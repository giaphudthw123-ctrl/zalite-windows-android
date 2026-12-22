//! UI-owned texture storage and cancellation-aware image request ownership.
use super::*;
use crate::media_resources::ResourceLru;
use std::cell::RefCell;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc,
};
use std::time::Instant;

pub(super) const CACHE_BYTES: u64 = 64 * 1024 * 1024;
pub(super) const AVATAR_CACHE_BYTES: u64 = 32 * 1024 * 1024;
pub(super) const HIDDEN_BYTES: u64 = 16 * 1024 * 1024;
pub(super) const IMAGE_BYTES: u64 = 16 * 1024 * 1024;

fn is_avatar_key(key: &str) -> bool {
    key.starts_with("ava_")
}

/// Identifies one image request; scope invalidation cancels every clone.
#[derive(Clone, Debug)]
pub struct MediaTicket {
    id: u64,
    cancelled: Arc<AtomicBool>,
}
impl MediaTicket {
    pub(super) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }
    pub(super) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

/// A completed buffer keeps its job permit until the UI consumes or discards it.
/// This bounds decoded buffers waiting in the otherwise unbounded event channel.
pub struct DecodedMedia {
    pub(super) image: egui::ColorImage,
    _pending_bytes: Option<rush::Gauge>,
    _permit: tokio::sync::OwnedSemaphorePermit,
}
impl DecodedMedia {
    pub(super) fn new(image: egui::ColorImage, permit: tokio::sync::OwnedSemaphorePermit) -> Self {
        Self {
            _pending_bytes: rush::gauge(Metric::DecodedBytes, image.pixels.len() as u64 * 4),
            image,
            _permit: permit,
        }
    }
}

/// Pending/failed keys preserve the old rendering API without frame-driven retries.
#[derive(Default)]
pub(super) struct PendingImages {
    pending: HashMap<String, (MediaTicket, Instant)>,
    failed: HashSet<String>,
}
impl PendingImages {
    pub(super) fn insert(&mut self, key: String) -> bool {
        if self.contains(&key) || self.failed.len() >= 4096 {
            return false;
        }
        // Keep avatar admission isolated from chat-photo bursts so switching into a media-heavy
        // conversation cannot starve sidebar or message avatars.
        let avatar = is_avatar_key(&key);
        let bucket_count = self
            .pending
            .keys()
            .filter(|existing| is_avatar_key(existing) == avatar)
            .count();
        if bucket_count >= 128 {
            return false;
        }
        self.pending
            .insert(key, (MediaTicket::new(), Instant::now()));
        true
    }
    pub(super) fn contains(&self, key: &str) -> bool {
        self.pending.contains_key(key) || self.failed.contains(key)
    }
    pub(super) fn is_pending(&self, key: &str) -> bool {
        self.pending.contains_key(key)
    }
    pub(super) fn retry(&mut self, key: String) -> bool {
        self.failed.remove(&key);
        self.insert(key)
    }
    pub(super) fn ticket(&self, key: &str) -> MediaTicket {
        self.pending
            .get(key)
            .map(|(t, _)| t.clone())
            .unwrap_or_else(|| {
                let t = MediaTicket::new();
                t.cancel();
                t
            })
    }
    pub(super) fn complete(&mut self, key: &str, ticket: &MediaTicket, success: bool) -> bool {
        if ticket.is_cancelled()
            || !self
                .pending
                .get(key)
                .is_some_and(|(t, _)| t.id == ticket.id)
        {
            return false;
        }
        self.pending.remove(key);
        if !success {
            self.failed.insert(key.to_owned());
        }
        true
    }
    pub(super) fn cancel_scope(&mut self, hd_only: bool) {
        self.pending.retain(|key, (t, _)| {
            let keep = hd_only && !key.starts_with("hd_");
            if !keep {
                t.cancel();
            }
            keep
        });
        self.failed.retain(|key| hd_only && !key.starts_with("hd_"));
    }
    pub(super) fn cancel_non_avatars(&mut self) {
        self.pending.retain(|key, (t, _)| {
            let keep = is_avatar_key(key);
            if !keep {
                t.cancel();
            }
            keep
        });
        self.failed.retain(|key| is_avatar_key(key));
    }
    fn expire(&mut self) {
        let expired: Vec<_> = self
            .pending
            .iter()
            .filter(|(_, (_, at))| at.elapsed() >= Duration::from_secs(35))
            .map(|(k, _)| k.clone())
            .collect();
        for key in expired {
            if let Some((ticket, _)) = self.pending.remove(&key) {
                ticket.cancel();
                self.failed.insert(key);
            }
        }
    }
}
impl Drop for PendingImages {
    fn drop(&mut self) {
        self.cancel_scope(false);
    }
}

