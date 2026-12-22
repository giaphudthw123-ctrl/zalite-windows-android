use super::*;

/// Cached originals may be left by older builds that accepted arbitrary HTTP 200 bodies.
fn invalid_video_prefix(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes).trim_start().to_ascii_lowercase();
    bytes.len() < 8 || bytes.starts_with(b"\xff\xd8\xff") || bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(b"GIF8") || bytes.get(8..12) == Some(b"WEBP")
        || text.starts_with('<') || text.starts_with('{') || text.starts_with("#extm3u")
}

/// Probe only a private cache entry. A missing decoder or timeout never invalidates a file.
async fn cached_video_valid(path: &std::path::Path) -> Result<bool, String> {
    use std::process::Stdio;
    use tokio::io::AsyncReadExt;
    let mut file = tokio::fs::File::open(path).await.map_err(|_| "Không đọc được tệp đệm video.")?;
    let mut prefix = [0u8; 128];
    let n = file.read(&mut prefix).await.map_err(|_| "Không đọc được tệp đệm video.")?;
    if invalid_video_prefix(&prefix[..n]) {
        return Ok(false);
    }
    let mut probe = tokio::process::Command::from(crate::video_tools::ffmpeg_command());
    probe.args(["-nostdin", "-loglevel", "error", "-protocol_whitelist", "file,pipe", "-i"])
        .arg(path).args(["-map", "0:v:0", "-frames:v", "1", "-vf", "scale=2:2", "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
        .stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    probe.creation_flags(0x08000000);
    let out = tokio::time::timeout(Duration::from_secs(15), probe.output()).await
        .map_err(|_| "Quá thời gian kiểm tra video.")?
        .map_err(|_| "Không khởi động được FFmpeg để kiểm tra video.")?;
    Ok(out.status.success() && out.stdout.len() == 16)
}

fn video_download_error(error: crate::media_resources::MediaError) -> String {
    use crate::media_resources::MediaError::*;
    match error {
        TooLarge => "Video vượt giới hạn cache 512 MB.",
        Cancelled => "Đã dừng tải video.",
        Timeout => "Quá thời gian tải video. Hãy thử lại.",
        Offline => "Kết nối tải video bị gián đoạn.",
        NotFound | Http(410) => "Video không còn trên máy chủ hoặc đã hết hạn.",
        Http(401 | 403) => "Máy chủ từ chối truy cập video. Liên kết có thể đã hết hạn.",
        Http(300..=399) => "Máy chủ chuyển hướng tải video. ZaLite đã dừng để bảo vệ phiên.",
        Http(code) => return format!("Máy chủ tải video trả lỗi HTTP {code}."),
        Io => "Không thể ghi tệp video vào bộ nhớ đệm.",
        Decoder => "Dữ liệu nhận được không phải video hợp lệ.",
        AccountMismatch => "Phiên xem video đã thay đổi.",
    }.to_string()
}

/// A failed cache probe permits exactly one fresh download. The replacement is atomic.
async fn ensure_video_cache<F, Fut>(path: &std::path::Path, fetch: F) -> Result<bool, String>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    if path.is_file() && cached_video_valid(path).await? {
        return Ok(false);
    }
    fetch().await?;
    if !cached_video_valid(path).await? {
        return Err("Tệp tải về không chứa khung hình video hợp lệ.".into());
    }
    Ok(true)
}

#[cfg(test)]
mod video_cache_tests {
    use super::*;
    #[tokio::test]
    async fn video_startup_recovers_bad_cache_once() {
        let root = std::env::temp_dir().join(format!("zalite-play-{}", std::process::id()));
        let cache = crate::media_resources::PrivateMediaCache::new(&root, "fixture").unwrap();
        let key = crate::media_resources::MediaKey {
            account: "fixture".into(), thread: "two".into(), message: "22".into(),
            quality: crate::media_resources::MediaQuality::Original,
        };
        let path = cache.path_for(&key).unwrap();
        for bad in [&b""[..], b"<html>error", b"\xff\xd8\xff000000", b"GIF89a0000"] {
            std::fs::write(&path, bad).unwrap();
            assert!(!cached_video_valid(&path).await.unwrap());
            let mut downloads = 0;
            let result = ensure_video_cache(&path, || async {
                downloads += 1;
                std::fs::write(&path, bad).unwrap();
                Ok(())
            }).await;
            assert!(result.is_err());
            assert_eq!(downloads, 1);
        }
        std::fs::remove_dir_all(root).unwrap();
        use crate::media_resources::MediaError;
        assert!(video_download_error(MediaError::Http(302)).contains("chuyển hướng"));
        assert_ne!(video_download_error(MediaError::NotFound), video_download_error(MediaError::Io));
    }
}

/// The worker serializes starts and stops; only the active generation may cancel its job.
#[derive(Default)]
struct VideoJob {
    current: Option<(u64, tokio::task::JoinHandle<()>)>,
}

impl VideoJob {
    async fn cancel(&mut self, generation: Option<u64>) -> bool {
        if generation.is_some_and(|id| !self.current.as_ref().is_some_and(|(active, _)| *active == id)) {
            return false;
        }
        if let Some((id, task)) = self.current.take() {
            task.abort();
            let _ = task.await;
            crate::video_player::stop(id);
        }
        true
    }
}

#[cfg(test)]
#[tokio::test]
async fn video_lifecycle_stale_stop_cannot_cancel_next_play() {
    let mut video = VideoJob { current: Some((77, tokio::spawn(std::future::pending()))) };
    assert!(!video.cancel(Some(76)).await);
    assert_eq!(video.current.as_ref().map(|entry| entry.0), Some(77));
    assert!(video.cancel(Some(77)).await);
    assert!(video.current.is_none());
}

const STARTUP_CACHE_INTERVAL: Duration = Duration::from_millis(900);

fn extend_push_roster(threads: &mut Vec<Thread>, known: &[(String, String, bool)]) {
    // The cloud entry and the first appearance of a contact take precedence.
    let mut seen = HashSet::with_capacity(known.len());
    let cloud = threads.first().map(|t| t.id.clone());
    threads.extend(known.iter().filter_map(|(id, name, is_group)| {
        if cloud.as_ref() == Some(id) || !seen.insert(id.as_str()) {
            return None;
        }
        Some(Thread {
            id: id.clone(),
            name: name.clone(),
            is_group: *is_group,
            ..Default::default()
        })
    }));
}

fn local_history_page(
    store: &crate::store::MessageStore,
    thread_id: &str,
    page: &super::history_pages::LocalHistoryPage,
) -> anyhow::Result<Vec<ChatMessage>> {
    use super::history_pages::LocalHistoryPage;
    match page {
        LocalHistoryPage::Recent => store.timeline_page(thread_id, None, CHAT_RENDER_STEP),
        LocalHistoryPage::Before { ts, id } => {
            store.timeline_page(thread_id, Some((*ts, id.as_str())), CHAT_RENDER_STEP)
        }
        LocalHistoryPage::PreviouslyLoaded(from) => store.timeline_since(thread_id, *from),
    }
}

pub(super) fn persist_snapshot(
    store: &mut crate::store::MessageStore,
    threads: &[Thread],
    startup_cache: Option<Vec<Thread>>,
) -> anyhow::Result<Vec<Thread>> {
    let inserted = crate::store::persist_threads(store, threads)?;
    rush::add(Metric::QueuedDbInserted, inserted as u64);
    Ok(startup_cache.unwrap_or_else(|| {
        let snapshot = crate::chat::startup_thread_snapshot(threads);
        if rush::enabled() {
            rush::add(Metric::WorkerCacheBuilds, 1);
            rush::add(Metric::WorkerCacheRows, rush::rows(&snapshot));
        }
        snapshot
    }))
}

pub(super) struct StartupCacheBatch {
    owner_uid: String,
    threads: Vec<Thread>,
    revision: u64,
    deadline: tokio::time::Instant,
}

impl StartupCacheBatch {
    pub(super) fn owner_matches(active: Option<&str>, owner: &str) -> bool {
        let matches = active == Some(owner);
        if !matches {
            rush::add(Metric::WrongOwner, 1);
        }
        matches
    }

    pub(super) fn finish_write(
        slot: &mut Option<Self>,
        owner: &str,
        cache: Option<Vec<Thread>>,
        revision: u64,
        now: tokio::time::Instant,
    ) -> bool {
        let Some(cache) = cache else {
            rush::add(Metric::DbErr, 1);
            return false;
        };
        rush::add(Metric::DbOk, 1);
        Self::stage(slot, owner.to_owned(), cache, revision, now);
        true
    }

    pub(super) fn deadline(&self) -> tokio::time::Instant {
        self.deadline
    }

    fn stage(
        slot: &mut Option<Self>,
        owner_uid: String,
        threads: Vec<Thread>,
        revision: u64,
        now: tokio::time::Instant,
    ) {
        rush::add(Metric::Staged, 1);
        if slot.is_some() {
            rush::add(Metric::Replaced, 1);
        }
        let deadline = slot.as_ref().filter(|pending| pending.owner_uid == owner_uid)
            .map_or(now + STARTUP_CACHE_INTERVAL, |pending| pending.deadline);
        *slot = Some(Self { owner_uid, threads, revision, deadline });
    }

    pub(super) fn discard(slot: &mut Option<Self>) {
        if slot.take().is_some() {
            rush::add(Metric::CacheDiscarded, 1);
        }
    }

    async fn flush(slot: &mut Option<Self>) {
        if Self::flush_with(slot, crate::chat::write_deferred_thread_cache).await.is_err() {
            crate::logger::log_error("thread_cache", "Could not write startup history cache");
        }
    }

    pub(super) async fn flush_with(
        slot: &mut Option<Self>,
        writer: impl FnOnce(&[Thread], &str, u64) -> anyhow::Result<Metric> + Send + 'static,
    ) -> anyhow::Result<()> {
        let Some(Self { owner_uid, threads, revision, .. }) = slot.take() else { return Ok(()); };
        rush::add(Metric::Flushes, 1);
        // Count the final outcome on the receiver, including a failed blocking job.
        let result = tokio::task::spawn_blocking(move || {
            writer(&threads, &owner_uid, revision)
        }).await.map_err(anyhow::Error::from).and_then(|result| result);
        rush::add(result.as_ref().copied().unwrap_or(Metric::CacheDeferredErr), 1);
        result.map(|_| ())
    }
}

// Only the login that issued a request may consume its expiry verdict.
fn same_active_login(live: &Session, request: &Session) -> bool {
    let (Some(active), Some(sent)) = (&live.login, &request.login) else {
        return false;
    };
    active.uin == sent.uin
        && std::sync::Arc::ptr_eq(&live.jar, &request.jar)
        && live.zpw_sek.is_some()
        && live.zpw_sek == request.zpw_sek
}

fn expire_if_current(live: &mut Session, request: &Session, path: &str) -> bool {
    if !same_active_login(live, request) {
        return false;
    }
    live.mark_expired();
    if live.save_to_file(path).is_err() {
        crate::logger::log_error("gui::expiry", "Không lưu được trạng thái phiên hết hạn");
    }
    live.logout();
    true
}

fn begin_login_qr(live: &mut Session) -> bool {
    if live.login.is_some() && !live.is_expired_marked() {
        return false;
    }
    live.logout();
    true
}

async fn report_session_expiry(
    session: &tokio::sync::Mutex<Session>,
    request: &Session,
    gui_tx: &GuiTx,
    ctx: &egui::Context,
    message: &str,
) {
    let mut live = session.lock().await;
    if expire_if_current(&mut live, request, "session.json") {
        let _ = gui_tx.send(GuiEvent::SessionExpired(message.to_owned()));
        if let Some(tx) = WORKER_TX.get() {
            let _ = tx.send(WorkerCmd::RequestQr);
        }
        ctx.request_repaint();
    }
}

/// Thread (id, name, is_group) list the poll timer maps incoming messages onto; the GUI
/// republishes it whenever its threads change.
pub(super) static KNOWN_THREADS: std::sync::Mutex<Vec<(String, String, bool)>> =
    std::sync::Mutex::new(Vec::new());

/// GIFs fetched per `@gif` query (the web client allows up to 50).
const GIF_RESULT_LIMIT: u32 = 30;

fn persist_app_settings(path: &std::path::Path, json: &str) -> std::io::Result<()> {
    std::fs::write(path, json)
}

async fn sync_thread_metadata(session: &Session, tx: &GuiTx) {
    let Some(login) = session.login.as_ref() else { return; };
    let requested_at = std::time::Instant::now();
    let (pins, unread) = tokio::join!(
        tokio::time::timeout(Duration::from_secs(10), crate::chat::get_pinned(session)),
        tokio::time::timeout(Duration::from_secs(10), crate::unread::fetch_manual_unread_marks(session)),
    );
    if let Ok(Ok(response)) = pins {
        if let Some(pins) = super::thread_state::confirmed_pin_list(&response) {
            let _ = tx.send(GuiEvent::PinnedSnapshotSynced {
                owner_uid: login.uin.clone(), requested_at, pins,
            });
        }
    }
    if let Ok(Ok(marks)) = unread {
        let _ = tx.send(GuiEvent::ManualUnreadSnapshotSynced {
            owner_uid: login.uin.clone(), requested_at, marks,
        });
    }
}

async fn prepare_app_quit(path: std::path::PathBuf, json: String, tx: &GuiTx) {
    let saved = tokio::task::spawn_blocking(move || persist_app_settings(&path, &json)).await;
    let _ = tx.send(GuiEvent::AppQuitPrepared(matches!(saved, Ok(Ok(())))));
}

/// Absolute cache directory for notification avatars; the native helper rejects relative paths.
fn notification_avatar_dir() -> Option<std::path::PathBuf> {
    Some(
        std::env::current_dir()
            .ok()?
            .join("media_cache/notification_avatar"),
    )
}

async fn cache_notification_avatar(
    session: &crate::session::Session,
    url: &str,
) -> Option<std::path::PathBuf> {
    const MAX_AVATAR_BYTES: usize = 2 * 1024 * 1024;
    if !crate::session::is_trusted_zalo_url(url) {
        return None;
    }
    let dir = notification_avatar_dir()?;
    crate::data_dir::ensure_private_dir(&dir).ok()?;
    let path = dir.join(format!("{}.png", crate::crypto::md5_hex(url)));
    if path.is_file() {
        return Some(path);
    }
    let response = session.http.get(url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = crate::media_resources::read_bounded_response(response, MAX_AVATAR_BYTES)
        .await
        .ok()?;
    let path_for_decode = path.clone();
    tokio::task::spawn_blocking(move || {
        let format = image::guess_format(&bytes).ok()?;
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes));
        reader.set_format(format);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(32 * 1024 * 1024);
        reader.limits(limits);
        let decoded = reader.decode().ok()?.thumbnail(256, 256);
        let mut encoded = std::io::Cursor::new(Vec::new());
        decoded
            .write_to(&mut encoded, image::ImageFormat::Png)
            .ok()?;
        crate::data_dir::write_private_file(&path_for_decode, encoded.get_ref()).ok()?;
        Some(path_for_decode)
    })
    .await
    .ok()
    .flatten()
}

pub enum WorkerCmd {
    GroupPoll {
        owner_uid: String,
        request_id: u64,
        poll_id: String,
        vote: Option<(crate::chat::poll::PollCardData, Vec<i64>)>,
    },
    /// Save the last settings snapshot in command order before acknowledging quit.
    PrepareAppQuit {
        json: String,
    },
    StartVideo {
        account: String,
        thread: String,
        message: String,
        generation: u64,
        url: String,
        start_at_seconds: f32,
        volume: f32,
    },
    StopVideo {
        generation: u64,
    },
    SetVideoVolume {
        generation: u64,
        volume: f32,
    },
    StartVoicePlayback {
        account: String,
        thread: String,
        message: String,
        generation: u64,
        url: String,
    },
    StopVoicePlayback {
        message: String,
    },
    VoiceStart {
        account: String,
        generation: u64,
        thread: String,
        is_group: bool,
    },
    VoiceStop {
        generation: u64,
        cancel: bool,
    },
    VoiceEncoded {
        account: String,
        generation: u64,
        thread: String,
        is_group: bool,
        result: Result<crate::voice::VoiceRecord, String>,
    },
    FetchDocPreview {
        account: String,
        generation: u64,
        url: String,
        name: String,
    },
    Productivity {
        account: String,
        action: crate::productivity::Action,
    },
    /// Download or install the video tools after a user action.
    InstallVideoTools,
    /// Re-scan FFmpeg and media devices off the UI thread.
    RefreshVideoTools,
    /// Persist a settings snapshot without filesystem work on the UI thread.
    SaveAppSettings {
        json: String,
    },
    PickDownloadDirectory,
    /// Read OS authorization without prompting.
    ReadNotificationAuthorization {
        request_id: u64,
    },
    /// Request OS authorization (Settings click, or once at macOS startup).
    RequestNotificationAuthorization {
        request_id: u64,
    },
    /// Post a native OS notification for an incoming message.
    PostNativeNotification {
        title: String,
        body: String,
        avatar_url: Option<String>,
    },
    RequestQr,
    LoginPassword {
        phone: String,
        pass: String,
    },
    RefreshThreads,
    RefreshThreadsManual,
    PollMessages,
    LoadGroupHistory {
        group_id: String,
        is_group: bool,
        /// Messages the GUI already holds. SQLite is read `have + 300` deep, so each
        /// "Tải thêm" reaches further back instead of re-reading the same newest 500.
        have: usize,
    },
    ReadLocalHistoryPage {
        owner_uid: String,
        request: u64,
        thread_id: String,
        page: super::history_pages::LocalHistoryPage,
    },
    SearchReleasedHistory {
        owner_uid: String,
        query: String,
        token: u64,
        earliest: HashMap<String, i64>,
    },
    /// Page group / Cloud history back from the server into SQLite: (id, name, is_group).
    SyncHistory {
        threads: Vec<(String, String, bool)>,
    },
    SendMessage {
        owner_uid: String,
        epoch: u64,
        to_id: String,
        text: String,
        is_group: bool,
        /// Keep raw input, reply and mention metadata until the worker has an outcome.
        draft: Box<crate::productivity::Draft>,
    },
    SendContactCard {
        account: String,
        thread: String,
        is_group: bool,
        contact: crate::chat::SidebarMember,
    },
    Forward {
        target_id: String,
        target_is_group: bool,
        msg: ChatMessage,
        target_name: String,
        /// Optional text sent right after the forwarded message (share dialog note).
        note: Option<String>,
    },
    React {
        to_id: String,
        is_group: bool,
        msg: ChatMessage,
        reaction: String,
    },
    DeleteForMe {
        to_id: String,
        is_group: bool,
        msg: ChatMessage,
    },
    RecallMessage {
        to_id: String,
        is_group: bool,
        msg: ChatMessage,
    },
    SendSticker {
        to_id: String,
        sticker_id: u64,
        cate_id: u64,
        sticker_type: u32,
        is_group: bool,
    },
    /// Read the account's conversation labels ("Phân loại").
    FetchConvLabels,
    /// GIF search for the composer `@gif` command; an empty query means trending.
    SearchGifs {
        query: String,
        seq: u64,
    },
    ListPersonalGifs,
    ImportPersonalGif,
    DeletePersonalGif {
        id: String,
    },
    SendGif {
        to_id: String,
        is_group: bool,
        item: crate::chat::GifItem,
        src: i32,
    },
    PickAndSendAttachment {
        owner_uid: String,
        epoch: u64,
        to_id: String,
        is_group: bool,
        images_only: bool,
        caption: String,
        preset_path: Option<std::path::PathBuf>,
        original_hd: bool,
    },
    /// Pick, validate, and privately copy an image for the quick-message editor.
    PickQuickMessageImage {
        request_id: u64,
    },
    PasteQuickMessageImage {
        owner_uid: String,
        request_id: u64,
    },
    LoadOwnProfile {
        owner_uid: String,
        request_id: u64,
    },
    SaveOwnProfile {
        owner_uid: String,
        request_id: u64,
        draft: crate::profile::ProfileDraft,
    },
    PickCatalogImage {
        account: String,
        request_id: u64,
    },
    CatalogImageSelected {
        account: String,
        request_id: u64,
        source: std::path::PathBuf,
    },
    PreviewCatalogImage {
        account: String,
        path: String,
    },
    /// Remove an unreferenced image from the managed quick-message directory.
    DeleteQuickMessageImage {
        path: String,
    },
    TriggerScreenshot,
    SendTyping {
        thread_id: String,
        is_group: bool,
    },
    FetchStickerImage {
        ticket: super::media_cache::MediaTicket,
        key: String,
        url: String,
    },
    FetchChatPhoto {
        ticket: super::media_cache::MediaTicket,
        key: String,
        url: String,
        thumbnail: Option<String>,
    },
    #[cfg(target_os = "windows")]
    CopyChatImage {
        account: String,
        url: String,
    },
    /// Rasterise a colour emoji cluster from the system emoji font. Terminal events are
    /// `MediaImageFinished` carries the same key and cancellation ticket.
    RasterizeEmoji {
        ticket: super::media_cache::MediaTicket,
        key: String,
        cluster: String,
    },
    FetchStickerStore,
    FetchStickerPack {
        cate_id: u64,
        name: String,
    },
    SearchStickers {
        keyword: String,
    },
    SuggestComposerStickers {
        keyword: String,
    },
    ParseLinkPreview {
        owner_uid: String,
        url: String,
    },
    LookupPhone {
        phone: String,
    },
    LookupUsername {
        username: String,
    },
    ResolveZaloGroupLink {
        url: String,
    },
    JoinZaloGroupLink {
        url: String,
    },
    StartCall {
        partner_id: String,
        partner_name: String,
        partner_avatar: Option<String>,
        is_video: bool,
        is_group: bool,
    },
    AnswerCall {
        call_id: i64,
        accept: bool,
        cam_start_off: bool,
    },
    SetCallMediaState {
        is_on_mic: bool,
        is_on_cam: bool,
    },
    InviteGroupCallMembers {
        user_ids: Vec<String>,
    },
    EndCall,
    AddFriend {
        user_id: String,
        user_name: String,
    },
    CheckFriendStatus {
        user_id: String,
    },
    AcceptFriend {
        user_id: String,
        user_name: String,
    },
    RejectFriend {
        user_id: String,
        user_name: String,
    },
    UndoFriend {
        user_id: String,
        user_name: String,
    },
    PersistThreads {
        probe: Option<rush::PendingWrite>,
        owner_uid: String,
        epoch: u64,
        write: u64,
        threads: Vec<Thread>,
        startup_cache: Option<Vec<Thread>>,
    },
    RecordThreadRead {
        owner_uid: String,
        thread_id: String,
        message_id: String,
    },
    CheckForUpdates {
        silent: bool,
    },
    DownloadAndApplyUpdate {
        download_url: String,
        asset_name: String,
        target_version: String,
        expected_sha256: Option<String>,
    },
    Logout,
    /// Delete local message data (`zalo_history.db` + `threads_cache.json`) without
    /// touching credentials. Separate from [`WorkerCmd::Logout`] by design (#21).
    WipeLocalData,
    ChangeThreadState {
        owner_uid: String,
        request_id: u64,
        thread_id: String,
        is_group: bool,
        change: super::thread_state::ThreadChange,
    },
    /// Reload pinned board items for one conversation (server is the source of truth).
    RefreshBoardPins {
        thread_id: String,
        is_group: bool,
    },
    /// Pin/unpin a single chat message through the group-board API (#119 follow-up).
    PinMessage {
        thread_id: String,
        is_group: bool,
        msg: crate::chat::ChatMessage,
        pin: bool,
        /// Board topic id, required to unpin a previously pinned message.
        topic_id: String,
    },
    MuteThread {
        thread_id: String,
        is_group: bool,
        duration_sec: i64,
        mute: bool,
    },
    HideThread {
        thread_id: String,
        is_group: bool,
        hide: bool,
    },
    DeleteThread {
        thread_id: String,
        is_group: bool,
        last_cli_msg_id: String,
    },
    FetchGroupMembers {
        group_id: String,
    },
    RefreshMessageQueues {
        threads: Vec<Thread>,
    },
    SyncPhoneMessages {
        threads: Vec<Thread>,
        platform: crate::history_sync::PhonePlatform,
    },
    SetProxy {
        proxy_url: String,
    },
    DownloadFile {
        account: String,
        key: String,
        url: String,
        file_name: String,
        download_dir: String,
    },
    SendSeen {
        thread_id: String,
        is_group: bool,
        last_msg_id: String,
    },
    SwitchAccount {
        target_uin: String,
    },
    RefreshSavedAccounts {
        account: String,
        delete: Option<String>,
    },
}

pub(super) static WORKER_TX: std::sync::OnceLock<tokio::sync::mpsc::UnboundedSender<WorkerCmd>> =
    std::sync::OnceLock::new();

pub(super) fn extract_msg_id(resp: &serde_json::Value) -> String {
    resp.get("data")
        .and_then(|d| d.get("msgId"))
        .and_then(|v| match v {
            serde_json::Value::String(s) => Some(s.clone()),
            serde_json::Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .unwrap_or_default()
}

pub(super) fn resp_error_code(resp: &serde_json::Value) -> Option<i64> {
    resp.get("error_code")
        .and_then(serde_json::Value::as_i64)
        .filter(|c| *c != 0)
}

fn prepare_avatar_texture(image: image::DynamicImage) -> image::RgbaImage {
    let rgba = image.to_rgba8();
    let target_side = rgba.width().max(rgba.height()).clamp(32, 160);
    let longest_side = rgba.width().max(rgba.height()).max(1);
    let scale = target_side as f64 / longest_side as f64;
    let fitted_width = ((rgba.width() as f64 * scale).round() as u32).max(1);
    let fitted_height = ((rgba.height() as f64 * scale).round() as u32).max(1);
    let fitted = image::imageops::resize(
        &rgba,
        fitted_width,
        fitted_height,
        image::imageops::FilterType::Triangle,
    );
    let mut canvas = image::RgbaImage::new(target_side, target_side);
    let x = (target_side - fitted.width()) / 2;
    let y = (target_side - fitted.height()) / 2;
    image::imageops::overlay(&mut canvas, &fitted, i64::from(x), i64::from(y));
    canvas
}

async fn handle_sync_v2_batch(
    s: &Session,
    tx: &GuiTx,
    ctx: &egui::Context,
    url: &str,
    sync_id: &str,
    batch_type: u8,
    is_last: bool,
) {
    let result = async {
        if !matches!(batch_type, 1 | 2) {
            anyhow::bail!("Unsupported Sync V2 batch type");
        }
        if batch_type != 2 {
            // A data event may be scheduled before its metadata task has finished.
            let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
            while !crate::history_sync::has_sync_v2_session(sync_id) {
                if crate::history_sync::v2_transfer(sync_id).is_none()
                    || tokio::time::Instant::now() >= deadline
                {
                    anyhow::bail!("Chưa nhận metadata của phiên Sync V2.");
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        let _decode_guard = crate::history_sync::V2_BATCH_LOCK.lock().await;
        if crate::history_sync::v2_transfer(sync_id).is_none() {
            anyhow::bail!("Phiên Sync V2 đã kết thúc.");
        }
        if batch_type == 2 {
            let meta = crate::history_sync::import_sync_v2_meta(s, url).await?;
            crate::history_sync::record_sync_v2_session(sync_id, &meta.session_id);
            Ok(0)
        } else {
            crate::history_sync::import_sync_v2_messages(s, url).await
        }
    }
    .await;
    crate::history_sync::finish_v2_batch(sync_id, result, batch_type != 2 && is_last);
    if let Some(state) = crate::history_sync::v2_transfer(sync_id) {
        let note = if let Some(error) = state.failure {
            error
        } else if state.saw_last && state.pending == 0 {
            format!("Đã tải và lưu {} tin nhắn từ điện thoại.", state.imported)
        } else {
            format!(
                "Đang tải lịch sử điện thoại: đã lưu {} tin nhắn…",
                state.imported
            )
        };
        crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
        let _ = tx.send(GuiEvent::StatusUpdate(note));
        ctx.request_repaint();
    }
}

pub(super) fn spawn_session_worker(session: Session, gui_tx: GuiTx, egui_ctx: egui::Context) {
    let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel::<WorkerCmd>();
    let _ = WORKER_TX.set(cmd_tx);

    let session = std::sync::Arc::new(tokio::sync::Mutex::new(session));
    let poll_state =
        std::sync::Arc::new(tokio::sync::Mutex::new(crate::chat::PollState::default()));
    let ctrl_poll_state = std::sync::Arc::new(tokio::sync::Mutex::new(
        crate::call::CtrlPollState::default(),
    ));

    std::thread::Builder::new()
        .name("zalo-worker".into())
        .spawn(move || {
            rush::start();
            // Lightweight 2-thread async runtime to keep memory & CPU footprint minimal
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap();

            rt.block_on(async move {
                if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::RefreshVideoTools);
                }
                {
                    let s = session.lock().await.clone();
                    let _ = crate::login::get_server_info(&s).await;
                }
                // Message poll timer. It used to live in the GUI's update(), which forced a full
                // repaint every 1.2 s just to fire it. The PollMessages handler skips while a
                // long-poll is in flight and when logged out.
                tokio::spawn(async {
                    let mut tick = tokio::time::interval(Duration::from_millis(1200));
                    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                    loop {
                        tick.tick().await;
                        if let Some(tx) = WORKER_TX.get() {
                            let _ = tx.send(WorkerCmd::PollMessages);
                        }
                    }
                });

                // Scheduled messages worker (#38)
                {
                    let s_sched = session.clone();
                    let gui_tx_sched = gui_tx.clone();
                    let ctx_sched = egui_ctx.clone();
                    tokio::spawn(async move {
                        let mut tick = tokio::time::interval(Duration::from_secs(2));
                        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                        loop {
                            tick.tick().await;
                            let now_ts = crate::login::unix_now() as i64;
                            let due = crate::scheduler::claim_due_scheduled_messages(
                                "zalo_history.db",
                                now_ts,
                            )
                            .unwrap_or_default();
                            if due.is_empty() {
                                continue;
                            }
                            let s = s_sched.lock().await.clone();
                            if s.login.is_none() {
                                for item in due {
                                    let _ = crate::scheduler::mark_scheduled_failed(
                                        "zalo_history.db",
                                        item.id,
                                        "Chưa đăng nhập phiên Zalo",
                                    );
                                }
                                let _ = gui_tx_sched.send(GuiEvent::ScheduledListUpdated);
                                ctx_sched.request_repaint();
                                continue;
                            }
                            for item in due {
                                let client_id = crate::chat::next_client_message_id();
                                let send_res = if item.is_group {
                                    crate::chat::send_group_message_with_client_id(&s, &item.thread_id, &item.text, client_id)
                                        .await
                                } else {
                                    crate::chat::send_message_with_client_id(&s, &item.thread_id, &item.text, client_id).await
                                };
                                match send_res {
                                    Ok(resp) => {
                                        if let Some(code) = resp_error_code(&resp) {
                                            let _ = crate::scheduler::mark_scheduled_failed(
                                                "zalo_history.db",
                                                item.id,
                                                &format!("Mã lỗi Zalo {code}"),
                                            );
                                        } else {
                                            let msg_id = extract_msg_id(&resp);
                                            let _ = crate::scheduler::mark_scheduled_sent(
                                                "zalo_history.db",
                                                item.id,
                                            );
                                            let _ = gui_tx_sched.send(GuiEvent::MessageSent {
                                                client_message_id: client_id.to_string(),
                                                thread_id: item.thread_id.clone(),
                                                text: item.text.clone(),
                                                msg_id,
                                                mentions: Vec::new(),
                                            });
                                        }
                                    }
                                    Err(e) => {
                                        let _ = crate::scheduler::mark_scheduled_failed(
                                            "zalo_history.db",
                                            item.id,
                                            &e.to_string(),
                                        );
                                    }
                                }
                            }
                            let _ = gui_tx_sched.send(GuiEvent::ScheduledListUpdated);
                            ctx_sched.request_repaint();
                        }
                    });
                }
                {
                    let s_kw = session.clone();
                    let gui_tx_kw = gui_tx.clone();
                    let ctx_kw = egui_ctx.clone();
                    tokio::spawn(async move {
                        let s = s_kw.lock().await.clone();
                        if s.login.is_some() {
                            if let Some(tx) = WORKER_TX.get() {
                                let _ = tx.send(WorkerCmd::RefreshThreads);
                            }
                            if let Ok(kws) = crate::chat::fetch_sticker_suggest_keywords(&s).await {
                                if !kws.is_empty() {
                                    let _ = gui_tx_kw
                                        .send(GuiEvent::StickerSuggestKeywordsLoaded(kws));
                                    ctx_kw.request_repaint();
                                }
                            }
                        }
                    });
                }

                let call_bridge = std::sync::Arc::new(crate::call::CallBridge::spawn(
                    session.clone(),
                    gui_tx.clone(),
                    egui_ctx.clone(),
                ));

                // 1) Real-time `zpw_ws` WebSocket loop for instant chat messages + VoIP events
                {
                    let s_ws = session.clone();
                    let cb = call_bridge.clone();
                    let gui_tx_ws = gui_tx.clone();
                    let ctx_ws = egui_ctx.clone();
                    tokio::spawn(async move {
                        let mut ws_rx: Option<
                            tokio::sync::mpsc::UnboundedReceiver<crate::socket::WsEvent>,
                        > = None;
                        let mut ws_sek = String::new();
                        loop {
                            let s_snap = s_ws.lock().await.clone();
                            if s_snap.login.is_some() {
                                let cur_sek = s_snap.zpw_sek.clone().unwrap_or_default();
                                if !cur_sek.is_empty() && (ws_rx.is_none() || ws_sek != cur_sek) {
                                    ws_sek = cur_sek;
                                    ws_rx = Some(crate::socket::spawn(s_snap.clone()));
                                }
                                if let Some(rx) = ws_rx.as_mut() {
                                    match tokio::time::timeout(
                                        Duration::from_millis(1500),
                                        rx.recv(),
                                    )
                                    .await
                                    {
                                        Ok(Some(ev)) => {
                                            crate::reactions::trace_ws_payload(
                                                ev.cmd,
                                                ev.sub_cmd,
                                                &ev.payload,
                                            );
                                            let data_node = ev
                                                .payload
                                                .get("data")
                                                .unwrap_or(&ev.payload);
                                            for voip_ev in
                                                crate::call::extract_voip_controls(data_node)
                                            {
                                                cb.handle_control_event(voip_ev);
                                            }
                                            crate::chat::dispatch_file_done_controls(data_node);
                                            let mute_evs = crate::chat::extract_mute_controls(
                                                data_node,
                                                crate::login::unix_now() as i64,
                                            );
                                            if !mute_evs.is_empty() {
                                                let _ = gui_tx_ws
                                                    .send(GuiEvent::MuteEventsReceived(mute_evs));
                                                ctx_ws.request_repaint();
                                            }
                                            let (typing_evs, seen_evs) =
                                                crate::chat::extract_typing_and_seen_controls(data_node);
                                            if !typing_evs.is_empty() {
                                                let _ = gui_tx_ws.send(GuiEvent::TypingEventsReceived(typing_evs));
                                                ctx_ws.request_repaint();
                                            }
                                            if !seen_evs.is_empty() {
                                                let _ = gui_tx_ws.send(GuiEvent::SeenEventsReceived(seen_evs));
                                                ctx_ws.request_repaint();
                                            }
                                            let react_evs =
                                                crate::reactions::parse_reaction_events(data_node);
                                            if !react_evs.is_empty() {
                                                let _ = gui_tx_ws
                                                    .send(GuiEvent::ReactionEventsReceived(react_evs));
                                                ctx_ws.request_repaint();
                                            }

                                            for sync_ev in
                                                crate::chat::extract_mobile_sync_controls(data_node)
                                            {
                                                crate::history_sync::record_android_control(&s_snap, &sync_ev);
                                                match sync_ev {
                                                    crate::chat::MobileSyncControlEvent::TransferAfterLogin {
                                                        temp_key,
                                                    } => {
                                                        crate::history_sync::set_latest_mobile_temp_key(&temp_key);
                                                        let known = crate::chat::load_threads_cache();
                                                        if let Some(wtx) = WORKER_TX.get() {
                                                            let _ = wtx.send(
                                                                WorkerCmd::RefreshMessageQueues { threads: known },
                                                            );
                                                        }
                                                    }
                                                    crate::chat::MobileSyncControlEvent::WaitingConfirmOnPhone { .. } => {
                                                        let note = "📲 Đang chờ bạn bấm 'Đồng bộ' trên màn hình Zalo điện thoại…".to_string();
                                                        crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                                                        let _ = gui_tx_ws.send(GuiEvent::StatusUpdate(note));
                                                        ctx_ws.request_repaint();
                                                    }
                                                    crate::chat::MobileSyncControlEvent::MobileBusyRestoring => {
                                                        let note = "⚠️ Điện thoại đang bận sao lưu/khôi phục phiên trước — hãy mở Zalo trên điện thoại xác nhận hoặc thử lại sau ít phút".to_string();
                                                        crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                                                        let _ = gui_tx_ws.send(GuiEvent::StatusUpdate(note));
                                                        ctx_ws.request_repaint();
                                                    }
                                                    crate::chat::MobileSyncControlEvent::UserConfirmed => {
                                                        let note = "📲 Điện thoại đã xác nhận đồng bộ — đang nén và đóng gói tin nhắn…".to_string();
                                                        crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                                                        let _ = gui_tx_ws.send(GuiEvent::StatusUpdate(note));
                                                        ctx_ws.request_repaint();
                                                    }
                                                    crate::chat::MobileSyncControlEvent::UserRejected => {
                                                        let note = "⚠️ Bạn đã từ chối yêu cầu đồng bộ tin nhắn trên điện thoại".to_string();
                                                        crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                                                        let _ = gui_tx_ws.send(GuiEvent::StatusUpdate(note));
                                                        ctx_ws.request_repaint();
                                                    }
                                                    crate::chat::MobileSyncControlEvent::BackupReady { url, encrypted_key, .. } => {
    let snapshot = s_snap.clone();
    tokio::spawn(async move {
        crate::history_sync::receive_android_backup(&snapshot, &url, &encrypted_key).await;
    });
}
                                                    crate::chat::MobileSyncControlEvent::SyncV2Batch { url, sync_id, batch_type, is_last } => {
    if crate::history_sync::enqueue_v2_batch(&sync_id) {
        let s_sync = s_snap.clone();
        let tx_sync = gui_tx_ws.clone();
        let ctx_sync = ctx_ws.clone();
        tokio::spawn(async move {
            handle_sync_v2_batch(&s_sync, &tx_sync, &ctx_sync, &url, &sync_id, batch_type, is_last).await;
        });
    }
}
                                                }
                                            }
                                            if ev.is_chat_ish() {
                                                let mut ws_threads = Vec::new();
                                                if let Some(li) = s_snap.login.as_ref() {
                                                    if !li.send2me_id.is_empty() {
                                                        ws_threads.push(Thread {
                                                            presentation: Default::default(),
                                                            unread: Default::default(),
                                                            id: li.send2me_id.clone(),
                                                            name: "Cloud của tôi (Lưu trữ)"
                                                                .into(),
                                                            preview: String::new(),
                                                            time: String::new(),
                                                            avatar: None,
                                                            is_group: false,
                                                            messages: Vec::new(),
                                                        });
                                                    }
                                                }
                                                if let Ok(known) = KNOWN_THREADS.lock() {
                                                    extend_push_roster(&mut ws_threads, &known);
                                                }
                                                crate::chat::merge_previews(
                                                    &mut ws_threads,
                                                    &ev.payload,
                                                );
                                                ws_threads.retain(|t| !t.messages.is_empty());
                                                if !ws_threads.is_empty() {
                                                    // Deliver incoming messages to UI immediately (0ms network wait)
                                                    let event = if ev.is_live_chat_push() {
                                                        rush::add(Metric::PushBatches, 1);
                                                        GuiEvent::ThreadsUpdated(ws_threads.clone())
                                                    } else {
                                                        GuiEvent::ThreadsHydrated(ws_threads.clone())
                                                    };
                                                    let _ = gui_tx_ws.send(event);
                                                    ctx_ws.request_repaint();
                                                    let needs_resolve = ws_threads.iter().any(|t| {
                                                        t.name.is_empty()
                                                            || t.name.starts_with("Người dùng ")
                                                            || crate::chat::is_generic_thread_name(&t.name)
                                                    });
                                                    if needs_resolve {
                                                        let s_bg = s_snap.clone();
                                                        let gui_tx_bg = gui_tx_ws.clone();
                                                        let ctx_bg = ctx_ws.clone();
                                                        tokio::spawn(async move {
                                                            let mut resolved = ws_threads;
                                                            crate::chat::resolve_thread_names(
                                                                &s_bg,
                                                                &mut resolved,
                                                            )
                                                            .await;
                                                            let _ = gui_tx_bg.send(
                                                                GuiEvent::ThreadsHydrated(resolved),
                                                            );
                                                            ctx_bg.request_repaint();
                                                        });
                                                    }
                                                }
                                            }
                                        }
                                        Ok(None) => {
                                            ws_rx = None;
                                            tokio::time::sleep(Duration::from_secs(2)).await;
                                        }
                                        Err(_) => {}
                                    }
                                } else {
                                    tokio::time::sleep(Duration::from_secs(2)).await;
                                }
                            } else {
                                ws_rx = None;
                                ws_sek.clear();
                                tokio::time::sleep(Duration::from_secs(3)).await;
                            }
                        }
                    });
                }

                // 2) Background HTTP long-poll fallback for VoIP & mute control events (`lp_control`)
                {
                    let s_ctrl = session.clone();
                    let cps = ctrl_poll_state.clone();
                    let cb = call_bridge.clone();
                    let gui_tx_ctrl = gui_tx.clone();
                    let ctx_ctrl = egui_ctx.clone();
                    tokio::spawn(async move {
                        loop {
                            let s_snap = s_ctrl.lock().await.clone();
                            if s_snap.login.is_some() {
                                let ctrl_res = {
                                    let mut st = cps.lock().await;
                                    crate::call::poll_control_events(&s_snap, &mut st).await
                                };
                                if let Ok((events, mute_evs, typing_evs, seen_evs)) = ctrl_res {
                                    for ev in events {
                                        cb.handle_control_event(ev);
                                    }
                                    if !mute_evs.is_empty() {
                                        let _ = gui_tx_ctrl
                                            .send(GuiEvent::MuteEventsReceived(mute_evs));
                                        ctx_ctrl.request_repaint();
                                    }
                                    if !typing_evs.is_empty() {
                                        let _ = gui_tx_ctrl
                                            .send(GuiEvent::TypingEventsReceived(typing_evs));
                                        ctx_ctrl.request_repaint();
                                    }
                                    if !seen_evs.is_empty() {
                                        let _ = gui_tx_ctrl
                                            .send(GuiEvent::SeenEventsReceived(seen_evs));
                                        ctx_ctrl.request_repaint();
                                    }
                                } else {
                                    tokio::time::sleep(Duration::from_secs(5)).await;
                                }
                            } else {
                                tokio::time::sleep(Duration::from_secs(3)).await;
                            }
                        }
                    });
                }

                // Periodic GitHub Releases update check (every 30 minutes). The first tick is
                // skipped because ZaloGuiApp::new already asks for a check at startup.
                #[cfg(not(target_os = "windows"))]
                {
                    let gui_tx_upd = gui_tx.clone();
                    let ctx_upd = egui_ctx.clone();
                    tokio::spawn(async move {
                        let mut ticker = tokio::time::interval(Duration::from_secs(30 * 60));
                        ticker.tick().await;
                        loop {
                            ticker.tick().await;
                            let res = fetch_github_latest_release().await;
                            let _ = gui_tx_upd.send(GuiEvent::UpdateCheckFinished {
                                result: res,
                                silent: true,
                            });
                            ctx_upd.request_repaint();
                        }
                    });
                }

                let mut current_qr_task: Option<tokio::task::JoinHandle<()>> = None;

                let mut voice_control:Option<(u64,std::sync::mpsc::Sender<bool>,std::sync::Arc<std::sync::atomic::AtomicBool>)>=None;
                let video_requests = crate::media_resources::RequestGeneration::default();
                let mut video_job = VideoJob::default();
                let voice_playback_requests = crate::media_resources::RequestGeneration::default();
                let mut pending_startup_cache: Option<StartupCacheBatch> = None;
                loop {
                    let cmd = if let Some(deadline) = pending_startup_cache.as_ref().map(StartupCacheBatch::deadline) {
                        tokio::select! {
                            biased;
                            _ = tokio::time::sleep_until(deadline) => {
                                StartupCacheBatch::flush(&mut pending_startup_cache).await;
                                continue;
                            }
                            cmd = cmd_rx.recv() => cmd,
                        }
                    } else {
                        cmd_rx.recv().await
                    };
                    let Some(cmd) = cmd else {
                        StartupCacheBatch::flush(&mut pending_startup_cache).await;
                        break;
                    };
                    match cmd {
                        WorkerCmd::StartVideo {
                            account,
                            thread,
                            message,
                            generation,
                            url,
                            start_at_seconds,
                            volume,
                        } => {
                            if session.lock().await.login.as_ref().is_none_or(|login| login.uin != account) {
                                let _ = gui_tx.send(GuiEvent::VideoFailed { generation, error: "Phiên xem video đã thay đổi.".into() });
                                continue;
                            }
                            video_requests.cancel();
                            video_job.cancel(None).await;
                            crate::video_player::stop_all();
                            let ticket = video_requests.capture();
                            let requests = video_requests.clone();
                            let session = session.clone();
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            let job = tokio::spawn(async move {
                                let result = async {
                                    if !crate::chat::playable_video_url(&url, None) {
                                        return Err("Liên kết video không thuộc máy chủ Zalo tin cậy.".to_string());
                                    }
                                    if !crate::video_tools::available() {
                                        return Err("Chưa có FFmpeg. Mở Cài đặt để cài công cụ video.".to_string());
                                    }
                                    let cache = crate::media_resources::PrivateMediaCache::new(
                                        std::path::Path::new("media_cache/video"),
                                        &account,
                                    )
                                    .map_err(|_| "Không tạo được bộ nhớ đệm video riêng tư.".to_string())?;
                                    let key = crate::media_resources::MediaKey {
                                        account: account.clone(),
                                        thread,
                                        message,
                                        quality: crate::media_resources::MediaQuality::Original,
                                    };
                                    let path = cache
                                        .path_for(&key)
                                        .map_err(|_| "Không tạo được đường dẫn cache video.".to_string())?;
                                    let downloaded = ensure_video_cache(&path, || async {
                                        requests.check(ticket).map_err(video_download_error)?;
                                        let client = if crate::session::is_trusted_zalo_url(&url) {
                                            session.lock().await.clone().http
                                        } else {
                                            crate::media_resources::credential_free_client()
                                                .map_err(|_| "Không chuẩn bị được kết nối tải video.".to_string())?
                                        };
                                        let progress_tx = tx.clone();
                                        crate::media_resources::stream_original_with_progress(
                                            &client,
                                            &url,
                                            &path,
                                            &requests,
                                            ticket,
                                            move |downloaded, total| {
                                                let _ = progress_tx.send(GuiEvent::VideoLoadProgress {
                                                    generation,
                                                    downloaded,
                                                    total,
                                                });
                                            },
                                        )
                                        .await
                                        .map_err(video_download_error)?;
                                        Ok(())
                                    }).await?;
                                    if downloaded {
                                        let _ = cache.prune();
                                    } else {
                                        let _ = cache.touch(&key);
                                    }
                                    requests
                                        .check(ticket)
                                        .map_err(|_| "Đã dừng tải video.".to_string())?;
                                    if session.lock().await.login.as_ref().is_none_or(|login| login.uin != account) {
                                        return Err("Phiên xem video đã thay đổi.".into());
                                    }
                                    requests.check(ticket).map_err(video_download_error)?;
                                    crate::video_player::start(
                                        path,
                                        generation,
                                        start_at_seconds,
                                        volume,
                                        tx.clone(),
                                        ctx.clone(),
                                    );
                                    Ok::<(), String>(())
                                }
                                .await;
                                if let Err(error) = result {
                                    if requests.is_current(ticket) {
                                        let _ = tx.send(GuiEvent::VideoFailed { generation, error });
                                        ctx.request_repaint();
                                    }
                                }
                            });
                            video_job.current = Some((generation, job));
                        }
                        WorkerCmd::StopVideo { generation } => {
                            if video_job.cancel(Some(generation)).await {
                                video_requests.cancel();
                            }
                        }
                        WorkerCmd::SetVideoVolume { generation, volume } => {
                            crate::video_player::set_volume(generation, volume);
                        }
                        WorkerCmd::StartVoicePlayback {
                            account,
                            thread,
                            message,
                            generation,
                            url,
                        } => {
                            voice_playback_requests.cancel();
                            let ticket = voice_playback_requests.capture();
                            let requests = voice_playback_requests.clone();
                            let session = session.clone();
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                let result = async {
                                    if !crate::session::is_trusted_zalo_media_url(&url) {
                                        return Err("Liên kết ghi âm không thuộc máy chủ Zalo tin cậy.".to_string());
                                    }
                                    if !crate::video_tools::available() {
                                        return Err("Chưa có FFmpeg. Mở Cài đặt để cài công cụ media.".to_string());
                                    }
                                    let cache = crate::media_resources::PrivateMediaCache::new(
                                        std::path::Path::new("media_cache/voice"),
                                        &account,
                                    )
                                    .map_err(|_| "Không tạo được bộ nhớ đệm ghi âm riêng tư.".to_string())?;
                                    let key = crate::media_resources::MediaKey {
                                        account,
                                        thread,
                                        message: message.clone(),
                                        quality: crate::media_resources::MediaQuality::Original,
                                    };
                                    let path = cache
                                        .path_for(&key)
                                        .map_err(|_| "Không tạo được đường dẫn cache ghi âm.".to_string())?;
                                    if path.is_file() {
                                        let _ = cache.touch(&key);
                                    } else {
                                        let client = if crate::session::is_trusted_zalo_url(&url) {
                                            session.lock().await.clone().http
                                        } else {
                                            crate::media_resources::credential_free_client()
                                                .map_err(|_| "Không chuẩn bị được kết nối tải ghi âm.".to_string())?
                                        };
                                        crate::media_resources::stream_original(
                                            &client,
                                            &url,
                                            &path,
                                            &requests,
                                            ticket,
                                        )
                                        .await
                                        .map_err(|error| match error {
                                            crate::media_resources::MediaError::TooLarge => {
                                                "Ghi âm vượt giới hạn cache.".to_string()
                                            }
                                            crate::media_resources::MediaError::Cancelled => {
                                                "Đã dừng tải ghi âm.".to_string()
                                            }
                                            _ => "Không tải được ghi âm từ Zalo.".to_string(),
                                        })?;
                                        let _ = cache.prune();
                                    }
                                    requests
                                        .check(ticket)
                                        .map_err(|_| "Đã dừng tải ghi âm.".to_string())?;
                                    crate::video_player::start_audio(
                                        path,
                                        generation,
                                        message.clone(),
                                        tx.clone(),
                                        ctx.clone(),
                                    );
                                    Ok::<(), String>(())
                                }
                                .await;
                                if let Err(error) = result {
                                    if requests.is_current(ticket) {
                                        let _ = tx.send(GuiEvent::VoicePlaybackFinished {
                                            message,
                                            error: Some(error),
                                        });
                                        ctx.request_repaint();
                                    }
                                }
                            });
                        }
                        WorkerCmd::StopVoicePlayback { message } => {
                            voice_playback_requests.cancel();
                            crate::video_player::stop_audio(&message);
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::InstallVideoTools => {
                            use std::sync::atomic::Ordering;
                            if crate::video_tools::INSTALLING.swap(true, Ordering::SeqCst) { continue; }
                            crate::video_tools::CANCEL_INSTALL.store(false, Ordering::Relaxed);
                            let tx = gui_tx.clone();
                            tokio::spawn(async move {
                                let result = async {
                                    let data_dir = std::env::current_dir()?;
                                    let progress_tx = tx.clone();
                                    crate::video_tools::install(&data_dir, move |progress, status| {
                                        let _ = progress_tx.send(GuiEvent::VideoToolsProgress { progress, status });
                                    }).await?;
                                    tokio::task::spawn_blocking(|| crate::media::list_media_devices(true)).await?;
                                    Ok::<(), anyhow::Error>(())
                                }.await.map_err(|error| error.to_string());
                                crate::video_tools::INSTALLING.store(false, Ordering::SeqCst);
                                let _ = tx.send(GuiEvent::VideoToolsFinished { result });
                            });
                        }
                        WorkerCmd::RefreshVideoTools => {
                            let tx = gui_tx.clone();
                            tokio::spawn(async move {
                                let available = match std::env::current_dir() {
                                    Ok(dir) => crate::video_tools::refresh(&dir).await,
                                    Err(_) => false,
                                };
                                let _ = tokio::task::spawn_blocking(|| crate::media::list_media_devices(true)).await;
                                let _ = tx.send(GuiEvent::VideoToolsChecked { available });
                            });
                        }
                        WorkerCmd::PrepareAppQuit { json } => {
                            StartupCacheBatch::flush(&mut pending_startup_cache).await;
                            prepare_app_quit("app_settings.json".into(), json, &gui_tx).await;
                        }
                        WorkerCmd::SaveAppSettings { json } => {
                            let saved = tokio::task::spawn_blocking(move || {
                                persist_app_settings(std::path::Path::new("app_settings.json"), &json)
                            }).await;
                            if !matches!(saved, Ok(Ok(()))) {
                                let _ = gui_tx.send(GuiEvent::StatusUpdate(
                                    "Không thể lưu lựa chọn giao diện vào cài đặt.".into(),
                                ));
                            }
                        }
                        WorkerCmd::PickDownloadDirectory => {
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                let selected = tokio::task::spawn_blocking(|| {
                                    pick_native_folder_dialog()
                                        .and_then(|path| path.canonicalize().ok())
                                })
                                .await
                                .ok()
                                .flatten();
                                let _ = tx.send(GuiEvent::DownloadDirectoryPicked(selected));
                                ctx.request_repaint();
                            });
                        }
                        WorkerCmd::ReadNotificationAuthorization { request_id }
                        | WorkerCmd::RequestNotificationAuthorization { request_id } => {
                            let request = matches!(
                                cmd, WorkerCmd::RequestNotificationAuthorization { .. }
                            );
                            let tx = gui_tx.clone();
                            tokio::spawn(async move {
                                let result = if request {
                                    crate::native_notifications::request_if_user_action(true).await
                                } else {
                                    crate::native_notifications::status().await
                                };
                                // Closing the UI receiver is normal during shutdown.
                                let _ = tx.send(GuiEvent::NotificationAuthorization {
                                    request_id, result,
                                });
                            });
                        }
                        WorkerCmd::PostNativeNotification {
                            title,
                            body,
                            avatar_url,
                        } => {
                            if crate::app_lock::notifications_blocked(){continue;}
                            let snapshot = session.lock().await.clone();
                            tokio::spawn(async move {
                                if crate::app_lock::notifications_blocked(){return;}
                                let attachment = match avatar_url {
                                    Some(url) => cache_notification_avatar(&snapshot, &url).await,
                                    None => None,
                                };
                                // Delivery is best-effort; a failure must never disturb chat flow.
                                if crate::app_lock::notifications_blocked(){return;}
                                if let Err(e) = crate::native_notifications::notify_with_attachment(
                                    &title,
                                    &body,
                                    attachment.as_deref(),
                                )
                                .await
                                {
                                    crate::logger::log_error(
                                        "native_notification",
                                        &format!("not delivered: {e:?}"),
                                    );
                                }
                            });
                        }
                        WorkerCmd::PersistThreads { owner_uid, epoch, write, threads, startup_cache, probe } => {
                            let catch_up = probe.map(rush::PendingWrite::receive).unwrap_or_default();
                            if !StartupCacheBatch::owner_matches(session.lock().await.login.as_ref()
                                .map(|login| login.uin.as_str()), &owner_uid) {
                                continue;
                            }
                            let complete = startup_cache.is_none();
                            let revision = crate::chat::thread_cache_revision();
                            // Commit SQLite before offering a disposable startup snapshot to the cache batch.
                            let started = rush::timer();
                            let result = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<Thread>> {
                                let mut store = crate::store::MessageStore::open("zalo_history.db")?;
                                persist_snapshot(&mut store, &threads, startup_cache)
                            }).await;
                            rush::elapsed(Metric::DbUs, started);
                            let saved = StartupCacheBatch::finish_write(&mut pending_startup_cache,
                                &owner_uid, result.ok().and_then(Result::ok), revision, tokio::time::Instant::now());
                            catch_up.committed(saved);
                            let _ = gui_tx.send(GuiEvent::ThreadPersistenceFinished { owner_uid, epoch, write, complete, saved });
                        }
                        WorkerCmd::RecordThreadRead { owner_uid, thread_id, message_id } => {
                            if !session.lock().await.login.as_ref().is_some_and(|login| login.uin == owner_uid) {
                                continue;
                            }
                            let result = tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
                                let mut store = crate::store::MessageStore::open("zalo_history.db")?;
                                store.set_thread_read(&thread_id, &message_id)
                            }).await;
                            if !matches!(result, Ok(Ok(()))) {
                                let _ = gui_tx.send(GuiEvent::StatusUpdate("Không thể lưu mốc đã đọc trên máy.".into()));
                            }
                        }
                        WorkerCmd::Logout => {
                            video_requests.cancel();
                            video_job.cancel(None).await;
                            StartupCacheBatch::flush(&mut pending_startup_cache).await;
                            if let Some((_,control,cancelled))=voice_control.take(){cancelled.store(true,std::sync::atomic::Ordering::Relaxed);let _=control.send(true);}
                            crate::history_sync::PHONE_SYNC_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
                            crate::history_sync::REFRESH_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
                            let _phone_sync = crate::history_sync::PHONE_SYNC_LOCK.lock().await;
                            let _decoding = crate::history_sync::V2_BATCH_LOCK.lock().await;
                            let mut live = session.lock().await;
                            let cur_uin = live.login.as_ref().map(|l| l.uin.clone()).unwrap_or_default();
                            if !cur_uin.is_empty() {
                                let _ = crate::account_manager::save_current_account_snapshot(&cur_uin);
                            }
                            if let Some(task) = current_qr_task.take() {
                                task.abort();
                            }
                            let _ = std::fs::remove_file("session.json");
                            let _ = std::fs::remove_file("threads_cache.json");
                            let _ = std::fs::remove_file("zalo_history.db");
                            live.logout();
                            drop(live);
                            {
                                let mut ps = poll_state.lock().await;
                                *ps = crate::chat::PollState::default();
                            }
                            let _ = gui_tx.send(GuiEvent::LoggedOut);
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::RefreshSavedAccounts { account, delete } => {
                            let active = session.lock().await.login.as_ref().map(|login| login.uin.clone()).unwrap_or_default();
                            let result = if active != account || active.is_empty() {
                                Err("Tài khoản đã thay đổi. Hãy mở lại danh sách.".to_owned())
                            } else {
                                let owner = account.clone();
                                tokio::task::spawn_blocking(move || -> Result<Vec<crate::account_manager::AccountProfile>, String> {
                                    if let Some(target) = delete {
                                        if target == owner { return Err("Không xóa tài khoản đang sử dụng.".into()); }
                                        crate::account_manager::delete_saved_account(&target).map_err(|_| "Không xóa được tài khoản đã lưu.".to_owned())?;
                                    }
                                    Ok(crate::account_manager::list_saved_accounts(&owner))
                                }).await.unwrap_or_else(|_| Err("Không tải được danh sách tài khoản.".into()))
                            };
                            let _ = gui_tx.send(GuiEvent::SavedAccounts { account, result });
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::SwitchAccount { target_uin } => {
                            video_requests.cancel();
                            video_job.cancel(None).await;
                            StartupCacheBatch::flush(&mut pending_startup_cache).await;
                            if let Some((_,control,cancelled))=voice_control.take(){cancelled.store(true,std::sync::atomic::Ordering::Relaxed);let _=control.send(true);}
                            crate::history_sync::PHONE_SYNC_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
                            crate::history_sync::REFRESH_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
                            let _phone_sync = crate::history_sync::PHONE_SYNC_LOCK.lock().await;
                            let _decoding = crate::history_sync::V2_BATCH_LOCK.lock().await;
                            let mut live = session.lock().await;
                            let cur_uin = live.login.as_ref().map(|l| l.uin.clone()).unwrap_or_default();
                            if let Err(e) = crate::account_manager::switch_to_account(&cur_uin, &target_uin) {
                                let _ = gui_tx.send(GuiEvent::StatusUpdate(format!("⚠️ Lỗi chuyển tài khoản: {e}")));
                                egui_ctx.request_repaint();
                            } else {
                                live.logout();
                                let mut s = live.clone();
                                if s.load_from_file("session.json").is_ok() {
                                    *live = s.clone();
                                    let uin = s.login.as_ref().map(|l| l.uin.clone()).unwrap_or_default();
                                    let name = s.login.as_ref().map(|l| l.display_name.clone()).unwrap_or_default();
                                    let ava = s.login.as_ref().and_then(|l| if l.avatar.is_empty() { None } else { Some(l.avatar.clone()) });
                                    let mut threads = crate::chat::load_threads_cache();
                                    if let Ok(store) = crate::store::MessageStore::open("zalo_history.db") {
                                        let _ = store.hydrate_threads(&mut threads, 50);
                                    }
                                    let _ = gui_tx.send(GuiEvent::AccountSwitched {
                                        uin,
                                        name,
                                        avatar: ava,
                                        threads,
                                    });
                                } else {
                                    let _ = gui_tx.send(GuiEvent::LoggedOut);
                                    let _ = gui_tx.send(GuiEvent::LoginFailed(
                                        "Không đọc được phiên đã chọn. Tệp phiên vẫn được giữ trên máy.".into(),
                                    ));
                                }
                                egui_ctx.request_repaint();
                            }
                        }
                        WorkerCmd::WipeLocalData => {
                            StartupCacheBatch::discard(&mut pending_startup_cache);
                            let _ = std::fs::remove_file("zalo_history.db");
                            let _ = std::fs::remove_file("threads_cache.json");
                            let _ = gui_tx.send(GuiEvent::LocalDataWiped);
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::RefreshBoardPins {
                            thread_id,
                            is_group,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let result =
                                    crate::chat::list_board_topics(&s, &thread_id, is_group).await;
                                let (topics, error) = match result {
                                    Ok(list) => (list, None),
                                    Err(e) => (Vec::new(), Some(e.to_string())),
                                };
                                let _ = gui_tx_clone.send(GuiEvent::BoardPinsUpdated {
                                    thread_id,
                                    topics,
                                    error,
                                });
                            });
                        }
                        WorkerCmd::PinMessage {
                            thread_id,
                            is_group,
                            msg,
                            pin,
                            topic_id,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let result = if pin {
                                    crate::chat::pin_message(&s, &thread_id, is_group, &msg).await
                                } else {
                                    crate::chat::unpin_message(&s, &thread_id, is_group, &topic_id)
                                        .await
                                };
                                match result {
                                    Ok(v) => {
                                        // The server answers with the board topic; keep its id so a
                                        // later unpin targets the right item. `data` may be a JSON
                                        // object or a JSON string, depending on the endpoint.
                                        let data = match v.get("data") {
                                            Some(serde_json::Value::String(txt)) => {
                                                serde_json::from_str::<serde_json::Value>(txt)
                                                    .unwrap_or(serde_json::Value::Null)
                                            }
                                            Some(other) => other.clone(),
                                            None => serde_json::Value::Null,
                                        };
                                        let pick = |val: &serde_json::Value| {
                                            val.as_str()
                                                .map(str::to_string)
                                                .or_else(|| val.as_i64().map(|n| n.to_string()))
                                        };
                                        let topic = pick(&data)
                                            .or_else(|| data.pointer("/topic/id").and_then(pick))
                                            .or_else(|| data.pointer("/id").and_then(pick))
                                            .or_else(|| data.pointer("/topicId").and_then(pick))
                                            .unwrap_or_default();
                                        let _ = gui_tx_clone.send(GuiEvent::MessagePinResult {
                                            thread_id,
                                            msg_id: msg.id.clone(),
                                            pin,
                                            topic_id: topic,
                                            error: None,
                                        });
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::MessagePinResult {
                                            thread_id,
                                            msg_id: msg.id.clone(),
                                            pin,
                                            topic_id: String::new(),
                                            error: Some(e.to_string()),
                                        });
                                    }
                                }
                            });
                        }
                        WorkerCmd::ChangeThreadState {
                            owner_uid,
                            request_id,
                            thread_id,
                            is_group,
                            change,
                        } => {
                            let request = session.lock().await.clone();
                            let live = session.clone();
                            let tx = gui_tx.clone();
                            tokio::spawn(async move {
                                use super::thread_state::ThreadChange;
                                if !request.login.as_ref().is_some_and(|login| login.uin == owner_uid) {
                                    return;
                                }
                                let response = tokio::time::timeout(Duration::from_secs(20), async {
                                    match change {
                                        ThreadChange::Pin(pin) => crate::chat::update_pinned_conversation(&request, &thread_id, is_group, pin).await,
                                        ThreadChange::Unread(unread) => crate::chat::set_unread_mark(&request, &thread_id, is_group, unread).await,
                                    }
                                }).await;
                                if same_active_login(&*live.lock().await, &request) {
                                    let confirmed = matches!(response, Ok(Ok(ref value)) if super::thread_state::confirmed_response(value));
                                    let _ = tx.send(GuiEvent::ThreadStateChanged { owner_uid, request_id, thread_id, change, confirmed });
                                }
                            });
                        }
                        WorkerCmd::MuteThread {
                            thread_id,
                            is_group,
                            duration_sec,
                            mute,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let _ = crate::chat::set_mute_conversation(
                                    &s,
                                    &thread_id,
                                    is_group,
                                    duration_sec,
                                    mute,
                                )
                                .await;
                                if let Ok(mute_resp) = crate::chat::get_mute_conversations(&s).await
                                {
                                    if let Some(mute_map) = crate::unread::extract_mute_map(
                                        &mute_resp,
                                        crate::login::unix_now() as i64,
                                    ) {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::MuteSnapshotSynced(mute_map));
                                        ctx_clone.request_repaint();
                                    }
                                }
                            });
                        }
                        WorkerCmd::HideThread {
                            thread_id,
                            is_group,
                            hide,
                        } => {
                            let session_clone = session.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let _ = crate::chat::set_hidden_conversation(
                                    &s, &thread_id, is_group, hide,
                                )
                                .await;
                            });
                        }
                        WorkerCmd::DeleteThread {
                            thread_id,
                            is_group,
                            last_cli_msg_id,
                        } => {
                            let session_clone = session.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let _ = crate::chat::delete_conversation(
                                    &s,
                                    &thread_id,
                                    is_group,
                                    &last_cli_msg_id,
                                )
                                .await;
                            });
                        }
                        WorkerCmd::RequestQr => {
                            let mut live = session.lock().await;
                            // An auto-refresh command can arrive after a successful login.
                            if !begin_login_qr(&mut live) {
                                continue;
                            }
                            if let Some(task) = current_qr_task.take() {
                                task.abort();
                            }
                            let s_snap = live.clone();
                            drop(live);
                            let session_clone = session.clone();
                            let poll_clone = poll_state.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();

                            let handle = tokio::spawn(async move {
                                {
                                    let mut ps = poll_clone.lock().await;
                                    *ps = crate::chat::PollState::default();
                                }
                                let _ = gui_tx_clone
                                    .send(GuiEvent::StatusUpdate("Đang xin mã QR mới…".into()));
                                ctx_clone.request_repaint();

                                let q_res = crate::qr::request_qr(&s_snap, "vi").await;

                                match q_res {
                                    Ok(q) => {
                                        if let Some(payload) = q.payload() {
                                            if let Ok(code) = qrcode::QrCode::new(payload.as_bytes())
                                            {
                                                let w = code.width();
                                                let quiet_zone = 4;
                                                let total_w = w + quiet_zone * 2;
                                                let mut pixels =
                                                    Vec::with_capacity(total_w * total_w * 4);
                                                for y in 0..total_w {
                                                    for x in 0..total_w {
                                                        let in_qr = x >= quiet_zone
                                                            && x < quiet_zone + w
                                                            && y >= quiet_zone
                                                            && y < quiet_zone + w;
                                                        let dark = in_qr
                                                            && (code[(
                                                                x - quiet_zone,
                                                                y - quiet_zone,
                                                            )] == qrcode::Color::Dark);
                                                        let c = if dark {
                                                            [15, 23, 42, 255]
                                                        } else {
                                                            [255, 255, 255, 255]
                                                        };
                                                        pixels.extend_from_slice(&c);
                                                    }
                                                }
                                                let img = egui::ColorImage::from_rgba_unmultiplied(
                                                    [total_w, total_w],
                                                    &pixels,
                                                );
                                                let _ = gui_tx_clone.send(GuiEvent::QrReady {
                                                    qr_login: q.clone(),
                                                    qr_image: img,
                                                });
                                                ctx_clone.request_repaint();

                                                let scan_res =
                                                    crate::qr::wait_for_scan(&s_snap, &q).await;

                                                if let Err(ref e) = scan_res {
                                                    // Expired / rejected QR: let the GUI fetch a new one.
                                                    let _ = gui_tx_clone.send(GuiEvent::QrExpired {
                                                        reason: e.to_string(),
                                                    });
                                                    ctx_clone.request_repaint();
                                                }
                                                if let Ok(scanned) = scan_res {
                                                    let name = scanned
                                                        .get("display_name")
                                                        .and_then(|v| v.as_str())
                                                        .unwrap_or("Zalo User");
                                                    let _ =
                                                        gui_tx_clone.send(GuiEvent::QrScanned {
                                                            name: name.to_string(),
                                                        });
                                                    ctx_clone.request_repaint();

                                                    let confirm_res =
                                                        crate::qr::confirm(&s_snap, &q).await;

                                                    if let Err(ref e) = confirm_res {
                                                        let _ = gui_tx_clone.send(GuiEvent::QrExpired {
                                                            reason: format!("chưa xác nhận đăng nhập: {e}"),
                                                        });
                                                        ctx_clone.request_repaint();
                                                    }
                                                    if let Ok(resp) = confirm_res {
                                                        let mut s = session_clone.lock().await;
                                                        if s.login.is_some() || !std::sync::Arc::ptr_eq(&s.jar, &s_snap.jar) {
                                                            return;
                                                        }
                                                        if let Some(sek) =
                                                            crate::qr::extract_zpw_sek(&resp)
                                                        {
                                                            s.set_zpw_sek(sek);
                                                        }
                                                        if let Some(data) = resp.get("data") {
                                                            crate::login::apply_login_config(
                                                                &mut s, data,
                                                            );
                                                        }
                                                        if let Ok(info) =
                                                            crate::login::get_login_info(&s).await
                                                        {
                                                            if let Some(cfg) = info.get("data") {
                                                                crate::login::apply_login_config(
                                                                    &mut s, cfg,
                                                                );
                                                                s.apply_server_info(cfg);
                                                            }
                                                        }
                                                        let _ = s.sync_profile_me().await;
                                                        let ready_to_save = s.login.as_ref().is_some_and(|login| {
                                                            !login.uin.trim().is_empty()
                                                        }) && s.zpw_sek.as_ref().is_some_and(|key| !key.is_empty());
                                                        if !ready_to_save {
                                                            s.logout();
                                                            let _ = gui_tx_clone.send(GuiEvent::LoginFailed(
                                                                "Máy chủ chưa trả đủ thông tin phiên; hãy thử đăng nhập lại".into(),
                                                            ));
                                                            ctx_clone.request_repaint();
                                                            return;
                                                        }
                                                        if s.save_to_file("session.json").is_err() {
                                                            s.logout();
                                                            let _ = gui_tx_clone.send(GuiEvent::LoginFailed(
                                                                "Không lưu được phiên vào thư mục dữ liệu; hãy kiểm tra quyền ghi".into(),
                                                            ));
                                                            ctx_clone.request_repaint();
                                                            return;
                                                        }

                                                        let uin = s
                                                            .login
                                                            .as_ref()
                                                            .map(|l| l.uin.clone())
                                                            .unwrap_or_default();
                                                        if let Err(e) = crate::account_manager::activate_account_data(&uin) {
                                                    crate::logger::log_error("account::activate", &e.to_string());
                                                }
                                                let _ = crate::account_manager::save_current_account_snapshot(&uin);
                                                        let dname = s
                                                            .login
                                                            .as_ref()
                                                            .map(|l| l.display_name.clone())
                                                            .unwrap_or_default();
                                                        let u_ava = s
                                                            .login
                                                            .as_ref()
                                                            .map(|l| l.avatar.clone())
                                                            .filter(|a| !a.is_empty());
                                                        let _ = gui_tx_clone.send(
                                                            GuiEvent::LoginSuccess {
                                                                name: dname,
                                                                uin: uin.clone(),
                                                                avatar: u_ava,
                                                            },
                                                        );
                                                        ctx_clone.request_repaint();

                                                        let mut list: Vec<Thread> = Vec::new();
                                                        if let Ok(friends) =
                                                            crate::chat::get_friends(&s).await
                                                        {
                                                            for ft in friends {
                                                                if let Some(ex) = list
                                                                    .iter_mut()
                                                                    .find(|t| t.id == ft.id)
                                                                {
                                                                    if !ft.name.is_empty() {
                                                                        ex.name = ft.name;
                                                                    }
                                                                    if crate::chat::should_replace_avatar(
                                                                        ex.avatar.as_deref(),
                                                                        ft.avatar.as_deref(),
                                                                    ) {
                                                                        ex.avatar = ft.avatar;
                                                                    }
                                                                    ex.is_group =
                                                                        ex.is_group || ft.is_group;
                                                                } else {
                                                                    list.push(ft);
                                                                }
                                                            }
                                                        }
                                                        if let Ok(groups) =
                                                            crate::chat::get_groups(&s).await
                                                        {
                                                            for gt in groups {
                                                                if let Some(ex) = list
                                                                    .iter_mut()
                                                                    .find(|t| t.id == gt.id)
                                                                {
                                                                    if !gt.name.is_empty() {
                                                                        ex.name = gt.name;
                                                                    }
                                                                    if crate::chat::should_replace_avatar(
                                                                        ex.avatar.as_deref(),
                                                                        gt.avatar.as_deref(),
                                                                    ) {
                                                                        ex.avatar = gt.avatar;
                                                                    }
                                                                    ex.presentation.posting_restricted = gt.presentation.posting_restricted;
                                                                    ex.is_group = true;
                                                                } else {
                                                                    list.push(gt);
                                                                }
                                                            }
                                                        }
                                                        let db_path = crate::store::db_path_for_account(&uin);
                                                        crate::store::load_history_into_threads(
                                                            &db_path,
                                                            &mut list,
                                                            crate::store::MessageStore::PRELOAD_MSGS,
                                                        );
                                                        {
                                                            let mut ps = poll_clone.lock().await;
                                                            let _ = crate::chat::poll_new_messages(
                                                                &s, &mut ps, &mut list,
                                                            )
                                                            .await;
                                                        }
                                                        if let Ok(mute_resp) =
                                                            crate::chat::get_mute_conversations(&s)
                                                                .await
                                                        {
                                                            crate::unread::merge_mute_metadata(
                                                                &mut list, &mute_resp,
                                                            );
                                                            if let Some(mute_map) =
                                                                crate::unread::extract_mute_map(
                                                                    &mute_resp,
                                                                    crate::login::unix_now() as i64,
                                                                )
                                                            {
                                                                let _ = gui_tx_clone.send(
                                                                    GuiEvent::MuteSnapshotSynced(
                                                                        mute_map,
                                                                    ),
                                                                );
                                                            }
                                                        }
                                                        let metadata_session = s.clone();
                                                        let metadata_tx = gui_tx_clone.clone();
                                                        tokio::spawn(async move {
                                                            sync_thread_metadata(&metadata_session, &metadata_tx).await;
                                                        });
                                                        let sync_snapshot = list.clone();
                                                        let _ = gui_tx_clone
                                                            .send(GuiEvent::ThreadsHydrated(list));
                                                        ctx_clone.request_repaint();

                                                        // Automatically sync Cloud/Group messages upon login without spamming phone prompt (#73)
                                                        if let Some(wtx) = WORKER_TX.get() {
                                                            let _ = wtx.send(
                                                                WorkerCmd::RefreshMessageQueues { threads: sync_snapshot },
                                                            );
                                                        }

                                                        let s_kw = s.clone();
                                                        let tx_kw = gui_tx_clone.clone();
                                                        let ctx_kw = ctx_clone.clone();
                                                        tokio::spawn(async move {
                                                            if let Ok(kws) = crate::chat::fetch_sticker_suggest_keywords(&s_kw).await {
                                                                if !kws.is_empty() {
                                                                    let _ = tx_kw.send(GuiEvent::StickerSuggestKeywordsLoaded(kws));
                                                                    ctx_kw.request_repaint();
                                                                }
                                                            }
                                                        });
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::LoginFailed(e.to_string()));
                                        ctx_clone.request_repaint();
                                    }
                                }
                            });
                            current_qr_task = Some(handle);
                        }
                        ref cmd @ (WorkerCmd::RefreshThreads | WorkerCmd::RefreshThreadsManual) => {
                            let manual = matches!(cmd, WorkerCmd::RefreshThreadsManual);
                            let session_clone = session.clone();
                            let poll_clone = poll_state.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let mut s = session_clone.lock().await.clone();
                                if s.login.is_some() {
                                    match s.session_status().await {
                                        crate::session::SessionStatus::Valid => {}
                                        crate::session::SessionStatus::Expired => {
                                            // Keep `session.json`: the old credentials stay
                                            // readable until a new login replaces the file (#21).
                                            report_session_expiry(&session_clone, &s, &gui_tx_clone, &ctx_clone, "Phiên đăng nhập (zpw_sek) đã hết hạn trên máy chủ Zalo").await;
                                            return;
                                        }
                                        crate::session::SessionStatus::Unreachable => {
                                            // Offline: keep the session, say so, and let the
                                            // next poll retry.
                                            crate::logger::log_error(
                                                "gui::refresh_threads",
                                                "không kết nối được máy chủ Zalo",
                                            );
                                            let _ = gui_tx_clone.send(GuiEvent::SessionUnreachable(
                                                "Không kết nối được máy chủ Zalo".into(),
                                            ));
                                            ctx_clone.request_repaint();
                                            return;
                                        }
                                    }
                                    let profile_request = s.clone();
                                    if let Some((uid, name)) = s.sync_profile_me().await {
                                        {
                                            let mut sl = session_clone.lock().await;
                                            if !same_active_login(&sl, &profile_request) {
                                                return;
                                            }
                                            if let Some(ref mut li) = sl.login {
                                                li.uin = uid.clone();
                                                if !name.is_empty() {
                                                    li.display_name = name.clone();
                                                }
                                            }
                                            let _ = sl.save_to_file("session.json");
                                        }
                                        let u_ava = s
                                            .login
                                            .as_ref()
                                            .map(|l| l.avatar.clone())
                                            .filter(|a| !a.is_empty());
                                        let _ = gui_tx_clone.send(GuiEvent::LoginSuccess {
                                            name,
                                            uin: uid,
                                            avatar: u_ava,
                                        });
                                    }
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                        "⏳ Đang làm mới danh bạ & nhóm từ máy chủ Zalo (1/3)…".into(),
                                    ));
                                    ctx_clone.request_repaint();
                                    let mut list = crate::chat::load_threads_cache();
                                    let mut errors = Vec::new();
                                    match crate::chat::get_friends(&s).await {
                                        Ok(friends) => {
                                            for ft in friends {
                                                if let Some(ex) = list.iter_mut().find(|t| t.id == ft.id) {
                                                    if !ft.name.is_empty() {
                                                        ex.name = ft.name;
                                                    }
                                                    if crate::chat::should_replace_avatar(
                                                        ex.avatar.as_deref(),
                                                        ft.avatar.as_deref(),
                                                    ) {
                                                        ex.avatar = ft.avatar;
                                                    }
                                                    ex.is_group = ex.is_group || ft.is_group;
                                                } else {
                                                    list.push(ft);
                                                }
                                            }
                                        }
                                        Err(e) => {
                                            crate::logger::log_error("gui::refresh_friends", &e.to_string());
                                            errors.push(format!("Danh bạ: {e}"));
                                        }
                                    }
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                        "⏳ Đang tải danh sách nhóm Zalo (2/3)…".into(),
                                    ));
                                    ctx_clone.request_repaint();
                                    match crate::chat::get_groups(&s).await {
                                        Ok(groups) => {
                                            for gt in groups {
                                                if let Some(ex) = list.iter_mut().find(|t| t.id == gt.id) {
                                                    if !gt.name.is_empty() {
                                                        ex.name = gt.name;
                                                    }
                                                    if crate::chat::should_replace_avatar(
                                                        ex.avatar.as_deref(),
                                                        gt.avatar.as_deref(),
                                                    ) {
                                                        ex.avatar = gt.avatar;
                                                    }
                                                    ex.presentation.posting_restricted = gt.presentation.posting_restricted;
                                                    ex.is_group = true;
                                                } else {
                                                    list.push(gt);
                                                }
                                            }
                                        }
                                        Err(e) => {
                                            crate::logger::log_error("gui::refresh_groups", &e.to_string());
                                            errors.push(format!("Nhóm: {e}"));
                                        }
                                    }
                                    let uin = s.login.as_ref().map(|l| l.uin.as_str()).unwrap_or_default();
                                    let db_path = crate::store::db_path_for_account(uin);
                                    crate::store::load_history_into_threads(
                                        &db_path,
                                        &mut list,
                                        crate::store::MessageStore::PRELOAD_MSGS,
                                    );
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                        format!("⏳ Đang làm mới tin nhắn cho {} hội thoại (3/3)…", list.len()),
                                    ));
                                    ctx_clone.request_repaint();
                                    let mut fresh_ps = crate::chat::PollState::default();
                                    if let Err(e) =
                                        crate::chat::poll_new_messages(&s, &mut fresh_ps, &mut list)
                                            .await
                                    {
                                        crate::logger::log_error("gui::refresh_poll", &e.to_string());
                                        errors.push(format!("Tin nhắn: {e}"));
                                    }
                                    {
                                        let mut ps = poll_clone.lock().await;
                                        *ps = fresh_ps;
                                    }
                                    if let Ok(mute_resp) =
                                        crate::chat::get_mute_conversations(&s).await
                                    {
                                        crate::unread::merge_mute_metadata(&mut list, &mute_resp);
                                        if let Some(mute_map) = crate::unread::extract_mute_map(
                                            &mute_resp,
                                            crate::login::unix_now() as i64,
                                        ) {
                                            let _ = gui_tx_clone
                                                .send(GuiEvent::MuteSnapshotSynced(mute_map));
                                        }
                                    }
                                    let metadata_session = s.clone();
                                    let metadata_tx = gui_tx_clone.clone();
                                    tokio::spawn(async move {
                                        sync_thread_metadata(&metadata_session, &metadata_tx).await;
                                    });
                                    let total_msgs: usize =
                                        list.iter().map(|t| t.messages.len()).sum();
                                    let n_threads = list.len();
                                    let _ = gui_tx_clone.send(GuiEvent::ThreadsHydrated(list));
                                    let _ = gui_tx_clone.send(GuiEvent::RefreshFinished {
                                        threads: n_threads,
                                        messages: total_msgs,
                                        errors,
                                        manual,
                                    });
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::PollMessages => {
                            static IS_POLLING: std::sync::atomic::AtomicBool =
                                std::sync::atomic::AtomicBool::new(false);
                            if IS_POLLING.swap(true, std::sync::atomic::Ordering::SeqCst) {
                                rush::add(Metric::PollBusy, 1);
                                continue;
                            }

                            let session_clone = session.clone();
                            let poll_clone = poll_state.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                if s.login.is_some() {
                                    // Busy ticks and logged-out sessions never need a roster copy.
                                    rush::add(Metric::PollRuns, 1);
                                    let known_threads =
                                        KNOWN_THREADS.lock().map(|k| k.clone()).unwrap_or_default();
                                    let mut temp_threads: Vec<Thread> = known_threads
                                        .into_iter()
                                        .map(|(id, name, is_group)| Thread {
                                            presentation: Default::default(),
                                            unread: Default::default(),
                                            id,
                                            name,
                                            preview: String::new(),
                                            time: String::new(),
                                            avatar: None,
                                            is_group,
                                            messages: Vec::new(),
                                        })
                                        .collect();

                                    let mut poll_err: Option<anyhow::Error> = None;
                                    for _ in 0..3 {
                                        let poll_res = {
                                            let mut ps = poll_clone.lock().await;
                                            rush::add(Metric::PollRequests, 1);
                                            crate::chat::get_chat_from_polling(&s, &mut ps).await
                                        };
                                        match poll_res {
                                            Ok(lp_resp) => {
                                                crate::chat::merge_previews(
                                                    &mut temp_threads,
                                                    &lp_resp,
                                                );
                                                let data_node =
                                                    lp_resp.get("data").unwrap_or(&lp_resp);
                                                for sync_ev in crate::chat::extract_mobile_sync_controls(data_node) {
                                                    crate::history_sync::record_android_control(&s, &sync_ev);
                                                match sync_ev {
                                                        crate::chat::MobileSyncControlEvent::TransferAfterLogin { temp_key } => {
                                                            crate::history_sync::set_latest_mobile_temp_key(&temp_key);
                                                        }
                                                        crate::chat::MobileSyncControlEvent::WaitingConfirmOnPhone { .. } => {
                                                            let note = "📲 Đang chờ bạn bấm 'Đồng bộ' trên màn hình Zalo điện thoại…".to_string();
                                                            crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                                                            let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(note));
                                                            ctx_clone.request_repaint();
                                                        }
                                                        crate::chat::MobileSyncControlEvent::MobileBusyRestoring => {
                                                            let note = "⏳ Điện thoại đang nén và chuẩn bị dữ liệu tin nhắn…".to_string();
                                                            crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                                                            let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(note));
                                                            ctx_clone.request_repaint();
                                                        }
                                                        crate::chat::MobileSyncControlEvent::UserConfirmed => {
                                                            let note = "📲 Điện thoại đã xác nhận đồng bộ — đang nén và đóng gói tin nhắn…".to_string();
                                                            crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                                                            let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(note));
                                                            ctx_clone.request_repaint();
                                                        }
                                                        crate::chat::MobileSyncControlEvent::UserRejected => {
                                                            let note = "⚠️ Bạn đã từ chối yêu cầu đồng bộ tin nhắn trên điện thoại".to_string();
                                                            crate::history_sync::set_last_mobile_sync_status(Some(note.clone()));
                                                            let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(note));
                                                            ctx_clone.request_repaint();
                                                        }
                                                        crate::chat::MobileSyncControlEvent::BackupReady { url, encrypted_key, .. } => {
    let snapshot = s.clone();
    tokio::spawn(async move {
        crate::history_sync::receive_android_backup(&snapshot, &url, &encrypted_key).await;
    });
}
                                                    crate::chat::MobileSyncControlEvent::SyncV2Batch { url, sync_id, batch_type, is_last } => {
    if crate::history_sync::enqueue_v2_batch(&sync_id) {
        let s_sync = s.clone();
        let tx_sync = gui_tx_clone.clone();
        let ctx_sync = ctx_clone.clone();
        tokio::spawn(async move {
            handle_sync_v2_batch(&s_sync, &tx_sync, &ctx_sync, &url, &sync_id, batch_type, is_last).await;
        });
    }
}
                                                    }
                                                }
                                                let more = data_node
                                                    .get("more")
                                                    .and_then(serde_json::Value::as_i64)
                                                    .unwrap_or(0);
                                                let has_reset = data_node
                                                    .get("resetLastActionId")
                                                    .and_then(serde_json::Value::as_str)
                                                    .map(|r| r != "0" && !r.is_empty())
                                                    .unwrap_or(false);
                                                if more == 0 && !has_reset {
                                                    rush::add(Metric::PollDrained, 1);
                                                    break;
                                                }
                                                rush::add(Metric::PollMorePages, 1);
                                            }
                                            Err(e) => {
                                                rush::add(Metric::PollErrors, 1);
                                                poll_err = Some(e);
                                                break;
                                            }
                                        }
                                    }

                                    match poll_err {
                                        Some(e) => {
                                            if crate::session::SessionStatus::from_error(&e)
                                                == crate::session::SessionStatus::Expired
                                            {
                                                report_session_expiry(&session_clone, &s, &gui_tx_clone, &ctx_clone, "Phiên đăng nhập (zpw_sek) đã hết hạn").await;
                                            } else {
                                                // The session is untouched: report and retry on
                                                // the next poll instead of logging the user out.
                                                crate::logger::log_error(
                                                    "gui::poll_messages",
                                                    &e.to_string(),
                                                );
                                                let _ = gui_tx_clone.send(
                                                    GuiEvent::SessionUnreachable(e.to_string()),
                                                );
                                                ctx_clone.request_repaint();
                                            }
                                        }
                                        None => {
                                            temp_threads.retain(|t| !t.messages.is_empty());
                                            if !temp_threads.is_empty() {
                                                // Deliver polled messages to UI immediately without blocking on profile HTTP
                                                rush::add(Metric::PollBatches, 1);
                                                let rows = temp_threads.clone();
                                                let event = if rush::enabled() {
                                                    GuiEvent::PolledThreads(rows, rush::CatchUp::polled())
                                                } else {
                                                    GuiEvent::ThreadsUpdated(rows)
                                                };
                                                let _ = gui_tx_clone.send(event);
                                                ctx_clone.request_repaint();

                                                let needs_resolve = temp_threads.iter().any(|t| {
                                                    t.name.is_empty()
                                                        || t.name.starts_with("Người dùng ")
                                                        || crate::chat::is_generic_thread_name(&t.name)
                                                });
                                                if needs_resolve {
                                                    crate::chat::resolve_thread_names(
                                                        &s,
                                                        &mut temp_threads,
                                                    )
                                                    .await;
                                                    let _ = gui_tx_clone
                                                        .send(GuiEvent::ThreadsHydrated(temp_threads.clone()));
                                                    ctx_clone.request_repaint();
                                                }
                                                let rules = crate::api_mcp::load_autoreply_rules();
                                                if rules.iter().any(|r| r.enabled) {
                                                    for t in &temp_threads {
                                                        for m in &t.messages {
                                                            if !m.is_outgoing {
                                                                if let Some(matched) = crate::api_mcp::match_autoreply_rule(&rules, &m.text, t.is_group) {
                                                                    let reply_text = matched.reply_text;
                                                                    let client_id = crate::chat::next_client_message_id();
                                                                    let res = if t.is_group {
                                                                        crate::chat::send_group_message_with_client_id(&s, &t.id, &reply_text, client_id).await
                                                                    } else {
                                                                        crate::chat::send_message_with_client_id(&s, &t.id, &reply_text, client_id).await
                                                                    };
                                                                    if let Ok(resp) = res {
                                                                        if resp_error_code(&resp).is_none() {
                                                                            let msg_id = extract_msg_id(&resp);
                                                                            let _ = gui_tx_clone.send(GuiEvent::MessageSent {
                                                                                client_message_id: client_id.to_string(),
                                                                                thread_id: t.id.clone(),
                                                                                text: reply_text,
                                                                                msg_id,
                                                                                mentions: Vec::new(),
                                                                            });
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                IS_POLLING.store(false, std::sync::atomic::Ordering::SeqCst);
                            });
                        }
                        WorkerCmd::SyncHistory { threads } => {
                            use std::sync::atomic::Ordering;
                            if crate::history_sync::RUNNING.swap(true, Ordering::SeqCst) {
                                continue;
                            }
                            crate::history_sync::CANCEL.store(false, Ordering::Relaxed);
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let total = threads.len();
                                let mut added = 0;
                                let mut errors = Vec::new();
                                for (i, (id, name, is_group)) in threads.into_iter().enumerate() {
                                    if crate::history_sync::CANCEL.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                        "Đang đồng bộ {}/{total} · {name}",
                                        i + 1
                                    )));
                                    ctx_clone.request_repaint();
                                    let mut t = Thread {
                                        id,
                                        name,
                                        preview: String::new(),
                                        time: String::new(),
                                        avatar: None,
                                        is_group,
                                        messages: Vec::new(),
                                        ..Default::default()
                                    };
                                    match crate::history_sync::sync_thread(&s, &mut t).await {
                                        Ok(n) => added += n,
                                        Err(e) => errors.push(format!("{}: {}", t.name,
                                            crate::history_sync::history_sync_error_message(&e))),
                                    }
                                    // Failed threads must not bypass the page-level pacing.
                                    if i + 1 < total {
                                        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                                    }
                                }
                                let _ = gui_tx_clone.send(GuiEvent::SyncFinished {
                                    added,
                                    errors,
                                    cancelled: crate::history_sync::CANCEL.load(Ordering::Relaxed),
                                });
                                ctx_clone.request_repaint();
                                crate::history_sync::RUNNING.store(false, Ordering::SeqCst);
                            });
                        }
                        WorkerCmd::SearchReleasedHistory { owner_uid, query, token, earliest } => {
                            if !session.lock().await.login.as_ref().is_some_and(|login| login.uin == owner_uid) {
                                continue;
                            }
                            let path = crate::store::db_path_for_account(&owner_uid);
                            let hits = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
                                let store = crate::store::MessageStore::open(&path)?;
                                let folded = fold_vn_search(&query);
                                store.search_released_timeline(&earliest, |text| matches_vn_query(text, &query, &folded))
                            }).await.ok().and_then(Result::ok).unwrap_or_default();
                            let _ = gui_tx.send(GuiEvent::ReleasedHistorySearchLoaded { owner_uid, token, hits });
                        }
                        WorkerCmd::ReadLocalHistoryPage { owner_uid, request, thread_id, page } => {
                            if !session.lock().await.login.as_ref().is_some_and(|login| login.uin == owner_uid) {
                                continue;
                            }
                            let id = thread_id.clone();
                            let path = crate::store::db_path_for_account(&owner_uid);
                            let messages = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
                                let store = crate::store::MessageStore::open(&path)?;
                                local_history_page(&store, &id, &page)
                            }).await.ok().and_then(Result::ok);
                            let _ = gui_tx.send(GuiEvent::LocalHistoryPageLoaded { owner_uid, request, thread_id, messages });
                        }
                        WorkerCmd::LoadGroupHistory {
                            group_id,
                            is_group,
                            have,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                if s.login.is_some() {
                                    let is_send2me = s
                                        .login
                                        .as_ref()
                                        .map(|l| !l.send2me_id.is_empty() && l.send2me_id == group_id)
                                        .unwrap_or(false);
                                    let mut t = Thread {
                                        id: group_id.clone(),
                                        is_group: is_group && !is_send2me,
                                        ..Default::default()
                                    };
                                    let uin = s.login.as_ref().map(|l| l.uin.as_str()).unwrap_or_default();
                                    let db_path = crate::store::db_path_for_account(uin);
                                    let id = group_id.clone();
                                    if let Ok(Ok(local)) = tokio::task::spawn_blocking(move || {
                                        crate::store::MessageStore::open(&db_path)?
                                            .history_for_chat(&id, have.saturating_add(300).max(500))
                                    }).await {
                                        t.is_group |= local.is_group;
                                        t.name = local.name;
                                        t.unread = local.unread;
                                        t.messages = local.messages;
                                        t.preview = local.preview;
                                        t.time = local.time;
                                    }
                                    if !is_group && !is_send2me {
                                        let mut one_list = vec![t.clone()];
                                        if let Ok(resp) = crate::chat::get_last_msgs(
                                            &s,
                                            std::slice::from_ref(&group_id),
                                        )
                                        .await
                                        {
                                            crate::chat::merge_previews(&mut one_list, &resp);
                                        }
                                        if let Ok(resp_all) =
                                            crate::chat::get_last_msgs(&s, &[]).await
                                        {
                                            crate::chat::merge_previews(&mut one_list, &resp_all);
                                        }
                                        if let Some(updated) =
                                            one_list.into_iter().find(|x| x.id == group_id)
                                        {
                                            t = updated;
                                        }
                                    }
                                    if is_group || is_send2me {
                                        if let Ok(cm_resp) = crate::chat::get_cloud_messages(
                                            &s,
                                            &group_id,
                                            "9223372036854775808",
                                            false,
                                            50,
                                        )
                                        .await
                                        {
                                            crate::chat::merge_group_history(&mut t, &cm_resp);
                                        }
                                        // Backfill up to 5 pages (250 messages) of older cloud history
                                        let mut cursor_id = t
                                            .messages
                                            .first()
                                            .map(|m| m.id.as_str())
                                            .filter(|id| {
                                                !id.is_empty()
                                                    && id.chars().all(|c| c.is_ascii_digit())
                                            })
                                            .unwrap_or("9223372036854775808")
                                            .to_string();
                                        for page in 1..=5 {
                                            let prev_len = t.messages.len();
                                            let Ok(cm_old) = crate::chat::get_cloud_messages(
                                                &s,
                                                &group_id,
                                                &cursor_id,
                                                true,
                                                50,
                                            )
                                            .await
                                            else {
                                                break;
                                            };
                                            crate::chat::merge_group_history(&mut t, &cm_old);
                                            let new_len = t.messages.len();
                                            let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                                format!(
                                                    "⏳ Đang đồng bộ lịch sử cũ (trang {page}/5 — {new_len} tin nhắn)…"
                                                ),
                                            ));
                                            ctx_clone.request_repaint();
                                            let data_node = cm_old
                                                .pointer("/data/data")
                                                .or_else(|| cm_old.get("data"))
                                                .unwrap_or(&cm_old);
                                            let has_more = data_node
                                                .get("hasMore")
                                                .and_then(|v| v.as_i64())
                                                .unwrap_or(0);
                                            let next_cursor = data_node
                                                .get("lastMsgId")
                                                .and_then(|v| {
                                                    v.as_str().map(str::to_string).or_else(|| {
                                                        v.as_u64().map(|n| n.to_string())
                                                    })
                                                })
                                                .filter(|s| {
                                                    !s.is_empty()
                                                        && s != "0"
                                                        && s.chars().all(|c| c.is_ascii_digit())
                                                })
                                                .or_else(|| {
                                                    t.messages
                                                        .first()
                                                        .map(|m| m.id.clone())
                                                        .filter(|id| {
                                                            !id.is_empty()
                                                                && id
                                                                    .chars()
                                                                    .all(|c| c.is_ascii_digit())
                                                        })
                                                });
                                            let Some(nc) = next_cursor else {
                                                break;
                                            };
                                            if has_more == 0 || nc == cursor_id || new_len == prev_len {
                                                break;
                                            }
                                            cursor_id = nc;
                                        }
                                    }
                                    if is_group
                                        && !is_send2me
                                        && (crate::chat::is_generic_thread_name(&t.name)
                                            || t.avatar.as_deref().unwrap_or("").is_empty())
                                    {
                                        crate::chat::resolve_thread_names(
                                            &s,
                                            std::slice::from_mut(&mut t),
                                        )
                                        .await;
                                    }
                                    let cnt = t.messages.len();
                                    if !t.messages.is_empty() || !t.name.is_empty() {
                                        let uin = s.login.as_ref().map(|l| l.uin.as_str()).unwrap_or_default();
                                        let db_path = crate::store::db_path_for_account(uin);
                                        if let Ok(mut store) =
                                            crate::store::MessageStore::open(&db_path)
                                        {
                                            let _ = crate::store::persist_threads(
                                                &mut store,
                                                std::slice::from_ref(&t),
                                            );
                                        }
                                        let _ = gui_tx_clone.send(GuiEvent::HistoryPageLoaded(t));
                                    }
                                    if cnt <= have {
                                        let _ = gui_tx_clone.send(GuiEvent::HistoryReachedStart(group_id.clone()));
                                    } else {
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "✅ Đã tải thêm {} tin nhắn cũ ({cnt} tin trong hội thoại)",
                                            cnt.saturating_sub(have)
                                        )));
                                    }
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::SendContactCard { account, thread, is_group, contact } => {
                            let request = session.lock().await.clone();
                            let live = session.clone();
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                if !request.login.as_ref().is_some_and(|login| login.uin == account) {
                                    return;
                                }
                                let client_id = crate::chat::next_client_message_id();
                                let result = crate::chat::send_contact_card(&request, &thread, is_group, &contact.id, client_id)
                                    .await
                                    .map(|(response, qr)| ChatMessage {
                                        kind: crate::message_model::MessageKind::Contact,
                                        id: {
                                            let id = extract_msg_id(&response);
                                            if id.is_empty() { format!("out_{client_id}") } else { id }
                                        },
                                        client_message_id: client_id.to_string(),
                                        sender: "Tôi".into(),
                                        text: format!("[Danh thiếp] {}", contact.name),
                                        time: crate::ui::clock(),
                                        is_outgoing: true,
                                        ts: (crate::login::unix_now() * 1000) as i64,
                                        link_title: Some(contact.name),
                                        link_desc: Some(serde_json::json!({"contactUid": contact.id, "qrCodeUrl": qr}).to_string()),
                                        link_thumb: contact.avatar,
                                        ..Default::default()
                                    })
                                    .map_err(|error| error.to_string());
                                if same_active_login(&*live.lock().await, &request) {
                                    let _ = tx.send(GuiEvent::ContactCardSent { account, thread, result });
                                    ctx.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::SendMessage {
                            owner_uid,
                            epoch,
                            to_id,
                            text,
                            is_group,
                            mut draft,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            // Resolve the active login before another command can switch accounts.
                            let s = session_clone.lock().await.clone();
                            tokio::spawn(async move {
                                if s.login.as_ref().is_none_or(|login| login.uin != owner_uid) || draft.thread_id != to_id {
                                    let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                        owner_uid, epoch, draft, error: "Phiên gửi đã thay đổi.".into(),
                                    });
                                    ctx_clone.request_repaint();
                                    return;
                                }
                                let client_id = crate::chat::next_client_message_id();
                                let mentions: Vec<_> = draft.mentions.iter()
                                    .filter(|_| is_group)
                                    .map(|(uid, name)| crate::chat::MentionPick { uid: uid.clone(), name: name.clone() })
                                    .collect();
                                if let Some(quoted) = draft.reply.take() {
                                    match crate::chat::send_quote_message_with_mentions(
                                        &s, &to_id, &text, &quoted, is_group, client_id, &mentions)
                                    .await
                                    {
                                        Ok(resp) => {
                                            let mentions = crate::chat::build_mention_info(&text, &mentions);
                                            let _ = gui_tx_clone.send(GuiEvent::QuoteSent {
                                                owner_uid, epoch,
                                                client_message_id: client_id.to_string(),
                                                thread_id: to_id,
                                                text,
                                                msg_id: extract_msg_id(&resp),
                                                quoted,
                                                mentions,
                                            });
                                        }
                                        Err(e) => {
                                            let error = e.to_string();
                                            crate::logger::log_error("gui::send_quote", &error);
                                            draft.reply = Some(quoted);
                                            let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                                owner_uid, epoch, draft, error,
                                            });
                                        }
                                    }
                                    ctx_clone.request_repaint();
                                    return;
                                }
                                // `sendlink` has no verified mention support, so a group text with
                                // tags goes through `group/mention` (the URL stays plain text).
                                let has_tags = is_group && !mentions.is_empty();
                                let link_url = if has_tags {
                                    None
                                } else {
                                    crate::chat::extract_first_url(&text)
                                };
                                if let Some(found_url) = link_url {
                                    let meta = crate::chat::parse_link_metadata(&s, &found_url)
                                        .await
                                        .unwrap_or_else(|_| crate::chat::LinkMetadata {
                                            url: found_url.clone(),
                                            title: found_url.clone(),
                                            desc: String::new(),
                                            thumb: String::new(),
                                            src: "Liên kết".into(),
                                        });
                                    if let Some(login) = &s.login {
                                        let _ = gui_tx_clone.send(GuiEvent::LinkPreviewReady {
                                            owner_uid: login.uin.clone(),
                                            meta: meta.clone(),
                                        });
                                    }
                                    match crate::chat::send_link_message_with_client_id(
                                        &s, &to_id, &text, &meta, is_group, client_id)
                                    .await
                                    {
                                        Ok(resp) => {
                                            let msg_id = extract_msg_id(&resp);
                                            let now = crate::ui::clock();
                                            let final_id = if msg_id.is_empty() {
                                                format!("out_{client_id}")
                                            } else {
                                                msg_id
                                            };
                                            let msg = ChatMessage {
                                                id: final_id,
                                                client_message_id: client_id.to_string(),
                                                sender: "Tôi".into(),
                                                text,
                                                time: now,
                                                is_outgoing: true,
                                                ts: (crate::login::unix_now() * 1000) as i64,
                                                link_url: Some(meta.url),
                                                link_title: if meta.title.is_empty() {
                                                    None
                                                } else {
                                                    Some(meta.title)
                                                },
                                                link_desc: if meta.desc.is_empty() {
                                                    None
                                                } else {
                                                    Some(meta.desc)
                                                },
                                                link_thumb: if meta.thumb.is_empty() {
                                                    None
                                                } else {
                                                    Some(meta.thumb)
                                                },
                                                link_src: if meta.src.is_empty() {
                                                    None
                                                } else {
                                                    Some(meta.src)
                                                },
                                                ..Default::default()
                                            };
                                            let _ = gui_tx_clone.send(GuiEvent::AttachmentSent {
                                                origin: Some((owner_uid, epoch)),
                                                thread_id: to_id,
                                                msg,
                                            });
                                            ctx_clone.request_repaint();
                                            return;
                                        }
                                        Err(e) => {
                                            let err_s = e.to_string();
                                            crate::logger::log_error("gui::send_link", &err_s);
                                            let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                                owner_uid, epoch, draft,
                                                error: err_s,
                                            });
                                            ctx_clone.request_repaint();
                                            return;
                                        }
                                    }
                                }

                                let res = if is_group {
                                    crate::chat::send_group_mention_message_with_client_id(
                                        &s, &to_id, &text, client_id, &mentions,
                                    )
                                    .await
                                } else {
                                    crate::chat::send_message_with_client_id(&s, &to_id, &text, client_id).await
                                };
                                match res {
                                    Ok(resp) => {
                                        let msg_id = extract_msg_id(&resp);
                                        let _ = gui_tx_clone.send(GuiEvent::ComposerSent {
                                            owner_uid, epoch,
                                            client_message_id: client_id.to_string(),
                                            mentions: if is_group {
                                                crate::chat::build_mention_info(&text, &mentions)
                                            } else {
                                                Vec::new()
                                            },
                                            thread_id: to_id,
                                            text,
                                            msg_id,
                                        });
                                        ctx_clone.request_repaint();
                                    }
                                    Err(e) => {
                                        let err_s = e.to_string();
                                        crate::logger::log_error("gui::send_message", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                            owner_uid, epoch, draft,
                                            error: err_s,
                                        });
                                        if crate::session::SessionStatus::from_error(&e)
                                            == crate::session::SessionStatus::Expired
                                        {
                                            report_session_expiry(&session_clone, &s, &gui_tx_clone, &ctx_clone, "Không thể gửi vì phiên zpw_sek đã hết hạn").await;
                                        }
                                        ctx_clone.request_repaint();
                                    }
                                }
                            });
                        }
                        WorkerCmd::Forward {
                            target_id,
                            target_is_group,
                            msg,
                            target_name,
                            note,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let client_id = crate::chat::next_client_message_id();
                                let res = crate::chat::forward_message_with_client_id(
                                    &s,
                                    &target_id,
                                    target_is_group,
                                    &msg, client_id)
                                .await;
                                match res {
                                    Ok(resp) if resp_error_code(&resp).is_none() => {
                                        let msg_id = extract_msg_id(&resp);
                                        if let Some(sid) = msg.sticker_id.filter(|v| *v > 0) {
                                            let _ = gui_tx_clone.send(GuiEvent::StickerSent {
                                                client_message_id: client_id.to_string(),
                                                thread_id: target_id.clone(),
                                                msg_id,
                                                sticker_id: sid,
                                                cate_id: msg.sticker_cate_id.unwrap_or(0),
                                                sticker_type: msg.sticker_type.unwrap_or(7),
                                            });
                                        } else if msg.link_url.is_some() {
                                            let clean_text = if let Some(stripped) = msg.text.strip_prefix("[Đã thu hồi] ") {
                                                stripped
                                            } else {
                                                &msg.text
                                            };
                                            let out_msg = ChatMessage {
                                                id: if msg_id.is_empty() { format!("out_{client_id}") } else { msg_id },
                                                client_message_id: client_id.to_string(),
                                                sender: "Tôi".into(),
                                                text: clean_text.to_string(),
                                                time: crate::ui::clock(),
                                                is_outgoing: true,
                                                ts: (crate::login::unix_now() * 1000) as i64,
                                                link_url: msg.link_url.clone(),
                                                link_thumb: msg.link_thumb.clone(),
                                                link_src: msg.link_src.clone(),
                                                ..Default::default()
                                            };
                                            let _ = gui_tx_clone.send(GuiEvent::AttachmentSent {
                                                origin: None,
                                                thread_id: target_id.clone(),
                                                msg: out_msg,
                                            });
                                        } else {
                                            let clean_text = if let Some(stripped) = msg.text.strip_prefix("[Đã thu hồi] ") {
                                                stripped
                                            } else {
                                                &msg.text
                                            };
                                            let _ = gui_tx_clone.send(GuiEvent::MessageSent {
                                                client_message_id: client_id.to_string(),
                                                thread_id: target_id.clone(),
                                                text: clean_text.to_string(),
                                                msg_id,
                                                mentions: Vec::new(),
                                            });
                                        }
                                        // The share-dialog note goes after the forwarded message.
                                        if let Some(note) = note.filter(|n| !n.trim().is_empty()) {
                                            let note_id = crate::chat::next_client_message_id();
                                            let sent = if target_is_group {
                                                crate::chat::send_group_message_with_client_id(
                                                    &s, &target_id, &note, note_id,
                                                )
                                                .await
                                            } else {
                                                crate::chat::send_message_with_client_id(
                                                    &s, &target_id, &note, note_id,
                                                )
                                                .await
                                            };
                                            match sent {
                                                Ok(resp) => {
                                                    let _ = gui_tx_clone.send(GuiEvent::MessageSent {
                                                        client_message_id: note_id.to_string(),
                                                        thread_id: target_id.clone(),
                                                        text: note,
                                                        msg_id: extract_msg_id(&resp),
                                                        mentions: Vec::new(),
                                                    });
                                                }
                                                Err(e) => {
                                                    crate::logger::log_error(
                                                        "gui::forward_note",
                                                        &e.to_string(),
                                                    );
                                                }
                                            }
                                        }
                                        let _ = gui_tx_clone.send(GuiEvent::ForwardFinished {
                                            target_name: target_name.clone(),
                                            error: None,
                                        });
                                    }
                                    Ok(resp) => {
                                        let err_s = format!(
                                            "server error {}",
                                            resp_error_code(&resp).unwrap_or(0)
                                        );
                                        crate::logger::log_error("gui::forward", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::ForwardFinished {
                                            target_name,
                                            error: Some(err_s),
                                        });
                                    }
                                    Err(e) => {
                                        let err_s = e.to_string();
                                        crate::logger::log_error("gui::forward", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::ForwardFinished {
                                            target_name,
                                            error: Some(err_s),
                                        });
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::React {
                            to_id,
                            is_group,
                            msg,
                            reaction,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let res = crate::chat::send_reaction(
                                    &s, &to_id, is_group, &msg, &reaction,
                                )
                                .await;
                                match res {
                                    Ok(resp) if resp_error_code(&resp).is_none() => {
                                        let _ = gui_tx_clone.send(GuiEvent::Reacted {
                                            thread_id: to_id,
                                            msg_id: msg.id.clone(),
                                            ts: msg.ts,
                                            reaction,
                                        });
                                    }
                                    Ok(resp) => {
                                        let err_s = format!(
                                            "server error {}",
                                            resp_error_code(&resp).unwrap_or(0)
                                        );
                                        crate::logger::log_error("gui::react", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Thả cảm xúc thất bại: {err_s}"
                                        )));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error("gui::react", &e.to_string());
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Thả cảm xúc thất bại: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::DeleteForMe {
                            to_id,
                            is_group,
                            msg,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let local_only = msg.id.is_empty()
                                    || msg.id.starts_with("out_")
                                    || msg.id.starts_with("local_");
                                let res: anyhow::Result<serde_json::Value> = if local_only {
                                    Ok(serde_json::json!({}))
                                } else {
                                    crate::chat::delete_message_for_me(&s, &to_id, is_group, &msg)
                                        .await
                                };
                                match res {
                                    Ok(resp) if resp_error_code(&resp).is_none() => {
                                        let (tid, mid, ts) =
                                            (to_id.clone(), msg.id.clone(), msg.ts);
                                        let _ = tokio::task::spawn_blocking(move || {
                                            if let Ok(mut store) =
                                                crate::store::MessageStore::open("zalo_history.db")
                                            {
                                                let _ = store.delete_message(&tid, &mid, ts);
                                            }
                                        })
                                        .await;
                                        let _ = gui_tx_clone.send(GuiEvent::MessageDeleted {
                                            thread_id: to_id,
                                            msg_id: msg.id.clone(),
                                            ts: msg.ts,
                                        });
                                    }
                                    Ok(resp) => {
                                        let err_s = format!(
                                            "server error {}",
                                            resp_error_code(&resp).unwrap_or(0)
                                        );
                                        crate::logger::log_error("gui::delete", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Xóa tin nhắn thất bại: {err_s}"
                                        )));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error("gui::delete", &e.to_string());
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Xóa tin nhắn thất bại: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::RecallMessage {
                            to_id,
                            is_group,
                            msg,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let local_only = msg.id.is_empty()
                                    || msg.id.starts_with("out_")
                                    || msg.id.starts_with("local_");
                                let res: anyhow::Result<serde_json::Value> = if local_only {
                                    Ok(serde_json::json!({}))
                                } else {
                                    crate::chat::recall_message(&s, &to_id, is_group, &msg).await
                                };
                                match res {
                                    Ok(resp) if resp_error_code(&resp).is_none() => {
                                        let _ = gui_tx_clone.send(GuiEvent::MessageRecalled {
                                            thread_id: to_id,
                                            msg_id: msg.id.clone(),
                                            ts: msg.ts,
                                        });
                                    }
                                    Ok(resp) => {
                                        let err_s = format!(
                                            "server error {}",
                                            resp_error_code(&resp).unwrap_or(0)
                                        );
                                        crate::logger::log_error("gui::recall", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Đã thu hồi cục bộ (Máy chủ: {err_s})"
                                        )));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error("gui::recall", &e.to_string());
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Không thể thu hồi trên máy chủ: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::FetchConvLabels => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let res = crate::chat::fetch_conv_labels(&s)
                                    .await
                                    .map_err(|e| e.to_string());
                                if let Err(ref e) = res {
                                    crate::logger::log_error("chat::fetch_conv_labels", e);
                                }
                                let _ = gui_tx_clone.send(GuiEvent::ConvLabelsLoaded(res));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SearchGifs { query, seq } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let res = if query.trim().is_empty() {
                                    crate::chat::gif_trending(&s, 0, GIF_RESULT_LIMIT).await
                                } else {
                                    crate::chat::gif_search(&s, query.trim(), 0, GIF_RESULT_LIMIT)
                                        .await
                                };
                                let (items, error) = match res {
                                    Ok(items) => (items, None),
                                    Err(e) => {
                                        crate::logger::log_error("chat::gif_search", &e.to_string());
                                        (Vec::new(), Some(e.to_string()))
                                    }
                                };
                                let _ = gui_tx_clone.send(GuiEvent::GifResults { seq, items, error });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::ListPersonalGifs => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let result = tokio::task::spawn_blocking(|| {
                                    let root = std::env::current_dir()?;
                                    crate::personal_gifs::list(&root)
                                })
                                .await
                                .map_err(|error| error.to_string())
                                .and_then(|result| result.map_err(|error| error.to_string()));
                                let _ = gui_tx_clone.send(GuiEvent::PersonalGifsLoaded(result));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::ImportPersonalGif => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let result = tokio::task::spawn_blocking(|| {
                                    let root = std::env::current_dir()?;
                                    if let Some(path) = pick_native_file_dialog(true) {
                                        crate::personal_gifs::import(&root, &path)?;
                                    }
                                    crate::personal_gifs::list(&root)
                                })
                                .await
                                .map_err(|error| error.to_string())
                                .and_then(|result| result.map_err(|error| error.to_string()));
                                let _ = gui_tx_clone.send(GuiEvent::PersonalGifsLoaded(result));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::DeletePersonalGif { id } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let result = tokio::task::spawn_blocking(move || {
                                    let root = std::env::current_dir()?;
                                    crate::personal_gifs::remove(&root, &id)?;
                                    crate::personal_gifs::list(&root)
                                })
                                .await
                                .map_err(|error| error.to_string())
                                .and_then(|result| result.map_err(|error| error.to_string()));
                                let _ = gui_tx_clone.send(GuiEvent::PersonalGifsLoaded(result));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SendGif {
                            to_id,
                            is_group,
                            item,
                            src,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let client_id = crate::chat::next_client_message_id();
                                match crate::chat::send_gif_with_client_id(
                                    &s, &to_id, is_group, &item, src, client_id,
                                )
                                .await
                                {
                                    Ok((_resp, msg)) => {
                                        let _ = gui_tx_clone.send(GuiEvent::AttachmentSent {
                                            origin: None,
                                            thread_id: to_id,
                                            msg,
                                        });
                                    }
                                    Err(e) => {
                                        let err_s = e.to_string();
                                        crate::logger::log_error("chat::send_gif", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!("Lỗi gửi GIF: {err_s}")));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SendSticker {
                            to_id,
                            sticker_id,
                            cate_id,
                            sticker_type,
                            is_group,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            if cate_id == AMI_FAT_CAT_CATE_ID {
                                if let Some((_lbl, _png_bytes, gif_bytes)) =
                                    get_ami_fat_cat_gif(sticker_id)
                                {
                                    tokio::spawn(async move {
                                        let idx = sticker_id.saturating_sub(999000);
                                        let _ = std::fs::create_dir_all("stickers_cache");
                                        let gif_path = std::path::PathBuf::from(format!(
                                            "stickers_cache/ami_fat_cat_{idx:02}.gif"
                                        ));
                                        if !gif_path.exists() {
                                            let _ = std::fs::write(&gif_path, gif_bytes);
                                        }
                                        let s = session_clone.lock().await.clone();
                                        let client_id = crate::chat::next_client_message_id();
                                        let ami_tag = format!("#ami_fat_cat_{idx:02}");
                                        match crate::chat::send_attachment(
                                            &s, &to_id, is_group, &gif_path, &ami_tag,
                                        )
                                        .await
                                        {
                                            Ok((_resp, cm)) => {
                                                let _ = gui_tx_clone.send(GuiEvent::StickerSent {
                                                    client_message_id: cm.client_message_id,
                                                    thread_id: to_id,
                                                    msg_id: cm.id,
                                                    sticker_id,
                                                    cate_id,
                                                    sticker_type,
                                                });
                                            }
                                            Err(e) => {
                                                let err_s = e.to_string();
                                                crate::logger::log_error(
                                                    "gui::send_ami_sticker",
                                                    &err_s,
                                                );
                                                let _ = gui_tx_clone.send(GuiEvent::StickerSent {
                                                    client_message_id: client_id.to_string(),
                                                    thread_id: to_id,
                                                    msg_id: format!("out_{client_id}"),
                                                    sticker_id,
                                                    cate_id,
                                                    sticker_type,
                                                });
                                            }
                                        }
                                        ctx_clone.request_repaint();
                                    });
                                    continue;
                                }
                            }
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let client_id = crate::chat::next_client_message_id();
                                let res = crate::chat::send_sticker_with_client_id(
                                    &s,
                                    &to_id,
                                    sticker_id,
                                    cate_id,
                                    sticker_type,
                                    is_group, client_id)
                                .await;
                                match res {
                                    Ok(resp) => {
                                        let msg_id = resp
                                            .get("data")
                                            .and_then(|d| d.get("msgId"))
                                            .and_then(|v| match v {
                                                serde_json::Value::String(s) => Some(s.clone()),
                                                serde_json::Value::Number(n) => Some(n.to_string()),
                                                _ => None,
                                            })
                                            .unwrap_or_default();
                                        let _ = gui_tx_clone.send(GuiEvent::StickerSent {
                                            client_message_id: client_id.to_string(),
                                            thread_id: to_id,
                                            msg_id,
                                            sticker_id,
                                            cate_id,
                                            sticker_type,
                                        });
                                        ctx_clone.request_repaint();
                                    }
                                    Err(e) => {
                                        let err_s = e.to_string();
                                        crate::logger::log_error("gui::send_sticker", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!("Lỗi gửi nhãn dán: {err_s}")));
                                        if crate::session::SessionStatus::from_error(&e)
                                            == crate::session::SessionStatus::Expired
                                        {
                                            report_session_expiry(&session_clone, &s, &gui_tx_clone, &ctx_clone, "Không thể gửi nhãn dán vì phiên zpw_sek đã hết hạn").await;
                                        }
                                        ctx_clone.request_repaint();
                                    }
                                }
                            });
                        }
                        #[cfg(target_os = "windows")]
                        WorkerCmd::CopyChatImage { account, url } => {
                            let live = session.clone();
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                let result = copy_chat_image(live, &account, &url).await;
                                if tx.send(GuiEvent::ChatImageCopied { account, result }).is_ok() {
                                    ctx.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::FetchStickerImage { key, url, ticket } => {
                            let session_clone = session.clone();
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                let result = tokio::time::timeout(Duration::from_secs(30), async {
                                    if ticket.is_cancelled() {
                                        return Err(crate::media_resources::MediaError::Cancelled);
                                    }
                                    let http = session_clone.lock().await.http.clone();
                                    load_ticketed_image(&http, &key, &url, &ticket).await
                                })
                                .await
                                .unwrap_or(Err(crate::media_resources::MediaError::Timeout));
                                // A dropped UI receiver means this request has no remaining owner.
                                if tx
                                    .send(GuiEvent::MediaImageFinished {
                                        key,
                                        ticket,
                                        result,
                                    })
                                    .is_ok()
                                {
                                    ctx.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::FetchChatPhoto { key, url, thumbnail, ticket } => {
                            let session = session.clone();
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                let http = session.lock().await.http.clone();
                                let result = tokio::time::timeout(Duration::from_secs(30),
                                    recover_chat_photo(&url, thumbnail.as_deref(), |candidate, attempt| {
                                        load_ticketed_image_with_photo_validation(&http, &key, candidate, &ticket, attempt)
                                    })
                                ).await.unwrap_or(Err(crate::media_resources::MediaError::Timeout));
                                if tx.send(GuiEvent::MediaImageFinished { key, ticket, result }).is_ok() {
                                    ctx.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::RasterizeEmoji {
                            key,
                            cluster,
                            ticket,
                        } => {
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                let permit = image_jobs().acquire_owned().await;
                                let work_ticket = ticket.clone();
                                let result = tokio::task::spawn_blocking(move || {
                                    let permit =
                                        permit.map_err(|_| crate::media_resources::MediaError::Cancelled)?;
                                    if work_ticket.is_cancelled() {
                                        return Err(crate::media_resources::MediaError::Cancelled);
                                    }
                                    let bmp = crate::emoji_raster::rasterize(&cluster, 96)
                                        .ok_or(crate::media_resources::MediaError::Decoder)?;
                                    if work_ticket.is_cancelled() {
                                        return Err(crate::media_resources::MediaError::Cancelled);
                                    }
                                    let edge = bmp.size as usize;
                                    Ok(super::media_cache::DecodedMedia::new(
                                        egui::ColorImage::from_rgba_unmultiplied([edge, edge], &bmp.rgba),
                                        permit,
                                    ))
                                })
                                .await
                                .unwrap_or(Err(crate::media_resources::MediaError::Decoder));
                                if tx
                                    .send(GuiEvent::MediaImageFinished {
                                        key,
                                        ticket,
                                        result,
                                    })
                                    .is_ok()
                                {
                                    ctx.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::FetchStickerStore => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::fetch_sticker_store_packs(&s).await {
                                    Ok(packs) => {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::StickerStoreLoaded(packs));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error(
                                            "gui::fetch_sticker_store",
                                            &e.to_string(),
                                        );
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::StickerStoreLoaded(Vec::new()));
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Không tải được kho nhãn dán: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::FetchStickerPack { cate_id, name } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::fetch_sticker_pack_items(&s, cate_id, &name)
                                    .await
                                {
                                    Ok(items) => {
                                        let _ = gui_tx_clone.send(
                                            GuiEvent::StickerPackItemsLoaded {
                                                cate_id,
                                                name,
                                                items,
                                            },
                                        );
                                    }
                                    Err(e) => {
                                        crate::logger::log_error(
                                            "gui::fetch_sticker_pack",
                                            &e.to_string(),
                                        );
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Không tải được bộ nhãn \"{name}\": {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SearchStickers { keyword } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::search_stickers_by_keyword(&s, &keyword).await {
                                    Ok(items) => {
                                        let _ = gui_tx_clone.send(GuiEvent::StickerSearchResults {
                                            keyword,
                                            items,
                                        });
                                        ctx_clone.request_repaint();
                                    }
                                    Err(e) => {
                                        crate::logger::log_error(
                                            "gui::search_stickers",
                                            &e.to_string(),
                                        );
                                        let _ = gui_tx_clone.send(GuiEvent::StickerSearchResults {
                                            keyword,
                                            items: Vec::new(),
                                        });
                                        ctx_clone.request_repaint();
                                    }
                                }
                            });
                        }
                        WorkerCmd::SuggestComposerStickers { keyword } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let items = crate::chat::search_stickers_by_keyword(&s, &keyword)
                                    .await
                                    .unwrap_or_default();
                                let _ =
                                    gui_tx_clone.send(GuiEvent::ComposerStickerSuggestions {
                                        keyword,
                                        items,
                                    });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::ParseLinkPreview { owner_uid, url } => {
                            let s = session.lock().await.clone();
                            let gui_tx_clone = gui_tx.clone();
                            tokio::spawn(async move {
                                if !s.login.as_ref().is_some_and(|login| login.uin == owner_uid) {
                                    return;
                                }
                                let meta = crate::chat::parse_link_metadata(&s, &url).await
                                    .unwrap_or_else(|_| crate::chat::LinkMetadata {
                                        title: url.clone(), url, ..Default::default()
                                    });
                                let _ = gui_tx_clone.send(GuiEvent::LinkPreviewReady { owner_uid, meta });
                            });
                        }
                        WorkerCmd::PickAndSendAttachment {
                            owner_uid,
                            epoch,
                            to_id,
                            is_group,
                            images_only,
                            caption,
                            preset_path,
                            original_hd,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            let s = session_clone.lock().await.clone();
                            tokio::spawn(async move {
                                let picked_path = if let Some(p) = preset_path {
                                    Some(p)
                                } else {
                                    tokio::task::spawn_blocking(move || {
                                        pick_native_file_dialog(images_only)
                                    })
                                    .await
                                    .ok()
                                    .flatten()
                                };

                                let Some(path) = picked_path else {
                                    if !caption.is_empty() {
                                        let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                            owner_uid, epoch,
                                            draft: Box::new(crate::productivity::Draft {
                                                thread_id: to_id, text: caption, ..Default::default()
                                            }),
                                            error: "Đã hủy chọn tệp.".into(),
                                        });
                                        ctx_clone.request_repaint();
                                    }
                                    return;
                                };
                                // The file picker can outlive a switch away and back to the same UID.
                                if s.login.as_ref().is_none_or(|login| login.uin != owner_uid)
                                    || !same_active_login(&*session_clone.lock().await, &s)
                                {
                                    let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                        owner_uid, epoch,
                                        draft: Box::new(crate::productivity::Draft {
                                            thread_id: to_id, text: caption, ..Default::default()
                                        }),
                                        error: "Phiên gửi đã thay đổi.".into(),
                                    });
                                    ctx_clone.request_repaint();
                                    return;
                                }
                                let fname = path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("tập tin")
                                    .to_string();
                                let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                    "⏳ Đang tải lên và gửi '{fname}'…"
                                )));
                                ctx_clone.request_repaint();

                                match crate::chat::send_attachment_ext(
                                    &s, &to_id, is_group, &path, &caption, original_hd,
                                )
                                .await
                                {
                                    Ok((_resp, cm)) => {
                                        let _ = gui_tx_clone.send(GuiEvent::AttachmentSent {
                                            origin: Some((owner_uid, epoch)),
                                            thread_id: to_id,
                                            msg: cm,
                                        });
                                    }
                                    Err(e) => {
                                        let err_s = e.to_string();
                                        crate::logger::log_error("gui::send_attachment", &err_s);
                                        let _ = gui_tx_clone.send(GuiEvent::SendFailed {
                                            owner_uid, epoch,
                                            draft: Box::new(crate::productivity::Draft {
                                                thread_id: to_id, text: caption, ..Default::default()
                                            }),
                                            error: format!("Lỗi gửi '{fname}': {err_s}"),
                                        });
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::GroupPoll { owner_uid, request_id, poll_id, vote } => {
                            let request = session.lock().await.clone();
                            let live = session.clone();
                            let tx = gui_tx.clone();
                            tokio::spawn(async move {
                                use crate::chat::poll::{fetch_poll_detail, vote_in_poll};
                                let mut result = if request.login.as_ref().is_some_and(|login| login.uin == owner_uid)
                                    && same_active_login(&*live.lock().await, &request)
                                {
                                    let voting = vote.is_some();
                                    let operation = async {
                                        match vote {
                                            Some((poll, ids)) => vote_in_poll(&request, poll, ids).await,
                                            None => fetch_poll_detail(&request, &poll_id).await,
                                        }
                                    };
                                    match tokio::time::timeout(Duration::from_secs(15), operation).await {
                                        Ok(Ok(poll)) => Ok(poll),
                                        Ok(Err(_)) | Err(_) if voting => Err("Chưa xác nhận được lá phiếu. Hãy tải lại bình chọn trước khi thử lại.".into()),
                                        _ => Err("Không tải được bình chọn. Hãy thử lại.".into()),
                                    }
                                } else { Err("Tài khoản đã thay đổi. Hãy mở lại bình chọn.".into()) };
                                if !same_active_login(&*live.lock().await, &request) {
                                    result = Err("Phiên đăng nhập đã thay đổi. Hãy mở lại bình chọn.".into());
                                }
                                let _ = tx.send(GuiEvent::GroupPollFinished { owner_uid, request_id, result });
                            });
                        }
                        WorkerCmd::LoadOwnProfile { owner_uid, request_id } => {
                            let request = session.lock().await.clone();
                            let live = session.clone();
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                let mut result = if request.login.as_ref().is_some_and(|login| login.uin == owner_uid) {
                                    crate::profile::fetch_editable_self(&request).await.map_err(|error| error.to_string())
                                } else { Err("Tài khoản đã thay đổi. Hãy mở lại hồ sơ.".into()) };
                                if !same_active_login(&*live.lock().await, &request) {
                                    result = Err("Phiên đăng nhập đã thay đổi. Hãy mở lại hồ sơ.".into());
                                }
                                let _ = tx.send(GuiEvent::OwnProfileLoaded { owner_uid, request_id, result });
                                ctx.request_repaint();
                            });
                        }
                        WorkerCmd::SaveOwnProfile { owner_uid, request_id, draft } => {
                            let request = session.lock().await.clone();
                            let live = session.clone();
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                let result = async {
                                    if !request.login.as_ref().is_some_and(|login| login.uin == owner_uid) {
                                        anyhow::bail!("Tài khoản đã thay đổi. Hãy tải lại hồ sơ.");
                                    }
                                    // Re-read Business fields immediately before writing, not from an old UI draft.
                                    let snapshot = crate::profile::fetch_editable_self(&request).await?;
                                    if !same_active_login(&*live.lock().await, &request) {
                                        anyhow::bail!("Phiên đăng nhập đã thay đổi. Hãy tải lại hồ sơ.");
                                    }
                                    crate::profile::update_self(&request, &snapshot, &draft).await?;
                                    // A refresh error after the ACK must never cause another write.
                                    let refreshed = crate::profile::fetch_editable_self(&request).await.ok();
                                    let mut active = live.lock().await;
                                    if same_active_login(&active, &request) {
                                        if let (Some(profile), Some(login)) = (&refreshed, active.login.as_mut()) {
                                            login.display_name = profile.name.clone();
                                        }
                                    }
                                    Ok::<_, anyhow::Error>(refreshed)
                                }.await.map_err(|error| error.to_string());
                                if !same_active_login(&*live.lock().await, &request) {
                                    return;
                                }
                                let _ = tx.send(GuiEvent::OwnProfileSaved { owner_uid, request_id, result });
                                ctx.request_repaint();
                            });
                        }
                        WorkerCmd::PickQuickMessageImage { request_id } => {
                            let gui_tx_clone = gui_tx.clone();
                            tokio::spawn(async move {
                                let result = tokio::task::spawn_blocking(move || {
                                    let Some(source) = pick_native_file_dialog(true) else {
                                        return Ok(None);
                                    };
                                    let root = std::env::current_dir()
                                        .map_err(|error| error.to_string())?;
                                    crate::quick_messages::import_image(&root, &source)
                                        .map(Some)
                                        .map_err(|error| error.to_string())
                                })
                                .await
                                .unwrap_or_else(|error| Err(error.to_string()));
                                let _ = gui_tx_clone.send(GuiEvent::QuickMessageImagePicked {
                                    owner_uid: None,
                                    request_id,
                                    result,
                                });
                            });
                        }
                        WorkerCmd::PasteQuickMessageImage { owner_uid, request_id } => {
                            let active = session.lock().await.login.as_ref().map(|login| login.uin.clone()).unwrap_or_default();
                            let root = std::env::current_dir().map_err(|_| "Không xác định được thư mục dữ liệu".to_string());
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                let result = if active != owner_uid || active.is_empty() {
                                    Err("Tài khoản đã thay đổi, hãy dán lại ảnh".into())
                                } else {
                                    tokio::task::spawn_blocking(move || {
                                        let root = root?;
                                        let imported = match read_clipboard_image() {
                                            Some(ClipboardImage::Pixels(image)) => crate::quick_messages::import_rgba_image(
                                                &root, image.width() as usize, image.height() as usize, image.as_raw(),
                                            ),
                                            Some(ClipboardImage::File(path)) => crate::quick_messages::import_image(&root, &path),
                                            None => return Err("Clipboard chưa có ảnh để dán".into()),
                                        };
                                        imported.map(Some).map_err(|error| error.to_string())
                                    }).await.unwrap_or_else(|_| Err("Không thể đọc ảnh Clipboard".into()))
                                };
                                let _ = tx.send(GuiEvent::QuickMessageImagePicked {
                                    owner_uid: Some(owner_uid), request_id, result,
                                });
                                ctx.request_repaint();
                            });
                        }
                        WorkerCmd::PickCatalogImage { account, request_id } => {
                            let active = session.lock().await.login.as_ref().map(|login| login.uin.clone()).unwrap_or_default();
                            if active != account || active.is_empty() {
                                let _ = gui_tx.send(GuiEvent::CatalogImagePicked { account, request_id, result: Err("Tài khoản đã thay đổi.".into()) });
                                egui_ctx.request_repaint();
                                continue;
                            }
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                match tokio::task::spawn_blocking(|| pick_native_file_dialog(true)).await {
                                    Ok(Some(source)) => {
                                        if WORKER_TX.get().is_some_and(|worker| worker.send(WorkerCmd::CatalogImageSelected { account: account.clone(), request_id, source }).is_ok()) {
                                            return;
                                        }
                                        let _ = tx.send(GuiEvent::CatalogImagePicked { account, request_id, result: Err("Không thể nhập ảnh sản phẩm".into()) });
                                    }
                                    Ok(None) => { let _ = tx.send(GuiEvent::CatalogImagePicked { account, request_id, result: Ok(None) }); }
                                    Err(_) => { let _ = tx.send(GuiEvent::CatalogImagePicked { account, request_id, result: Err("Không mở được bộ chọn ảnh".into()) }); }
                                }
                                ctx.request_repaint();
                            });
                        }
                        WorkerCmd::CatalogImageSelected { account, request_id, source } => {
                            let session_guard = session.lock().await;
                            let active = session_guard.login.as_ref().map(|login| login.uin.as_str()).unwrap_or_default();
                            if active != account || active.is_empty() {
                                let _ = gui_tx.send(GuiEvent::CatalogImagePicked { account, request_id, result: Err("Tài khoản đã thay đổi. Hãy chọn lại ảnh.".into()) });
                                egui_ctx.request_repaint();
                                continue;
                            }
                            drop(session_guard);
                            let root = std::env::current_dir().ok();
                            let image_account = account.clone();
                            let result = tokio::task::spawn_blocking(move || -> Result<Option<(String, egui::ColorImage)>, String> {
                                let root = root.ok_or_else(|| "Không xác định được thư mục dữ liệu".to_owned())?;
                                let owner = std::fs::read_to_string(root.join("active_account"))
                                    .map_err(|_| "Không xác định được tài khoản dữ liệu".to_owned())?;
                                if owner.trim() != image_account {
                                    return Err("Tài khoản đã thay đổi. Hãy chọn lại ảnh.".into());
                                }
                                let relative = crate::business_catalog::import_image(&root, &image_account, &source).map_err(|error| error.to_string())?;
                                let preview = crate::business_catalog::preview_image(&root, &relative).map_err(|error| error.to_string())?;
                                let color = egui::ColorImage::from_rgba_unmultiplied([preview.width() as usize, preview.height() as usize], preview.as_raw());
                                Ok(Some((relative, color)))
                            }).await.unwrap_or_else(|_| Err("Không thể nhập ảnh sản phẩm".into()));
                            let _ = gui_tx.send(GuiEvent::CatalogImagePicked { account, request_id, result });
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::PreviewCatalogImage { account, path } => {
                            let active = session.lock().await.login.as_ref().map(|login| login.uin.clone()).unwrap_or_default();
                            if active != account || active.is_empty() { continue; }
                            let root = std::env::current_dir().ok();
                            let tx = gui_tx.clone();
                            let ctx = egui_ctx.clone();
                            tokio::spawn(async move {
                                let relative = path.clone();
                                let result = tokio::task::spawn_blocking(move || -> Result<egui::ColorImage, String> {
                                    let root = root.ok_or_else(|| "Không xác định được thư mục dữ liệu".to_owned())?;
                                    let preview = crate::business_catalog::preview_image(&root, &relative).map_err(|_| "Không thể xem trước ảnh sản phẩm".to_owned())?;
                                    Ok(egui::ColorImage::from_rgba_unmultiplied([preview.width() as usize, preview.height() as usize], preview.as_raw()))
                                }).await.unwrap_or_else(|_| Err("Không thể xem trước ảnh sản phẩm".into()));
                                let _ = tx.send(GuiEvent::CatalogImagePreview { account, path, result });
                                ctx.request_repaint();
                            });
                        }
                        WorkerCmd::DeleteQuickMessageImage { path } => {
                            let gui_tx_clone = gui_tx.clone();
                            tokio::spawn(async move {
                                let result = tokio::task::spawn_blocking({
                                    let path = path.clone();
                                    move || -> Result<(), String> {
                                        let root = std::env::current_dir()
                                            .map_err(|error| error.to_string())?;
                                        crate::quick_messages::delete_image(&root, &path)
                                            .map_err(|error| error.to_string())
                                    }
                                })
                                .await
                                .unwrap_or_else(|error| Err(error.to_string()));
                                let _ = gui_tx_clone.send(GuiEvent::QuickMessageImageDeleted {
                                    error: result.err(),
                                });
                            });
                        }
                        WorkerCmd::TriggerScreenshot => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                capture_screen_interactive(gui_tx_clone, ctx_clone);
                            });
                        }
                        WorkerCmd::StartCall {
                            partner_id,
                            partner_name,
                            partner_avatar,
                            is_video,
                            is_group,
                        } => {
                            if let Some((_,control,cancelled))=voice_control.take(){cancelled.store(true,std::sync::atomic::Ordering::Relaxed);let _=control.send(true);}
                            let kind_label = if is_video { "Gọi video" } else { "Gọi thoại" };
                            call_bridge.make_call(
                                &partner_id,
                                &partner_name,
                                partner_avatar.as_deref(),
                                is_video,
                                is_group,
                            );
                            let status_msg = format!(
                                "📞 Đang khởi tạo {kind_label} trực tiếp (Pure-Rust) tới {partner_name} ({partner_id})…"
                            );
                            let _ = gui_tx.send(GuiEvent::StatusUpdate(status_msg));
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::AnswerCall {
                            call_id,
                            accept,
                            cam_start_off,
                        } => {
                            if let Some((_,control,cancelled))=voice_control.take(){cancelled.store(true,std::sync::atomic::Ordering::Relaxed);let _=control.send(true);}
                            call_bridge.answer_call(call_id, accept, cam_start_off);
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::SetCallMediaState {
                            is_on_mic,
                            is_on_cam,
                        } => {
                            call_bridge.set_media_state(is_on_mic, is_on_cam);
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::InviteGroupCallMembers { user_ids } => {
                            call_bridge.invite_group_members(user_ids);
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::EndCall => {
                            call_bridge.end_call();
                            let _ = gui_tx.send(GuiEvent::StatusUpdate(
                                "Đã kết thúc cuộc gọi".into(),
                            ));
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::CheckFriendStatus { user_id } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let status_res =
                                    crate::chat::check_friendship_status(&s, &user_id).await;
                                let online_opt =
                                    crate::chat::get_user_online_status(&s, &user_id).await.ok();
                                if let Ok(status) = status_res {
                                    let _ = gui_tx_clone.send(GuiEvent::FriendStatusChecked {
                                        user_id,
                                        status,
                                        online: online_opt,
                                    });
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::AcceptFriend { user_id, user_name } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::accept_friend_request(&s, &user_id).await {
                                    Ok(_) => {
                                        let _ = gui_tx_clone.send(GuiEvent::FriendStatusChecked {
                                            user_id,
                                            status: crate::chat::FriendshipStatus::Friend,
                                            online: None,
                                        });
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Đã đồng ý kết bạn với {user_name}!"
                                        )));
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Không thể đồng ý kết bạn với {user_name}: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::RejectFriend { user_id, user_name } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                if crate::chat::reject_friend_request(&s, &user_id)
                                    .await
                                    .is_ok()
                                {
                                    let _ = gui_tx_clone.send(GuiEvent::FriendStatusChecked {
                                        user_id,
                                        status: crate::chat::FriendshipStatus::Stranger,
                                        online: None,
                                    });
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                        "Đã từ chối lời mời kết bạn của {user_name}."
                                    )));
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::UndoFriend { user_id, user_name } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                if crate::chat::undo_friend_request(&s, &user_id).await.is_ok() {
                                    let _ = gui_tx_clone.send(GuiEvent::FriendStatusChecked {
                                        user_id,
                                        status: crate::chat::FriendshipStatus::Stranger,
                                        online: None,
                                    });
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                        "Đã hủy lời mời kết bạn tới {user_name}."
                                    )));
                                    ctx_clone.request_repaint();
                                }
                            });
                        }
                        WorkerCmd::AddFriend { user_id, user_name } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                // Check if there is an incoming request we can accept directly
                                if crate::chat::accept_friend_request(&s, &user_id).await.is_ok() {
                                    let _ = gui_tx_clone.send(GuiEvent::FriendStatusChecked {
                                        user_id,
                                        status: crate::chat::FriendshipStatus::Friend,
                                        online: None,
                                    });
                                    let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                        "Đã đồng ý kết bạn với {user_name}! Bạn có thể gọi lại ngay."
                                    )));
                                    ctx_clone.request_repaint();
                                    return;
                                }
                                match crate::chat::send_friend_request(
                                    &s,
                                    &user_id,
                                    "Xin chào, kết bạn với mình nhé!",
                                )
                                .await
                                {
                                    Ok(_) => {
                                        let _ = gui_tx_clone.send(GuiEvent::FriendStatusChecked {
                                            user_id: user_id.clone(),
                                            status: crate::chat::FriendshipStatus::OutgoingPending,
                                            online: None,
                                        });
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Đã gửi lời mời kết bạn tới {user_name} ({user_id})."
                                        )));
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Không thể gửi lời mời kết bạn tới {user_name}: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::LookupPhone { phone } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::find_user_by_phone(&s, &phone).await {
                                    Ok(profile) => {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::PhoneLookupSuccess(profile));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error(
                                            "gui::lookup_phone",
                                            &e.to_string(),
                                        );
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::PhoneLookupFailed(e.to_string()));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::LookupUsername { username } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::find_user_by_username(&s, &username).await {
                                    Ok(profile) => {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::PhoneLookupSuccess(profile));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error(
                                            "gui::lookup_username",
                                            &e.to_string(),
                                        );
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::PhoneLookupFailed(e.to_string()));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::ResolveZaloGroupLink { url } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::get_group_link_info(&s, &url).await {
                                    Ok(info) => {
                                        let summary = if info.total_member > 0 {
                                            format!(
                                                "Nhóm Zalo: {} ({} thành viên)",
                                                info.name, info.total_member
                                            )
                                        } else {
                                            format!("Nhóm Zalo: {}", info.name)
                                        };
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(summary));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error(
                                            "gui::resolve_zalo_group_link",
                                            &e.to_string(),
                                        );
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Không xem được thông tin nhóm: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::JoinZaloGroupLink { url } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                match crate::chat::join_group_link(&s, &url).await {
                                    Ok(crate::chat::GroupJoinOutcome::Joined) => {
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                            "Đã tham gia nhóm Zalo".to_string(),
                                        ));
                                    }
                                    Ok(crate::chat::GroupJoinOutcome::AlreadyMember) => {
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                            "Bạn đã là thành viên của nhóm này".to_string(),
                                        ));
                                    }
                                    Ok(crate::chat::GroupJoinOutcome::PendingApproval) => {
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                            "Đã gửi yêu cầu tham gia nhóm (đang chờ duyệt)"
                                                .to_string(),
                                        ));
                                    }
                                    Err(e) => {
                                        crate::logger::log_error(
                                            "gui::join_zalo_group_link",
                                            &e.to_string(),
                                        );
                                        let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(format!(
                                            "Không thể tham gia nhóm: {e}"
                                        )));
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::LoginPassword { phone, pass } => {
                            let session_clone = session.clone();
                            let poll_clone = poll_state.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let _ = gui_tx_clone.send(GuiEvent::StatusUpdate(
                                    "Đang xác thực tài khoản…".into(),
                                ));
                                ctx_clone.request_repaint();
                                let mut s = session_clone.lock().await;
                                match crate::login::login_by_password(&mut s, &phone, &pass, "VN")
                                    .await
                                {
                                    Ok(_) => {
                                        if let Ok(info) = crate::login::get_login_info(&s).await {
                                            if let Some(cfg) = info.get("data") {
                                                crate::login::apply_login_config(&mut s, cfg);
                                                s.apply_server_info(cfg);
                                                let _ = s.save_to_file("session.json");

                                                let uin = s
                                                    .login
                                                    .as_ref()
                                                    .map(|l| l.uin.clone())
                                                    .unwrap_or_default();
                                                if let Err(e) = crate::account_manager::activate_account_data(&uin) {
                                                    crate::logger::log_error("account::activate", &e.to_string());
                                                }
                                                let _ = crate::account_manager::save_current_account_snapshot(&uin);
                                                let name = s
                                                    .login
                                                    .as_ref()
                                                    .map(|l| l.display_name.clone())
                                                    .unwrap_or_default();
                                                let u_ava = s
                                                    .login
                                                    .as_ref()
                                                    .map(|l| l.avatar.clone())
                                                    .filter(|a| !a.is_empty());
                                                let _ = gui_tx_clone.send(GuiEvent::LoginSuccess {
                                                    name,
                                                    uin: uin.clone(),
                                                    avatar: u_ava,
                                                });
                                                ctx_clone.request_repaint();

                                                let mut list: Vec<Thread> = Vec::new();
                                                if let Ok(friends) =
                                                    crate::chat::get_friends(&s).await
                                                {
                                                    for ft in friends {
                                                        if let Some(ex) =
                                                            list.iter_mut().find(|t| t.id == ft.id)
                                                        {
                                                            if !ft.name.is_empty() {
                                                                ex.name = ft.name;
                                                            }
                                                            if crate::chat::should_replace_avatar(
                                                                ex.avatar.as_deref(),
                                                                ft.avatar.as_deref(),
                                                            ) {
                                                                ex.avatar = ft.avatar;
                                                            }
                                                            ex.is_group =
                                                                ex.is_group || ft.is_group;
                                                        } else {
                                                            list.push(ft);
                                                        }
                                                    }
                                                }
                                                if let Ok(groups) =
                                                    crate::chat::get_groups(&s).await
                                                {
                                                    for gt in groups {
                                                        if let Some(ex) =
                                                            list.iter_mut().find(|t| t.id == gt.id)
                                                        {
                                                            if !gt.name.is_empty() {
                                                                ex.name = gt.name;
                                                            }
                                                            if crate::chat::should_replace_avatar(
                                                                ex.avatar.as_deref(),
                                                                gt.avatar.as_deref(),
                                                            ) {
                                                                ex.avatar = gt.avatar;
                                                            }
                                                            ex.presentation.posting_restricted = gt.presentation.posting_restricted;
                                                            ex.is_group = true;
                                                        } else {
                                                            list.push(gt);
                                                        }
                                                    }
                                                }
                                                let db_path = crate::store::db_path_for_account(&uin);
                                                crate::store::load_history_into_threads(
                                                    &db_path,
                                                    &mut list,
                                                    crate::store::MessageStore::PRELOAD_MSGS,
                                                );
                                                {
                                                    let mut ps = poll_clone.lock().await;
                                                    *ps = crate::chat::PollState::default();
                                                    let _ = crate::chat::poll_new_messages(
                                                        &s, &mut ps, &mut list,
                                                    )
                                                    .await;
                                                }
                                                if let Ok(mute_resp) =
                                                    crate::chat::get_mute_conversations(&s).await
                                                {
                                                    crate::unread::merge_mute_metadata(
                                                        &mut list, &mute_resp,
                                                    );
                                                    if let Some(mute_map) =
                                                        crate::unread::extract_mute_map(
                                                            &mute_resp,
                                                            crate::login::unix_now() as i64,
                                                        )
                                                    {
                                                        let _ = gui_tx_clone.send(
                                                            GuiEvent::MuteSnapshotSynced(mute_map),
                                                        );
                                                    }
                                                }
                                                let sync_snapshot = list.clone();
                                                let _ = gui_tx_clone
                                                    .send(GuiEvent::ThreadsHydrated(list));
                                                ctx_clone.request_repaint();

                                                // Automatically sync Cloud/Group messages upon password login without spamming phone prompt (#73)
                                                if let Some(wtx) = WORKER_TX.get() {
                                                    let _ = wtx.send(
                                                        WorkerCmd::RefreshMessageQueues { threads: sync_snapshot },
                                                    );
                                                }
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone
                                            .send(GuiEvent::LoginFailed(e.to_string()));
                                        ctx_clone.request_repaint();
                                    }
                                }
                            });
                        }
                        WorkerCmd::CheckForUpdates { silent } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let res = fetch_github_latest_release().await;
                                let _ = gui_tx_clone.send(GuiEvent::UpdateCheckFinished {
                                    result: res,
                                    silent,
                                });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::DownloadAndApplyUpdate {
                            download_url,
                            asset_name,
                            target_version,
                            expected_sha256,
                        } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let _ = gui_tx_clone.send(GuiEvent::UpdateDownloadStatus {
                                    downloading: true,
                                    message: format!(
                                        "Đang tải bản cập nhật v{target_version}…"
                                    ),
                                });
                                ctx_clone.request_repaint();
                                match apply_github_release_update(
                                    &download_url,
                                    &asset_name,
                                    &target_version,
                                    expected_sha256.as_deref(),
                                    &gui_tx_clone,
                                    &ctx_clone,
                                )
                                .await
                                {
                                    Ok(restarting) => {
                                        if restarting {
                                            let _ = gui_tx_clone.send(
                                                GuiEvent::UpdateAppliedAndRestarting(target_version),
                                            );
                                        } else {
                                            let _ = gui_tx_clone.send(
                                                GuiEvent::UpdateDownloadStatus {
                                                    downloading: false,
                                                    message: if cfg!(target_os = "windows") {
                                                        format!("Đã tải gói {asset_name} (v{target_version}) vào Downloads; hãy tự kiểm tra trước khi cài")
                                                    } else {
                                                        format!("Đã tải và mở bộ cài đặt {asset_name} (v{target_version})")
                                                    },
                                                },
                                            );
                                        }
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::UpdateDownloadStatus {
                                            downloading: false,
                                            message: format!("Lỗi cập nhật: {e}"),
                                        });
                                    }
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::FetchGroupMembers { group_id } => {
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            let s = session.lock().await.clone();
                            tokio::spawn(async move {
                                let Some(owner_uid) = s.login.as_ref().map(|login| login.uin.clone()) else { return; };
                                if let Ok((info_map, _)) = crate::chat::fetch_group_profiles(&s, &[group_id.clone()]).await {
                                    if let Some(info) = info_map.get(&group_id) {
                                        let mut member_uids: Vec<String> = Vec::new();
                                        if let Some(arr) = info.get("memVerList").and_then(serde_json::Value::as_array) {
                                            for item in arr {
                                                if let Some(s_val) = item.as_str() {
                                                    let uid = s_val.split('_').next().unwrap_or("").trim();
                                                    if !uid.is_empty() && !member_uids.contains(&uid.to_string()) {
                                                        member_uids.push(uid.to_string());
                                                    }
                                                }
                                            }
                                        }
                                        let creator_id = crate::chat::pick_str(info, &["creatorId"]).unwrap_or_default();
                                        if !creator_id.is_empty() && !member_uids.contains(&creator_id) {
                                            member_uids.insert(0, creator_id.clone());
                                        }
                                        let mut admin_ids: Vec<String> = Vec::new();
                                        if let Some(admins) = info.get("adminIds").and_then(serde_json::Value::as_array) {
                                            for a in admins {
                                                if let Some(aid) = a.as_str() {
                                                    let aid_s = aid.to_string();
                                                    if !member_uids.contains(&aid_s) {
                                                        member_uids.push(aid_s.clone());
                                                    }
                                                    if !admin_ids.contains(&aid_s) {
                                                        admin_ids.push(aid_s);
                                                    }
                                                }
                                            }
                                        }
                                        let mut profiles = serde_json::Map::new();
                                        for chunk in member_uids.chunks(50) {
                                            if let Ok(mp) = crate::chat::get_mini_profiles(&s, chunk).await {
                                                for (k, v) in mp {
                                                    profiles.insert(k, v);
                                                }
                                            }
                                        }
                                        let mut members = Vec::new();
                                        for uid in &member_uids {
                                            let mut m_name = "Thành viên".to_string();
                                            let mut m_ava = None;
                                            if let Some(p) = profiles.get(uid) {
                                                if let Some(n) = crate::chat::pick_str(p, &["displayName", "zaloName", "name"]) {
                                                    if !n.is_empty() {
                                                        m_name = n;
                                                    }
                                                }
                                                if let Some(a) = crate::chat::pick_str(p, &["avatar", "avt"]) {
                                                    if !a.is_empty() && !a.ends_with("/default") {
                                                        m_ava = Some(a);
                                                    }
                                                }
                                            }
                                            let role = if uid == &creator_id {
                                                "creator".to_string()
                                            } else if admin_ids.contains(uid) {
                                                "admin".to_string()
                                            } else {
                                                "member".to_string()
                                            };
                                            members.push(crate::chat::SidebarMember {
                                                id: uid.clone(),
                                                name: m_name,
                                                avatar: m_ava,
                                                role,
                                            });
                                        }
                                        let _ = gui_tx_clone.send(GuiEvent::GroupMembersLoaded {
                                            owner_uid,
                                            group_id,
                                            members,
                                        });
                                        ctx_clone.request_repaint();
                                        return;
                                    }
                                }
                                let _ = gui_tx_clone.send(GuiEvent::GroupMembersLoaded {
                                    owner_uid,
                                    group_id,
                                    members: Vec::new(),
                                });
                                ctx_clone.request_repaint();
                            });
                        }
                        command @ (WorkerCmd::SyncPhoneMessages { .. } | WorkerCmd::RefreshMessageQueues { .. }) => {
                            let (mut threads, platform) = match command {
                                WorkerCmd::SyncPhoneMessages { threads, platform } => (threads, Some(platform)),
                                WorkerCmd::RefreshMessageQueues { threads } => (threads, None),
                                _ => unreachable!(),
                            };
                            let send_phone_prompt = platform.is_some();
                            let running = if send_phone_prompt { &crate::history_sync::PHONE_SYNC_RUNNING } else { &crate::history_sync::REFRESH_RUNNING };
                            let cancel = if send_phone_prompt { &crate::history_sync::PHONE_SYNC_CANCEL } else { &crate::history_sync::REFRESH_CANCEL };
                            if send_phone_prompt {
                                crate::history_sync::REFRESH_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
                            } else if crate::history_sync::PHONE_SYNC_RUNNING.load(std::sync::atomic::Ordering::Relaxed) {
                                continue;
                            }
                            use std::sync::atomic::Ordering;
                            if running.swap(true, Ordering::SeqCst)
                            {
                                let _ = gui_tx.send(GuiEvent::StatusUpdate(
                                    "⚠️ Tiến trình đồng bộ tin nhắn đang chạy ngầm, vui lòng chờ trong giây lát…".into(),
                                ));
                                egui_ctx.request_repaint();
                                continue;
                            }
                            cancel.store(false, Ordering::Relaxed);
                            let account_uin = session.lock().await.login.as_ref().map(|l| l.uin.clone()).unwrap_or_default();
                            let session_clone = session.clone();
                            let poll_clone = poll_state.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let _phone_sync = crate::history_sync::PHONE_SYNC_LOCK.lock().await;
                                let s = session_clone.lock().await.clone();
                                if s.login.as_ref().map(|l| l.uin.as_str()) != Some(account_uin.as_str()) {
                                    running.store(false, Ordering::SeqCst);
                                    return;
                                }
                                let gui_tx_prog = gui_tx_clone.clone();
                                let ctx_prog = ctx_clone.clone();
                                let progress_account = account_uin.clone();
                                let res = crate::history_sync::sync_phone_messages_opts(
                                    &s,
                                    &poll_clone,
                                    &mut threads,
                                    platform,
                                    move |progress, status| {
                                        if !send_phone_prompt { return; }
                                        let _ = gui_tx_prog.send(GuiEvent::PhoneSyncProgress {
                                            account_uin: progress_account.clone(),
                                            progress,
                                            status,
                                        });
                                        ctx_prog.request_repaint();
                                    },
                                )
                                .await;
                                let cancelled = cancel.load(Ordering::Relaxed);
                                let catch_up = rush::CatchUp::worker_done(res.is_ok(), cancelled);
                                if !send_phone_prompt {
                                    if session_clone.lock().await.login.as_ref().map(|l| l.uin.as_str()) == Some(account_uin.as_str()) {
                                        let _ = gui_tx_clone.send(GuiEvent::MessageQueuesRefreshed { account_uin: account_uin.clone(), threads, catch_up });
                                        ctx_clone.request_repaint();
                                    }
                                    running.store(false, Ordering::SeqCst);
                                    return;
                                }
                                let phone_imported = if send_phone_prompt { crate::history_sync::last_phone_imported_count() } else { 0 };
                                let phone_complete = send_phone_prompt && crate::history_sync::last_phone_sync_complete();
                                match res {
                                    Ok((added, active_threads)) => {
                                        let _ = gui_tx_clone.send(GuiEvent::PhoneSyncFinished {
                                            account_uin: account_uin.clone(),
                                            threads,
                                            catch_up,
                                            added,
                                            active_threads,
                                            phone_imported,
                                            phone_complete,
                                            cancelled,
                                            error: None,
                                        });
                                    }
                                    Err(e) => {
                                        let _ = gui_tx_clone.send(GuiEvent::PhoneSyncFinished {
                                            account_uin: account_uin.clone(),
                                            threads,
                                            catch_up,
                                            added: 0,
                                            active_threads: 0,
                                            phone_imported,
                                            phone_complete,
                                            cancelled,
                                            error: if cancelled { None } else { Some(crate::history_sync::phone_sync_error_message(&e)) },
                                        });
                                    }
                                }
                                ctx_clone.request_repaint();
                                running.store(false, Ordering::SeqCst);
                            });
                        }
                        WorkerCmd::Productivity { account, action } => {
                            let active = session.lock().await.login.as_ref().map(|l|l.uin.clone()).unwrap_or_default();
                            if active != account || active.is_empty() {
                                let _=gui_tx.send(GuiEvent::Productivity{account,update:Err("Tài khoản đã thay đổi. Hãy thực hiện lại thao tác trong tài khoản hiện tại.".into())});
                                egui_ctx.request_repaint();continue;
                            }
                            if matches!(&action,crate::productivity::Action::Quit(_)){if let Some((_,control,cancelled))=voice_control.take(){cancelled.store(true,std::sync::atomic::Ordering::Relaxed);let _=control.send(true);}}
                            let catalog_action = matches!(&action, crate::productivity::Action::CatalogSave(_) | crate::productivity::Action::CatalogDelete(_) | crate::productivity::Action::CatalogList(_));

                            let update = tokio::task::spawn_blocking(move || -> anyhow::Result<crate::productivity::Update> {
                                let store = crate::store::MessageStore::open("zalo_history.db")?;
                                crate::productivity::execute(store, action, crate::login::unix_now() as i64)
                            }).await;
                            let result = match update {
                                Ok(Ok(result)) => Ok(result),
                                Ok(Err(error)) if catalog_action => {
                                    let message = error.to_string();
                                    let is_validation = ["Nhập tên sản phẩm", "Giá không được âm", "Mã SKU này đã tồn tại", "Mã sản phẩm nội bộ không hợp lệ", "Từ khóa tìm kiếm quá dài", "Mã sản phẩm quá dài", "Tên sản phẩm quá dài", "Mô tả quá dài", "Biến thể quá dài", "Ghi chú tồn kho quá dài", "Mã sản phẩm chứa ký tự điều khiển", "Tên sản phẩm chứa ký tự điều khiển", "Mô tả chứa ký tự điều khiển", "Biến thể chứa ký tự điều khiển", "Ghi chú tồn kho chứa ký tự điều khiển"].contains(&message.as_str());
                                    Err(if is_validation { message } else { "Không thể cập nhật danh mục trên máy. Hãy thử lại.".to_owned() })
                                }
                                _ => Err("Không thể cập nhật dữ liệu cá nhân trên máy. Hãy thử lại.".to_owned()),
                            };
                            let _ = gui_tx.send(GuiEvent::Productivity { account, update:result });
                            egui_ctx.request_repaint();
                        }
                        WorkerCmd::FetchDocPreview { account, generation, url, name } => {
                            let snapshot=session.lock().await.clone();
                            if snapshot.login.as_ref().map(|l|l.uin.as_str())!=Some(account.as_str()) {
                                let _=gui_tx.send(GuiEvent::DocPreview{account,generation,result:Err("Tài khoản đã thay đổi. Hãy mở lại tài liệu.".into())});
                                egui_ctx.request_repaint();continue;
                            }
                            let tx=gui_tx.clone(); let ctx=egui_ctx.clone();
                            tokio::spawn(async move {
                                let result=fetch_document_preview(&snapshot,&url,&name).await.map_err(|_|"Không thể xem trước tài liệu. Kiểm tra định dạng, giới hạn dung lượng hoặc tải để mở bên ngoài.".to_owned());
                                let _=tx.send(GuiEvent::DocPreview{account,generation,result});ctx.request_repaint();
                            });
                        }
                        WorkerCmd::VoiceStart {account,generation,thread,is_group} => {
                            if session.lock().await.login.as_ref().map(|l|l.uin.as_str())!=Some(account.as_str()){
                                let _=gui_tx.send(GuiEvent::VoiceFinished{account,generation,thread,result:Err("Tài khoản đã thay đổi. Hãy bắt đầu ghi âm lại.".into())});
                                egui_ctx.request_repaint();continue;
                            }
                            if let Some((_,control,cancelled))=voice_control.take(){cancelled.store(true,std::sync::atomic::Ordering::Relaxed);let _=control.send(true);}
                            let (control,cancelled)=spawn_voice_capture(account,generation,thread,is_group,gui_tx.clone(),egui_ctx.clone());
                            voice_control=Some((generation,control,cancelled));
                        }
                        WorkerCmd::VoiceStop {generation,cancel} => {
                            if let Some((current,control,cancelled))=voice_control.as_ref(){if *current==generation {if cancel{cancelled.store(true,std::sync::atomic::Ordering::Relaxed);}let _=control.send(cancel);}}
                        }
                        WorkerCmd::VoiceEncoded {account,generation,thread,is_group,result} => {
                            let mut result=result;
                            if voice_control.as_ref().is_some_and(|(current,_,_)|*current==generation){if let Some((_,_,cancelled))=voice_control.take(){if cancelled.load(std::sync::atomic::Ordering::Relaxed){result=Err("Đã hủy ghi âm.".into());}}}
                            let snapshot=session.lock().await.clone();
                            if snapshot.login.as_ref().map(|l|l.uin.as_str())!=Some(account.as_str()){continue;}
                            let result=match result {
                                Ok(record)=>crate::chat::send_voice_message(&snapshot,&thread,is_group,&record.path,&record.mime,record.duration_secs).await.map(|(_,message)|message).map_err(|_|"Chưa xác nhận gửi được ghi âm. Kiểm tra hội thoại trước khi thử lại.".to_owned()),
                                Err(error)=>Err(error),
                            };
                            let _=gui_tx.send(GuiEvent::VoiceFinished{account,generation,thread,result});egui_ctx.request_repaint();
                        }
                        WorkerCmd::SetProxy { proxy_url } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let res = {
                                    let mut s = session_clone.lock().await;
                                    let r = s
                                        .set_proxy(Some(&proxy_url))
                                        .map_err(|e| e.to_string());
                                    if r.is_ok() {
                                        let _ = s.save_to_file("session.json");
                                    }
                                    r
                                };
                                let _ = gui_tx_clone.send(GuiEvent::ProxyUpdated(res));
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::DownloadFile {
                            account,
                            key,
                            url,
                            file_name,
                            download_dir,
                        } => {
                            let session_clone = session.clone();
                            let gui_tx_clone = gui_tx.clone();
                            let ctx_clone = egui_ctx.clone();
                            tokio::spawn(async move {
                                let session = session_clone.lock().await.clone();
                                let result = if session.login.as_ref().is_some_and(|login| login.uin == account) {
                                    download_attachment_with_original_name(&session.http, &url, &file_name, &download_dir).await
                                } else {
                                    Err("Tài khoản đã thay đổi. Hãy mở lại tệp.".into())
                                };
                                let _ = gui_tx_clone.send(GuiEvent::FileDownloaded { account, key, result });
                                ctx_clone.request_repaint();
                            });
                        }
                        WorkerCmd::SendTyping {
                            thread_id,
                            is_group,
                        } => {
                            let session_clone = session.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let _ = crate::chat::send_typing_indicator(&s, &thread_id, is_group).await;
                            });
                        }
                        WorkerCmd::SendSeen {
                            thread_id,
                            is_group,
                            last_msg_id,
                        } => {
                            let session_clone = session.clone();
                            tokio::spawn(async move {
                                let s = session_clone.lock().await.clone();
                                let _ = crate::chat::send_seen_v2(&s, &thread_id, is_group, &last_msg_id).await;
                            });
                        }
                    }
                }
            });
        })
        .expect("Failed to spawn zalo-worker thread");
}