/// Texture handles stay on the UI thread; LRU metadata uses interior mutability for render reads.
/// Avatar textures (`ava_*`) live in a dedicated LRU so chat photos and chat switches never evict
/// visible sidebar or message avatars back to fallback initials.
pub(super) struct TextureCache {
    textures: HashMap<String, TextureHandle>,
    lru: RefCell<ResourceLru>,
    avatar_textures: HashMap<String, TextureHandle>,
    avatar_lru: RefCell<ResourceLru>,
}
impl Default for TextureCache {
    fn default() -> Self {
        Self {
            textures: HashMap::new(),
            lru: RefCell::new(ResourceLru::new(CACHE_BYTES)),
            avatar_textures: HashMap::new(),
            avatar_lru: RefCell::new(ResourceLru::new(AVATAR_CACHE_BYTES)),
        }
    }
}
impl TextureCache {
    pub(super) fn get(&self, key: &str) -> Option<&TextureHandle> {
        if is_avatar_key(key) {
            self.avatar_lru.borrow_mut().touch(key);
            return self.avatar_textures.get(key);
        }
        self.lru.borrow_mut().touch(key);
        self.textures.get(key)
    }
    pub(super) fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }
    pub(super) fn insert(&mut self, key: String, texture: TextureHandle) {
        // Live call frames are a separate, fixed-size set, never LRU history entries.
        if key.starts_with("call_") {
            self.textures.insert(key, texture);
            return;
        }
        let Some(bytes) = rgba_bytes(texture.size()) else {
            return;
        };
        if bytes > IMAGE_BYTES {
            return;
        }
        if is_avatar_key(&key) {
            let evicted = self.avatar_lru.borrow_mut().insert(key.clone(), bytes);
            self.avatar_textures.insert(key, texture);
            for evicted_key in evicted {
                self.avatar_textures.remove(&evicted_key);
            }
            return;
        }
        let evicted = self.lru.borrow_mut().insert(key.clone(), bytes);
        self.textures.insert(key, texture);
        for key in evicted {
            self.textures.remove(&key);
        }
    }
    pub(super) fn remove(&mut self, key: &str) {
        if is_avatar_key(key) {
            self.avatar_lru.borrow_mut().remove(key);
            self.avatar_textures.remove(key);
            return;
        }
        self.lru.borrow_mut().remove(key);
        self.textures.remove(key);
    }
    fn trim(&mut self, budget: u64) {
        for key in self.lru.borrow_mut().set_budget(budget) {
            self.textures.remove(&key);
        }
    }
    fn clear(&mut self) {
        self.textures.clear();
        self.lru.borrow_mut().clear();
        self.avatar_textures.clear();
        self.avatar_lru.borrow_mut().clear();
    }
    fn clear_hd(&mut self) {
        let keys: Vec<_> = self
            .textures
            .keys()
            .filter(|k| k.starts_with("hd_"))
            .cloned()
            .collect();
        for key in keys {
            self.remove(&key);
        }
    }
}

pub(super) fn rgba_bytes(size: [usize; 2]) -> Option<u64> {
    u64::try_from(size[0])
        .ok()?
        .checked_mul(u64::try_from(size[1]).ok()?)?
        .checked_mul(4)
}

impl ZaloGuiApp {
    pub(super) fn release_viewer_images(&mut self) {
        self.loading_stickers.cancel_scope(true);
        self.sticker_textures.clear_hd();
    }
    pub(super) fn reset_media_account(&mut self) {
        self.loading_stickers.cancel_scope(false);
        self.sticker_textures.clear();
        self.image_viewer = None;
    }
    pub(super) fn trim_hidden_media(&mut self) {
        self.loading_stickers.cancel_non_avatars();
        self.sticker_textures.trim(HIDDEN_BYTES);
        self.shared_archive_cache = None;
        self.member_lookup_cache = None;
    }