/// Releases of this fork. Update checks only talk to GitHub (`api.github.com`,
/// `github.com/.../releases`) and never carry Zalo cookies; every download is size-limited and
/// verified against the release's SHA-256 digest before install.
const GITHUB_REPO: &str = "minhkhang1008/ctdozlite-next";

#[cfg(target_os = "windows")]
pub(crate) async fn fetch_github_latest_release() -> Result<UpdateCheckResult, String> {
    use crate::updater::{windows_release_metadata, WINDOWS_RELEASE_REPO};
    let current = env!("CARGO_PKG_VERSION");
    let offline =
        || "Không đọc được bản phát hành. Bạn có thể mở GitHub để kiểm tra trực tiếp.".to_owned();
    let client = reqwest::Client::builder()
        .user_agent(format!("Zalite/{current}"))
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| offline())?;
    let response = client
        .get(format!(
            "https://api.github.com/repos/{WINDOWS_RELEASE_REPO}/releases?per_page=20"
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| offline())?;
    let bytes = crate::media_resources::read_bounded_response(response, 512 * 1024)
        .await
        .map_err(|_| offline())?;
    let releases = serde_json::from_slice(&bytes).map_err(|_| offline())?;
    windows_release_metadata(&releases, current)
        .map(update_check_result)
        .ok_or_else(offline)
}

#[cfg(not(target_os = "windows"))]
pub(crate) async fn fetch_github_latest_release() -> Result<UpdateCheckResult, String> {
    let current_ver = env!("CARGO_PKG_VERSION").to_string();
    let client = reqwest::Client::builder()
        .user_agent(format!("ctdozlite/{current_ver}"))
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("Khởi tạo HTTP client thất bại: {e}"))?;

    let latest_url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let mut rel_json: Option<serde_json::Value> = None;

    if let Ok(resp) = client
        .get(&latest_url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(v) = resp.json::<serde_json::Value>().await {
                rel_json = Some(v);
            }
        }
    }

    if rel_json.is_none() {
        let list_url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases?per_page=5");
        if let Ok(resp) = client
            .get(&list_url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(arr) = resp.json::<serde_json::Value>().await {
                    if let Some(first) = arr
                        .as_array()
                        .and_then(|a| {
                            a.iter()
                                .find(|r| {
                                    !r.get("draft").and_then(|v| v.as_bool()).unwrap_or(false)
                                })
                                .or_else(|| a.first())
                        })
                        .cloned()
                    {
                        rel_json = Some(first);
                    }
                }
            }
        }
    }

    // Rate-limit resilient fallback: fetch static `latest.json` directly from GitHub Release CDN
    if rel_json.is_none() {
        let cdn_manifest_url =
            format!("https://github.com/{GITHUB_REPO}/releases/latest/download/latest.json");
        if let Ok(resp) = client.get(&cdn_manifest_url).send().await {
            if resp.status().is_success() {
                if let Ok(manifest) = resp.json::<serde_json::Value>().await {
                    rel_json = Some(manifest);
                }
            }
        }
    }

    let Some(rel) = rel_json else {
        return Err("Không truy cập được máy chủ GitHub Releases API".into());
    };

    let mut meta = crate::updater::parse_github_release_value(
        &rel,
        &current_ver,
        GITHUB_REPO,
        std::env::consts::OS,
        std::env::consts::ARCH,
    );

    if meta.expected_sha256.is_none() {
        if let (Some(ref s_url), Some(ref b_name)) = (&meta.sha256sums_url, &meta.asset_name) {
            if crate::updater::validate_github_release_asset_url(
                s_url,
                GITHUB_REPO,
                &meta.latest_version,
                "SHA256SUMS.txt",
            )
            .is_ok()
            {
                if let Ok(resp) = client.get(s_url).send().await {
                    if let Ok(txt) = resp.text().await {
                        meta.expected_sha256 =
                            crate::updater::parse_sha256sums_for_asset(&txt, b_name);
                    }
                }
            }
        }
    }

    Ok(update_check_result(meta))
}