    #[cfg(target_os = "windows")]
    pub(super) fn release_tray_textures(&mut self) {
        self.loading_stickers.cancel_scope(false);
        self.sticker_textures.trim(0);
        for key in self.sticker_textures.avatar_lru.borrow_mut().set_budget(4 * 1024 * 1024) {
            self.sticker_textures.avatar_textures.remove(&key);
        }
    }
    pub(super) fn update_media_cache(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::WindowFocused(true)))
        }) {
            self.media_hidden = false;
        }
        self.loading_stickers.expire();
        if self.media_hidden {
            return;
        }
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if minimized {
            let since = *self.media_minimized_at.get_or_insert_with(Instant::now);
            let delay = Duration::from_secs(45).saturating_sub(since.elapsed());
            if delay.is_zero() {
                if !self.media_minimized_trimmed {
                    self.trim_hidden_media();
                    self.media_minimized_trimmed = true;
                }
            } else {
                ctx.request_repaint_after(delay);
            }
        } else {
            self.media_minimized_at = None;
            self.media_minimized_trimmed = false;
            self.sticker_textures.trim(CACHE_BYTES);
            self.sticker_textures.avatar_lru.borrow_mut().set_budget(AVATAR_CACHE_BYTES);
        }
        if !self.loading_stickers.pending.is_empty() {
            ctx.request_repaint_after(Duration::from_secs(35));
        }
        if !self.loading_stickers.failed.is_empty() {
            egui::Area::new(egui::Id::new("media_retry"))
                .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -124.0])
                .show(ctx, |ui| {
                    if ui
                        .button(format!(
                            "Thử tải lại ảnh ({})",
                            self.loading_stickers.failed.len()
                        ))
                        .on_hover_text(
                            "Một số ảnh không tải được. Bấm để thử lại các ảnh đang xem.",
                        )
                        .clicked()
                    {
                        self.loading_stickers.failed.clear();
                    }
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancelled_result_cannot_complete_new_request_with_same_key() {
        let mut pending = PendingImages::default();
        assert!(pending.insert("hd_a".into()));
        let old = pending.ticket("hd_a");
        pending.cancel_scope(true);
        assert!(old.is_cancelled());
        assert!(pending.insert("hd_a".into()));
        let new = pending.ticket("hd_a");
        assert!(!pending.complete("hd_a", &old, true));
        assert!(pending.contains("hd_a"));
        assert!(pending.complete("hd_a", &new, true));
    }
    #[test]
    fn failure_requires_user_retry_and_hd_cancel_keeps_other_requests() {
        let mut pending = PendingImages::default();
        pending.insert("ava_a".into());
        let avatar = pending.ticket("ava_a");
        pending.insert("hd_a".into());
        pending.cancel_scope(true);
        assert!(!avatar.is_cancelled());
        assert!(pending.complete("ava_a", &avatar, false));
        assert!(!pending.insert("ava_a".into()));
        pending.failed.clear();
        assert!(pending.insert("ava_a".into()));
    }
    #[test]
    fn texture_eviction_releases_handles_and_preserves_recent_image() {
        let ctx = egui::Context::default();
        let initial = ctx.tex_manager().read().num_allocated();
        let mut cache = TextureCache::default();
        cache.trim(8);
        for key in ["a", "b"] {
            cache.insert(
                key.into(),
                ctx.load_texture(
                    key,
                    egui::ColorImage::new([1, 1], Color32::WHITE),
                    Default::default(),
                ),
            );
        }
        cache.get("a");
        cache.insert(
            "c".into(),
            ctx.load_texture(
                "c",
                egui::ColorImage::new([1, 1], Color32::WHITE),
                Default::default(),
            ),
        );
        assert!(cache.get("b").is_none());
        assert!(cache.get("a").is_some());
        assert_eq!(cache.lru.borrow().used(), 8);
        assert_eq!(ctx.tex_manager().read().num_allocated(), initial + 2);
        cache.clear();
        assert_eq!(cache.lru.borrow().used(), 0);
        assert_eq!(ctx.tex_manager().read().num_allocated(), initial);
        assert_eq!(rgba_bytes([usize::MAX, usize::MAX]), None);
    }
    #[test]
    fn cache_accounting_measurement_for_repeated_media_navigation() {
        let started = Instant::now();
        let mut lru = ResourceLru::new(CACHE_BYTES);
        let bytes_per_image = 4 * 1024 * 1024;
        let mut maximum = 0;
        for round in 0..3 {
            lru.set_budget(CACHE_BYTES);
            for image in 0..120 {
                lru.insert(format!("{round}_{image}"), bytes_per_image);
                maximum = maximum.max(lru.used());
                assert!(lru.used() <= CACHE_BYTES);
            }
            lru.set_budget(HIDDEN_BYTES);
            assert!(lru.used() <= HIDDEN_BYTES);
        }
        println!("{{\"task\":\"media_cache_accounting\",\"images_per_round\":120,\"rounds\":3,\"rgba_bytes_per_image\":{bytes_per_image},\"old_unbounded_first_round_bytes\":{},\"bounded_max_bytes\":{maximum},\"trimmed_bytes\":{},\"elapsed_us\":{}}}", 120 * bytes_per_image, lru.used(), started.elapsed().as_micros());
    }
    #[test]
    fn admission_is_bounded_and_account_reset_cancels_all_scopes() {
        let mut pending = PendingImages::default();
        for n in 0..128 {
            assert!(pending.insert(format!("image_{n}")));
        }
        assert!(!pending.insert("overflow".into()));
        let ticket = pending.ticket("image_1");
        pending.cancel_scope(false);
        assert!(ticket.is_cancelled());
        assert!(!pending.complete("image_1", &ticket, true));
        assert!(pending.insert("overflow".into()));
    }
    #[test]
    fn expired_or_dropped_requests_cancel_their_workers() {
        let mut pending = PendingImages::default();
        pending.insert("image".into());
        let ticket = pending.ticket("image");
        pending.pending.get_mut("image").unwrap().1 = Instant::now() - Duration::from_secs(36);
        pending.expire();
        assert!(ticket.is_cancelled());
        assert!(!pending.insert("image".into()));
        pending.insert("another".into());
        let other = pending.ticket("another");
        drop(pending);
        assert!(other.is_cancelled());
    }
    #[test]
    fn queued_image_keeps_admission_permit_until_consumed() {
        let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(1));
        let permit = semaphore.clone().try_acquire_owned().unwrap();
        let decoded = DecodedMedia::new(egui::ColorImage::new([1, 1], Color32::WHITE), permit);
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(decoded).ok().unwrap();
        assert_eq!(semaphore.available_permits(), 0);
        drop(rx.recv().unwrap());
        assert_eq!(semaphore.available_permits(), 1);
    }
    #[test]
    fn avatars_survive_photo_lru_overflow_and_hidden_trim() {
        let ctx = egui::Context::default();
        let mut cache = TextureCache::default();
        cache.trim(16);
        for i in 0..24 {
            let key = format!("ava_{i}");
            cache.insert(
                key.clone(),
                ctx.load_texture(
                    key,
                    egui::ColorImage::new([4, 4], Color32::WHITE),
                    Default::default(),
                ),
            );
        }
        // Flood the shared media LRU well past its 16-byte test budget and trim to 0.
        for i in 0..20 {
            let key = format!("msg_photo_{i}");
            cache.insert(
                key.clone(),
                ctx.load_texture(
                    key,
                    egui::ColorImage::new([4, 4], Color32::WHITE),
                    Default::default(),
                ),
            );
        }
        cache.trim(HIDDEN_BYTES);
        for i in 0..24 {
            assert!(
                cache.get(&format!("ava_{i}")).is_some(),
                "avatar ava_{i} must survive chat-photo LRU overflow and hidden trim"
            );
        }
    }
    #[test]
    fn pending_is_pending_and_retry_distinguish_failed_keys() {
        let mut pending = PendingImages::default();
        assert!(pending.insert("msg_photo_1".into()));
        assert!(pending.is_pending("msg_photo_1"));
        let ticket = pending.ticket("msg_photo_1");
        assert!(pending.complete("msg_photo_1", &ticket, false));
        assert!(pending.contains("msg_photo_1"));
        assert!(!pending.is_pending("msg_photo_1"));
        assert!(pending.retry("msg_photo_1".into()));
        assert!(pending.is_pending("msg_photo_1"));
    }
    #[test]
    fn media_burst_does_not_starve_avatar_pending_admission() {
        let mut pending = PendingImages::default();
        for n in 0..128 {
            assert!(pending.insert(format!("msg_photo_{n}")));
        }
        assert!(!pending.insert("msg_photo_overflow".into()));
        assert!(pending.insert("ava_sidebar_0".into()));
        assert!(pending.is_pending("ava_sidebar_0"));
    }
}