fn update_check_result(meta: crate::updater::GitHubReleaseMetadata) -> UpdateCheckResult {
    UpdateCheckResult {
        current_version: meta.current_version,
        latest_version: meta.latest_version,
        has_update: meta.has_update,
        release_title: meta.release_title,
        release_notes: meta.release_notes,
        html_url: meta.html_url,
        download_url: meta.download_url,
        asset_name: meta.asset_name,
        asset_size: meta.asset_size,
        expected_sha256: meta.expected_sha256,
        published_at: meta.published_at,
    }
}

/// Stream-download the release asset from GitHub Releases with real-time progress reporting,
/// verify binary integrity (PE/ELF magic + SHA-256 checksum when provided) via [`crate::updater`],
/// and atomically replace the running executable in-place with automatic rollback on failure.
async fn apply_github_release_update(
    download_url: &str,
    asset_name: &str,
    target_version: &str,
    expected_sha256: Option<&str>,
    gui_tx: &GuiTx,
    ctx: &egui::Context,
) -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        crate::updater::validate_github_release_asset_url(
            download_url,
            GITHUB_REPO,
            target_version,
            asset_name,
        )?;
        if expected_sha256.is_none() {
            return Err("Thiếu SHA-256; không tải gói cập nhật Windows".into());
        }
    }
    let client = reqwest::Client::builder()
        .user_agent(format!("ctdozlite/{target_version}"))
        .timeout(Duration::from_secs(240))
        .build()
        .map_err(|e| format!("Khởi tạo HTTP client thất bại: {e}"))?;

    let req = crate::updater::DownloadRequest {
        url: download_url,
        asset_name,
        expected_sha256,
        expected_size: None,
        limits: crate::updater::DownloadLimits::default(),
    };

    let bytes = crate::updater::download_release(&client, &req, |downloaded, total| {
        let _ = gui_tx.send(GuiEvent::UpdateDownloadProgress { downloaded, total });
        ctx.request_repaint();
    })
    .await?;

    // On Windows the verified download is staged only. Never replace the running EXE or
    // launch an installer from an in-app update notification.
    #[cfg(target_os = "windows")]
    {
        let downloads = std::env::var_os("USERPROFILE")
            .map(std::path::PathBuf::from)
            .ok_or_else(|| "Không xác định được thư mục người dùng Windows".to_string())?
            .join("Downloads");
        std::fs::create_dir_all(&downloads)
            .map_err(|e| format!("Không tạo được thư mục Downloads: {e}"))?;
        crate::updater::install_release(
            &bytes,
            &crate::updater::InstallTarget::Installer(downloads.join(asset_name)),
            |_| Ok(()),
        )?;
        return Ok(false);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let name_low = asset_name.to_lowercase();

        // macOS: replace the running .app in place (only for a SHA-256-verified DMG), then relaunch.
        #[cfg(target_os = "macos")]
        if name_low.ends_with(".dmg") && expected_sha256.is_some() {
            if let Some(bundle) = crate::updater::current_app_bundle() {
                let dmg = bytes.clone();
                let target = bundle.clone();
                let installed = tokio::task::spawn_blocking(move || {
                    crate::updater::install_macos_app_from_dmg(&dmg, &target)
                })
                .await
                .map_err(|e| format!("Lỗi tác vụ cài đặt: {e}"))?;
                match installed {
                    Ok(()) => {
                        crate::updater::relaunch_app_bundle_after_exit(&bundle)?;
                        return Ok(true);
                    }
                    Err(e) => {
                        // Fall through to the manual path (open the DMG) below.
                        crate::logger::log_error("updater::install_macos_app", &e);
                    }
                }
            }
        }

        let is_portable_bin = (cfg!(target_os = "windows")
            && name_low.ends_with(".exe")
            && !name_low.contains("setup"))
            || (cfg!(target_os = "linux") && name_low.ends_with(".appimage"));

        if is_portable_bin {
            if let Ok(exe_path) = std::env::current_exe() {
                #[cfg(target_os = "windows")]
                {
                    // On Windows a running .exe cannot be overwritten directly, so rename current exe
                    // to `.exe.old` and atomically place the new portable binary at `exe_path`.
                    let new_path = exe_path.with_extension("exe.new");
                    let old_path = exe_path.with_extension("exe.old");
                    if std::fs::write(&new_path, &bytes).is_ok() {
                        let _ = std::fs::remove_file(&old_path);
                        if std::fs::rename(&exe_path, &old_path).is_ok() {
                            if std::fs::rename(&new_path, &exe_path).is_ok() {
                                let args: Vec<String> = std::env::args().skip(1).collect();
                                if std::process::Command::new(&exe_path)
                                    .args(&args)
                                    .spawn()
                                    .is_ok()
                                {
                                    return Ok(true);
                                }
                                let _ = std::fs::rename(&old_path, &exe_path);
                            } else {
                                let _ = std::fs::rename(&old_path, &exe_path);
                            }
                        }
                        let _ = std::fs::remove_file(&new_path);
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    let args: Vec<String> = std::env::args().skip(1).collect();
                    if crate::updater::install_release(
                        &bytes,
                        &crate::updater::InstallTarget::Portable(exe_path),
                        |installed_path| {
                            std::process::Command::new(installed_path)
                                .args(&args)
                                .spawn()
                                .map(|_| ())
                                .map_err(|e| e.to_string())
                        },
                    )
                    .is_ok()
                    {
                        return Ok(true);
                    }
                }
            }
        }

        // Fallback / Installer mode: save to Downloads (or current directory) via transactional installer
        let dl_dir = std::env::var("USERPROFILE")
            .ok()
            .map(|p| std::path::PathBuf::from(p).join("Downloads"))
            .or_else(|| {
                std::env::var("HOME")
                    .ok()
                    .map(|h| std::path::PathBuf::from(h).join("Downloads"))
            })
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let _ = std::fs::create_dir_all(&dl_dir);
        let dest_path = dl_dir.join(asset_name);

        crate::updater::install_release(
            &bytes,
            &crate::updater::InstallTarget::Installer(dest_path),
            |installer_path| {
                #[cfg(target_os = "windows")]
                {
                    std::process::Command::new(installer_path)
                        .spawn()
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                }
                #[cfg(target_os = "macos")]
                {
                    std::process::Command::new("open")
                        .arg(installer_path)
                        .spawn()
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                }
                #[cfg(not(any(target_os = "windows", target_os = "macos")))]
                {
                    std::process::Command::new("xdg-open")
                        .arg(installer_path)
                        .spawn()
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                }
            },
        )?;
        Ok(false)
    }
}

pub(super) fn attachment_download_dir(download_dir: &str) -> std::path::PathBuf {
    if !download_dir.trim().is_empty() {
        std::path::PathBuf::from(download_dir.trim())
    } else {
        std::env::var("USERPROFILE")
            .ok()
            .map(|p| {
                std::path::PathBuf::from(p)
                    .join("Downloads")
                    .join("Zalo Received Files")
            })
            .or_else(|| {
                std::env::var("HOME").ok().map(|h| {
                    std::path::PathBuf::from(h)
                        .join("Downloads")
                        .join("Zalo Received Files")
                })
            })
            .unwrap_or_else(|| std::path::PathBuf::from("Downloads"))
    }
}

/// Download a Zalo file attachment (`share.file` / `chat.file` / `/renewMedia`) and save it
/// inside `download_dir` using the sender's original filename instead of `renewMedia.doc` (#74).
async fn download_attachment_with_original_name(
    client: &reqwest::Client,
    url: &str,
    file_name: &str,
    download_dir: &str,
) -> Result<(String, std::path::PathBuf), String> {
    let clean_name = crate::chat::resolve_attachment_file_name(Some(file_name), file_name, url);
    let public_client;
    let client = if crate::session::is_trusted_zalo_url(url) {
        client
    } else if crate::session::is_trusted_zalo_media_url(url) {
        public_client = crate::media_resources::credential_free_client()
            .map_err(|_| "Không chuẩn bị được kết nối tải tệp.")?;
        &public_client
    } else {
        return Err("Nguồn tệp không thuộc máy chủ Zalo tin cậy.".into());
    };
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Không thể tải tập tin: {}", e.without_url()))?;
    if !resp.status().is_success() {
        return Err(format!("Máy chủ trả về mã HTTP {}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Lỗi đọc dữ liệu tập tin: {e}"))?;

    let target_dir = attachment_download_dir(download_dir);

    tokio::task::spawn_blocking(move || {
        use std::io::{ErrorKind, Write as _};

        let target_dir = std::path::absolute(target_dir)
            .map_err(|e| format!("Đường dẫn lưu tệp không hợp lệ: {e}"))?;
        std::fs::create_dir_all(&target_dir)
            .map_err(|e| format!("Không thể tạo thư mục lưu file: {e}"))?;

        let (stem, ext) = match clean_name.rfind('.') {
            Some(dot_idx) if dot_idx > 0 && dot_idx + 1 < clean_name.len() => {
                (&clean_name[..dot_idx], Some(&clean_name[dot_idx + 1..]))
            }
            _ => (clean_name.as_str(), None),
        };

        for suffix in 0.. {
            let final_name = match (suffix, ext) {
                (0, _) => clean_name.clone(),
                (_, Some(ext)) => format!("{stem} ({suffix}).{ext}"),
                (_, None) => format!("{stem} ({suffix})"),
            };
            let path = target_dir.join(&final_name);
            let mut file = match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(file) => file,
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("Không thể tạo tệp: {error}")),
            };
            if let Err(error) = file.write_all(&bytes) {
                drop(file);
                let _ = std::fs::remove_file(&path);
                return Err(format!("Không thể ghi tệp: {error}"));
            }
            return Ok((final_name, path));
        }
        unreachable!("unbounded filename suffixes")
    })
    .await
    .map_err(|e| format!("Lỗi tác vụ lưu file: {e}"))?
}

pub(crate) fn capture_screen_interactive(gui_tx: crate::gui::GuiTx, ctx: egui::Context) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "Start-Process ms-screenclip:"])
            .status();
        let _ = gui_tx.send(crate::gui::GuiEvent::StatusUpdate(
            "Đã mở công cụ chụp ảnh màn hình — sau khi chụp hãy nhấn Ctrl+V để dán".into(),
        ));
        ctx.request_repaint();
    }

    #[cfg(not(target_os = "windows"))]
    {
        let now = crate::login::unix_now();
        let temp_path = std::env::temp_dir().join(format!("ctdozlite_screenshot_{now}.png"));

        #[cfg(target_os = "macos")]
        let status = std::process::Command::new("/usr/sbin/screencapture")
            .args(["-i", "-x", temp_path.to_str().unwrap_or("")])
            .status();

        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let status = {
            let temp_str = temp_path.to_str().unwrap_or("");
            std::process::Command::new("flameshot")
                .args(["gui", "-r", "-p", temp_str])
                .status()
                .or_else(|_| {
                    std::process::Command::new("gnome-screenshot")
                        .args(["-a", "-f", temp_str])
                        .status()
                })
                .or_else(|_| {
                    std::process::Command::new("spectacle")
                        .args(["-b", "-r", "-o", temp_str])
                        .status()
                })
                .or_else(|_| {
                    std::process::Command::new("scrot")
                        .args(["-s", temp_str])
                        .status()
                })
        };

        if let Ok(st) = status {
            if st.success() && temp_path.exists() {
                if let Ok(meta) = std::fs::metadata(&temp_path) {
                    if meta.len() > 0 {
                        if let Ok(bytes) = std::fs::read(&temp_path) {
                            if let Ok(dyn_img) = image::load_from_memory(&bytes) {
                                if let Some((final_path, w, h, col_img)) =
                                    crate::gui::messages::finalize_clipboard_rgba_image(
                                        dyn_img.to_rgba8(),
                                    )
                                {
                                    let _ = std::fs::remove_file(&temp_path);
                                    let _ = gui_tx.send(crate::gui::GuiEvent::ScreenshotCaptured {
                                        path: final_path,
                                        width: w,
                                        height: h,
                                        image: col_img,
                                    });
                                    ctx.request_repaint();
                                    return;
                                }
                            }
                        }
                    }
                }
            }
        }
        let _ = std::fs::remove_file(&temp_path);
        let _ = gui_tx.send(crate::gui::GuiEvent::StatusUpdate(
            "Đã huỷ chụp màn hình".into(),
        ));
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn push_roster_keeps_cloud_and_first_contact_in_order() {
        let mut threads = vec![super::Thread { id: "cloud".into(), ..Default::default() }];
        let known = [
            ("a".into(), "first".into(), true),
            ("cloud".into(), "duplicate".into(), true),
            ("b".into(), "second".into(), false),
            ("a".into(), "duplicate".into(), false),
        ];
        super::extend_push_roster(&mut threads, &known);
        assert_eq!(threads.len(), 3);
        assert_eq!(threads[0].id, "cloud");
        assert!(!threads[0].is_group);
        assert_eq!(threads[1].name, "first");
        assert!(threads[1].is_group);
        assert_eq!(threads[2].id, "b");
    }

    #[test]
    fn older_page_uses_chat_id_even_when_cursor_names_another_chat() -> anyhow::Result<()> {
        use super::{ChatMessage, Thread};
        use crate::gui::history_pages::LocalHistoryPage;
        let mut store = crate::store::MessageStore::open(":memory:")?;
        let threads = [("a", "10"), ("20", "11")].map(|(chat, message)| Thread {
            id: chat.into(),
            name: format!("Room {chat}"),
            is_group: true,
            messages: vec![ChatMessage { id: message.into(), ts: 1, ..Default::default() }],
            ..Default::default()
        });
        crate::store::persist_threads(&mut store, &threads)?;
        let page = LocalHistoryPage::Before { ts: 2, id: "20".into() };
        let rows = super::local_history_page(&store, "a", &page)?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "10");
        let chat = store.history_for_chat("a", 500)?;
        assert_eq!(chat.name, "Room a");
        assert!(chat.is_group);
        assert_eq!(chat.messages.len(), 1);
        assert_eq!(chat.messages[0].id, "10");
        Ok(())
    }

    #[test]
    fn startup_cache_uses_latest_payload_without_extending_the_first_deadline() {
        let now = tokio::time::Instant::now();
        let mut slot = None;
        for (name, delay) in [("first", 0), ("latest", 450)] {
            super::StartupCacheBatch::stage(
                &mut slot,
                "owner".into(),
                vec![super::Thread { name: name.into(), ..Default::default() }],
                delay,
                now + super::Duration::from_millis(delay),
            );
        }
        let batch = slot.unwrap();
        assert_eq!(batch.deadline, now + super::STARTUP_CACHE_INTERVAL);
        assert_eq!(batch.threads[0].name, "latest");
        assert_eq!(batch.revision, 450);
    }

    #[test]
    fn stale_expiry_and_queued_qr_preserve_the_current_login() {
        use crate::session::{LoginInfo, Session};
        fn fixture() -> Session {
            let mut s = Session::new(false, false, false).unwrap();
            s.login = Some(LoginInfo {
                uin: "offline-fixture".into(),
                ..Default::default()
            });
            s.set_zpw_sek("fixture-key-one".into());
            s
        }
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("zalite-expiry-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("session.json");
        let path = file.to_str().unwrap();
        let mut live = fixture();
        live.save_to_file(path).unwrap();
        let before = std::fs::read(&file).unwrap();
        let old_login = fixture(); // Same account/key, separate login context.
        assert!(!super::expire_if_current(&mut live, &old_login, path));
        let old_key = live.clone();
        live.set_zpw_sek("fixture-key-two".into());
        assert!(!super::expire_if_current(&mut live, &old_key, path));
        assert!(!super::begin_login_qr(&mut live));
        assert!(live.login.is_some());
        assert!(std::fs::read(&file).unwrap() == before);
        let matching = live.clone();
        assert!(super::expire_if_current(&mut live, &matching, path));
        assert!(!super::expire_if_current(&mut live, &matching, path));
        assert!(live.login.is_none());
        let mut saved = Session::new(false, false, false).unwrap();
        saved.load_from_file(path).unwrap();
        assert!(saved.is_expired_marked() && saved.login.is_some());
        assert!(super::begin_login_qr(&mut saved));
        assert!(saved.login.is_none());
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    use super::prepare_avatar_texture;
    use image::{DynamicImage, Rgba, RgbaImage};

    #[tokio::test]
    async fn quit_acknowledges_persisted_background_choice_and_reports_write_failure() {
        let dir = std::env::temp_dir().join(format!(
            "zalite-quit-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("app_settings.json");
        let (sender, receiver) = std::sync::mpsc::channel();
        let tx = super::GuiTx::new(sender, eframe::egui::Context::default());
        for enabled in [true, false] {
            let settings = super::AppSettings {
                run_in_background_on_close: enabled,
                ..Default::default()
            };
            super::prepare_app_quit(path.clone(), serde_json::to_string(&settings).unwrap(), &tx)
                .await;
            assert!(matches!(
                receiver.try_recv().unwrap(),
                super::GuiEvent::AppQuitPrepared(true)
            ));
            assert_eq!(
                super::AppSettings::load_from(&path).run_in_background_on_close,
                enabled
            );
        }
        super::prepare_app_quit(dir.clone(), "{}".into(), &tx).await;
        assert!(matches!(
            receiver.try_recv().unwrap(),
            super::GuiEvent::AppQuitPrepared(false)
        ));
        assert!(!super::AppSettings::load_from(&path).run_in_background_on_close);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saved_theme_survives_reopening_settings() {
        let path = std::env::temp_dir().join(format!(
            "ctdozlite-theme-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        assert_eq!(super::AppSettings::load_from(&path).theme_mode, "dark");
        for mode in ["dark", "light", "dark"] {
            let settings = super::AppSettings {
                theme_mode: mode.into(),
                ..Default::default()
            };
            super::persist_app_settings(&path, &serde_json::to_string(&settings).unwrap()).unwrap();
            assert_eq!(super::AppSettings::load_from(&path).theme_mode, mode);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn notification_avatar_dir_is_absolute_for_the_native_helper() {
        let dir = super::notification_avatar_dir().expect("current directory");
        assert!(dir.is_absolute(), "{dir:?}");
        assert!(dir.ends_with("media_cache/notification_avatar"));
    }

    #[test]
    fn avatar_texture_center_fits_the_complete_source_image() {
        let source = RgbaImage::from_fn(400, 100, |x, _| {
            if x < 200 {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([0, 0, 255, 255])
            }
        });

        let avatar = prepare_avatar_texture(DynamicImage::ImageRgba8(source));

        assert_eq!(avatar.dimensions(), (160, 160));
        assert_eq!(avatar.get_pixel(0, 80), &Rgba([255, 0, 0, 255]));
        assert_eq!(avatar.get_pixel(159, 80), &Rgba([0, 0, 255, 255]));
        assert_eq!(avatar.get_pixel(80, 0).0[3], 0);
        assert_eq!(avatar.get_pixel(80, 159).0[3], 0);
    }
}

async fn fetch_document_preview(
    s: &crate::session::Session,
    url: &str,
    name: &str,
) -> anyhow::Result<String> {
    anyhow::ensure!(
        crate::session::is_trusted_zalo_url(url),
        "Untrusted document URL"
    );
    anyhow::ensure!(
        crate::doc_preview::supports(name),
        "Unsupported document preview type"
    );
    let mut response = s.http.get(url).send().await?.error_for_status()?;
    let cap = crate::doc_preview::MAX_PREVIEW_BYTES;
    anyhow::ensure!(
        response.content_length().unwrap_or(0) <= cap as u64,
        "Document too large"
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(
            bytes.len().saturating_add(chunk.len()) <= cap,
            "Document too large"
        );
        bytes.extend_from_slice(&chunk);
    }
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_owned();
    if ext.eq_ignore_ascii_case("pdf") {
        return crate::doc_preview::extract_pdf_isolated(bytes).await;
    }
    tokio::task::spawn_blocking(move || {
        crate::doc_preview::extract_text(&bytes, &ext).map_err(anyhow::Error::msg)
    })
    .await?
}

fn spawn_voice_capture(
    account: String,
    generation: u64,
    thread: String,
    is_group: bool,
    tx: GuiTx,
    ctx: egui::Context,
) -> (
    std::sync::mpsc::Sender<bool>,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    let (control, rx) = std::sync::mpsc::channel();
    let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let capture_cancelled = cancelled.clone();
    std::thread::spawn(move || {
        let result = (|| -> anyhow::Result<crate::voice::VoiceRecord> {
            let recorder = crate::voice::VoiceRecorder::start()?;
            loop {
                let _ = tx.send(GuiEvent::VoiceProgress {
                    account: account.clone(),
                    generation,
                    seconds: recorder.elapsed().as_secs(),
                    peak: recorder.peak(),
                    encoding: false,
                });
                ctx.request_repaint();
                if let Some(error) = recorder.take_error() {
                    anyhow::bail!("{error}");
                }
                match rx.recv_timeout(Duration::from_millis(150)) {
                    Ok(false) => break,
                    Ok(true) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        recorder.cancel();
                        anyhow::bail!("Đã hủy ghi âm.");
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                }
                if recorder.elapsed().as_secs() >= 300 {
                    recorder.cancel();
                    anyhow::bail!("Ghi âm đã đạt 5 phút và được hủy. Hãy thu đoạn ngắn hơn.");
                }
            }
            let _ = tx.send(GuiEvent::VoiceProgress {
                account: account.clone(),
                generation,
                seconds: recorder.elapsed().as_secs(),
                peak: 0.0,
                encoding: true,
            });
            ctx.request_repaint();
            let record = recorder.stop_and_encode()?;
            anyhow::ensure!(
                !capture_cancelled.load(std::sync::atomic::Ordering::Relaxed),
                "Đã hủy ghi âm."
            );
            Ok(record)
        })()
        .map_err(|e| e.to_string());
        if let Some(worker) = WORKER_TX.get() {
            let _ = worker.send(WorkerCmd::VoiceEncoded {
                account,
                generation,
                thread,
                is_group,
                result,
            });
        }
    });
    (control, cancelled)
}

#[cfg(target_os = "windows")]
async fn copy_chat_image(
    live: std::sync::Arc<tokio::sync::Mutex<Session>>,
    account: &str,
    url: &str,
) -> Result<(), String> {
    static COPYING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let _copy = COPYING
        .try_acquire()
        .map_err(|_| "Đang sao chép ảnh khác".to_owned())?;
    if !url.starts_with("https://") || !crate::session::is_trusted_zalo_url(url) {
        return Err("Không thể sao chép ảnh từ liên kết này".into());
    }
    let request = live.lock().await.clone();
    if !request
        .login
        .as_ref()
        .is_some_and(|login| login.uin == account)
    {
        return Err("Tài khoản đã thay đổi".into());
    }
    let key = format!("hd_{}", crate::crypto::md5_hex(url));
    let ticket = super::media_cache::MediaTicket::new();
    let image = tokio::time::timeout(
        Duration::from_secs(25),
        load_ticketed_image(&request.http, &key, url, &ticket),
    )
    .await
    .map_err(|_| "Hết thời gian tải ảnh".to_owned())?
    .map_err(|_| "Không tải được ảnh để sao chép".to_owned())?;

    tokio::task::spawn_blocking(move || {
        let bytes =
            crate::clipboard_dib::encode_dib_v5(&image.image).map_err(|error| error.to_string())?;
        let active = live.blocking_lock();
        if !same_active_login(&active, &request) {
            return Err("Tài khoản đã thay đổi".into());
        }
        let window = super::tray::native_window()
            .ok_or_else(|| "Không tìm thấy cửa sổ Zalite".to_owned())?;
        let _clipboard = clipboard_win::Clipboard::new_attempts_for(window, 10)
            .map_err(|_| "Không mở được clipboard".to_owned())?;
        clipboard_win::raw::set(clipboard_win::formats::CF_DIBV5, &bytes)
            .map_err(|_| "Không ghi được ảnh vào clipboard".to_owned())
    })
    .await
    .map_err(|_| "Không thể sao chép ảnh".to_owned())?
}

/// Limit in-flight decoding as well as downloading; queued tickets hold no image buffers.
async fn load_ticketed_image(
    http: &reqwest::Client,
    key: &str,
    url: &str,
    ticket: &super::media_cache::MediaTicket,
) -> Result<super::media_cache::DecodedMedia, crate::media_resources::MediaError> {
    load_ticketed_image_inner(http, key, url, ticket, false, ImageAttempt::Cached)
        .await
        .map_err(ImageLoadFailure::media_error)
}

/// Preserve the difference between corrupt cached bytes and an invalid source.
pub(super) enum ImageLoadFailure {
    InvalidatedCache,
    Other(crate::media_resources::MediaError),
}

impl From<crate::media_resources::MediaError> for ImageLoadFailure {
    fn from(error: crate::media_resources::MediaError) -> Self {
        Self::Other(error)
    }
}

impl ImageLoadFailure {
    fn media_error(self) -> crate::media_resources::MediaError {
        match self {
            Self::InvalidatedCache => crate::media_resources::MediaError::Decoder,
            Self::Other(error) => error,
        }
    }
}

/// A fresh preview skips the primary cache and requests only its JPEG-compatible URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ImageAttempt {
    Cached,
    FreshPreview,
    Exact,
}

impl ImageAttempt {
    fn candidates(self, url: &str) -> Vec<String> {
        if self == Self::Exact {
            return vec![url.to_owned()];
        }
        let converted = crate::store::jxl_to_jpg_url(url);
        if self == Self::Cached && converted != url {
            vec![converted, url.to_owned()]
        } else {
            vec![converted]
        }
    }
}

async fn load_ticketed_image_with_photo_validation(
    http: &reqwest::Client,
    key: &str,
    url: &str,
    ticket: &super::media_cache::MediaTicket,
    attempt: ImageAttempt,
) -> Result<super::media_cache::DecodedMedia, ImageLoadFailure> {
    load_ticketed_image_inner(http, key, url, ticket, true, attempt).await
}

/// Keep recovery behind the same UI ticket and stop after one extra candidate.
pub(super) async fn recover_chat_photo<'a, T, F, E>(
    primary: &'a str,
    thumbnail: Option<&'a str>,
    mut load: impl FnMut(&'a str, ImageAttempt) -> F,
) -> Result<T, crate::media_resources::MediaError>
where
    F: std::future::Future<Output = Result<T, E>>,
    E: Into<ImageLoadFailure>,
{
    use crate::media_resources::MediaError;
    use ImageAttempt::{Cached, Exact, FreshPreview};
    let thumbnail = thumbnail.filter(|url| *url != primary);
    let (source, attempt) = match load(primary, Cached).await.map_err(Into::into) {
        Ok(image) => return Ok(image),
        Err(ImageLoadFailure::InvalidatedCache) => {
            if !crate::session::is_trusted_zalo_url(primary) {
                return Err(MediaError::Decoder);
            }
            (primary, FreshPreview)
        }
        Err(ImageLoadFailure::Other(MediaError::TooLarge)) => {
            let Some(url) = thumbnail.filter(|url| crate::session::is_trusted_zalo_url(url)) else {
                return Err(MediaError::TooLarge);
            };
            (url, FreshPreview)
        }
        Err(ImageLoadFailure::Other(error)) => {
            if matches!(error, MediaError::Cancelled | MediaError::Http(429)
                | MediaError::AccountMismatch)
            {
                return Err(error);
            }
            if let Some(thumbnail) = thumbnail {
                (thumbnail, Cached)
            } else if error == MediaError::Decoder && crate::store::jxl_to_jpg_url(primary) != primary {
                (primary, Exact)
            } else if matches!(error, MediaError::Timeout | MediaError::Offline | MediaError::Http(500..=599)) {
                tokio::time::sleep(Duration::from_millis(300)).await;
                (primary, Cached)
            } else {
                return Err(error);
            }
        }
    };
    rush::add(Metric::PhotoRetries, 1);
    load(source, attempt).await.map_err(|error| error.into().media_error())
}

#[cfg(test)]
mod photo_recovery_tests {
    use super::{decode_ticketed_preview, recover_chat_photo, ImageLoadFailure};
    use super::ImageAttempt::{Cached, Exact, FreshPreview};
    use crate::media_resources::MediaError;
    use std::future::ready;

    #[tokio::test]
    async fn corrupt_cached_jpeg_refetches_once() {
        let dir = crate::data_dir::PrivateTempDir::new("photo-cache").unwrap();
        let cache = dir.path().join("preview.png");
        std::fs::write(&cache, b"truncated").unwrap();
        let mut encoded = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(8, 5)
            .write_to(&mut encoded, image::ImageFormat::Jpeg)
            .unwrap();
        let url = format!("{}fixture.jpg", crate::endpoints::ZPROTO_PUBLIC_ORIGIN);
        let mut loads = 0;
        let result = recover_chat_photo(&url, None, |source, attempt| {
            assert_eq!(source, url);
            loads += 1;
            if loads == 1 {
                assert_eq!(attempt, Cached);
                let bytes = std::fs::read(&cache).unwrap();
                ready(decode_ticketed_preview(&bytes, "thumb_test", true, Some(&cache)))
            } else {
                assert_eq!(attempt, FreshPreview);
                assert!(!cache.exists());
                ready(decode_ticketed_preview(encoded.get_ref(), "thumb_test", true, None))
            }
        }).await;
        assert_eq!(result.unwrap().size, [8, 5]);
        assert_eq!(loads, 2);
    }

    #[tokio::test]
    async fn cache_refetch_exhausts_the_only_recovery_slot() {
        let url = format!("{}fixture.jpg", crate::endpoints::ZPROTO_PUBLIC_ORIGIN);
        let mut calls = Vec::new();
        let result: Result<(), _> = recover_chat_photo(&url, Some("thumbnail"), |source, attempt| {
            calls.push((source, attempt));
            ready(Err(if attempt == FreshPreview {
                ImageLoadFailure::from(MediaError::Timeout)
            } else {
                ImageLoadFailure::InvalidatedCache
            }))
        }).await;
        assert_eq!(result, Err(MediaError::Timeout));
        assert_eq!(calls, [(url.as_str(), Cached), (url.as_str(), FreshPreview)]);
    }

    #[tokio::test]
    async fn invalidated_jxl_cache_requests_only_the_jpeg_variant() {
        let origin = crate::endpoints::ZPROTO_PUBLIC_ORIGIN;
        let url = format!("{origin}jxl/fixture.jxl?jxlstatus=1");
        let mut calls = 0;
        let result = recover_chat_photo(&url, None, |source, attempt| {
            calls += 1;
            ready(if calls == 1 {
                Err(ImageLoadFailure::InvalidatedCache)
            } else {
                Ok(attempt.candidates(source))
            })
        }).await;
        assert_eq!(result, Ok(vec![format!("{origin}jpg/fixture.jpg")]));
        assert_eq!(calls, 2);
    }

    #[tokio::test]
    async fn oversized_photo_only_tries_a_distinct_trusted_thumbnail() {
        let origin = crate::endpoints::ZPROTO_PUBLIC_ORIGIN;
        let primary = format!("{origin}large.jpg");
        let thumb = format!("{origin}small.jpg");
        for candidate in [None, Some(primary.as_str()), Some("local://fixture.jpg"), Some(thumb.as_str())] {
            let mut calls = Vec::new();
            let result = recover_chat_photo(&primary, candidate, |url, attempt| {
                calls.push((url, attempt));
                ready(if url == thumb { Ok(()) } else { Err(MediaError::TooLarge) })
            }).await;
            if candidate == Some(thumb.as_str()) {
                assert_eq!(result, Ok(()));
                assert_eq!(calls, [(primary.as_str(), Cached), (thumb.as_str(), FreshPreview)]);
            } else {
                assert_eq!(result, Err(MediaError::TooLarge));
                assert_eq!(calls, [(primary.as_str(), Cached)]);
            }
        }
    }

    #[tokio::test]
    async fn source_decode_errors_and_failed_eviction_never_refetch_a_single_jpeg() {
        let dir = crate::data_dir::PrivateTempDir::new("photo-source").unwrap();
        let original = dir.path().join("local.jpg");
        std::fs::write(&original, b"truncated").unwrap();
        let url = format!("{}fixture.jpg", crate::endpoints::ZPROTO_PUBLIC_ORIGIN);
        for cache in [None, Some(dir.path())] {
            let mut calls = 0;
            let result = recover_chat_photo(&url, None, |_, _| {
                calls += 1;
                let bytes = std::fs::read(&original).unwrap();
                ready(decode_ticketed_preview(&bytes, "thumb_test", true, cache))
            }).await;
            assert!(matches!(result, Err(MediaError::Decoder)));
            assert_eq!(calls, 1);
            assert_eq!(std::fs::read(&original).unwrap(), b"truncated");
        }
    }

    #[tokio::test]
    async fn mixed_photo_burst_uses_one_alternative_per_failed_original() {
        let results = futures_util::future::join_all((0..20).map(|number| async move {
            let mut requests = Vec::new();
            let thumbnail = (number < 18).then_some("thumbnail");
            let result = recover_chat_photo("original", thumbnail, |url, attempt| {
                requests.push((url, attempt));
                async move {
                    tokio::task::yield_now().await;
                    match (url, number) {
                        ("original", 0..=5) => Ok("4K"),
                        ("original", 6..=10) => Err(MediaError::NotFound),
                        ("original", 11..=15) => Err(MediaError::Decoder),
                        ("original", 16..=17) => Err(MediaError::Http(429)),
                        ("original", _) => Err(MediaError::NotFound),
                        _ => Ok("thumbnail"),
                    }
                }
            }).await;
            let expected_attempts = if (6..=15).contains(&number) { 2 } else { 1 };
            assert_eq!(requests.len(), expected_attempts);
            result
        })).await;
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 16);
    }

    #[tokio::test]
    async fn temporary_photo_failure_gets_one_retry() {
        let mut attempts = 0;
        let result = recover_chat_photo("original", None, |_, _| {
            attempts += 1;
            ready(if attempts == 1 { Err(MediaError::Timeout) } else { Ok(()) })
        }).await;
        assert_eq!(result, Ok(()));
        assert_eq!(attempts, 2);
    }

    #[tokio::test]
    async fn broken_compatibility_image_tries_the_original_variant_after_decoder_failure() {
        let mut attempts = Vec::new();
        let result = recover_chat_photo("https://f45-zpg-r.zdn.vn/jxl/fixture.jxl", None, |_, attempt| {
            attempts.push(attempt);
            ready(if attempt == Exact { Ok(()) } else { Err(MediaError::Decoder) })
        }).await;
        assert_eq!(result, Ok(()));
        assert_eq!(attempts, [Cached, Exact]);
    }
}

fn decode_ticketed_preview(
    bytes: &[u8],
    key: &str,
    reject_empty_photo: bool,
    cache: Option<&std::path::Path>,
) -> Result<egui::ColorImage, ImageLoadFailure> {
    use crate::media_resources::MediaError;
    let decoded = decode_media_preview(bytes, key).and_then(|image| {
        if reject_empty_photo && (image.size[0] <= 2 || image.size[1] <= 2) {
            return Err(MediaError::Decoder);
        }
        Ok(image)
    });
    decoded.map_err(|error| {
        if error == MediaError::Decoder && cache.is_some_and(|path| std::fs::remove_file(path).is_ok()) {
            ImageLoadFailure::InvalidatedCache
        } else {
            error.into()
        }
    })
}

async fn load_ticketed_image_inner(
    http: &reqwest::Client,
    key: &str,
    url: &str,
    ticket: &super::media_cache::MediaTicket,
    reject_empty_photo: bool,
    attempt: ImageAttempt,
) -> Result<super::media_cache::DecodedMedia, ImageLoadFailure> {
    use crate::media_resources::{MediaError, PREVIEW_LIMIT};
    if ticket.is_cancelled() {
        return Err(MediaError::Cancelled.into());
    }
    rush::add(Metric::ImageLoads, 1);
    let permit = image_jobs()
        .acquire_owned()
        .await
        .map_err(|_| MediaError::Cancelled)?;
    if ticket.is_cancelled() {
        return Err(MediaError::Cancelled.into());
    }
    let cache_path = std::path::PathBuf::from("stickers_cache").join(format!("{key}.png"));
    let path = cache_path.clone();
    let local = (!url.starts_with("http://") && !url.starts_with("https://"))
        .then(|| std::path::PathBuf::from(url.strip_prefix("local://").unwrap_or(url)));
    let bundled = key
        .strip_prefix("stk_99901_")
        .and_then(|s| s.parse::<u64>().ok())
        .and_then(get_ami_fat_cat_gif)
        .map(|(_, png, _)| png.to_vec());
    let uses_disk_cache = local.is_none() && bundled.is_none();
    let (cached, permit) = tokio::task::spawn_blocking(move || {
        let result = (|| {
            use std::io::Read;
            if let Some(bytes) = bundled {
                return Ok(Some(bytes));
            }
            // A thumbnail shares the primary cache key, including any oversized bytes.
            if uses_disk_cache && attempt == ImageAttempt::FreshPreview {
                return Ok(None);
            }
            let mut bytes = Vec::new();
            match std::fs::File::open(local.as_ref().unwrap_or(&path)) {
                Ok(file) => {
                    file.take(PREVIEW_LIMIT as u64 + 1)
                        .read_to_end(&mut bytes)
                        .map_err(|_| MediaError::Io)?;
                    if bytes.len() > PREVIEW_LIMIT {
                        return Err(MediaError::TooLarge);
                    }
                    Ok(Some(bytes))
                }
                Err(_) if local.is_none() => Ok(None),
                Err(_) => Err(MediaError::Io),
            }
        })();
        (result, permit)
    })
    .await
    .map_err(|_| MediaError::Io)?;
    let cached = cached?;
    if ticket.is_cancelled() {
        return Err(MediaError::Cancelled.into());
    }
    let (bytes, from_network) = if let Some(bytes) = cached {
        (bytes, false)
    } else {
        let candidates = attempt.candidates(url);
        let category = if key.starts_with("hd_") {
            "Ảnh kích thước đầy đủ"
        } else {
            "Ảnh xem trước, avatar hoặc nhãn dán"
        };
        let mut last_err = MediaError::Offline;
        let mut fetched: Option<Vec<u8>> = None;
        for fetch_url in &candidates {
            if ticket.is_cancelled() {
                return Err(MediaError::Cancelled.into());
            }
            let started = std::time::Instant::now();
            let mut req = http
                .get(fetch_url)
                .header("Accept", "image/png,image/jpeg,image/gif,*/*;q=0.8")
                .timeout(Duration::from_secs(15));
            if crate::session::is_trusted_zalo_url(fetch_url) {
                req = req.header("Referer", crate::endpoints::ZPROTO_PUBLIC_ORIGIN);
            }
            let response = match req.send().await {
                Ok(resp) => resp,
                Err(e) => {
                    last_err = if e.is_timeout() {
                        MediaError::Timeout
                    } else {
                        MediaError::Offline
                    };
                    continue;
                }
            };
            let status = response.status().as_u16();
            match crate::media_resources::read_bounded_response(response, PREVIEW_LIMIT).await {
                Ok(b) => {
                    crate::logger::log_download(
                        category,
                        status,
                        b.len(),
                        started.elapsed().as_millis(),
                    );
                    fetched = Some(b);
                    break;
                }
                Err(err) => {
                    if reject_empty_photo && matches!(err, MediaError::Http(429) | MediaError::TooLarge) {
                        return Err(err.into());
                    }
                    last_err = err;
                }
            }
        }
        match fetched {
            Some(b) => (b, true),
            None => return Err(last_err.into()),
        }
    };
    if ticket.is_cancelled() {
        return Err(MediaError::Cancelled.into());
    }
    let key = key.to_owned();
    let ticket = ticket.clone();
    // A timed-out blocking decode keeps its permit until it actually finishes.
    let result = tokio::task::spawn_blocking(move || {
        if ticket.is_cancelled() {
            return Err(ImageLoadFailure::from(MediaError::Cancelled));
        }
        // Local originals and bundled resources must never enter cache eviction.
        let cache = (uses_disk_cache && !from_network).then_some(cache_path.as_path());
        let decoding = rush::gauge(Metric::Decoding, 1);
        let image = decode_ticketed_preview(&bytes, &key, reject_empty_photo, cache)?;
        drop(decoding);
        if ticket.is_cancelled() {
            return Err(MediaError::Cancelled.into());
        }
        if from_network {
            // Disk cache writes are best-effort; a failed write does not hide a valid image.
            if std::fs::create_dir_all("stickers_cache").is_ok() {
                let _ = std::fs::write(cache_path, &bytes);
            }
        }
        Ok(super::media_cache::DecodedMedia::new(image, permit))
    })
    .await
    .map_err(|_| MediaError::Decoder)?;
    result
}

/// A shared admission limit prevents raster and network image work from exceeding four jobs.
fn image_jobs() -> std::sync::Arc<tokio::sync::Semaphore> {
    static JOBS: std::sync::OnceLock<std::sync::Arc<tokio::sync::Semaphore>> =
        std::sync::OnceLock::new();
    JOBS.get_or_init(|| std::sync::Arc::new(tokio::sync::Semaphore::new(4)))
        .clone()
}

/// Decode untrusted image bytes under allocation/dimension limits, then fit the UI preview.
fn decode_media_preview(
    bytes: &[u8],
    key: &str,
) -> Result<egui::ColorImage, crate::media_resources::MediaError> {
    use crate::media_resources::MediaError;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| MediaError::Decoder)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode().map_err(|_| MediaError::Decoder)?;
    let decoded = if key.starts_with("ava_") {
        image::DynamicImage::ImageRgba8(prepare_avatar_texture(decoded))
    } else {
        let side = if key.starts_with("personal_") {
            240
        } else if key.starts_with("hd_") {
            2048
        } else {
            1280
        };
        if decoded.width() > side || decoded.height() > side {
            decoded.resize(side, side, image::imageops::FilterType::Lanczos3)
        } else {
            decoded
        }
    };
    let rgba = decoded.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    if super::media_cache::rgba_bytes(size).is_none_or(|n| n > super::media_cache::IMAGE_BYTES) {
        return Err(MediaError::TooLarge);
    }
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        size,
        rgba.as_raw(),
    ))
}

#[cfg(test)]
mod media_preview_tests {
    use super::*;
    fn png(width: u32, height: u32) -> Vec<u8> {
        let image = image::DynamicImage::ImageRgba8(image::RgbaImage::new(width, height));
        let mut output = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut output, image::ImageFormat::Png)
            .unwrap();
        output.into_inner()
    }
    #[test]
    fn small_previews_are_not_upscaled_and_hd_is_bounded() {
        assert_eq!(
            decode_media_preview(&png(2, 1), "thumb_fixture")
                .unwrap()
                .size,
            [2, 1]
        );
        let hd = decode_media_preview(&png(3000, 30), "hd_fixture").unwrap();
        assert!(hd.size[0] <= 2048 && hd.size[1] <= 2048);
        assert!(
            super::super::media_cache::rgba_bytes(hd.size).unwrap()
                <= super::super::media_cache::IMAGE_BYTES
        );
    }
    #[test]
    fn corrupt_and_oversized_headers_are_rejected() {
        assert!(decode_media_preview(b"invalid-image", "hd_fixture").is_err());
        assert!(decode_media_preview(&png(8193, 1), "hd_fixture").is_err());
    }
}
