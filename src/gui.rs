//! Complete native desktop GUI powered by `eframe` and `egui`.
//!
//! Designed with the UI/UX Pro Max Minimalism & Swiss Style system:
//! - Zero-idle-CPU reactive architecture (event-driven repaint, zero per-frame Thread cloning)
//! - Custom vector icons rendered via `egui::Painter` (zero texture/SVG bloat)
//! - High-contrast Light & Dark semantic color tokens (`#0068FF` / `#2563EB` primary, `#059669` online accent)
//! - Filterable conversation sidebar (`Tất cả`, `Cá nhân`, `Nhóm`), avatar badges, and grouped chat bubbles
//! - Built-in Zalo Sticker rendering & picker (`[Nhãn dán]`)

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, CursorIcon, FontId, Id, Key, Layout, Margin, Pos2, Rect, RichText,
    Rounding, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
};

use crate::chat::{ChatMessage, Thread};
use crate::logger::{self, FindingLevel, LogEntry, ScanFinding};
use crate::qr::QrLogin;
use crate::session::Session;
use crate::rush::{self, Metric};

#[cfg(target_os = "windows")]
mod app_lock_ui;
mod appearance;
mod background;
#[cfg(target_os = "windows")]
mod capture_guard;
mod composer_tools;
mod doc_preview_ui;
mod emoji_input;
mod group_polls;
#[cfg(test)]
mod g3_qa;
#[cfg(test)]
mod switch_qa;
#[cfg(all(test, target_os = "windows"))]
mod windows_qa;
mod thread_state;
mod hidden_chat;
mod icons;
mod incoming;
mod history_pages;
mod keyboard;
mod keyboard_settings;
mod layout;
#[cfg(target_os = "macos")]
mod macos_clipboard;
#[cfg(target_os = "macos")]
mod macos_drag;
mod media_cache;
mod messages;
mod modals;
mod productivity;
mod profile_editor;
mod reactions_dialog;
mod schedule_picker;
mod stickers;
mod theme;
mod tray;
mod video_tools_ui;
// Voice recording has no entry point since the bottom toolbar was removed; kept dormant until a
// composer-integrated microphone control is designed.
#[allow(dead_code)]
mod voice_ui;
mod worker;
#[cfg(feature = "ui-preview")]
mod workload_preview;
mod workspace;

use messages::*;
use stickers::*;
use theme::*;
pub use theme::{emoji_to_tex_key, load_app_icon, lucide, REACTION_LIST};

#[cfg(target_os = "windows")]
pub fn request_restore_from_second_instance() {
    tray::request_show_from_second_instance();
}
pub use worker::WorkerCmd;
use worker::*;

fn merge_sent_message(thread: &mut Thread, message: ChatMessage) {
    crate::chat::merge_sent_message(thread, message);
}

pub enum GuiEvent {
    ReleasedHistorySearchLoaded {
        owner_uid: String,
        token: u64,
        hits: Vec<(String, String, String, i64)>,
    },
    LocalHistoryPageLoaded {
        owner_uid: String,
        request: u64,
        thread_id: String,
        messages: Option<Vec<ChatMessage>>,
    },
    ThreadPersistenceFinished {
        owner_uid: String,
        epoch: u64,
        write: u64,
        complete: bool,
        saved: bool,
    },
    /// Ordered settings persistence finished; the UI may now complete an explicit quit.
    AppQuitPrepared(bool),
    GroupPollFinished {
        owner_uid: String,
        request_id: u64,
        result: Result<crate::chat::poll::PollCardData, String>,
    },
    VoiceProgress {
        account: String,
        generation: u64,
        seconds: u64,
        peak: f32,
        encoding: bool,
    },
    VoiceFinished {
        account: String,
        generation: u64,
        thread: String,
        result: Result<ChatMessage, String>,
    },
    VoicePlaybackFinished {
        message: String,
        error: Option<String>,
    },
    DocPreview {
        account: String,
        generation: u64,
        result: Result<String, String>,
    },
    ContactCardSent {
        account: String,
        thread: String,
        result: Result<ChatMessage, String>,
    },
    Productivity {
        account: String,
        update: Result<crate::productivity::Update, String>,
    },
    VideoToolsProgress {
        progress: f32,
        status: String,
    },
    VideoToolsFinished {
        result: Result<(), String>,
    },
    VideoToolsChecked {
        available: bool,
    },
    /// Terminal response for a Settings authorization action.
    NotificationAuthorization {
        request_id: u64,
        result: Result<
            crate::native_notifications::AuthorizationStatus,
            crate::native_notifications::NotificationError,
        >,
    },
    QrReady {
        qr_login: QrLogin,
        qr_image: egui::ColorImage,
    },
    /// The QR expired or the scan/confirm failed; the login screen asks for a fresh one.
    QrExpired {
        reason: String,
    },
    QrScanned {
        name: String,
    },
    LoginSuccess {
        name: String,
        uin: String,
        avatar: Option<String>,
    },
    LoginFailed(String),
    DownloadDirectoryPicked(Option<std::path::PathBuf>),
    ThreadsUpdated(Vec<Thread>),
    PolledThreads(Vec<Thread>, rush::CatchUp),
    ThreadsHydrated(Vec<Thread>),
    /// History loaded by an explicit timeline pagination command.
    HistoryPageLoaded(Thread),
    HiddenChatPinChecked {
        account: String,
        request: u64,
        result: hidden_chat::PinResult,
    },
    MessageQueuesRefreshed {
        account_uin: String,
        threads: Vec<Thread>,
        catch_up: rush::CatchUp,
    },
    ComposerSent {
        owner_uid: String,
        epoch: u64,
        client_message_id: String,
        thread_id: String,
        text: String,
        msg_id: String,
        mentions: Vec<serde_json::Value>,
    },
    MessageSent {
        client_message_id: String,
        thread_id: String,
        text: String,
        msg_id: String,
        /// `mentionInfo` entries sent with the text, so our own bubble highlights the tags.
        mentions: Vec<serde_json::Value>,
    },
    StickerSent {
        client_message_id: String,
        thread_id: String,
        msg_id: String,
        sticker_id: u64,
        cate_id: u64,
        sticker_type: u32,
    },
    AttachmentSent {
        origin: Option<(String, u64)>,
        thread_id: String,
        msg: ChatMessage,
    },
    OwnProfileLoaded {
        owner_uid: String,
        request_id: u64,
        result: Result<crate::profile::EditableSelfProfile, String>,
    },
    OwnProfileSaved {
        owner_uid: String,
        request_id: u64,
        result: Result<Option<crate::profile::EditableSelfProfile>, String>,
    },
    QuickMessageImagePicked {
        owner_uid: Option<String>,
        request_id: u64,
        result: Result<Option<String>, String>,
    },
    CatalogImagePicked {
        account: String,
        request_id: u64,
        result: Result<Option<(String, egui::ColorImage)>, String>,
    },
    CatalogImagePreview {
        account: String,
        path: String,
        result: Result<egui::ColorImage, String>,
    },
    QuickMessageImageDeleted {
        error: Option<String>,
    },
    MediaImageFinished {
        key: String,
        ticket: media_cache::MediaTicket,
        result: Result<media_cache::DecodedMedia, crate::media_resources::MediaError>,
    },
    #[cfg(target_os = "windows")]
    ChatImageCopied {
        account: String,
        result: Result<(), String>,
    },
    StickerImageReady {
        key: String,
        image: egui::ColorImage,
    },
    StickerImageFailed {
        key: String,
    },
    VideoLoadProgress {
        generation: u64,
        downloaded: u64,
        total: u64,
    },
    VideoPlaybackStarted {
        generation: u64,
        duration_seconds: Option<f32>,
    },
    VideoFrame {
        generation: u64,
        image: egui::ColorImage,
    },
    VideoFinished {
        generation: u64,
    },
    VideoFailed {
        generation: u64,
        error: String,
    },
    StickerStoreLoaded(Vec<crate::chat::StickerPackInfo>),
    StickerPackItemsLoaded {
        cate_id: u64,
        name: String,
        items: Vec<crate::chat::StickerItem>,
    },
    StickerSearchResults {
        keyword: String,
        items: Vec<crate::chat::StickerItem>,
    },
    StickerSuggestKeywordsLoaded(Vec<String>),
    ConvLabelsLoaded(Result<Vec<crate::chat::ConvLabel>, String>),
    /// Results for `WorkerCmd::SearchGifs` with the same `seq`.
    GifResults {
        seq: u64,
        items: Vec<crate::chat::GifItem>,
        error: Option<String>,
    },
    PersonalGifsLoaded(Result<Vec<crate::personal_gifs::PersonalGif>, String>),
    ComposerStickerSuggestions {
        keyword: String,
        items: Vec<crate::chat::StickerItem>,
    },
    LinkPreviewReady {
        owner_uid: String,
        meta: crate::chat::LinkMetadata,
    },
    GroupMembersLoaded {
        owner_uid: String,
        group_id: String,
        members: Vec<crate::chat::SidebarMember>,
    },
    PhoneLookupSuccess(crate::chat::PhoneLookupResult),
    PhoneLookupFailed(String),
    FriendStatusChecked {
        user_id: String,
        status: crate::chat::FriendshipStatus,
        online: Option<(bool, String)>,
    },
    QuoteSent {
        owner_uid: String,
        epoch: u64,
        client_message_id: String,
        thread_id: String,
        text: String,
        msg_id: String,
        quoted: ChatMessage,
        /// `mentionInfo` entries sent with the reply, kept so our own bubble shows the tags.
        mentions: Vec<serde_json::Value>,
    },
    Reacted {
        thread_id: String,
        msg_id: String,
        ts: i64,
        reaction: String,
    },
    ReactionEventsReceived(Vec<crate::reactions::ReactionEvent>),
    MessageDeleted {
        thread_id: String,
        msg_id: String,
        ts: i64,
    },
    MessageRecalled {
        thread_id: String,
        msg_id: String,
        ts: i64,
    },
    ForwardFinished {
        target_name: String,
        error: Option<String>,
    },
    ScreenshotCaptured {
        path: std::path::PathBuf,
        width: u32,
        height: u32,
        image: egui::ColorImage,
    },
    TypingEventsReceived(Vec<crate::chat::TypingEvent>),
    SeenEventsReceived(Vec<crate::chat::SeenEvent>),
    SendFailed {
        owner_uid: String,
        epoch: u64,
        draft: Box<crate::productivity::Draft>,
        error: String,
    },
    SessionExpired(String),
    /// The server could not be reached: the session is intact, show it and retry (#21).
    SessionUnreachable(String),
    /// `zalo_history.db` + `threads_cache.json` were removed on request (#21).
    LocalDataWiped,
    CallStateChanged(String),
    IncomingCall {
        call_id: i64,
        caller_id: String,
        caller_name: String,
        is_video: bool,
        is_group: bool,
    },
    CallRejected {
        code: i64,
        reason: String,
    },
    StatusUpdate(String),
    RefreshFinished {
        threads: usize,
        messages: usize,
        errors: Vec<String>,
        manual: bool,
    },
    ScheduledListUpdated,
    SyncFinished {
        added: usize,
        errors: Vec<String>,
        cancelled: bool,
    },
    UpdateCheckFinished {
        result: Result<UpdateCheckResult, String>,
        silent: bool,
    },
    UpdateDownloadStatus {
        downloading: bool,
        message: String,
    },
    UpdateDownloadProgress {
        downloaded: u64,
        total: u64,
    },
    UpdateAppliedAndRestarting(String),
    MuteSnapshotSynced(HashMap<String, i64>),
    PinnedSnapshotSynced {
        owner_uid: String,
        requested_at: std::time::Instant,
        pins: Vec<String>,
    },
    ManualUnreadSnapshotSynced {
        owner_uid: String,
        requested_at: std::time::Instant,
        marks: Vec<crate::unread::ManualUnreadMark>,
    },
    ThreadStateChanged {
        owner_uid: String,
        request_id: u64,
        thread_id: String,
        change: thread_state::ThreadChange,
        confirmed: bool,
    },
    MuteEventsReceived(Vec<crate::chat::MuteControlEvent>),
    PhoneSyncProgress {
        account_uin: String,
        progress: f32,
        status: String,
    },
    PhoneSyncFinished {
        account_uin: String,
        threads: Vec<Thread>,
        catch_up: rush::CatchUp,
        added: usize,
        active_threads: usize,
        phone_imported: usize,
        phone_complete: bool,
        cancelled: bool,
        error: Option<String>,
    },
    /// Result of pinning/unpinning a single chat message through the group-board API.
    MessagePinResult {
        thread_id: String,
        msg_id: String,
        pin: bool,
        topic_id: String,
        error: Option<String>,
    },
    /// Server-side pinned board items for one conversation.
    BoardPinsUpdated {
        thread_id: String,
        topics: Vec<crate::chat::BoardTopic>,
        error: Option<String>,
    },
    ProxyUpdated(Result<Option<String>, String>),
    SavedAccounts {
        account: String,
        result: Result<Vec<crate::account_manager::AccountProfile>, String>,
    },
    FileDownloaded {
        account: String,
        key: String,
        result: Result<(String, std::path::PathBuf), String>,
    },
    AttachmentLocationFailed(String),
    LoggedOut,
    HistoryReachedStart(String),
    AccountSwitched {
        uin: String,
        name: String,
        avatar: Option<String>,
        threads: Vec<Thread>,
    },
}

fn phone_sync_completion_message(
    added: usize,
    active_threads: usize,
    cancelled: bool,
    error: Option<&str>,
    phone_imported: usize,
    phone_complete: bool,
) -> String {
    if let Some(err) = error {
        return format!("⚠️ Đồng bộ thất bại: {err}");
    }
    if phone_imported > 0 || phone_complete {
        return format!(
            "{}: đã tải và lưu {phone_imported} tin từ điện thoại; {} tin mới từ Cloud/Nhóm.",
            if cancelled {
                "Đã dừng đồng bộ"
            } else if phone_complete {
                "Đồng bộ xong"
            } else {
                "Đồng bộ chưa đầy đủ"
            },
            added.saturating_sub(phone_imported)
        );
    }
    let prefix = if cancelled {
        "Đã dừng"
    } else {
        "Đồng bộ chưa đầy đủ"
    };
    format!(
        "{prefix} yêu cầu: {added} tin mới từ Cloud/Nhóm ({active_threads} hội thoại). Lịch sử điện thoại chưa được tải vào ứng dụng."
    )
}

fn video_position_seconds(base: f32, elapsed: f32, duration: Option<f32>) -> f32 {
    let position = (base + elapsed).max(0.0);
    duration
        .filter(|duration| duration.is_finite() && *duration >= 0.0)
        .map_or(position, |duration| position.min(duration))
}

fn format_media_clock(seconds: f32) -> String {
    let seconds = seconds.max(0.0).floor() as u64;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn media_progress_fraction(elapsed: f32, duration: f32) -> f32 {
    if !elapsed.is_finite() || !duration.is_finite() || duration <= 0.0 {
        0.0
    } else {
        (elapsed / duration).clamp(0.0, 1.0)
    }
}

fn next_video_generation() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[derive(Debug, Clone)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_title: String,
    pub release_notes: String,
    pub html_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: u64,
    pub expected_sha256: Option<String>,
    pub published_at: String,
}

/// Compare semantic versions (`"v0.0.2"` > `"0.0.1"`).
pub fn is_newer_semver(remote: &str, current: &str) -> bool {
    crate::updater::is_newer_semver(remote, current)
}

/// Query GitHub Releases API (`/repos/ctdoteam1110/ctdozlite/releases/latest`) for updates.
pub async fn check_github_release_cli() -> Result<UpdateCheckResult, String> {
    worker::fetch_github_latest_release().await
}

#[derive(Debug, Clone)]
struct ActiveCallOverlay {
    incoming_id: i64,
    partner_id: String,
    partner_name: String,
    is_video: bool,
    is_group: bool,
    state_label: String,
    started_at: std::time::Instant,
    mic_muted: bool,
    cam_enabled: bool,
    is_incoming_ringing: bool,
    error_code: Option<i64>,
    error_reason: Option<String>,
    speaker_view: bool,
    pinned_tile_idx: usize,
    call_page: usize,
    members_popover_open: bool,
    invite_search_query: String,
}

#[derive(Debug, Clone)]
struct ImageViewerModal {
    origin: Option<(String, String)>,
    tex_key: String,
    hd_tex_key: Option<String>,
    full_url: String,
    title: String,
    sender: String,
    time: String,
    zoom: f32,
    pan: Vec2,
}

struct VideoPlayerModal {
    generation: u64,
    account: String,
    thread: String,
    message: String,
    url: String,
    title: String,
    status: String,
    progress: f32,
    texture: Option<TextureHandle>,
    finished: bool,
    playing: bool,
    position_seconds: f32,
    started_at: Option<std::time::Instant>,
    duration_seconds: Option<f32>,
    volume: f32,
}

#[derive(Debug, Clone)]
struct QuickMessageEditor {
    editing_index: Option<usize>,
    shortcut: String,
    group: String,
    content: String,
    image_path: Option<String>,
    original_image_path: Option<String>,
    image_loading: bool,
    image_request_id: Option<u64>,
    error: Option<String>,
}

impl QuickMessageEditor {
    fn create() -> Self {
        Self {
            editing_index: None,
            shortcut: String::new(),
            group: String::new(),
            content: String::new(),
            image_path: None,
            original_image_path: None,
            image_loading: false,
            image_request_id: None,
            error: None,
        }
    }

    fn edit(index: usize, item: &crate::quick_messages::QuickMessage) -> Self {
        Self {
            editing_index: Some(index),
            shortcut: item.shortcut.clone(),
            group: item.group.clone(),
            content: item.content.clone(),
            image_path: item.image_path.clone(),
            original_image_path: item.image_path.clone(),
            image_loading: false,
            image_request_id: None,
            error: None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContactsSubTab {
    Friends,
    Groups,
    FriendRequests,
    GroupInvites,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Account,
    Privacy,
    Sync,
    Appearance,
    Notifications,
    Messages,
    Keyboard,
    Utilities,
    Update,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MediaArchiveTab {
    Media,
    Files,
    Links,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct AppSettings {
    // 1. Cài đặt chung
    phone_sync_platform: Option<crate::history_sync::PhonePlatform>,
    render_markdown: bool,
    zalo_single_star_bold: bool,
    show_all_contacts: bool,
    language: String,
    autostart_on_boot: bool,
    run_in_background_on_close: bool,
    remember_login: bool,
    download_dir: String,
    downloaded_attachments: doc_preview_ui::DownloadedAttachments,
    // 2. Quyền riêng tư
    show_birthday: String,
    show_online_status: bool,
    show_seen_status: bool,
    allow_message_from: String,
    block_typing: bool,
    block_delivered: bool,
    block_seen: bool,
    #[cfg(target_os = "windows")]
    protect_window_capture: bool,
    allow_call_from: String,
    allow_search_by_phone: bool,
    friend_src_qr: bool,
    friend_src_group: bool,
    friend_src_card: bool,
    // 3. Giao diện
    theme_mode: String, // "light" | "dark" | "system"
    #[serde(default)]
    appearance_version: u8,
    #[serde(default, deserialize_with = "appearance::deserialize_neon_or_default")]
    neon: appearance::NeonSettings,
    use_avatar_as_wallpaper: bool,
    // 4. Thông báo
    enable_notifications: bool,
    play_notification_sound: bool,
    // 5. Tin nhắn
    #[serde(default)]
    keyboard: keyboard_settings::KeyboardPreferences,
    local_profile_names: HashMap<String, String>,
    quick_messages_enabled: bool,
    quick_messages: Vec<crate::quick_messages::QuickMessage>,
    hidden_chat_pin_enabled: bool,
    /// Whether hidden-chat PIN digits are masked (defaults to false so first 4 digits are visible).
    #[serde(default)]
    mask_hidden_pin: bool,
    split_priority_inbox: bool,
    excel_paste_mode: String, // "image" | "text" | "ask"
    double_click_to_reply: bool,
    show_typing_indicator: bool,
    send_message_key: String, // "enter" | "cmd_enter"
    // 6. Tiện ích
    suggest_stickers_while_typing: bool,
    suggest_mentions: bool,
    enable_gif_search: bool,
    enable_sticker_keyword_search: bool,
    // 7. Thiết bị cuộc gọi (Mic & Camera)
    selected_mic_device: String,
    selected_camera_device: String,
    mic_gain_percent: u32,
    // 8. Quản lý hội thoại (Context menu: Ghim, Phân loại, Tắt thông báo, Ẩn)
    pinned_threads: Vec<String>,
    muted_threads: HashMap<String, i64>,
    hidden_threads: HashSet<String>,
    hidden_chat_threads: HashMap<String, HashSet<String>>,
    hidden_chat_pins: HashMap<String, hidden_chat::PinVerifier>,
    thread_labels: HashMap<String, String>,
    // 9. Cập nhật tự động qua GitHub Releases API
    auto_check_updates: bool,
    skipped_update_version: String,
    // 10. Proxy & Đa tài khoản (#64)
    proxy_url: String,
    multi_profile_name: String,
    info_drawer_open: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        let default_dl = std::env::var("USERPROFILE")
            .ok()
            .map(|p| format!(r"{p}\Downloads\Zalo Received Files"))
            .or_else(|| {
                std::env::var("HOME")
                    .ok()
                    .map(|h| format!("{h}/Downloads/Zalo Received Files"))
            })
            .unwrap_or_else(|| "Downloads/Zalo Received Files".into());
        Self {
            phone_sync_platform: None,
            render_markdown: true,
            zalo_single_star_bold: true,
            show_all_contacts: false,
            language: "Tiếng Việt".into(),
            autostart_on_boot: true,
            run_in_background_on_close: true,
            remember_login: true,
            download_dir: default_dl,
            downloaded_attachments: Default::default(),
            show_birthday: "Không hiện".into(),
            show_online_status: true,
            show_seen_status: true,
            block_typing: false,
            block_delivered: false,
            block_seen: false,
            #[cfg(target_os = "windows")]
            protect_window_capture: false,
            allow_message_from: "Tất cả mọi người".into(),
            allow_call_from: "Bạn bè và người lạ từng liên hệ".into(),
            allow_search_by_phone: true,
            friend_src_qr: true,
            friend_src_group: true,
            friend_src_card: true,
            theme_mode: "dark".into(),
            appearance_version: 2,
            neon: appearance::NeonSettings::default(),
            use_avatar_as_wallpaper: false,
            enable_notifications: true,
            play_notification_sound: true,
            keyboard: Default::default(),
            local_profile_names: HashMap::new(),
            quick_messages_enabled: true,
            quick_messages: Vec::new(),
            hidden_chat_pin_enabled: true,
            mask_hidden_pin: false,
            split_priority_inbox: false,
            excel_paste_mode: "ask".into(),
            double_click_to_reply: true,
            show_typing_indicator: true,
            send_message_key: "enter".into(),
            suggest_stickers_while_typing: true,
            suggest_mentions: true,
            enable_gif_search: true,
            enable_sticker_keyword_search: true,
            selected_mic_device: String::new(),
            selected_camera_device: String::new(),
            mic_gain_percent: 100,
            pinned_threads: Vec::new(),
            muted_threads: HashMap::new(),
            hidden_threads: HashSet::new(),
            hidden_chat_threads: HashMap::new(),
            hidden_chat_pins: HashMap::new(),
            thread_labels: HashMap::new(),
            auto_check_updates: true,
            skipped_update_version: String::new(),
            proxy_url: String::new(),
            multi_profile_name: "acc2".into(),
            info_drawer_open: false,
        }
    }
}

impl AppSettings {
    fn migrate_appearance(&mut self) -> bool {
        let mut changed = false;
        if self.appearance_version < 1 {
            self.theme_mode = "dark".into();
            changed = true;
        }
        if self.appearance_version < 2 {
            if appearance::is_legacy_green_accent(self.neon.color_rgb) {
                self.neon.color_rgb = appearance::DEFAULT_ACCENT_RGB;
            }
            self.appearance_version = 2;
            changed = true;
        }
        changed
    }
    fn load() -> Self {
        Self::load_from(std::path::Path::new("app_settings.json"))
    }

    fn load_from(path: &std::path::Path) -> Self {
        let mut settings = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .unwrap_or_default();
        settings.quick_messages = crate::quick_messages::sanitize_items(settings.quick_messages);
        settings
    }

    fn save(&self) -> bool {
        // Keep snapshots ordered through the worker, including quick theme changes.
        serde_json::to_string_pretty(self).ok().is_some_and(|json| {
            WORKER_TX
                .get()
                .is_some_and(|tx| tx.send(WorkerCmd::SaveAppSettings { json }).is_ok())
        })
    }
}

/// Cached group-chat sender avatar/name lookup maps, reused across frames to avoid per-frame clones.
#[derive(Default)]
struct MemberLookupMaps {
    avatar_by_key: HashMap<String, String>,
    name_by_uid: HashMap<String, String>,
}

struct MemberLookupCache {
    thread_id: String,
    maps: std::rc::Rc<MemberLookupMaps>,
}

/// A loaded-message jump stays bound to its conversation and exact reference.
struct QuoteJump {
    thread_id: String,
    reference: String,
    highlight_until: std::time::Instant,
    scroll_pending: bool,
}

impl QuoteJump {
    fn target_index(&self, thread_id: &str, messages: &[ChatMessage]) -> Option<usize> {
        if self.thread_id != thread_id || std::time::Instant::now() >= self.highlight_until {
            return None;
        }
        crate::message_navigation::unique_reference_index(messages, &self.reference)
    }
}

/// Bubbles rendered per step in the chat view; "Tải thêm tin nhắn cũ" adds another step.
const CHAT_RENDER_STEP: usize = 60;

/// Worker → GUI channel that wakes the UI on every send. The GUI no longer repaints on a
/// 1.2 s timer, so an event sent without a repaint would sit unseen until the next mouse move.
#[derive(Clone)]
pub struct GuiTx {
    tx: Sender<GuiEvent>,
    ctx: egui::Context,
}

impl GuiTx {
    pub fn new(tx: Sender<GuiEvent>, ctx: egui::Context) -> Self {
        Self { tx, ctx }
    }

    /// Same contract as `Sender::send` (callers already `let _ =` it), plus the wake-up.
    #[allow(clippy::result_large_err)]
    pub fn send(&self, ev: GuiEvent) -> Result<(), std::sync::mpsc::SendError<GuiEvent>> {
        let res = self.tx.send(ev);
        self.ctx.request_repaint();
        res
    }
}

pub struct ZaloGuiApp {
    #[cfg(target_os = "windows")]
    app_lock: app_lock_ui::State,
    saved_accounts_owner: Option<String>,
    saved_accounts_pending: bool,
    saved_accounts: Vec<crate::account_manager::AccountProfile>,
    productivity: productivity::State,
    doc_preview: doc_preview_ui::State,
    pending_attachment_downloads: HashSet<String>,
    contact_card_picker: Option<composer_tools::ContactPicker>,
    voice: voice_ui::State,
    video_tools_status: String,
    video_tools_progress: f32,
    video_tools_busy: bool,
    // Theme state
    dark_mode: bool,
    cached_palette: ThemePalette,
    neon_editor: Option<appearance::NeonEditorState>,
    keyboard_editor: Option<keyboard_settings::KeyboardEditorState>,
    telex_state: crate::vietnamese_input::TelexState,
    own_profile: profile_editor::ProfileEditorState,
    group_poll: group_polls::GroupPollPanel,
    theme_dirty: bool,

    // Session state
    is_logged_in: bool,
    user_name: String,
    user_uin: String,
    user_avatar: Option<String>,

    // Login screen state
    login_in_progress: bool,
    login_status_msg: String,

    // QR state
    qr_texture: Option<TextureHandle>,
    qr_status: String,
    /// One-shot: maximize the window on the first frame.
    startup_maximized: bool,
    /// When the shown QR stops being valid (from `qr_timeout`); drives the countdown + refresh.
    qr_expires_at: Option<std::time::Instant>,
    /// The QR was scanned and we wait for "Đăng nhập" on the phone (countdown paused).
    qr_scanned: bool,
    qr_quick_failures: u32,
    qr_last_auto_refresh: Option<std::time::Instant>,
    /// "Điện thoại báo không kết nối được máy chủ?" help expanded.
    qr_help_open: bool,

    // Chat screen state
    threads: Vec<Thread>,
    /// Event ledger for reaction counts (see `reactions::ReactionInbox`).
    reaction_inbox: crate::reactions::ReactionInbox,
    selected_thread_index: usize,
    thread_filter: ThreadFilter,
    search_query: String,
    input_message: String,
    status_msg: String,

    // Reply / forward state
    replying_to: Option<ChatMessage>,
    forward_msg: Option<ChatMessage>,
    forward_filter: String,
    /// Share dialog: picked targets (id, is_group, name), active tab, optional note.
    forward_selected: Vec<(String, bool, String)>,
    forward_tab: u8,
    forward_note: String,
    forward_focus_pending: bool,
    /// Extra messages shared together with `forward_msg` (multi-select "Chia sẻ").
    forward_more: Vec<ChatMessage>,
    /// Multi-select mode: (thread id, selected message keys in selection order).
    multi_select: Option<(String, Vec<String>)>,
    /// Message shown in the "Xem chi tiết" dialog.
    message_details: Option<ChatMessage>,
    /// Share dialog "Phân loại" filter: selected label ids and dropdown state.
    forward_label_filter: Vec<i64>,
    forward_label_menu_open: bool,
    /// Conversation labels from the account (fetched on demand).
    conv_labels: Vec<crate::chat::ConvLabel>,
    conv_labels_loading: bool,
    /// Sidebar "Phân loại" filter (label ids) and its dropdown.
    sidebar_label_filter: Vec<i64>,
    sidebar_label_menu_open: bool,
    /// (thread id, message id) whose reaction list is open.
    reactions_dialog: Option<(String, String)>,
    /// Selected reaction type tab in that dialog (None = all).
    reactions_tab: Option<i32>,
    filter_starred_only: bool,
    pub(crate) send_hd_original: bool,
    pub(crate) typing_map: HashMap<String, (String, std::time::Instant)>,
    pub(crate) last_typing_ping_at: std::time::Instant,
    active_call: Option<ActiveCallOverlay>,
    image_viewer: Option<ImageViewerModal>,
    video_player: Option<VideoPlayerModal>,

    info_drawer_open: bool,
    profile_menu_open: bool,
    profile_menu_opened_this_frame: bool,
    profile_menu_anchor_rect: Option<Rect>,
    profile_menu_anchor_bottom: bool,
    /// "Xoá dữ liệu tin nhắn cục bộ" is pending confirmation (#21).
    wipe_confirm_open: bool,
    toast_notice: Option<(String, std::time::Instant)>,
    phone_modal_open: bool,
    phone_modal_input: String,
    phone_lookup_loading: bool,
    phone_lookup_result: Option<crate::chat::PhoneLookupResult>,
    phone_lookup_error: Option<String>,
    in_chat_search_open: bool,
    in_chat_search_query: String,
    in_chat_search_focus_pending: bool,
    /// When false (default), in-chat search jumps to matches inside the full timeline; when true, filters to matching messages only.
    in_chat_search_filter_mode: bool,
    in_chat_search_cursor: usize,
    in_chat_search_last_query: String,
    media_archive_tab: MediaArchiveTab,
    media_archive_filter: String,
    history_auto_load_inflight: Option<(String, usize)>,
    history_prepend_anchor: Option<(String, String)>,
    // Sticker picker & image cache state
    sticker_picker_open: bool,
    sticker_tab: StickerTab,
    sticker_textures: media_cache::TextureCache,
    loading_stickers: media_cache::PendingImages,
    media_minimized_at: Option<std::time::Instant>,
    media_minimized_trimmed: bool,
    media_hidden: bool,
    emoji_textures: HashMap<String, TextureHandle>,
    app_logo_texture: Option<TextureHandle>,
    sticker_store_packs: Vec<crate::chat::StickerPackInfo>,
    sticker_store_loading: bool,
    sticker_store_filter: String,
    sticker_pack_items: HashMap<u64, Vec<crate::chat::StickerItem>>,
    loading_sticker_packs: HashSet<u64>,
    pinned_sticker_packs: Vec<(u64, String)>,
    sticker_search_query: String,
    sticker_search_results: Vec<crate::chat::StickerItem>,
    sticker_search_loading: bool,
    last_sticker_search_dispatched: String,
    last_sticker_search_edit_at: std::time::Instant,
    sticker_suggest_keywords: HashSet<String>,
    composer_sticker_cache: HashMap<String, Vec<crate::chat::StickerItem>>,
    composer_sticker_loading: HashSet<String>,
    dismissed_sticker_suggest_for: String,
    last_composer_text: String,
    last_composer_edit_at: std::time::Instant,
    composer_sticker_selected: Option<usize>,
    composer_mention_selected: usize,
    composer_quick_message_selected: usize,
    quick_message_last_query: String,
    quick_message_dismissed_for: Option<String>,
    dismissed_mention_suggest_for: String,
    /// Members picked from the @ popover for the current draft; sent as Zalo tags.
    composer_mentions: Vec<crate::chat::MentionPick>,
    /// `@Sender` tag auto-inserted when entering reply mode; removed again on cancel.
    reply_auto_mention: Option<crate::chat::MentionPick>,
    /// Query the @ popover selection belongs to; a different query resets it to 0.
    mention_last_query: String,
    /// Last time the @ popover re-requested an empty group member list (retry throttle).
    mention_member_retry_at: HashMap<String, std::time::Instant>,
    composer_focus_pending: bool,
    pending_clipboard_image: Option<(std::path::PathBuf, u32, u32, TextureHandle)>,
    /// Files dropped on the composer zone, shown as a preview strip until sent or removed.
    pending_drop_files: Vec<workspace::PendingDropFile>,
    /// Height of the banners + composer below the message list, measured last frame.
    chat_bottom_stack_h: f32,
    /// Composer `@gif` command state (re-notes/39).
    gif_results: Vec<crate::chat::GifItem>,
    personal_gifs: Vec<crate::personal_gifs::PersonalGif>,
    personal_gif_mode: bool,
    personal_gifs_loading: bool,
    personal_gif_visible: usize,
    gif_seq: u64,
    gif_loading: bool,
    gif_error: Option<String>,
    gif_selected: usize,
    /// Query last sent to the worker, and when the typed query last changed (debounce).
    gif_query_sent: Option<String>,
    gif_query_seen: String,
    gif_query_changed_at: std::time::Instant,
    /// Composer text for which the user closed the GIF popover with Esc.
    gif_dismissed_for: Option<String>,
    /// Scroll the keyboard-selected GIF into view on the next frame.
    gif_scroll_pending: bool,
    /// Off-thread size + thumbnail results for `pending_drop_files`.
    drop_thumb_tx: std::sync::mpsc::Sender<workspace::DropThumb>,
    drop_thumb_rx: std::sync::mpsc::Receiver<workspace::DropThumb>,
    /// Zone under the cursor on the last drag-hover frame (fallback when no position is known).
    drop_zone_last: Option<workspace::DropZone>,
    unread_counts: HashMap<String, usize>,
    unread_since_ms: i64,
    hidden_chat: hidden_chat::Access,
    link_metadata_cache: HashMap<String, crate::chat::LinkMetadata>,
    loading_link_previews: HashSet<String>,
    dismissed_link_preview_for: String,
    friend_status_map: HashMap<String, crate::chat::FriendshipStatus>,
    checking_friend_status: HashSet<String>,
    group_members_map: HashMap<String, Vec<crate::chat::SidebarMember>>,
    fetching_group_members: HashSet<String>,
    group_member_search: String,
    group_members_expanded: bool,
    business_menu_open: bool,
    user_online_map: HashMap<String, (bool, String)>,
    allow_quit: bool,
    quit_pending: bool,
    #[cfg(target_os = "windows")]
    capture_affinity_applied: Option<bool>,
    /// Tray icon handle; dropping it removes the icon.
    _tray: Option<tray::Tray>,
    settings_modal_open: bool,
    settings_tab: SettingsTab,
    quick_message_manager_open: bool,
    quick_message_search: String,
    quick_message_editor: Option<QuickMessageEditor>,
    quick_message_delete_confirm: Option<usize>,
    quick_message_image_request_id: u64,
    notification_authorization: crate::native_notifications::AuthorizationState,
    /// The one-shot macOS permission request at startup has been dispatched.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    startup_notification_request_sent: bool,
    settings: AppSettings,
    settings_blur_tex: Option<TextureHandle>,
    settings_blur_req_at: Option<std::time::Instant>,
    update_checking: bool,
    update_downloading: bool,
    update_progress: Option<(u64, u64)>,
    update_status: String,
    update_info: Option<UpdateCheckResult>,
    update_modal_open: bool,
    update_banner_dismissed: bool,
    last_notified_update_version: Option<String>,
    dev_mode: bool,
    dev_panel_open: bool,
    dev_tab: DevTab,
    selected_log: Option<LogEntry>,
    scanner_findings: Vec<ScanFinding>,
    conversation_sidebar_width: f32,
    contacts_view_open: bool,
    contacts_sub_tab: ContactsSubTab,
    contacts_search_query: String,
    schedule_modal_open: bool,
    schedule_time: Option<schedule_picker::ScheduleTime>,
    schedule_text: String,
    schedule_editing_id: Option<i64>,
    scheduled_items: Vec<crate::scheduler::ScheduledMessage>,
    phone_sync_progress: f32,
    phone_sync_status: String,
    last_typing_sent_at: Option<(String, std::time::Instant)>,
    last_synced_icon_unread: Option<usize>,

    // Background channels
    event_rx: Receiver<GuiEvent>,
    pending_gui_event: Option<GuiEvent>,
    appearance_save_pending: bool,
    #[allow(dead_code)]
    event_tx: Sender<GuiEvent>,
    /// (thread id, number of newest bubbles rendered) — see `CHAT_RENDER_STEP`.
    chat_render_window: (String, usize),
    chat_reading_history: bool,
    quote_jump: Option<QuoteJump>,
    ime_active: bool,
    ime_just_committed: bool,
    history_reached_start: HashSet<String>,
    force_scroll_to_bottom: bool,
    member_lookup_cache: Option<MemberLookupCache>,
    thread_state_sync: thread_state::ThreadStateSync,
    thread_events_in_progress: bool,
    thread_persist_pending: Option<ThreadPersistScope>,
    pending_catch_up: rush::CatchUp,
    thread_persist_ready: bool,
    thread_persist_epoch: u64,
    #[cfg(test)]
    test_thread_writes: Vec<WorkerCmd>,
    #[cfg(test)]
    test_media_commands: Vec<WorkerCmd>,
    history_pages: history_pages::HistoryPages,
    shared_archive_cache: Option<(String, usize, std::rc::Rc<workspace::SharedArchive>)>,
}

enum ThreadPersistScope {
    All,
    Changed(HashMap<String, HashSet<String>>),
}

// Only fields that a message merge can change. Avoid copying member lists,
// unread ID sets or history to detect a duplicate poll.
#[derive(PartialEq, Eq)]
struct MergeMetadata {
    name: String,
    avatar: Option<String>,
    preview: String,
    time: String,
    group: bool,
    posting_restricted: Option<bool>,
    pinned: bool,
    hidden: bool,
    muted: bool,
    unread_muted: bool,
    muted_until: Option<i64>,
    seen: Option<String>,
}

impl From<&Thread> for MergeMetadata {
    fn from(t: &Thread) -> Self {
        Self {
            name: t.name.clone(),
            avatar: t.avatar.clone(),
            preview: t.preview.clone(),
            time: t.time.clone(),
            group: t.is_group,
            posting_restricted: t.presentation.posting_restricted,
            pinned: t.presentation.pinned,
            hidden: t.presentation.hidden,
            muted: t.presentation.muted,
            unread_muted: t.unread.muted,
            muted_until: t.unread.muted_until,
            seen: t.unread.last_seen_id.clone(),
        }
    }
}

impl ThreadPersistScope {
    fn into_snapshot(self, threads: &[Thread]) -> (Vec<Thread>, Option<Vec<Thread>>) {
        match self {
            Self::All => (threads.to_vec(), None),
            Self::Changed(ids) => {
                let changed = threads.iter().filter_map(|thread| {
                    let rows = ids.get(&thread.id)?;
                    Some(Thread {
                        id: thread.id.clone(),
                        name: thread.name.clone(),
                        is_group: thread.is_group,
                        unread: crate::unread::UnreadState {
                            last_seen_id: thread.unread.last_seen_id.clone(),
                            ..Default::default()
                        },
                        messages: thread.messages.iter()
                            .filter(|message| rows.contains(&message.id))
                            .cloned()
                            .collect(),
                        ..Default::default()
                    })
                }).collect();
                (changed, Some(crate::chat::startup_thread_snapshot(threads)))
            }
        }
    }
}

fn count_merge(counts: crate::chat::MergeCounts, realtime: bool) {
    if !rush::enabled() { return; }
    rush::add(Metric::IgnoredRows, counts.ignored);
    if realtime {
        rush::add(Metric::LiveInsertedRows, counts.inserted);
        rush::add(Metric::LiveIncomingRows, counts.incoming);
        rush::add(Metric::LiveReplayRows, counts.replayed);
        rush::add(Metric::LiveChangedRows, counts.changed);
    } else {
        rush::add(Metric::HistoryInsertedRows, counts.inserted);
        rush::add(Metric::HistoryReplayRows, counts.replayed);
        rush::add(Metric::HistoryChangedRows, counts.changed);
    }
}

/// Coalesced deltas can contain the same row twice before the first unread count.
fn merge_new_thread(thread: &mut Thread, realtime: bool) {
    if thread.messages.len() > 1 {
        let rows = Thread { messages: std::mem::take(&mut thread.messages), ..Default::default() };
        count_merge(crate::chat::merge_thread_into_tracking(thread, rows, false, None, |_| {}), realtime);
    } else if let Some(row) = thread.messages.first() {
        let mut counts = crate::chat::MergeCounts::default();
        if row.text == "sendBubbleMessage" {
            counts.ignored = 1;
            thread.messages.clear();
        } else {
            counts.inserted = 1;
            counts.incoming = u64::from(!row.is_outgoing);
        }
        count_merge(counts, realtime);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum DevTab {
    Logs,
    Scanner,
    CryptoState,
}

/// Every user-visible string in `threads` (names + message bodies), for font coverage checks.
fn thread_texts(threads: &[Thread]) -> impl Iterator<Item = &str> {
    threads.iter().flat_map(|t| {
        std::iter::once(t.name.as_str()).chain(t.messages.iter().map(|m| m.text.as_str()))
    })
}

impl ZaloGuiApp {
    fn open_video_tools_setup(&mut self) {
        self.settings_modal_open = true;
        self.settings_tab = SettingsTab::General;
        self.install_video_tools();
        self.show_toast("Đang chuẩn bị công cụ gọi video. Cài xong, bạn có thể gọi lại ngay.");
    }

    fn install_video_tools(&mut self) {
        if self.video_tools_busy {
            return;
        }
        let sent = WORKER_TX
            .get()
            .is_some_and(|tx| tx.send(WorkerCmd::InstallVideoTools).is_ok());
        if sent {
            self.video_tools_busy = true;
            self.video_tools_progress = 0.02;
            self.video_tools_status = "Đang chuẩn bị cài công cụ gọi video…".into();
        } else {
            self.show_toast("Tác vụ nền chưa sẵn sàng. Hãy thử lại.");
        }
    }

    fn set_theme(&mut self, dark: bool) {
        self.dark_mode = dark;
        self.settings.theme_mode = if dark { "dark" } else { "light" }.into();
        self.theme_dirty = true;
        if !self.settings.save() {
            self.show_toast("Không thể lưu giao diện: tác vụ nền chưa sẵn sàng.");
        }
    }

    fn start_phone_sync(&mut self) {
        let Some(platform) = self.settings.phone_sync_platform else {
            self.settings_modal_open = true;
            self.settings_tab = SettingsTab::Sync;
            self.phone_sync_status = "Chọn Android hoặc iPhone trước khi đồng bộ.".into();
            self.show_toast(self.phone_sync_status.clone());
            return;
        };
        if crate::history_sync::PHONE_SYNC_RUNNING.load(std::sync::atomic::Ordering::Relaxed) {
            self.show_toast("Đang đồng bộ tin nhắn, vui lòng chờ…");
            return;
        }
        let sent = WORKER_TX.get().is_some_and(|tx| {
            tx.send(WorkerCmd::SyncPhoneMessages {
                threads: self.threads.clone(),
                platform,
            })
            .is_ok()
        });
        if sent {
            self.phone_sync_progress = 0.05;
            self.phone_sync_status = "Đang chuẩn bị đồng bộ điện thoại…".into();
            self.status_msg = self.phone_sync_status.clone();
            self.show_toast(self.phone_sync_status.clone());
        } else {
            self.show_toast("Không thể bắt đầu đồng bộ: tác vụ nền chưa sẵn sàng.");
        }
    }

    pub fn new(
        cc: &eframe::CreationContext<'_>,
        session: Session,
        dev_mode: bool,
        initial_threads: Vec<Thread>,
    ) -> Self {
        Self::new_with_worker(cc, session, dev_mode, initial_threads, true)
    }

    fn new_with_worker(
        cc: &eframe::CreationContext<'_>,
        session: Session,
        dev_mode: bool,
        initial_threads: Vec<Thread>,
        start_worker: bool,
    ) -> Self {
        #[cfg(target_os = "windows")]
        tray::register_restore_context(cc);
        Self::new_with_ctx(
            &cc.egui_ctx,
            session,
            dev_mode,
            initial_threads,
            start_worker,
        )
    }

    #[cfg(test)]
    pub(super) fn test_stub(ctx: &egui::Context) -> Self {
        Self::new_with_ctx(
            ctx,
            Session::new(false, false, false).expect("test session"),
            false,
            Vec::new(),
            false,
        )
    }

    fn new_with_ctx(
        egui_ctx: &egui::Context,
        mut session: Session,
        dev_mode: bool,
        initial_threads: Vec<Thread>,
        start_worker: bool,
    ) -> Self {
        setup_custom_fonts(egui_ctx);
        let isolated_test = cfg!(test) && !start_worker;
        let mut loaded_settings = if isolated_test {
            AppSettings::default()
        } else {
            AppSettings::load()
        };
        let appearance_save_pending = loaded_settings.migrate_appearance();
        egui_ctx.set_zoom_factor(0.9);
        if session.proxy_url.is_none() && !loaded_settings.proxy_url.trim().is_empty() {
            let _ = session.set_proxy(Some(&loaded_settings.proxy_url));
        } else if let Some(ref p) = session.proxy_url {
            if loaded_settings.proxy_url.trim().is_empty() {
                loaded_settings.proxy_url = p.clone();
            }
        }
        crate::media::set_selected_mic_device(&loaded_settings.selected_mic_device);
        crate::media::set_selected_camera_device(&loaded_settings.selected_camera_device);
        crate::media::set_mic_gain_percent(loaded_settings.mic_gain_percent);
        crate::session::set_privacy_blocker(
            loaded_settings.block_typing,
            loaded_settings.block_delivered,
            loaded_settings.block_seen,
        );
        let dark_mode = loaded_settings.theme_mode != "light";
        let (drop_thumb_tx, drop_thumb_rx) = std::sync::mpsc::channel();
        let cached_palette =
            ThemePalette::load_with_custom_override(dark_mode).with_neon(loaded_settings.neon);
        cached_palette.apply_to_ctx(egui_ctx);

        let (tx, rx) = channel();

        // A session the server already refused is not "logged in": jump straight to the
        // login prompt instead of re-testing it (#21).
        let is_logged_in = session.login.is_some() && !session.is_expired_marked();
        let (user_name, user_uin, user_avatar) = session
            .login
            .as_ref()
            .map(|l| {
                (
                    l.display_name.clone(),
                    l.uin.clone(),
                    if l.avatar.is_empty() {
                        None
                    } else {
                        Some(l.avatar.clone())
                    },
                )
            })
            .unwrap_or_default();

        // main() already read threads_cache.json and hydrated it from SQLite; reading, merging,
        // hydrating and rewriting the cache again here doubled startup I/O.
        let mut threads = initial_threads;
        if let Some(li) = session.login.as_ref() {
            if !li.send2me_id.is_empty() {
                for t in threads.iter_mut() {
                    if !t.is_group && t.name.contains("Cloud của tôi") {
                        t.id = li.send2me_id.clone();
                    }
                }
            }
        }
        let now_ts = crate::login::unix_now() as i64;
        for t in threads.iter_mut() {
            incoming::mark_own_messages(t, &user_uin);
            if let Some(&until) = loaded_settings.muted_threads.get(&t.id) {
                if until == -1 || until > now_ts {
                    t.presentation.muted = true;
                    t.unread.muted = true;
                    t.unread.muted_until = (until > 0).then_some(until);
                }
            } else if t.unread.is_muted() {
                t.presentation.muted = true;
            }
        }
        crate::chat::deduplicate_threads(&mut threads, None);

        let selected_thread_index = threads
            .iter()
            .enumerate()
            .max_by_key(|(_, t)| t.messages.last().map(|m| m.ts).unwrap_or(0))
            .map(|(idx, _)| idx)
            .unwrap_or(0);

        let app = Self {
            #[cfg(target_os = "windows")]
            app_lock: app_lock_ui::State::start(egui_ctx.clone()),
            productivity: Default::default(),
            saved_accounts_owner: None,
            saved_accounts_pending: false,
            saved_accounts: Vec::new(),
            doc_preview: Default::default(),
            pending_attachment_downloads: HashSet::new(),
            contact_card_picker: None,
            voice: Default::default(),
            video_tools_status: "Đang kiểm tra công cụ gọi video…".into(),
            video_tools_progress: 0.0,
            video_tools_busy: false,
            dark_mode,
            cached_palette,
            neon_editor: None,
            keyboard_editor: None,
            telex_state: Default::default(),
            own_profile: Default::default(),
            group_poll: Default::default(),
            theme_dirty: false,
            is_logged_in,
            user_name,
            user_uin,
            user_avatar,
            login_in_progress: false,
            login_status_msg: String::new(),
            qr_texture: None,
            qr_status: "Đang tạo mã QR đăng nhập…".into(),
            startup_maximized: false,
            qr_expires_at: None,
            qr_scanned: false,
            qr_quick_failures: 0,
            qr_last_auto_refresh: None,
            qr_help_open: false,
            threads,
            reaction_inbox: crate::reactions::ReactionInbox::default(),

            selected_thread_index,
            thread_filter: ThreadFilter::All,
            search_query: String::new(),
            input_message: String::new(),
            replying_to: None,
            forward_msg: None,
            forward_filter: String::new(),
            forward_selected: Vec::new(),
            forward_tab: 0,
            forward_note: String::new(),
            forward_focus_pending: false,
            forward_more: Vec::new(),
            multi_select: None,
            message_details: None,
            forward_label_filter: Vec::new(),
            forward_label_menu_open: false,
            conv_labels: Vec::new(),
            conv_labels_loading: false,
            sidebar_label_filter: Vec::new(),
            sidebar_label_menu_open: false,
            reactions_dialog: None,
            reactions_tab: None,
            filter_starred_only: false,
            send_hd_original: true,
            typing_map: HashMap::new(),
            last_typing_ping_at: std::time::Instant::now(),
            active_call: None,
            image_viewer: None,
            video_player: None,
            status_msg: "Trực tuyến · Sẵn sàng".into(),
            info_drawer_open: loaded_settings.info_drawer_open,
            profile_menu_open: false,
            profile_menu_opened_this_frame: false,
            profile_menu_anchor_rect: None,
            profile_menu_anchor_bottom: false,
            wipe_confirm_open: false,
            toast_notice: None,
            phone_modal_open: false,
            phone_modal_input: String::new(),
            phone_lookup_loading: false,
            phone_lookup_result: None,
            phone_lookup_error: None,
            in_chat_search_open: false,
            in_chat_search_query: String::new(),
            in_chat_search_focus_pending: false,
            in_chat_search_filter_mode: false,
            in_chat_search_cursor: 0,
            in_chat_search_last_query: String::new(),
            media_archive_tab: MediaArchiveTab::Media,
            media_archive_filter: String::new(),
            history_auto_load_inflight: None,
            history_prepend_anchor: None,
            sticker_picker_open: false,
            sticker_tab: StickerTab::Popular,
            sticker_textures: Default::default(),
            loading_stickers: Default::default(),
            media_minimized_at: None,
            media_minimized_trimmed: false,
            media_hidden: false,
            emoji_textures: load_default_emoji_textures(egui_ctx),
            app_logo_texture: load_app_logo_texture(egui_ctx),
            sticker_store_packs: Vec::new(),
            sticker_store_loading: false,
            sticker_store_filter: String::new(),
            sticker_pack_items: FEATURED_PACK_TABS
                .iter()
                .filter_map(|&(cid, _)| builtin_pack_stickers(cid).map(|items| (cid, items)))
                .collect(),
            loading_sticker_packs: HashSet::new(),
            pinned_sticker_packs: FEATURED_PACK_TABS
                .iter()
                .map(|&(cid, title)| (cid, title.to_string()))
                .collect(),
            sticker_search_query: String::new(),
            sticker_search_results: Vec::new(),
            sticker_search_loading: false,
            last_sticker_search_dispatched: String::new(),
            last_sticker_search_edit_at: std::time::Instant::now(),
            sticker_suggest_keywords: HashSet::new(),
            composer_sticker_cache: HashMap::new(),
            composer_sticker_loading: HashSet::new(),
            dismissed_sticker_suggest_for: String::new(),
            last_composer_text: String::new(),
            last_composer_edit_at: std::time::Instant::now(),
            composer_sticker_selected: None,
            composer_mention_selected: 0,
            composer_quick_message_selected: 0,
            quick_message_last_query: String::new(),
            quick_message_dismissed_for: None,
            dismissed_mention_suggest_for: String::new(),
            composer_mentions: Vec::new(),
            reply_auto_mention: None,
            mention_last_query: String::new(),
            mention_member_retry_at: HashMap::new(),
            composer_focus_pending: false,
            pending_clipboard_image: None,
            pending_drop_files: Vec::new(),
            chat_bottom_stack_h: 0.0,
            gif_results: Vec::new(),
            personal_gifs: Vec::new(),
            personal_gif_mode: false,
            personal_gifs_loading: false,
            personal_gif_visible: 24,
            gif_seq: 0,
            gif_loading: false,
            gif_error: None,
            gif_selected: 0,
            gif_query_sent: None,
            gif_query_seen: String::new(),
            gif_query_changed_at: std::time::Instant::now(),
            gif_dismissed_for: None,
            gif_scroll_pending: false,
            drop_thumb_tx,
            drop_thumb_rx,
            drop_zone_last: None,
            unread_counts: HashMap::new(),
            unread_since_ms: chrono::Utc::now().timestamp() * 1000,
            hidden_chat: hidden_chat::Access::default(),
            link_metadata_cache: HashMap::new(),
            loading_link_previews: HashSet::new(),
            dismissed_link_preview_for: String::new(),
            friend_status_map: HashMap::new(),
            checking_friend_status: HashSet::new(),
            group_members_map: HashMap::new(),
            fetching_group_members: HashSet::new(),
            group_member_search: String::new(),
            group_members_expanded: false,
            business_menu_open: false,
            user_online_map: HashMap::new(),
            allow_quit: false,
            quit_pending: false,
            #[cfg(target_os = "windows")]
            capture_affinity_applied: None,
            _tray: tray::Tray::new(egui_ctx),
            settings_modal_open: false,
            settings_tab: SettingsTab::General,
            quick_message_manager_open: false,
            quick_message_search: String::new(),
            quick_message_editor: None,
            quick_message_delete_confirm: None,
            quick_message_image_request_id: 0,
            notification_authorization: Default::default(),
            startup_notification_request_sent: false,
            settings: loaded_settings,
            settings_blur_tex: None,
            settings_blur_req_at: None,
            update_checking: false,
            update_downloading: false,
            update_progress: None,
            update_status: String::new(),
            update_info: None,
            update_modal_open: false,
            update_banner_dismissed: false,
            last_notified_update_version: None,
            dev_mode,
            dev_panel_open: false,
            dev_tab: DevTab::Logs,
            selected_log: None,
            scanner_findings: Vec::new(),
            conversation_sidebar_width: 280.0,
            contacts_view_open: false,
            contacts_sub_tab: ContactsSubTab::Friends,
            contacts_search_query: String::new(),
            schedule_modal_open: false,
            schedule_time: None,
            schedule_text: String::new(),
            schedule_editing_id: None,
            scheduled_items: if isolated_test {
                Vec::new()
            } else {
                crate::scheduler::list_pending_scheduled("zalo_history.db", None)
                    .unwrap_or_default()
            },
            phone_sync_progress: 0.0,
            phone_sync_status: String::new(),
            last_typing_sent_at: None,
            last_synced_icon_unread: None,
            event_rx: rx,
            pending_gui_event: None,
            appearance_save_pending,
            event_tx: tx.clone(),
            chat_render_window: (String::new(), CHAT_RENDER_STEP),
            chat_reading_history: false,
            quote_jump: None,
            ime_active: false,
            ime_just_committed: false,
            history_reached_start: HashSet::new(),
            force_scroll_to_bottom: false,
            member_lookup_cache: None,
            thread_state_sync: Default::default(),
            thread_events_in_progress: false,
            thread_persist_pending: None,
            pending_catch_up: rush::CatchUp::default(),
            thread_persist_ready: false,
            thread_persist_epoch: 0,
            #[cfg(test)]
            test_thread_writes: Vec::new(),
            #[cfg(test)]
            test_media_commands: Vec::new(),
            history_pages: Default::default(),
            shared_archive_cache: None,
        };
        let mut app = app;
        let _ = app.reload_custom_sticker_packs();

        // Clean up any leftover `.old` executable from a previous in-place self-update
        if let Ok(exe_path) = std::env::current_exe() {
            let old_path = exe_path.with_extension("exe.old");
            let _ = std::fs::remove_file(&old_path);
            let old_unix = exe_path.with_extension("old");
            let _ = std::fs::remove_file(&old_unix);
        }

        app.publish_known_threads();
        if start_worker {
            spawn_session_worker(
                session,
                GuiTx {
                    tx,
                    ctx: egui_ctx.clone(),
                },
                egui_ctx.clone(),
            );
        }
        ensure_cjk_font(egui_ctx, thread_texts(&app.threads));

        if let Some(wtx) = WORKER_TX.get().filter(|_| start_worker) {
            if is_logged_in {
                let _ = wtx.send(WorkerCmd::RefreshThreads);
            } else {
                let _ = wtx.send(WorkerCmd::RequestQr);
            }
            #[cfg(not(target_os = "windows"))]
            let _ = wtx.send(WorkerCmd::CheckForUpdates { silent: true });
            if app.is_logged_in {
                app.conv_labels_loading = true;
                let _ = wtx.send(WorkerCmd::FetchConvLabels);
            }
        }
        app
    }

    fn palette(&self) -> ThemePalette {
        let mut palette = self.cached_palette;
        palette.neon = self
            .neon_editor
            .as_ref()
            .filter(|_| {
                self.settings_modal_open && matches!(self.settings_tab, SettingsTab::Appearance)
            })
            .map(|e| e.draft)
            .unwrap_or(self.settings.neon);
        if palette.neon == self.cached_palette.neon {
            palette
        } else {
            palette.with_neon(palette.neon)
        }
    }

    pub(super) fn reload_custom_sticker_packs(&mut self) -> usize {
        let packs = load_custom_sticker_packs();
        let count = packs.len();
        for p in packs {
            if !self
                .pinned_sticker_packs
                .iter()
                .any(|(cid, _)| *cid == p.cate_id)
            {
                self.pinned_sticker_packs.push((p.cate_id, p.name.clone()));
            }
            if let Some(items) = builtin_pack_stickers(p.cate_id) {
                self.sticker_pack_items.insert(p.cate_id, items);
            }
        }
        count
    }

    pub(super) fn refresh_scheduled_items(&mut self) {
        self.scheduled_items =
            crate::scheduler::list_pending_scheduled("zalo_history.db", None).unwrap_or_default();
    }

    /// Hand the worker's poll timer the thread ids/names it maps incoming messages onto.
    fn publish_known_threads(&self) {
        if let Ok(mut known) = KNOWN_THREADS.lock() {
            *known = self
                .threads
                .iter()
                .map(|t| (t.id.clone(), t.name.clone(), t.is_group))
                .collect();
        }
    }

    /// Re-read the pinned board of the open thread, throttled.
    ///
    /// Parked for now: `friendboard/list` rejects the request shapes we can build (error 114), so
    /// polling only produced a toast on every thread switch. The read-back will come from the
    /// socket control events (`pin_message` / `unpin_topic`) instead.
    fn maybe_refresh_board_pins(&mut self) {}

    fn persist_threads_async(&mut self) {
        self.queue_thread_persist(ThreadPersistScope::All);
    }

    fn queue_thread_persist(&mut self, scope: ThreadPersistScope) {
        if self.shared_archive_cache.as_ref().is_some_and(|(id, _, _)| match &scope {
            ThreadPersistScope::All => true,
            ThreadPersistScope::Changed(rows) => rows.contains_key(id),
        }) {
            self.shared_archive_cache = None;
        }
        self.member_lookup_cache = None;
        self.thread_persist_pending = Some(match (self.thread_persist_pending.take(), scope) {
            (Some(ThreadPersistScope::All), _) | (_, ThreadPersistScope::All) => {
                ThreadPersistScope::All
            }
            (Some(ThreadPersistScope::Changed(mut pending)), ThreadPersistScope::Changed(changed)) => {
                for (id, rows) in changed {
                    pending.entry(id).or_default().extend(rows);
                }
                ThreadPersistScope::Changed(pending)
            }
            (None, scope) => scope,
        });
        if !self.thread_events_in_progress {
            self.flush_thread_persist();
        }
    }

    fn flush_thread_persist(&mut self) {
        let Some(pending) = self.thread_persist_pending.take() else {
            return;
        };
        self.publish_known_threads();
        let scope = if self.thread_persist_ready {
            pending
        } else {
            ThreadPersistScope::All
        };
        let start = rush::timer();
        let (threads, startup_cache) = scope.into_snapshot(&self.threads);
        let mut probe = rush::PendingWrite::queued(start, &threads, startup_cache.as_deref());
        let marker = std::mem::take(&mut self.pending_catch_up);
        if let Some(probe) = &mut probe {
            probe.catch_up = marker;
        }
        let cmd = WorkerCmd::PersistThreads {
            probe,
            owner_uid: self.user_uin.clone(),
            epoch: self.thread_persist_epoch,
            write: self.history_pages.queued_write(),
            threads,
            startup_cache,
        };
        #[cfg(test)]
        self.test_thread_writes.push(cmd);
        #[cfg(not(test))]
        if !WORKER_TX.get().is_some_and(|tx| tx.send(cmd).is_ok()) {
            self.thread_persist_ready = false;
            self.status_msg = "Không thể lưu lịch sử trên máy.".into();
        }
    }

    fn apply_sent_message(&mut self, thread_id: String, message: ChatMessage) {
        let Some(thread) = self.threads.iter_mut().find(|t| t.id == thread_id) else {
            return;
        };
        let mut rows = HashSet::new();
        let preview = thread.preview.clone();
        let time = thread.time.clone();
        let stable = crate::chat::merge_sent_message_tracking(thread, message, &mut rows);
        if !self.thread_persist_ready || stable.is_none() || thread_id.is_empty() || thread_id == "0" {
            self.persist_threads_async();
        } else if !rows.is_empty() || preview != thread.preview || time != thread.time {
            self.queue_thread_persist(ThreadPersistScope::Changed(HashMap::from([(thread_id, rows)])));
        }
    }

    fn replay_reactions(&mut self, changed: &mut HashMap<String, HashSet<String>>) {
        if self.reaction_inbox.is_empty() {
            return;
        }
        for thread in &mut self.threads {
            self.reaction_inbox.apply_tracking(&mut thread.messages, |id| {
                changed.entry(thread.id.clone()).or_default().insert(id.to_owned());
            });
        }
    }

    fn group_members(&self, thread_id: &str) -> &[crate::chat::SidebarMember] {
        self.group_members_map.get(thread_id)
            .filter(|members| !members.is_empty())
            .or_else(|| self.threads.get(self.selected_thread_index)
                .filter(|thread| thread.id == thread_id)
                .map(|thread| &thread.presentation.members))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    fn fetch_group_members_once(&mut self, thread_id: &str) {
        if self.fetching_group_members.contains(thread_id) {
            return;
        }
        if WORKER_TX.get().is_some_and(|tx| tx.send(WorkerCmd::FetchGroupMembers {
            group_id: thread_id.to_owned(),
        }).is_ok()) {
            self.fetching_group_members.insert(thread_id.to_owned());
        }
    }

    fn cached_group_member_maps(&mut self, thread_id: &str) -> std::rc::Rc<MemberLookupMaps> {
        if let Some(cache) = &self.member_lookup_cache {
            if cache.thread_id == thread_id {
                return std::rc::Rc::clone(&cache.maps);
            }
        }
        let mut avas = HashMap::new();
        let mut names = HashMap::new();
        for th in self.threads.iter().filter(|th| !th.is_group) {
            if let Some(ref ava) = th.avatar {
                if !ava.is_empty() {
                    avas.insert(th.id.clone(), ava.clone());
                    avas.insert(th.name.clone(), ava.clone());
                }
            }
            names.insert(th.id.clone(), th.name.clone());
        }
        for m in self.group_members(thread_id) {
            if let Some(ref ava) = m.avatar {
                if !ava.is_empty() {
                    avas.insert(m.id.clone(), ava.clone());
                    avas.insert(m.name.clone(), ava.clone());
                }
            }
            if !m.name.is_empty() {
                names.insert(m.id.clone(), m.name.clone());
            }
        }
        let maps = std::rc::Rc::new(MemberLookupMaps {
            avatar_by_key: avas,
            name_by_uid: names,
        });
        self.member_lookup_cache = Some(MemberLookupCache {
            thread_id: thread_id.to_owned(),
            maps: std::rc::Rc::clone(&maps),
        });
        maps
    }

    fn check_events(&mut self, ctx: &egui::Context) {
        self.thread_events_in_progress = true;
        let mut image_uploads = 0;
        let mut avatar_uploads = 0;
        let event_frame_start = std::time::Instant::now();
        let mut deferred = self.pending_gui_event.take();
        while let Some(event) = deferred.take().or_else(|| self.event_rx.try_recv().ok()) {
            match event {
                GuiEvent::LocalHistoryPageLoaded { owner_uid, request, thread_id, messages } => {
                    self.finish_local_history(ctx, &owner_uid, request, &thread_id, messages);
                }
                GuiEvent::ReleasedHistorySearchLoaded { owner_uid, token, hits } => {
                    if owner_uid == self.user_uin {
                        self.history_pages.finish_search(token, hits);
                    }
                }
                GuiEvent::ThreadPersistenceFinished { owner_uid, epoch, write, complete, saved } => {
                    if owner_uid == self.user_uin && epoch == self.thread_persist_epoch {
                        if !saved {
                            self.thread_persist_ready = false;
                            self.status_msg = "Không thể lưu lịch sử trên máy.".into();
                        } else if complete {
                            self.thread_persist_ready = true;
                        }
                        self.history_pages.acknowledge(write, saved && self.thread_persist_ready);
                    }
                }
                GuiEvent::AppQuitPrepared(saved) => {
                    self.quit_pending = false;
                    if saved {
                        if self.is_logged_in {
                            self.request_local_quit(ctx);
                            continue;
                        }
                        std::process::exit(0);
                    }
                    self.allow_quit = false;
                    self.show_toast("Không lưu được cài đặt. Hãy thử thoát lại.");
                }
                GuiEvent::VoiceProgress {
                    account,
                    generation,
                    seconds,
                    peak,
                    encoding,
                } => {
                    if self.is_logged_in
                        && account == self.user_uin
                        && generation == self.voice.generation
                    {
                        self.voice.recording = !encoding;
                        self.voice.seconds = seconds;
                        self.voice.peak = peak;
                    }
                }
                GuiEvent::VoiceFinished {
                    account,
                    generation,
                    thread,
                    result,
                } => {
                    if self.is_logged_in
                        && account == self.user_uin
                        && generation == self.voice.generation
                    {
                        self.voice.busy = false;
                        self.voice.recording = false;
                        match result {
                            Ok(message) => {
                                if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread) {
                                    t.preview = message.text.clone();
                                    merge_sent_message(t, message);
                                }
                                self.persist_threads_async();
                                self.show_toast("Đã gửi ghi âm.");
                            }
                            Err(error) => self.show_toast(error),
                        }
                    }
                }
                GuiEvent::VoicePlaybackFinished { message: _, error } => {
                    if let Some(error) = error {
                        self.show_toast(error);
                    }
                }
                GuiEvent::ContactCardSent {
                    account,
                    thread,
                    result,
                } => {
                    if self.is_logged_in && account == self.user_uin {
                        self.finish_contact_card(&thread, result);
                    }
                }
                GuiEvent::DocPreview {
                    account,
                    generation,
                    result,
                } => {
                    if account == self.user_uin && generation == self.doc_preview.generation {
                        self.doc_preview.loading = false;
                        match result {
                            Ok(text) => self.doc_preview.text = text,
                            Err(error) => self.doc_preview.error = Some(error),
                        }
                    }
                }
                GuiEvent::Productivity { account, update } => self.local_update(account, update),
                GuiEvent::CatalogImagePicked {
                    account,
                    request_id,
                    result,
                } => {
                    self.local_image_picked(ctx, account, request_id, result);
                }
                GuiEvent::CatalogImagePreview {
                    account,
                    path,
                    result,
                } => {
                    self.local_image_preview(ctx, account, path, result);
                }
                GuiEvent::NotificationAuthorization { request_id, result } => {
                    self.notification_authorization.finish(request_id, result);
                }
                GuiEvent::QrReady { qr_image, qr_login } => {
                    self.qr_texture =
                        Some(ctx.load_texture("qr_code_tex", qr_image, TextureOptions::NEAREST));
                    self.qr_status = "Mở ứng dụng Zalo trên điện thoại và quét mã QR".into();
                    self.login_in_progress = false;
                    // Zalo states the lifetime (`qr_timeout`, usually 180 s); refresh a little
                    // before the server drops it, like Zalo PC does.
                    let life = qr_login.qr_timeout.clamp(30, 600).saturating_sub(5);
                    self.qr_expires_at =
                        Some(std::time::Instant::now() + std::time::Duration::from_secs(life));
                    self.qr_scanned = false;
                }
                GuiEvent::QrExpired { reason } => {
                    self.qr_expires_at = None;
                    if !self.is_logged_in {
                        // Back-to-back failures (e.g. no network) stop auto-refreshing after 3 tries.
                        let quick = self
                            .qr_last_auto_refresh
                            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(20));
                        self.qr_quick_failures = if quick { self.qr_quick_failures + 1 } else { 0 };
                        if self.qr_quick_failures < 3 {
                            self.request_new_qr("Mã QR đã hết hạn — đang lấy mã mới…");
                        } else {
                            self.qr_status = format!(
                                "Không lấy được mã QR mới ({reason}). Kiểm tra mạng rồi bấm Làm mới mã QR."
                            );
                        }
                    }
                }
                GuiEvent::QrScanned { name } => {
                    self.qr_scanned = true;
                    self.qr_status =
                        format!("Đã quét bởi {name} — Vui lòng bấm 'Đăng nhập' trên điện thoại…");
                }
                GuiEvent::LoginSuccess { name, uin, avatar } => {
                    self.reset_account_editors();
                    if self.user_uin != uin {
                        self.reset_media_account();
                        self.unread_since_ms = chrono::Utc::now().timestamp() * 1000;
                    }
                    if let Some(tx) = WORKER_TX.get() {
                        self.conv_labels_loading = true;
                        let _ = tx.send(WorkerCmd::FetchConvLabels);
                    }
                    // On session refresh under the same account, keep thread list & unread counts.
                    // Clearing + re-fetching counts all existing history as brand-new unread (#119).
                    let is_refresh = self.is_logged_in;
                    self.is_logged_in = true;
                    self.user_name = name;
                    self.user_uin = uin;
                    if avatar.is_some() {
                        self.user_avatar = avatar;
                    }
                    if !is_refresh {
                        self.threads.clear();
                        self.unread_counts.clear();
                        self.history_reached_start.clear();
                        self.selected_thread_index = 0;
                    }
                    self.login_in_progress = false;
                    self.composer_sticker_cache.retain(|_, v| !v.is_empty());
                    self.status_msg = "Trực tuyến · Đồng bộ thời gian thực".into();
                }
                GuiEvent::LoginFailed(err) => {
                    self.login_in_progress = false;
                    self.login_status_msg = format!("Lỗi đăng nhập: {err}");
                }
                GuiEvent::HiddenChatPinChecked {
                    account,
                    request,
                    result,
                } => {
                    self.complete_hidden_chat_pin(&account, request, result);
                }
                GuiEvent::DownloadDirectoryPicked(Some(path)) => {
                    self.settings.download_dir = path.display().to_string();
                    self.settings.save();
                    self.show_toast(format!(
                        "Đã chọn thư mục lưu tệp: {}",
                        self.settings.download_dir
                    ));
                }
                GuiEvent::DownloadDirectoryPicked(None) => {}
                event @ (GuiEvent::ThreadsUpdated(_)
                | GuiEvent::PolledThreads(..)
                | GuiEvent::ThreadsHydrated(_)
                | GuiEvent::HistoryPageLoaded(_)
                | GuiEvent::MessageQueuesRefreshed { .. }) => {
                    let merge_start = rush::timer();
                    let mut catch_up = rush::CatchUp::default();
                    let (updates, realtime, history_page) = match event {
                        GuiEvent::ThreadsUpdated(threads) => (
                            incoming::coalesce_tracked(threads, &self.event_rx, &mut deferred, &mut catch_up),
                            true,
                            false,
                        ),
                        GuiEvent::PolledThreads(threads, marker) => {
                            catch_up = marker;
                            (incoming::coalesce_tracked(threads, &self.event_rx, &mut deferred, &mut catch_up), true, false)
                        }
                        GuiEvent::ThreadsHydrated(threads) => (threads, false, false),
                        GuiEvent::HistoryPageLoaded(thread) => (vec![thread], false, true),
                        GuiEvent::MessageQueuesRefreshed {
                            account_uin,
                            threads,
                            catch_up: marker,
                        } => {
                            if account_uin != self.user_uin {
                                continue;
                            }
                            catch_up = marker;
                            (threads, false, false)
                        }
                        _ => unreachable!(),
                    };
                    if rush::enabled() {
                        rush::add(if realtime { Metric::LiveBatches } else if history_page {
                            Metric::PageBatches
                        } else { Metric::HydratedBatches }, 1);
                        rush::add(Metric::InputRows, rush::rows(&updates));
                    }
                    ensure_cjk_font(ctx, thread_texts(&updates));
                    if self.is_logged_in && !updates.is_empty() {
                        let prev_selected = self
                            .threads
                            .get(self.selected_thread_index)
                            .map(incoming::selection_identity);
                        let live_ids: HashSet<String> = self
                            .threads
                            .iter()
                            .chain(updates.iter())
                            .filter(|u| !u.id.is_empty() && u.id != "0")
                            .map(|u| u.id.clone())
                            .collect();
                        let update_ids: HashSet<String> = updates
                            .iter()
                            .filter(|u| !u.id.is_empty() && u.id != "0")
                            .map(|u| u.id.clone())
                            .collect();
                        let prior_thread_count = self.threads.len();
                        let can_track_rows = self.thread_persist_ready;
                        let update_count = updates.len();
                        let mut exact_matches = 0;
                        let mut changed_rows = HashMap::new();

                        let active_tid = prev_selected
                            .as_ref()
                            .map(|t| t.id.clone())
                            .unwrap_or_default();
                        let is_focused = ctx.input(|i| {
                            i.viewport().focused.unwrap_or(i.focused)
                                && !i.viewport().minimized.unwrap_or(false)
                        }) && !self.media_hidden;
                        let showing_chat = is_focused && !self.contacts_view_open;
                        let unread_since_ms = self.unread_since_ms;
                        let mut new_incoming_alert = false;

                        let now_ts = crate::login::unix_now() as i64;
                        for mut nt in updates {
                            incoming::mark_own_messages(&mut nt, &self.user_uin);
                            let incoming_hidden = self.is_thread_hidden(&nt);
                            let settings_muted_until = self
                                .settings
                                .muted_threads
                                .get(&nt.id)
                                .copied()
                                .filter(|&u| u == -1 || u > now_ts);
                            if let Some(until) = settings_muted_until {
                                nt.presentation.muted = true;
                                nt.unread.muted = true;
                                nt.unread.muted_until = (until > 0).then_some(until);
                            } else if nt.unread.is_muted() {
                                nt.presentation.muted = true;
                            }
                            if let Some(existing) = self.threads.iter_mut().find(|t| t.id == nt.id)
                            {
                                exact_matches += usize::from(!nt.id.is_empty() && nt.id != "0");
                                let is_thread_muted = settings_muted_until.is_some()
                                    || existing.presentation.muted
                                    || existing.unread.is_muted()
                                    || nt.presentation.muted
                                    || nt.unread.is_muted();
                                let old_len = existing.messages.len();
                                let timeline_matches = existing.id == self.chat_render_window.0;
                                let requested_page = history_page
                                    && self.history_auto_load_inflight.as_ref().is_some_and(
                                        |(thread, _)| thread == &existing.id,
                                    );
                                let keep_visible_rows = timeline_matches
                                    && !realtime
                                    && (requested_page || self.chat_reading_history);
                                let first_rendered = if keep_visible_rows && self.history_prepend_anchor.is_none() {
                                    existing.messages.get(old_len.saturating_sub(self.chat_render_window.1))
                                        .map(|message| message.id.clone())
                                } else {
                                    None
                                };
                                let last_seen =
                                    existing.unread.last_seen_id.clone().unwrap_or_default();
                                let hidden = incoming_hidden || existing.presentation.hidden;
                                let viewing = showing_chat
                                    && existing.id == active_tid
                                    && (!hidden || self.hidden_chat.granted);
                                let mut inc_cnt = 0;
                                let mut newest_incoming = None;
                                let mut seen_now = None;
                                let before = can_track_rows.then(|| MergeMetadata::from(&*existing));
                                let mut rows = HashSet::new();
                                let tracked_rows = can_track_rows.then_some(&mut rows);
                                let counts = crate::chat::merge_thread_into_tracking(
                                    existing,
                                    nt,
                                    true,
                                    tracked_rows,
                                    |inserted| {
                                        if !realtime || (hidden && !viewing) {
                                            return;
                                        }
                                        let unread = inserted.iter().filter(|msg| {
                                            incoming::is_new_arrival(
                                                msg,
                                                &last_seen,
                                                unread_since_ms,
                                            )
                                        });
                                        if viewing {
                                            seen_now = unread
                                                .max_by_key(|msg| {
                                                    crate::clock::normalize_ts_ms(msg.ts)
                                                })
                                                .map(|msg| msg.id.clone());
                                            return;
                                        }
                                        inc_cnt = unread.clone().count();
                                        if self.settings.enable_notifications && !is_thread_muted {
                                            newest_incoming = unread
                                                .max_by_key(|msg| msg.ts)
                                                .map(|msg| (msg.sender.clone(), msg.text.clone()));
                                        }
                                    },
                                );
                                count_merge(counts, realtime);
                                if viewing && self.unread_counts.remove(&existing.id).is_some() {
                                    self.thread_state_sync.consumed_arrivals(&existing.id);
                                    let total: usize = self.unread_counts.values().sum();
                                    let title = if total == 0 {
                                        crate::APP_DISPLAY_NAME.to_owned()
                                    } else {
                                        format!("({total}) {}", crate::APP_DISPLAY_NAME)
                                    };
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
                                }
                                if let Some(message_id) = seen_now.filter(|id| !id.is_empty()) {
                                    existing.unread.last_seen_id = Some(message_id.clone());
                                    if !self.settings.block_seen {
                                        if let Some(tx) = WORKER_TX.get() {
                                            let _ = tx.send(WorkerCmd::SendSeen {
                                                thread_id: existing.id.clone(),
                                                is_group: existing.is_group,
                                                last_msg_id: message_id,
                                            });
                                        }
                                    }
                                }
                                if is_thread_muted {
                                    existing.presentation.muted = true;
                                    existing.unread.muted = true;
                                    if let Some(until) = settings_muted_until {
                                        existing.unread.muted_until = (until > 0).then_some(until);
                                    }
                                }
                                if !rows.is_empty() || before.is_some_and(|old| old != MergeMetadata::from(&*existing)) {
                                    if realtime && rows.is_empty() {
                                        rush::add(Metric::LiveMetadataOnly, 1);
                                    }
                                    changed_rows.entry(existing.id.clone()).or_insert_with(HashSet::new).extend(rows);
                                }
                                let added = existing.messages.len().saturating_sub(old_len);
                                if added > 0 || inc_cnt > 0 {
                                    if inc_cnt > 0 {
                                        if !is_thread_muted {
                                            new_incoming_alert = true;
                                        }
                                        if incoming::should_queue_unread(realtime, viewing) {
                                            *self
                                                .unread_counts
                                                .entry(existing.id.clone())
                                                .or_insert(0) += inc_cnt;
                                            if let Some((sender, text)) = newest_incoming {
                                                let sender_label =
                                                    if existing.is_group && !sender.is_empty() {
                                                        format!("{} · {}", sender, existing.name)
                                                    } else {
                                                        existing.name.clone()
                                                    };
                                                let preview_raw = text.trim();
                                                let preview_short: String =
                                                    if preview_raw.chars().count() > 96 {
                                                        let s: String =
                                                            preview_raw.chars().take(96).collect();
                                                        format!("{s}…")
                                                    } else if preview_raw.is_empty() {
                                                        "[ Đính kèm / Nhãn dán ]".to_string()
                                                    } else {
                                                        preview_raw.to_string()
                                                    };
                                                // Native OS notification replaces the old
                                                // self-drawn corner popup.
                                                if let Some(tx) = WORKER_TX.get() {
                                                    let _ = tx.send(
                                                        WorkerCmd::PostNativeNotification {
                                                            title: sender_label,
                                                            body: preview_short,
                                                            avatar_url: existing.avatar.clone(),
                                                        },
                                                    );
                                                }
                                            }
                                        }
                                    }
                                    if added > 0 && keep_visible_rows {
                                        self.chat_render_window.1 += added;
                                        if let Some(anchor) = first_rendered {
                                            let start = existing.messages.len()
                                                .saturating_sub(self.chat_render_window.1);
                                            if existing.messages.get(start)
                                                .is_some_and(|first| first.id != anchor)
                                            {
                                                self.history_prepend_anchor = Some((existing.id.clone(), anchor));
                                            }
                                        }
                                    }
                                    if added > 0 && timeline_matches && history_page {
                                        self.show_toast(format!("Đã tải thêm {added} tin nhắn cũ"));
                                    }
                                }
                            } else if let Some(existing) = self.threads.iter_mut().find(|t| {
                                !update_ids.contains(&t.id)
                                    && crate::chat::threads_represent_same_contact(t, &nt)
                            }) {
                                let counts = crate::chat::merge_thread_into_tracking(existing, nt, true, None, |_| {});
                                count_merge(counts, realtime);
                            } else if !nt.id.is_empty() && nt.id != "0" {
                                merge_new_thread(&mut nt, realtime);
                                // Brand-new thread: only count incoming messages newer than the
                                // persisted read-point (#119). Without this, reopening the app
                                // counts the entire loaded history of every thread as unread.
                                let seen = nt.unread.last_seen_id.as_deref().unwrap_or("");
                                let inc_cnt = nt
                                    .messages
                                    .iter()
                                    .filter(|m| {
                                        realtime
                                            && !incoming_hidden
                                            && incoming::is_new_arrival(m, seen, unread_since_ms)
                                    })
                                    .count();
                                if inc_cnt > 0 {
                                    self.unread_counts.insert(nt.id.clone(), inc_cnt);
                                }
                                self.threads.push(nt);
                            } else {
                                rush::add(Metric::IgnoredRows, nt.messages.len() as u64);
                            }
                        }

                        if new_incoming_alert
                            && self.settings.enable_notifications
                            && !crate::app_lock::notifications_blocked()
                        {
                            if self.settings.play_notification_sound {
                                crate::media::play_notification_chime();
                            }
                            let total_unread: usize = self.unread_counts.values().sum();
                            let title = if total_unread > 0 {
                                format!("({total_unread}) {}", crate::APP_DISPLAY_NAME)
                            } else {
                                crate::APP_DISPLAY_NAME.to_string()
                            };
                            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
                            if !is_focused {
                                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                                    egui::UserAttentionType::Informational,
                                ));
                            }
                        }
                        crate::chat::deduplicate_threads(&mut self.threads, Some(&live_ids));
                        let pins_changed = self.thread_state_sync.apply_pins(&mut self.threads);
                        let marks_changed = self.thread_state_sync.apply_manual_marks(&mut self.threads);

                        // Restore selected thread by exact `id` first so contacts sharing the
                        // same Zalo display name never jump to each other's chat window (#63).
                        if let Some(prev) = prev_selected {
                            if let Some(idx) = self.threads.iter().position(|t| t.id == prev.id) {
                                self.selected_thread_index = idx;
                            } else if let Some(idx) = self
                                .threads
                                .iter()
                                .position(|t| crate::chat::threads_represent_same_contact(t, &prev))
                            {
                                self.selected_thread_index = idx;
                            }
                        }
                        if self.selected_thread_index >= self.threads.len() {
                            self.selected_thread_index = self.threads.len().saturating_sub(1);
                        }
                        // A merge may bring a stale history total; the event ledger is authoritative.
                        self.replay_reactions(&mut changed_rows);
                        let mut needs_write = true;
                        if can_track_rows
                            && exact_matches == update_count
                            && self.threads.len() == prior_thread_count
                        {
                            if !changed_rows.is_empty() || pins_changed || marks_changed {
                                self.queue_thread_persist(ThreadPersistScope::Changed(changed_rows));
                            } else {
                                needs_write = false;
                            }
                        } else {
                            self.persist_threads_async();
                        }
                        // A pin/unpin from another device arrives only as an event message, so the
                        // board has to be re-read before the banner/chips can match the server.
                        self.maybe_refresh_board_pins();
                        catch_up.applied(&mut self.pending_catch_up, needs_write);
                    } else if self.is_logged_in {
                        catch_up.applied(&mut self.pending_catch_up, false);
                    }
                    rush::elapsed(Metric::MergeUs, merge_start);
                    rush::history(&self.threads, self.selected_thread_index);
                    self.status_msg = format!("Trực tuyến · Cập nhật {}", crate::ui::clock());
                }
                GuiEvent::SessionExpired(reason) => {
                    self.reset_account_editors();
                    self.reset_media_account();
                    self.productivity = Default::default();
                    self.voice = Default::default();
                    self.doc_preview = Default::default();
                    self.is_logged_in = false;
                    self.qr_texture = None;
                    self.qr_status =
                        format!("{reason} — Quét mã QR bên dưới để khôi phục phiên trực tuyến.");
                    self.status_msg = format!("{reason} (Lịch sử tin nhắn vẫn được bảo toàn)");
                }
                GuiEvent::SessionUnreachable(reason) => {
                    // Only the network failed: stay logged in, keep the thread list, and
                    // let the next poll retry (#21).
                    self.status_msg = format!("⚠️ {reason} — đang thử lại…");
                }
                GuiEvent::LocalDataWiped => {
                    self.reset_history_writes();
                    self.threads.clear();
                    self.selected_thread_index = 0;
                    self.status_msg = "Đã xoá dữ liệu tin nhắn cục bộ (session giữ nguyên)".into();
                }
                GuiEvent::LoggedOut => {
                    self.reset_account_editors();
                    self.reset_media_account();
                    self.productivity = Default::default();
                    self.voice = Default::default();
                    self.doc_preview = Default::default();
                    self.is_logged_in = false;
                    self.user_name.clear();
                    self.user_uin.clear();
                    self.threads.clear();
                    self.selected_thread_index = 0;
                    self.qr_texture = None;
                    self.qr_status = "Đang xin mã QR mới…".into();
                    self.status_msg = "Đã đăng xuất".into();
                }
                GuiEvent::AccountSwitched {
                    uin,
                    name,
                    avatar,
                    mut threads,
                } => {
                    self.reset_account_editors();
                    self.reset_media_account();
                    self.is_logged_in = true;
                    self.saved_accounts_owner = None;
                    self.saved_accounts.clear();
                    self.saved_accounts_pending = false;
                    self.user_uin = uin;
                    self.unread_since_ms = chrono::Utc::now().timestamp() * 1000;
                    self.user_name = name.clone();
                    self.user_avatar = avatar;
                    for thread in &mut threads {
                        incoming::mark_own_messages(thread, &self.user_uin);
                    }
                    self.threads = threads;
                    self.selected_thread_index = 0;
                    self.productivity = Default::default();
                    self.input_message.clear();
                    self.pending_drop_files.clear();
                    self.composer_mentions.clear();
                    self.status_msg = format!("Đã chuyển sang tài khoản {name}");
                    self.show_toast(format!("Đã chuyển sang tài khoản {name}"));
                    self.history_reached_start.clear();
                }
                GuiEvent::ComposerSent { ref owner_uid, epoch, .. }
                    if !self.is_logged_in || owner_uid != &self.user_uin || epoch != self.thread_persist_epoch =>
                {
                    continue;
                }
                GuiEvent::ComposerSent { client_message_id, thread_id, text, msg_id, mentions, .. }
                | GuiEvent::MessageSent {
                    client_message_id,
                    thread_id,
                    text,
                    msg_id,
                    mentions,
                } => {
                    let now = crate::ui::clock();
                    rush::add(Metric::AckEvents, 1);
                    let final_id = if msg_id.trim().is_empty() || msg_id == "0" {
                        format!("out_{client_message_id}")
                    } else {
                        msg_id
                    };
                    let mut sent = ChatMessage {
                        id: final_id,
                        client_message_id,
                        sender: "Tôi".into(),
                        text,
                        time: now,
                        is_outgoing: true,
                        ts: (crate::login::unix_now() * 1000) as i64,
                        ..Default::default()
                    };
                    if !mentions.is_empty() {
                        sent.wire_ref
                            .fields
                            .insert("mentions".into(), serde_json::Value::Array(mentions));
                    }
                    self.apply_sent_message(thread_id, sent);
                    self.status_msg = format!("Đã gửi tin nhắn lúc {}", crate::ui::clock());
                }
                GuiEvent::StickerSent {
                    client_message_id,
                    thread_id,
                    msg_id,
                    sticker_id,
                    cate_id,
                    sticker_type,
                } => {
                    let now = crate::ui::clock();
                    let final_id = if msg_id.trim().is_empty() || msg_id == "0" {
                        format!("out_{client_message_id}")
                    } else {
                        msg_id
                    };
                    self.apply_sent_message(
                        thread_id,
                        ChatMessage {
                            id: final_id,
                            client_message_id,
                            sender: "Tôi".into(),
                            text: "[Nhãn dán]".into(),
                            time: now,
                            is_outgoing: true,
                            ts: (crate::login::unix_now() * 1000) as i64,
                            sticker_id: Some(sticker_id),
                            sticker_cate_id: Some(cate_id),
                            sticker_type: Some(sticker_type),
                            ..Default::default()
                        },
                    );
                    self.status_msg = format!("Đã gửi nhãn dán lúc {}", crate::ui::clock());
                }
                GuiEvent::AttachmentSent { origin: Some((ref owner_uid, epoch)), .. }
                    if !self.is_logged_in || owner_uid != &self.user_uin || epoch != self.thread_persist_epoch => {}
                GuiEvent::AttachmentSent { thread_id, msg, .. } => {
                    self.apply_sent_message(thread_id, msg);
                    self.status_msg = format!("Đã gửi đính kèm lúc {}", crate::ui::clock());
                }
                GuiEvent::GroupPollFinished { owner_uid, request_id, result } => {
                    if self.is_logged_in && owner_uid == self.user_uin {
                        self.finish_group_poll(request_id, result);
                    }
                }
                GuiEvent::OwnProfileLoaded {
                    owner_uid,
                    request_id,
                    result,
                } => {
                    if self.is_logged_in && owner_uid == self.user_uin {
                        self.own_profile
                            .accept_loaded(&owner_uid, request_id, result);
                    }
                }
                GuiEvent::OwnProfileSaved {
                    owner_uid,
                    request_id,
                    result,
                } => {
                    if self.is_logged_in && owner_uid == self.user_uin {
                        let accepted = self.own_profile.open
                            && self.own_profile.saving
                            && self.own_profile.request_id == request_id;
                        if accepted {
                            if let Ok(Some(profile)) = &result {
                                self.user_name = profile.name.clone();
                            }
                        }
                        self.own_profile
                            .accept_saved(&owner_uid, request_id, result);
                    }
                }
                GuiEvent::QuickMessageImagePicked {
                    owner_uid,
                    request_id,
                    result,
                } => {
                    if owner_uid
                        .as_deref()
                        .is_some_and(|owner| owner != self.user_uin || !self.is_logged_in)
                    {
                        if let Some(editor) = self
                            .quick_message_editor
                            .as_mut()
                            .filter(|editor| editor.image_request_id == Some(request_id))
                        {
                            editor.image_loading = false;
                            editor.image_request_id = None;
                            editor.error = Some("Tài khoản đã thay đổi. Hãy dán lại ảnh.".into());
                        }
                        if let Ok(Some(path)) = result {
                            self.delete_quick_message_image_if_unreferenced(&path);
                        }
                        continue;
                    }
                    let mut old_path = None;
                    let mut stale_path = None;
                    if let Some(editor) = self.quick_message_editor.as_mut() {
                        if editor.image_request_id == Some(request_id) {
                            editor.image_loading = false;
                            editor.image_request_id = None;
                            match result {
                                Ok(Some(path)) => {
                                    old_path = editor.image_path.replace(path);
                                    editor.error = None;
                                }
                                Ok(None) => {}
                                Err(error) => editor.error = Some(error),
                            }
                        } else if let Ok(Some(path)) = result {
                            stale_path = Some(path);
                        }
                    } else if let Ok(Some(path)) = result {
                        stale_path = Some(path);
                    }
                    if let Some(path) = old_path.filter(|path| {
                        self.quick_message_editor
                            .as_ref()
                            .and_then(|editor| editor.image_path.as_ref())
                            != Some(path)
                    }) {
                        self.delete_quick_message_image_if_unreferenced(&path);
                    }
                    if let Some(path) = stale_path {
                        self.delete_quick_message_image_if_unreferenced(&path);
                    }
                }
                GuiEvent::QuickMessageImageDeleted { error } => {
                    if let Some(error) = error {
                        crate::logger::log_error("gui::quick_message_image_delete", &error);
                    }
                }
                GuiEvent::QuoteSent { ref owner_uid, epoch, .. }
                    if !self.is_logged_in || owner_uid != &self.user_uin || epoch != self.thread_persist_epoch => {}
                GuiEvent::QuoteSent {
                    client_message_id,
                    thread_id,
                    text,
                    msg_id,
                    quoted,
                    mentions,
                    ..
                } => {
                    let now = crate::ui::clock();
                    let final_id = if msg_id.trim().is_empty() || msg_id == "0" {
                        format!("out_{client_message_id}")
                    } else {
                        msg_id
                    };
                    let mut sent = ChatMessage {
                        id: final_id,
                        client_message_id,
                        sender: "Tôi".into(),
                        text,
                        time: now,
                        is_outgoing: true,
                        ts: (crate::login::unix_now() * 1000) as i64,
                        reply_to_id: Some(quoted.id.clone()),
                        reply_to_sender: Some(quoted.sender.clone()),
                        reply_to_text: Some(quoted.text.clone()),
                        ..Default::default()
                    };
                    if !mentions.is_empty() {
                        sent.wire_ref
                            .fields
                            .insert("mentions".into(), serde_json::Value::Array(mentions));
                    }
                    self.apply_sent_message(thread_id, sent);
                    self.status_msg = format!("Đã gửi trả lời lúc {}", crate::ui::clock());
                }
                GuiEvent::Reacted { .. } => {
                    // Counts come only from the `chat.reaction` echo (ReactionEventsReceived);
                    // adding here as well double-counted every click.
                    self.status_msg = "Đã thả cảm xúc".into();
                }
                GuiEvent::ReactionEventsReceived(events) => {
                    let total = events.len();
                    let pending_before = self.reaction_inbox.pending_len();
                    self.reaction_inbox.record(&events);
                    let mut rows = HashMap::new();
                    self.replay_reactions(&mut rows);
                    let changed = !rows.is_empty();
                    crate::reactions::trace_batch(
                        total,
                        total.saturating_sub(
                            self.reaction_inbox
                                .pending_len()
                                .saturating_sub(pending_before),
                        ),
                        usize::from(changed),
                        &[],
                    );
                    if changed {
                        self.queue_thread_persist(ThreadPersistScope::Changed(rows));
                    }
                }
                GuiEvent::MessageDeleted {
                    thread_id,
                    msg_id,
                    ts,
                } => {
                    if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                        t.messages.retain(|m| {
                            !((!msg_id.is_empty() && m.id == msg_id)
                                || (msg_id.is_empty() && m.ts == ts))
                        });
                        if let Some(last) = t.messages.last() {
                            t.preview = last.text.clone();
                        }
                        self.persist_threads_async();
                    }
                    self.status_msg = "Đã xóa tin nhắn ở phía bạn".into();
                }
                GuiEvent::MessageRecalled {
                    thread_id,
                    msg_id,
                    ts,
                } => {
                    if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                        if let Some(m) = t.messages.iter_mut().find(|m| {
                            (!msg_id.is_empty() && m.id == msg_id)
                                || (msg_id.is_empty() && m.ts == ts)
                        }) {
                            if !m.text.starts_with("[Đã thu hồi]") {
                                if m.text.trim().is_empty() {
                                    m.text = "[Tin nhắn đã thu hồi]".into();
                                } else {
                                    m.text = format!("[Đã thu hồi] {}", m.text);
                                }
                            }
                            // Anti-recall: Preserve sticker_id, link_url, link_thumb so user can still see media!
                        }
                        if let Some(last) = t.messages.last() {
                            t.preview = last.text.clone();
                        }
                        self.persist_threads_async();
                    }
                    self.status_msg = "Có tin nhắn vừa bị thu hồi (đã lưu lại)".into();
                }
                GuiEvent::ForwardFinished { target_name, error } => match error {
                    None => {
                        self.show_toast(format!("Đã chuyển tiếp tới {target_name}"));
                        self.status_msg = format!("Đã chuyển tiếp tới {target_name}");
                    }
                    Some(err) => {
                        self.show_toast(format!("Chuyển tiếp tới {target_name} thất bại: {err}"));
                        self.status_msg = format!("Chuyển tiếp thất bại: {err}");
                    }
                },
                GuiEvent::ScreenshotCaptured {
                    path,
                    width,
                    height,
                    image,
                } => {
                    let tex = ctx.load_texture(
                        format!("clip_preview_{}", crate::login::unix_now()),
                        image,
                        TextureOptions::LINEAR,
                    );
                    self.pending_clipboard_image = Some((path, width, height, tex));
                    self.composer_focus_pending = true;
                    self.show_toast(format!(
                        "Đã chụp ảnh màn hình ({width}×{height} px) — nhấn Enter để gửi"
                    ));
                    self.status_msg = format!("Đã chụp ảnh màn hình ({width}×{height} px)");
                }
                GuiEvent::TypingEventsReceived(evs) => {
                    for ev in evs {
                        if ev.is_typing {
                            let name = if let Some(t) =
                                self.threads.iter().find(|t| t.id == ev.thread_id)
                            {
                                if t.is_group {
                                    self.group_members_map
                                        .get(&t.id)
                                        .and_then(|members| members.iter().find(|m| m.id == ev.uid))
                                        .map(|m| m.name.clone())
                                        .unwrap_or_else(|| {
                                            if ev.uid.is_empty() {
                                                "Thành viên".to_string()
                                            } else {
                                                format!("Người dùng {}", ev.uid)
                                            }
                                        })
                                } else {
                                    t.name.clone()
                                }
                            } else {
                                "Đối phương".to_string()
                            };
                            self.typing_map.insert(
                                ev.thread_id,
                                (
                                    name,
                                    std::time::Instant::now() + std::time::Duration::from_secs(6),
                                ),
                            );
                        } else {
                            self.typing_map.remove(&ev.thread_id);
                        }
                    }
                    ctx.request_repaint();
                }
                GuiEvent::SeenEventsReceived(evs) => {
                    for ev in evs {
                        if let Some(t) = self.threads.iter_mut().find(|t| t.id == ev.thread_id) {
                            for m in t.messages.iter_mut().filter(|m| m.is_outgoing) {
                                if ev.seen_ts == 0 || m.ts <= ev.seen_ts * 1000 + 5000 {
                                    m.delivery = crate::message_model::DeliveryState::Read;
                                }
                            }
                        }
                    }
                    ctx.request_repaint();
                }
                #[cfg(target_os = "windows")]
                GuiEvent::ChatImageCopied { account, result } => {
                    if self.is_logged_in && self.user_uin == account {
                        self.show_toast(match result {
                            Ok(()) => "Đã sao chép ảnh".to_owned(),
                            Err(error) => error,
                        });
                    }
                }
                GuiEvent::MediaImageFinished {
                    key,
                    ticket,
                    result,
                } => {
                    let valid = result.as_ref().is_ok_and(|image| {
                        media_cache::rgba_bytes(image.image.size)
                            .is_some_and(|n| n <= media_cache::IMAGE_BYTES)
                    });
                    if self.loading_stickers.complete(&key, &ticket, valid) && valid {
                        if let Ok(image) = result {
                            let is_avatar = key.starts_with("ava_");
                            let tex = ctx.load_texture(&key, image.image, TextureOptions::LINEAR);
                            self.sticker_textures.insert(key, tex);
                            if is_avatar {
                                avatar_uploads += 1;
                                if avatar_uploads >= 24 {
                                    ctx.request_repaint();
                                    break;
                                }
                            } else {
                                image_uploads += 1;
                                // Flush egui's upload delta before accepting more large image buffers.
                                if image_uploads >= 4 {
                                    ctx.request_repaint();
                                    break;
                                }
                            }
                        }
                    }
                }
                GuiEvent::StickerImageReady { key, image } => {
                    // Unsolicited frames are permitted only for the existing live-call path.
                    if !key.starts_with("call_") {
                        continue;
                    }
                    let tex = ctx.load_texture(&key, image, TextureOptions::LINEAR);
                    self.sticker_textures.insert(key, tex);
                }
                GuiEvent::StickerImageFailed { key } => {
                    if key.starts_with("call_remote_video") {
                        self.sticker_textures.remove(&key);
                        ctx.request_repaint();
                    }
                }
                GuiEvent::VideoLoadProgress {
                    generation,
                    downloaded,
                    total,
                } => {
                    if let Some(player) = self
                        .video_player
                        .as_mut()
                        .filter(|player| player.generation == generation && player.playing)
                    {
                        player.progress = if total > 0 {
                            (downloaded as f32 / total as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        player.status = if total > 0 {
                            format!(
                                "Đang tải video: {} / {} MB",
                                downloaded / (1024 * 1024),
                                total / (1024 * 1024)
                            )
                        } else {
                            format!("Đang tải video: {} MB", downloaded / (1024 * 1024))
                        };
                    }
                }
                GuiEvent::VideoPlaybackStarted {
                    generation,
                    duration_seconds,
                } => {
                    if let Some(player) = self
                        .video_player
                        .as_mut()
                        .filter(|player| player.generation == generation && player.playing)
                    {
                        player.progress = 1.0;
                        if player.started_at.is_none() {
                            player.status = "Đang giải mã video…".into();
                        }
                        if duration_seconds.is_some() {
                            player.duration_seconds = duration_seconds;
                        }
                    }
                }
                GuiEvent::VideoFrame { generation, image } => {
                    crate::video_player::acknowledge_frame(generation);
                    if let Some(player) = self
                        .video_player
                        .as_mut()
                        .filter(|player| player.generation == generation && player.playing)
                    {
                        if player.started_at.is_none() {
                            player.status = "Đang phát".into();
                            player.started_at = Some(std::time::Instant::now());
                        }
                        if let Some(texture) = player.texture.as_mut() {
                            texture.set(image, TextureOptions::LINEAR);
                        } else {
                            player.texture = Some(ctx.load_texture(
                                format!("video_player_{generation}"),
                                image,
                                TextureOptions::LINEAR,
                            ));
                        }
                    }
                }
                GuiEvent::VideoFinished { generation } => {
                    if let Some(player) = self
                        .video_player
                        .as_mut()
                        .filter(|player| player.generation == generation && player.playing)
                    {
                        player.status = if player.started_at.is_some() {
                            "Đã phát xong".into()
                        } else {
                            "Video kết thúc trước khi có hình ảnh.".into()
                        };
                        player.finished = true;
                        player.playing = false;
                        let elapsed = player
                            .started_at
                            .take()
                            .map(|started| started.elapsed().as_secs_f32())
                            .unwrap_or(0.0);
                        player.position_seconds = video_position_seconds(
                            player.position_seconds,
                            elapsed,
                            player.duration_seconds,
                        );
                    }
                }
                GuiEvent::VideoFailed { generation, error } => {
                    if let Some(player) = self
                        .video_player
                        .as_mut()
                        .filter(|player| player.generation == generation && player.playing)
                    {
                        player.status = error;
                        player.finished = true;
                        player.playing = false;
                        player.started_at = None;
                    }
                }
                GuiEvent::StickerStoreLoaded(packs) => {
                    self.sticker_store_loading = false;
                    let count = packs.len();
                    self.sticker_store_packs = packs;
                    self.status_msg = format!("Đã tải Kho Nhãn Dán Zalo ({count} bộ nhãn)");
                }
                GuiEvent::StickerPackItemsLoaded {
                    cate_id,
                    name,
                    items,
                } => {
                    self.loading_sticker_packs.remove(&cate_id);
                    let count = items.len();
                    if !self
                        .pinned_sticker_packs
                        .iter()
                        .any(|(id, _)| *id == cate_id)
                    {
                        self.pinned_sticker_packs.insert(0, (cate_id, name.clone()));
                    }
                    self.sticker_pack_items.insert(cate_id, items);
                    self.status_msg = format!("Đã mở bộ nhãn \"{name}\" ({count} nhãn dán)");
                }
                GuiEvent::StickerSearchResults { keyword, items } => {
                    self.sticker_search_loading = false;
                    let count = items.len();
                    self.sticker_search_results = items;
                    self.status_msg =
                        format!("Tìm thấy {count} nhãn dán cho từ khóa \"{keyword}\"");
                }
                GuiEvent::StickerSuggestKeywordsLoaded(kws) => {
                    for k in kws {
                        self.sticker_suggest_keywords.insert(k);
                    }
                }
                GuiEvent::ConvLabelsLoaded(res) => {
                    self.conv_labels_loading = false;
                    if let Ok(labels) = res {
                        self.conv_labels = labels;
                    }
                }
                GuiEvent::GifResults { seq, items, error } => {
                    // Stale answers for an older query are ignored.
                    if seq == self.gif_seq {
                        self.gif_loading = false;
                        self.gif_error = error;
                        self.gif_results = items;
                        self.gif_selected = 0;
                    }
                }
                GuiEvent::PersonalGifsLoaded(result) => {
                    self.personal_gifs_loading = false;
                    match result {
                        Ok(items) => self.personal_gifs = items,
                        Err(error) => self.status_msg = error,
                    }
                }
                GuiEvent::ComposerStickerSuggestions { keyword, items } => {
                    self.composer_sticker_loading.remove(&keyword);
                    self.composer_sticker_cache.insert(keyword, items);
                }
                GuiEvent::LinkPreviewReady { owner_uid, meta } => {
                    if !self.is_logged_in || owner_uid != self.user_uin {
                        continue;
                    }
                    self.loading_link_previews.remove(&meta.url);
                    if !meta.thumb.is_empty() {
                        let key = format!("thumb_{}", crate::crypto::md5_hex(&meta.thumb));
                        if !self.sticker_textures.contains_key(&key)
                            && self.loading_stickers.insert(key.clone())
                        {
                            if let Some(tx) = WORKER_TX.get() {
                                let _ = tx.send(WorkerCmd::FetchStickerImage {
                                    ticket: self.loading_stickers.ticket(&key),
                                    key,
                                    url: meta.thumb.clone(),
                                });
                            }
                        }
                    }
                    self.link_metadata_cache.insert(meta.url.clone(), meta);
                }
                GuiEvent::GroupMembersLoaded { owner_uid, group_id, members } => {
                    if !self.is_logged_in || owner_uid != self.user_uin {
                        continue;
                    }
                    self.fetching_group_members.remove(&group_id);
                    if members.is_empty() {
                        self.group_members_map.entry(group_id).or_default();
                        continue;
                    }
                    for m in &members {
                        if let Some(ref ava_url) = m.avatar {
                            if ava_url.starts_with("http") {
                                let file_or_base =
                                    crate::chat::avatar_file_key(Some(ava_url.as_str()))
                                        .unwrap_or_else(|| {
                                            ava_url.split('?').next().unwrap_or(ava_url).to_string()
                                        });
                                let key = format!("ava_{}", crate::crypto::md5_hex(&file_or_base));
                                if !self.sticker_textures.contains_key(&key)
                                    && self.loading_stickers.insert(key.clone())
                                {
                                    if let Some(tx) = WORKER_TX.get() {
                                        let _ = tx.send(WorkerCmd::FetchStickerImage {
                                            ticket: self.loading_stickers.ticket(&key),
                                            key,
                                            url: ava_url.clone(),
                                        });
                                    }
                                }
                            }
                        }
                    }
                    if let Some(t) = self.threads.iter_mut().find(|th| th.id == group_id) {
                        t.presentation.members = members.clone();
                        t.presentation.member_count = Some(members.len() as u64);
                    }
                    self.group_members_map.insert(group_id, members);
                    self.persist_threads_async();
                }
                GuiEvent::FriendStatusChecked {
                    user_id,
                    status,
                    online,
                } => {
                    self.checking_friend_status.remove(&user_id);
                    self.friend_status_map.insert(user_id.clone(), status);
                    if let Some(onl) = online {
                        self.user_online_map.insert(user_id.clone(), onl);
                    }
                    if let Some(ref mut prof) = self.phone_lookup_result {
                        if prof.user_id == user_id {
                            prof.friendship = status;
                        }
                    }
                }
                GuiEvent::PhoneLookupSuccess(res) => {
                    self.phone_lookup_loading = false;
                    self.phone_lookup_error = None;
                    self.phone_modal_open = true;
                    self.show_toast(format!("Đã tìm thấy tài khoản: {}", res.display_name));
                    self.friend_status_map
                        .insert(res.user_id.clone(), res.friendship);
                    self.phone_lookup_result = Some(res);
                }
                GuiEvent::PhoneLookupFailed(err) => {
                    self.phone_lookup_loading = false;
                    self.phone_lookup_result = None;
                    self.phone_modal_open = true;
                    self.phone_lookup_error = Some(err);
                }
                GuiEvent::SendFailed {
                    owner_uid,
                    epoch,
                    draft,
                    error,
                } => {
                    if self.is_logged_in && owner_uid == self.user_uin && epoch == self.thread_persist_epoch {
                        self.recover_failed_send(*draft);
                        self.status_msg = format!("Không gửi được: {error}");
                    }
                }
                GuiEvent::CallStateChanged(state) => {
                    if state == "free" {
                        // Keep modal open if there is a rejection reason so the user can read it
                        let has_error = self
                            .active_call
                            .as_ref()
                            .and_then(|c| c.error_reason.as_ref())
                            .is_some();
                        self.sticker_textures.remove("call_remote_video");
                        self.sticker_textures.remove("call_remote_video_1");
                        self.sticker_textures.remove("call_remote_video_2");
                        self.sticker_textures.remove("call_remote_video_3");
                        self.sticker_textures.remove("call_remote_video_4");
                        self.sticker_textures.remove("call_remote_video_5");
                        self.sticker_textures.remove("call_local_video");
                        if !has_error {
                            self.active_call = None;
                        }
                    } else if let Some(ref mut call) = self.active_call {
                        if state == "incall" || state == "connected" {
                            call.is_incoming_ringing = false;
                        }
                        if call.error_reason.is_none() {
                            call.state_label = match state.as_str() {
                                "calling" | "ringing" => "Đang đổ chuông…".into(),
                                "incoming_ringing" => "Cuộc gọi đến đang đổ chuông…".into(),
                                "connecting" => "Đang kết nối luồng âm thanh/video…".into(),
                                "incall" | "connected" => {
                                    "Đang trong cuộc gọi (Pure-Rust VoIP)".into()
                                }
                                _ => format!("Đang kết nối ({state})…"),
                            };
                        }
                    }
                }
                GuiEvent::IncomingCall {
                    call_id,
                    caller_id,
                    caller_name,
                    is_video,
                    is_group,
                } => {
                    let resolved_name = self
                        .threads
                        .iter()
                        .find(|t| t.id == caller_id)
                        .map(|t| t.name.clone())
                        .unwrap_or(caller_name);
                    self.status_msg = format!(
                        "📲 Cuộc gọi {} đến từ {resolved_name}…",
                        if is_video { "video" } else { "thoại" }
                    );
                    self.active_call = Some(ActiveCallOverlay {
                        incoming_id: call_id,
                        partner_id: caller_id,
                        partner_name: resolved_name,
                        is_video,
                        is_group,
                        state_label: "Cuộc gọi đến đang đổ chuông…".into(),
                        started_at: std::time::Instant::now(),
                        mic_muted: false,
                        cam_enabled: is_video,
                        is_incoming_ringing: true,
                        error_code: None,
                        error_reason: None,
                        speaker_view: false,
                        pinned_tile_idx: 0,
                        call_page: 0,
                        members_popover_open: false,
                        invite_search_query: String::new(),
                    });
                    self.media_hidden = false;
                    background::show_app(ctx);
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                        egui::UserAttentionType::Critical,
                    ));
                }
                GuiEvent::CallRejected { code, reason } => {
                    self.status_msg = format!("⚠️ Từ chối cuộc gọi (mã {code}): {reason}");
                    if let Some(ref mut call) = self.active_call {
                        call.state_label = "Không thể thực hiện cuộc gọi".into();
                        call.error_code = Some(code);
                        call.error_reason = Some(reason);
                    }
                }
                GuiEvent::StatusUpdate(msg) => {
                    self.status_msg = msg;
                }
                GuiEvent::HistoryReachedStart(tid) => {
                    if self
                        .history_auto_load_inflight
                        .as_ref()
                        .is_some_and(|(t, _)| t == &tid)
                    {
                        self.history_auto_load_inflight = None;
                    }
                    if self.history_prepend_anchor.as_ref().is_some_and(|(thread, _)| thread == &tid) {
                        self.history_prepend_anchor = None;
                    }
                    self.history_reached_start.insert(tid);
                    self.show_toast("Đã hiển thị toàn bộ lịch sử tin nhắn của cuộc trò chuyện này");
                }
                GuiEvent::RefreshFinished {
                    threads,
                    messages,
                    errors,
                    manual,
                } => {
                    let msg = if errors.is_empty() {
                        format!("✅ Đã làm mới {threads} hội thoại ({messages} tin nhắn)")
                    } else {
                        format!(
                            "⚠️ Làm mới {threads} hội thoại · {} lỗi (vd. {})",
                            errors.len(),
                            errors[0]
                        )
                    };
                    self.status_msg = msg.clone();
                    if manual {
                        self.show_toast(msg);
                    }
                }
                GuiEvent::ScheduledListUpdated => {
                    let prev_cnt = self.scheduled_items.len();
                    self.refresh_scheduled_items();
                    if self.scheduled_items.len() < prev_cnt {
                        if self.settings.enable_notifications
                            && self.settings.play_notification_sound
                        {
                            crate::media::play_notification_chime();
                        }
                        self.show_toast("⏰ Đã gửi tự động tin nhắn hẹn giờ / nhắc hẹn");
                    }
                }
                GuiEvent::SyncFinished {
                    added,
                    errors,
                    cancelled,
                } => {
                    let head = if cancelled {
                        "Đã dừng đồng bộ"
                    } else if !errors.is_empty() {
                        "Đồng bộ chưa đầy đủ"
                    } else {
                        "Đồng bộ xong"
                    };
                    let mut msg = format!("{head}: lưu thêm {added} tin cũ");
                    if let Some(first) = errors.first() {
                        msg.push_str(&format!(" · {} lỗi (vd. {first})", errors.len()));
                    }
                    self.status_msg = msg.clone();
                    self.show_toast(msg);
                }
                GuiEvent::UpdateCheckFinished { result, silent } => {
                    self.update_checking = false;
                    match result {
                        Ok(info) => {
                            if info.has_update {
                                let msg = format!(
                                    "🚀 Có bản cập nhật mới v{} trên GitHub (hiện tại: v{})",
                                    info.latest_version, info.current_version
                                );
                                self.update_status = msg.clone();
                                let is_skipped = silent
                                    && !self.settings.skipped_update_version.is_empty()
                                    && self.settings.skipped_update_version == info.latest_version;
                                let already_notified = self.last_notified_update_version.as_deref()
                                    == Some(info.latest_version.as_str());
                                if !is_skipped {
                                    self.show_toast(msg);
                                    if !already_notified || !silent {
                                        self.last_notified_update_version =
                                            Some(info.latest_version.clone());
                                        self.update_modal_open = true;
                                        self.update_banner_dismissed = false;
                                        if self.settings.enable_notifications {
                                            let (title, body) =
                                                crate::updater::new_update_notification(
                                                    &info.latest_version,
                                                    &info.current_version,
                                                );
                                            if let Some(tx) = WORKER_TX.get() {
                                                let _ =
                                                    tx.send(WorkerCmd::PostNativeNotification {
                                                        title,
                                                        body,
                                                        avatar_url: None,
                                                    });
                                            }
                                        }
                                    }
                                }
                            } else {
                                self.update_status = format!(
                                    "✅ Bạn đang sử dụng phiên bản mới nhất (v{})",
                                    info.current_version
                                );
                                if !silent {
                                    self.show_toast(&self.update_status.clone());
                                }
                            }
                            self.update_info = Some(info);
                        }
                        Err(e) => {
                            self.update_status = format!("⚠️ Không kiểm tra được cập nhật: {e}");
                            if !silent {
                                self.show_toast(&self.update_status.clone());
                            }
                        }
                    }
                }
                GuiEvent::UpdateDownloadStatus {
                    downloading,
                    message,
                } => {
                    self.update_downloading = downloading;
                    if !downloading {
                        self.update_progress = None;
                    }
                    self.update_status = message.clone();
                    self.show_toast(message);
                }
                GuiEvent::UpdateDownloadProgress { downloaded, total } => {
                    self.update_downloading = true;
                    self.update_progress = Some((downloaded, total));
                }
                GuiEvent::UpdateAppliedAndRestarting(ver) => {
                    self.update_downloading = false;
                    self.show_toast(format!("✅ Đã cập nhật lên v{ver} — Đang khởi động lại…"));
                    self.allow_quit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    if self.is_logged_in {
                        self.request_local_quit(ctx);
                        return;
                    }
                    std::process::exit(0);
                }
                GuiEvent::MuteSnapshotSynced(mute_map) => {
                    self.settings.muted_threads = mute_map.clone();
                    self.settings.save();
                    let now_ts = crate::login::unix_now() as i64;
                    for t in &mut self.threads {
                        if let Some(&until) = mute_map.get(&t.id) {
                            let active = until == -1 || until > now_ts;
                            t.presentation.muted = active;
                            t.unread.muted = active;
                            t.unread.muted_until = (until > 0).then_some(until);
                            t.unread.settings_fresh = true;
                            t.unread.fresh = true;
                        } else {
                            t.presentation.muted = false;
                            t.unread.muted = false;
                            t.unread.muted_until = None;
                            t.unread.settings_fresh = true;
                            t.unread.fresh = true;
                        }
                    }
                    self.persist_threads_async();
                }
                GuiEvent::PinnedSnapshotSynced { owner_uid, requested_at, pins } => {
                    if self.is_logged_in && owner_uid == self.user_uin
                        && self.thread_state_sync.accept_pins(requested_at, pins)
                    {
                        if self.thread_state_sync.apply_pins(&mut self.threads) {
                            self.persist_threads_async();
                        }
                    }
                }
                GuiEvent::ManualUnreadSnapshotSynced { owner_uid, requested_at, marks } => {
                    if self.is_logged_in && owner_uid == self.user_uin
                        && self.thread_state_sync.accept_manual_marks(requested_at, marks)
                    {
                        if self.thread_state_sync.apply_manual_marks(&mut self.threads) {
                            self.persist_threads_async();
                        }
                    }
                }
                GuiEvent::ThreadStateChanged { owner_uid, request_id, thread_id, change, confirmed } => {
                    if self.is_logged_in && owner_uid == self.user_uin {
                        self.finish_thread_change(ctx, &thread_id, request_id, change, confirmed);
                    }
                }
                GuiEvent::MuteEventsReceived(events) => {
                    let mut changed = false;
                    for ev in events {
                        if ev.muted {
                            let until_val = ev.muted_until.unwrap_or(-1);
                            self.settings
                                .muted_threads
                                .insert(ev.thread_id.clone(), until_val);
                        } else {
                            self.settings.muted_threads.remove(&ev.thread_id);
                        }
                        if let Some(t) = self.threads.iter_mut().find(|t| t.id == ev.thread_id) {
                            t.presentation.muted = ev.muted;
                            t.unread.muted = ev.muted;
                            t.unread.muted_until = ev.muted_until;
                            t.unread.settings_fresh = true;
                            t.unread.fresh = true;
                        }
                        changed = true;
                    }
                    if changed {
                        self.settings.save();
                        self.persist_threads_async();
                    }
                }
                GuiEvent::VideoToolsProgress { progress, status } => {
                    self.video_tools_progress = progress;
                    self.video_tools_status = status;
                }
                GuiEvent::VideoToolsFinished { result } => {
                    self.video_tools_busy = false;
                    self.video_tools_progress = 0.0;
                    self.video_tools_status = match result {
                        Ok(()) => {
                            "Đã cài công cụ gọi video. Bạn có thể bật camera hoặc gọi lại ngay."
                                .into()
                        }
                        Err(error) => error,
                    };
                    self.show_toast(self.video_tools_status.clone());
                }
                GuiEvent::VideoToolsChecked { available } => {
                    if !self.video_tools_busy {
                        self.video_tools_status = if available {
                            "Công cụ gọi video đã sẵn sàng."
                        } else {
                            "Chưa có FFmpeg để dùng camera và xem video cuộc gọi."
                        }
                        .into();
                    }
                }
                GuiEvent::PhoneSyncProgress {
                    account_uin,
                    progress,
                    status,
                } => {
                    if account_uin != self.user_uin {
                        continue;
                    }
                    self.phone_sync_progress = progress;
                    self.phone_sync_status = status.clone();
                    self.status_msg = status;
                }
                GuiEvent::PhoneSyncFinished {
                    account_uin,
                    threads,
                    catch_up,
                    added,
                    active_threads,
                    phone_imported,
                    phone_complete,
                    cancelled,
                    error,
                } => {
                    if account_uin != self.user_uin {
                        continue;
                    }
                    self.phone_sync_progress = 0.0;
                    let needs_write = !threads.is_empty();
                    if needs_write {
                        if rush::enabled() {
                            rush::add(Metric::InputRows, rush::rows(&threads));
                        }
                        for mut nt in threads {
                            if let Some(existing) = self.threads.iter_mut().find(|t| t.id == nt.id)
                            {
                                let counts = crate::chat::merge_thread_into_tracking(existing, nt, true, None, |_| {});
                                count_merge(counts, false);
                            } else if !nt.id.is_empty() && nt.id != "0" {
                                merge_new_thread(&mut nt, false);
                                self.threads.push(nt);
                            } else {
                                rush::add(Metric::IgnoredRows, nt.messages.len() as u64);
                            }
                        }
                        self.thread_state_sync.apply_pins(&mut self.threads);
                        self.thread_state_sync.apply_manual_marks(&mut self.threads);
                        self.settings.save();
                        self.persist_threads_async();
                    }
                    catch_up.applied(&mut self.pending_catch_up, needs_write);
                    let msg = phone_sync_completion_message(
                        added,
                        active_threads,
                        cancelled,
                        error.as_deref(),
                        phone_imported,
                        phone_complete,
                    );
                    self.phone_sync_status = msg.clone();
                    self.status_msg = msg.clone();
                    self.show_toast(msg);
                }
                GuiEvent::MessagePinResult {
                    thread_id,
                    msg_id,
                    pin,
                    topic_id,
                    error,
                } => {
                    if let Some(err) = error {
                        // The server refused the board call: roll the optimistic flip back.
                        if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                            if let Some(m) = t.messages.iter_mut().find(|m| m.id == msg_id) {
                                m.is_pinned = !pin;
                                if !pin {
                                    m.board_topic_id.clear();
                                }
                            }
                        }
                        let msg = format!("⚠️ Không ghim được tin nhắn: {err}");
                        self.status_msg = msg.clone();
                        self.show_toast(msg);
                    } else if !topic_id.is_empty() {
                        if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                            if let Some(m) = t.messages.iter_mut().find(|m| m.id == msg_id) {
                                m.board_topic_id = topic_id;
                            }
                        }
                        self.persist_threads_async();
                    }
                }
                GuiEvent::BoardPinsUpdated {
                    thread_id,
                    topics,
                    error,
                } => {
                    if let Some(_err) = error {
                        // Board read-back is parked (the list API rejects every shape we can build),
                        // so stay completely silent: a toast on each thread switch is unacceptable.
                    } else {
                        // The server is authoritative: match each topic back to its bubble and drop
                        // stale local pin flags inside this thread.
                        let pinned_ids: Vec<String> = topics.iter().map(|t| t.id.clone()).collect();
                        if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                            let mut changed = false;
                            for m in t.messages.iter_mut() {
                                let mut found: Option<&crate::chat::BoardTopic> = None;
                                for topic in &topics {
                                    if topic.msg_ids.iter().any(|id| {
                                        id == &m.id
                                            || (!m.client_message_id.is_empty()
                                                && id == &m.client_message_id)
                                    }) {
                                        found = Some(topic);
                                        break;
                                    }
                                }
                                match found {
                                    Some(topic) => {
                                        if !m.is_pinned || m.board_topic_id != topic.id {
                                            m.is_pinned = true;
                                            m.board_topic_id = topic.id.clone();
                                            changed = true;
                                        }
                                    }
                                    None => {
                                        if m.is_pinned && !pinned_ids.contains(&m.board_topic_id) {
                                            m.is_pinned = false;
                                            m.board_topic_id.clear();
                                            changed = true;
                                        }
                                    }
                                }
                            }
                            if changed {
                                self.persist_threads_async();
                            }
                        }
                    }
                }
                GuiEvent::SavedAccounts { account, result } => {
                    if account == self.user_uin
                        && self.saved_accounts_owner.as_deref() == Some(account.as_str())
                    {
                        self.saved_accounts_pending = false;
                        match result {
                            Ok(accounts) => self.saved_accounts = accounts,
                            Err(error) => self.show_toast(error),
                        }
                    }
                }
                GuiEvent::ProxyUpdated(res) => match res {
                    Ok(Some(url)) => {
                        let redacted = crate::session::redact_proxy_url(&url);
                        self.settings.proxy_url = url;
                        self.settings.save();
                        let msg = format!("🌐 Đã áp dụng Proxy: {redacted}");
                        self.status_msg = msg.clone();
                        self.show_toast(msg);
                    }
                    Ok(None) => {
                        self.settings.proxy_url.clear();
                        self.settings.save();
                        let msg = "🌐 Đã tắt Proxy (kết nối trực tiếp)".to_string();
                        self.status_msg = msg.clone();
                        self.show_toast(msg);
                    }
                    Err(e) => {
                        let msg = format!("⚠️ Lỗi cấu hình Proxy: {e}");
                        self.status_msg = msg.clone();
                        self.show_toast(msg);
                    }
                },
                GuiEvent::FileDownloaded {
                    account,
                    key,
                    result,
                } => {
                    self.pending_attachment_downloads.remove(&key);
                    let active = account == self.user_uin && self.is_logged_in;
                    match result {
                        Ok((fname, path)) => {
                            self.settings.downloaded_attachments.remember(key, path);
                            self.settings.save();
                            if active {
                                let msg = format!("Đã lưu {fname}");
                                self.status_msg = msg.clone();
                                self.show_toast(msg);
                            }
                        }
                        Err(e) if active => {
                            let msg = format!("Lỗi lưu tệp: {e}");
                            self.status_msg = msg.clone();
                            self.show_toast(msg);
                        }
                        Err(_) => {}
                    }
                }
                GuiEvent::AttachmentLocationFailed(error) => self.show_toast(error),
            }
            if incoming::frame_budget_exhausted(event_frame_start) {
                ctx.request_repaint();
                break;
            }
        }
        self.pending_gui_event = deferred;
        self.thread_events_in_progress = false;
        self.flush_thread_persist();
    }
}

// ---------------------------------------------------------------------------
// Lightweight Background Session Worker (2-thread Tokio pool, off-UI disk I/O)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Main eframe::App Implementation
// ---------------------------------------------------------------------------

impl eframe::App for ZaloGuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Open filling the screen (owner preference). Done after the first frame: on macOS a
        // borderless window created with `with_maximized(true)` never became visible.
        if !self.startup_maximized {
            self.startup_maximized = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
        #[cfg(target_os = "windows")]
        if self.capture_affinity_applied != Some(self.settings.protect_window_capture) {
            match capture_guard::apply(self.settings.protect_window_capture) {
                Ok(true) => {
                    self.capture_affinity_applied = Some(self.settings.protect_window_capture);
                }
                Ok(false) => {}
                Err(_) => {
                    self.settings.protect_window_capture = false;
                    self.capture_affinity_applied = Some(false);
                    self.settings.save();
                    self.show_toast("Windows không bật được hạn chế chụp cửa sổ này");
                }
            }
        }
        if self.appearance_save_pending && self.settings.save() {
            self.appearance_save_pending = false;
        }
        if !self.settings_modal_open || !matches!(self.settings_tab, SettingsTab::Appearance) {
            self.neon_editor = None;
        }
        if !self.settings_modal_open || !matches!(self.settings_tab, SettingsTab::Keyboard) {
            self.keyboard_editor = None;
        }
        self.update_media_cache(ctx);
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        #[cfg(target_os = "windows")]
        let close_exits = close_requested && !self.settings.run_in_background_on_close;
        #[cfg(not(target_os = "windows"))]
        let close_exits = false;
        // Explicit quit takes precedence over hiding, including when both events arrive together.
        let quit_requested = tray::take_quit_request()
            || ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::Q))
            || (close_requested && (self.allow_quit || close_exits));
        if close_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if close_requested && !quit_requested && !self.quit_pending {
            self.lock_hidden_chats();
            #[cfg(target_os = "windows")]
            self.app_lock.lock();
            self.trim_hidden_media();
            self.media_hidden = tray::is_active();
            #[cfg(target_os = "windows")]
            if self.media_hidden {
                self.release_tray_textures();
                self.history_pages.suspend();
                self.history_auto_load_inflight = None;
                if !self.thread_persist_ready && self.is_logged_in {
                    self.persist_threads_async();
                }
            }
            background::hide_app(ctx);
        }
        if tray::take_show_request() {
            self.media_hidden = false;
            background::show_app(ctx);
        }
        if quit_requested && !self.quit_pending {
            // Persist the final snapshot after earlier writes before terminating the process.
            let queued = serde_json::to_string_pretty(&self.settings)
                .ok()
                .is_some_and(|json| {
                    let Some(tx) = WORKER_TX.get() else {
                        return false;
                    };
                    let _ = tx.send(WorkerCmd::EndCall);
                    tx.send(WorkerCmd::PrepareAppQuit { json }).is_ok()
                });
            self.quit_pending = queued;
            if !queued {
                self.allow_quit = false;
                self.show_toast("Chưa thể lưu cài đặt để thoát. Hãy thử lại.");
            }
        }
        if ctx.input(|i| {
            (i.modifiers.ctrl || i.modifiers.command) && i.modifiers.shift && i.key_pressed(Key::P)
        }) {
            self.settings_modal_open = true;
            self.settings_tab = SettingsTab::Privacy;
        }
        let appearance_palette = self.palette();
        if self.theme_dirty || appearance_palette.neon != self.cached_palette.neon {
            self.cached_palette = if self.theme_dirty {
                ThemePalette::load_with_custom_override(self.dark_mode)
                    .with_neon(appearance_palette.neon)
            } else {
                appearance_palette
            };
            self.cached_palette.apply_to_ctx(ctx);
            self.theme_dirty = false;
        }

        // GuiTx wakes on every event; do not repaint idle message history on a polling timer.
        if self.appearance_save_pending {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        #[cfg(target_os = "windows")]
        self.app_lock.tick(ctx);
        self.check_events(ctx);
        self.close_stale_video();
        #[cfg(target_os = "windows")]
        if self.app_lock.blocked() { self.stop_open_video(); }
        self.release_saved_history(self.media_hidden);
        if rush::enabled() {
            rush::window_state(self.media_hidden, ctx.input(|i| i.viewport().minimized.unwrap_or(false)));
        }
        #[cfg(target_os = "windows")]
        if self.app_lock.blocked() {
            // Never render identity, chat, inspector, popups or call viewports behind the gate.
            let children = ctx.input(|input| {
                input
                    .raw
                    .viewports
                    .keys()
                    .copied()
                    .filter(|id| *id != egui::ViewportId::ROOT)
                    .collect::<Vec<_>>()
            });
            for id in children {
                ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Close);
            }
            let lock_palette = self.palette();
            self.app_lock.render_gate(ctx, &lock_palette);
            return;
        }

        if self.media_hidden || ctx.input(|i| i.viewport().minimized.unwrap_or(false)) {
            if self.hidden_chat.granted {
                self.lock_hidden_chats();
            }
            return;
        }

        self.ime_just_committed = false;
        ctx.input_mut(|i| {
            let mut ime_commit_in_frame = false;
            let mut ime_space_commit = false;

            #[cfg(target_os = "macos")]
            let space_is_down = {
                #[link(name = "CoreGraphics", kind = "framework")]
                extern "C" {
                    fn CGEventSourceKeyState(state_id: i32, key: u16) -> bool;
                }
                // state_id = 0 (kCGEventSourceStateCombinedSessionState), key = 49 (kVK_Space)
                unsafe { CGEventSourceKeyState(0, 49) }
            };
            #[cfg(not(target_os = "macos"))]
            let space_is_down = false;

            let space_in_events = i.events.iter().any(|e| match e {
                egui::Event::Key {
                    key: Key::Space,
                    pressed: true,
                    ..
                } => true,
                egui::Event::Text(s) if s == " " => true,
                _ => false,
            }) || i.key_down(Key::Space);

            // Check whether Enter, non-space punctuation/navigation, or a mouse click
            // occurred in the same frame so we only auto-append a trailing space when
            // Spacebar triggered the macOS Vietnamese Telex IME commit (#71).
            let enter_pressed = i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: Key::Enter,
                        pressed: true,
                        ..
                    }
                )
            });
            let non_space_trigger = i.events.iter().any(|e| match e {
                egui::Event::Text(s) => s != " ",
                egui::Event::Key {
                    key, pressed: true, ..
                } => !matches!(key, Key::Space | Key::Backspace),
                _ => false,
            });
            let mouse_clicked =
                i.pointer.any_pressed() || i.pointer.any_released() || i.pointer.any_click();
            let space_pressed = space_is_down || space_in_events;
            let mut was_composing = self.ime_active;

            for event in &mut i.events {
                match event {
                    // `Enabled` only means a TextEdit gained focus and the IME may be used; it
                    // carries no preedit. Treating it as "composing" left `ime_active` stuck true
                    // until the first commit, which disabled @-popover keys and stripped Enter.
                    egui::Event::Ime(egui::ImeEvent::Enabled) => {}
                    egui::Event::Ime(egui::ImeEvent::Preedit(text)) => {
                        self.ime_active = !text.is_empty();
                        if !text.is_empty() {
                            was_composing = true;
                        }
                    }
                    egui::Event::Ime(egui::ImeEvent::Commit(ref mut text)) => {
                        let inferred_macos_space_commit = cfg!(target_os = "macos")
                            && was_composing
                            && !enter_pressed
                            && !non_space_trigger
                            && !mouse_clicked;
                        if (space_pressed || inferred_macos_space_commit)
                            && !text.is_empty()
                            && !text.ends_with(' ')
                            && !text.chars().any(crate::gui::theme::is_cjk)
                        {
                            text.push(' ');
                            ime_space_commit = true;
                        }
                        self.ime_active = false;
                        self.ime_just_committed = true;
                        ime_commit_in_frame = true;
                    }
                    egui::Event::Ime(egui::ImeEvent::Disabled) => {
                        self.ime_active = false;
                    }
                    _ => {}
                }
            }

            if ime_space_commit {
                // Prevent duplicate space insertion if winit also forwarded a Space event in the same frame.
                i.events.retain(|e| {
                    !matches!(e, egui::Event::Text(s) if s == " ")
                        && !matches!(
                            e,
                            egui::Event::Key {
                                key: Key::Space,
                                pressed: true,
                                ..
                            }
                        )
                });
            }

            if self.ime_active || ime_commit_in_frame {
                // Suppress Enter key events during IME composition/commit so pressing Enter
                // to accept an IME candidate does not blur TextEdit or send prematurely (#71).
                i.events.retain(|e| {
                    !matches!(
                        e,
                        egui::Event::Key {
                            key: Key::Enter,
                            ..
                        }
                    )
                });
            }
        });

        // No timer repaint: the worker owns the poll timer and every GuiTx send wakes the UI.

        let pal = self.palette();

        self.request_notification_permission_at_startup();
        Self::handle_frameless_resize(ctx);
        self.render_custom_title_bar(ctx, &pal);
        // Dev Inspector Panel
        if self.dev_mode && self.dev_panel_open {
            egui::TopBottomPanel::bottom("dev_inspector")
                .resizable(true)
                .default_height(250.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("Dev Inspector & Protocol Scanner");
                        ui.separator();
                        ui.selectable_value(
                            &mut self.dev_tab,
                            DevTab::Logs,
                            "Lưu lượng mạng (Logs)",
                        );
                        ui.selectable_value(
                            &mut self.dev_tab,
                            DevTab::Scanner,
                            "Quét lỗi hệ thống (Scanner)",
                        );
                        ui.selectable_value(
                            &mut self.dev_tab,
                            DevTab::CryptoState,
                            "Trạng thái Crypto & Keys",
                        );

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Làm mới quét").clicked() {
                                self.scanner_findings = logger::scan_logs();
                            }
                            if ui.button("Xóa log").clicked() {
                                logger::clear_entries();
                                self.selected_log = None;
                                self.scanner_findings.clear();
                            }
                        });
                    });
                    ui.separator();

                    match self.dev_tab {
                        DevTab::Logs => self.render_dev_logs(ui),
                        DevTab::Scanner => self.render_dev_scanner(ui),
                        DevTab::CryptoState => self.render_dev_crypto(ui),
                    }
                });
        }

        // Main Workspace
        if !self.is_logged_in {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(pal.bg_chat_canvas))
                .show(ctx, |ui| {
                    self.render_login_screen(ui, &pal);
                });
        } else {
            ctx.data_mut(|d| {
                d.insert_temp(
                    Id::new("markdown-options"),
                    (
                        self.settings.render_markdown,
                        self.settings.zalo_single_star_bold,
                    ),
                )
            });
            let before_draft = self.local_begin(ctx);
            self.render_chat_workspace(ctx, &pal);
            self.local_end(before_draft);
            self.render_local_window(ctx);
            self.render_doc_preview(ctx);
            self.render_contact_card_picker(ctx);
        }

        // Auto-notification modal for new GitHub Releases (works on both Login & Chat screens)
        self.render_update_notification_modal(ctx, &pal);
        #[cfg(target_os = "windows")]
        if !self.settings_modal_open || self.settings_tab != SettingsTab::Privacy {
            self.app_lock.cancel_editor();
        }

        #[cfg(target_os = "windows")]
        if self.app_lock.blocked() {
            // A settings button can lock late in this frame; cover its already-built shapes.
            ctx.layer_painter(egui::LayerId::new(
                egui::Order::Debug,
                Id::new("app-lock-late-curtain"),
            ))
            .rect_filled(ctx.screen_rect(), Rounding::ZERO, pal.bg_chat_canvas);
            self.app_lock.hide_title(ctx);
            let children = ctx.input(|input| {
                input
                    .raw
                    .viewports
                    .keys()
                    .copied()
                    .filter(|id| *id != egui::ViewportId::ROOT)
                    .collect::<Vec<_>>()
            });
            for id in children {
                ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }

        if !ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            let screen = ctx.screen_rect();
            ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                Id::new("window_border_overlay"),
            ))
            .rect_stroke(
                screen.shrink(0.5),
                Rounding::ZERO,
                Stroke::new(1.0_f32, pal.border),
            );
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        std::process::exit(0);
    }
}

// ---------------------------------------------------------------------------
// Screen Renderers
// ---------------------------------------------------------------------------

impl ZaloGuiApp {
    fn handle_frameless_resize(ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            return;
        }
        let screen = ctx.screen_rect();
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let border = 5.0_f32;
        let corner = 9.0_f32;
        let left = (pos.x - screen.left()).abs() <= border;
        let right = (screen.right() - pos.x).abs() <= border;
        let top = (pos.y - screen.top()).abs() <= border;
        let bottom = (screen.bottom() - pos.y).abs() <= border;

        let left_c = (pos.x - screen.left()).abs() <= corner;
        let right_c = (screen.right() - pos.x).abs() <= corner;
        let top_c = (pos.y - screen.top()).abs() <= corner;
        let bottom_c = (screen.bottom() - pos.y).abs() <= corner;

        let dir_and_cursor = if top_c && left_c && (top || left) {
            Some((egui::ResizeDirection::NorthWest, CursorIcon::ResizeNwSe))
        } else if top_c && right_c && (top || right) {
            Some((egui::ResizeDirection::NorthEast, CursorIcon::ResizeNeSw))
        } else if bottom_c && left_c && (bottom || left) {
            Some((egui::ResizeDirection::SouthWest, CursorIcon::ResizeNeSw))
        } else if bottom_c && right_c && (bottom || right) {
            Some((egui::ResizeDirection::SouthEast, CursorIcon::ResizeNwSe))
        } else if left {
            Some((egui::ResizeDirection::West, CursorIcon::ResizeHorizontal))
        } else if right {
            Some((egui::ResizeDirection::East, CursorIcon::ResizeHorizontal))
        } else if top {
            Some((egui::ResizeDirection::North, CursorIcon::ResizeVertical))
        } else if bottom {
            Some((egui::ResizeDirection::South, CursorIcon::ResizeVertical))
        } else {
            None
        };

        if let Some((dir, cursor)) = dir_and_cursor {
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary)) {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
            }
        }
    }

    fn render_custom_title_bar(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let total_unread = self.total_unread_count();
        if self.last_synced_icon_unread != Some(total_unread) {
            self.last_synced_icon_unread = Some(total_unread);
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(if total_unread == 0 {
                crate::APP_DISPLAY_NAME.to_owned()
            } else {
                format!("({total_unread}) {}", crate::APP_DISPLAY_NAME)
            }));
            if let Some(icon) = crate::gui::theme::load_app_icon_with_badge(total_unread) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(std::sync::Arc::new(icon))));
            }
        }

        egui::TopBottomPanel::top("custom_title_bar")
            .exact_height(32.0)
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_app)
                    .inner_margin(Margin {
                        left: 12.0,
                        right: 0.0,
                        top: 0.0,
                        bottom: 0.0,
                    })
                    .stroke(Stroke::new(1.0_f32, pal.border)),
            )
            .show(ctx, |ui| {
                let bar_rect = ui.max_rect();
                let mut buttons_left_x = bar_rect.right();

                ui.horizontal_centered(|ui| {
                    // 1. App Logo (20x20)
                    let (logo_rect, _) =
                        ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::hover());
                    if let Some(tex) = &self.app_logo_texture {
                        ui.painter().image(
                            tex.id(),
                            logo_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        ui.painter()
                            .rect_filled(logo_rect, Rounding::same(5.0), pal.primary);
                    }

                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(crate::APP_DISPLAY_NAME)
                            .color(pal.chrome_fg)
                            .size(13.5)
                            .strong(),
                    );

                    // Subtle "Native v<version>" pill badge
                    egui::Frame::none()
                        .fill(pal.chrome_pill_bg)
                        .rounding(Rounding::same(4.0))
                        .inner_margin(Margin::symmetric(5.0, 1.5))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                    .color(pal.chrome_pill_fg)
                                    .size(10.5)
                                    .strong(),
                            );
                        });

                    if total_unread > 0 {
                        ui.add_space(4.0);
                        egui::Frame::none()
                            .fill(pal.danger)
                            .rounding(Rounding::same(8.0))
                            .inner_margin(Margin::symmetric(6.0, 1.5))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{total_unread} tin mới"))
                                        .color(Color32::WHITE)
                                        .size(10.5)
                                        .strong(),
                                );
                            });
                    } else if self.is_logged_in && !self.local_profile_display_name().is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("·  {}", truncate_chars(self.local_profile_display_name(), 30)))
                                .color(pal.chrome_fg_muted)
                                .size(12.0),
                        );
                    }

                    // 2. Right-side Window Control Buttons
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;

                        // Close Button (46x32)
                        let (close_rect, close_resp) =
                            ui.allocate_exact_size(Vec2::new(46.0, 32.0), Sense::click());
                        if close_resp.hovered() {
                            ui.painter().rect_filled(
                                close_rect,
                                Rounding::ZERO,
                                Color32::from_rgb(232, 17, 35),
                            );
                        }
                        let close_fg = if close_resp.hovered() {
                            Color32::WHITE
                        } else {
                            pal.chrome_fg_muted
                        };
                        let cc = close_rect.center();
                        let d = 4.6_f32;
                        ui.painter().line_segment(
                            [Pos2::new(cc.x - d, cc.y - d), Pos2::new(cc.x + d, cc.y + d)],
                            Stroke::new(1.4_f32, close_fg),
                        );
                        ui.painter().line_segment(
                            [Pos2::new(cc.x + d, cc.y - d), Pos2::new(cc.x - d, cc.y + d)],
                            Stroke::new(1.4_f32, close_fg),
                        );
                        let close_resp =
                            close_resp.on_hover_text("Chạy nền (Ctrl+Q để thoát hẳn)");
                        if close_resp.clicked() || close_resp.secondary_clicked() {
                            #[cfg(target_os = "windows")]
                            self.app_lock.lock();
                            background::hide_app(ctx);
                        }

                        // Maximize / Restore Button (46x32)
                        let (max_rect, max_resp) =
                            ui.allocate_exact_size(Vec2::new(46.0, 32.0), Sense::click());
                        if max_resp.hovered() {
                            ui.painter()
                                .rect_filled(max_rect, Rounding::ZERO, pal.chrome_hover);
                        }
                        let max_fg = if max_resp.hovered() {
                            pal.chrome_fg
                        } else {
                            pal.chrome_fg_muted
                        };
                        let mc = max_rect.center();
                        if is_maximized {
                            let back = Rect::from_center_size(
                                Pos2::new(mc.x + 1.2, mc.y - 1.2),
                                Vec2::splat(7.8),
                            );
                            let front = Rect::from_center_size(
                                Pos2::new(mc.x - 1.2, mc.y + 1.2),
                                Vec2::splat(7.8),
                            );
                            ui.painter()
                                .rect_stroke(back, Rounding::same(1.0), Stroke::new(1.25_f32, max_fg));
                            ui.painter().rect_filled(
                                front,
                                Rounding::same(1.0),
                                if max_resp.hovered() {
                                    pal.chrome_hover
                                } else {
                                    pal.bg_app
                                },
                            );
                            ui.painter()
                                .rect_stroke(front, Rounding::same(1.0), Stroke::new(1.25_f32, max_fg));
                        } else {
                            let sq = Rect::from_center_size(mc, Vec2::splat(9.5));
                            ui.painter()
                                .rect_stroke(sq, Rounding::same(1.2), Stroke::new(1.3_f32, max_fg));
                        }
                        if max_resp
                            .on_hover_text(if is_maximized {
                                "Khôi phục kích thước"
                            } else {
                                "Phóng to toàn màn hình"
                            })
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                        }

                        // Minimize Button (46x32)
                        let (min_rect, min_resp) =
                            ui.allocate_exact_size(Vec2::new(46.0, 32.0), Sense::click());
                        if min_resp.hovered() {
                            ui.painter()
                                .rect_filled(min_rect, Rounding::ZERO, pal.chrome_hover);
                        }
                        let min_fg = if min_resp.hovered() {
                            pal.chrome_fg
                        } else {
                            pal.chrome_fg_muted
                        };
                        let mnc = min_rect.center();
                        ui.painter().line_segment(
                            [Pos2::new(mnc.x - 5.0, mnc.y), Pos2::new(mnc.x + 5.0, mnc.y)],
                            Stroke::new(1.4_f32, min_fg),
                        );
                        if min_resp.on_hover_text("Thu nhỏ").clicked() {
                            #[cfg(target_os="windows")]
                            self.app_lock.minimize();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }

                        // Quick Theme Toggle (36x32)
                        let (th_rect, th_resp) =
                            ui.allocate_exact_size(Vec2::new(36.0, 32.0), Sense::click());
                        if th_resp.hovered() {
                            ui.painter()
                                .rect_filled(th_rect, Rounding::ZERO, pal.chrome_hover);
                        }
                        let th_icon = if self.dark_mode {
                            lucide::SUN
                        } else {
                            lucide::MOON
                        };
                        ui.painter().text(
                            th_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            th_icon,
                            FontId::proportional(13.5),
                            if th_resp.hovered() {
                                pal.chrome_fg
                            } else {
                                pal.chrome_fg_muted
                            },
                        );
                        if th_resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Chuyển đổi giao diện Sáng / Tối")
                            .clicked()
                        {
                            self.set_theme(!self.dark_mode);
                        }

                        buttons_left_x = th_rect.left();

                        if let Some(ref upd) = self.update_info {
                            if upd.has_update {
                                ui.add_space(6.0);
                                let badge_txt = if self.update_downloading {
                                    let (dl, tot) = self.update_progress.unwrap_or((0, 0));
                                    if tot > 0 {
                                        let pct = ((dl as f64 / tot as f64) * 100.0).clamp(0.0, 100.0);
                                        format!("⏳ Đang cập nhật {pct:.0}%")
                                    } else {
                                        "⏳ Đang tải cập nhật…".to_string()
                                    }
                                } else {
                                    format!("🚀 Cập nhật mới v{}", upd.latest_version)
                                };
                                let upd_pill = egui::Button::new(
                                    RichText::new(badge_txt)
                                        .size(11.2)
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(pal.accent_online)
                                .rounding(Rounding::same(5.0));
                                let r = ui
                                    .add(upd_pill)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(format!(
                                        "Đã có phiên bản v{} trên GitHub Releases — Bấm để xem chi tiết & cập nhật tự động",
                                        upd.latest_version
                                    ));
                                buttons_left_x = r.rect.left() - 8.0;
                                if r.clicked() {
                                    self.update_modal_open = true;
                                    self.update_banner_dismissed = false;
                                }
                            }
                        }

                        if !self.is_logged_in && !self.threads.is_empty() {
                            ui.add_space(8.0);
                            let hist_btn = egui::Button::new(
                                RichText::new("Xem lịch sử đã lưu")
                                    .size(11.5)
                                    .color(pal.chrome_pill_fg)
                                    .strong(),
                            )
                            .fill(pal.chrome_pill_bg)
                            .stroke(Stroke::new(1.0_f32, pal.chrome_pill_fg.gamma_multiply(0.6)))
                            .rounding(Rounding::same(5.0));
                            let r = ui
                                .add(hist_btn)
                                .on_hover_cursor(CursorIcon::PointingHand);
                            buttons_left_x = r.rect.left() - 8.0;
                            if r.clicked() {
                                self.is_logged_in = true;
                            }
                        }
                    });
                });

                // 3. Interactive drag / double-click region covering everything left of the control buttons
                let drag_rect = Rect::from_min_max(
                    bar_rect.min,
                    Pos2::new((buttons_left_x - 2.0).max(bar_rect.left() + 40.0), bar_rect.max.y),
                );
                let drag_resp = ui.interact(
                    drag_rect,
                    Id::new("custom_title_bar_drag"),
                    Sense::click_and_drag(),
                );
                if drag_resp.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                } else if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
            });
    }

    fn render_login_screen(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        ui.vertical_centered(|ui| {
            let avail_h = ui.available_height();
            ui.add_space((avail_h * 0.08).max(20.0));
            if let Some(tex) = &self.app_logo_texture {
                ui.image((tex.id(), Vec2::new(64.0, 64.0)));
                ui.add_space(10.0);
            }
            ui.label(
                RichText::new("Đăng nhập Zalo")
                    .color(pal.primary)
                    .size(26.0)
                    .strong(),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("Khởi chạy nhẹ, bảo mật và đồng bộ tin nhắn thời gian thực")
                    .color(pal.text_secondary)
                    .size(13.5),
            );
            ui.add_space(18.0);

            egui::Frame::none()
                .fill(pal.bg_elevated)
                .rounding(Rounding::same(16.0))
                .stroke(Stroke::new(1.0_f32, pal.border))
                .inner_margin(Margin::symmetric(28.0, 24.0))
                .show(ui, |ui| {
                    ui.set_width(360.0);
                    ui.vertical_centered(|ui| {
                        {
                                if let Some(tex) = &self.qr_texture {
                                    egui::Frame::none()
                                        .fill(Color32::WHITE)
                                        .rounding(Rounding::same(12.0))
                                        .stroke(Stroke::new(1.0_f32, pal.border))
                                        .inner_margin(Margin::same(14.0))
                                        .show(ui, |ui| {
                                            ui.image((tex.id(), Vec2::new(240.0, 240.0)));
                                        });
                                } else {
                                    let (rect, _) = ui.allocate_exact_size(
                                        Vec2::new(268.0, 268.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        rect,
                                        Rounding::same(12.0),
                                        pal.bg_input,
                                    );
                                    ui.painter().rect_stroke(
                                        rect,
                                        Rounding::same(12.0),
                                        Stroke::new(1.0_f32, pal.border),
                                    );
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "Đang tải mã QR…",
                                        FontId::proportional(14.5),
                                        pal.text_secondary,
                                    );
                                }

                                ui.add_space(14.0);
                                ui.label(
                                    RichText::new(&self.qr_status)
                                        .color(pal.text_primary)
                                        .size(13.5),
                                );
                                ui.add_space(12.0);

                                let refresh_btn = egui::Button::new(
                                    RichText::new("Tạo / Làm mới mã QR")
                                        .size(13.5)
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(pal.primary)
                                .rounding(Rounding::same(8.0))
                                .min_size(Vec2::new(200.0, 36.0));

                                if ui
                                    .add(refresh_btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.qr_quick_failures = 0;
                                    self.request_new_qr("Đang xin mã QR…");
                                }

                                // Countdown + auto refresh (the official client rotates the QR too).
                                if let Some(exp) = self.qr_expires_at {
                                    let left = exp.saturating_duration_since(std::time::Instant::now());
                                    if left.is_zero() {
                                        self.request_new_qr("Mã QR đã hết hạn — đang lấy mã mới…");
                                    } else if !self.qr_scanned {
                                        ui.add_space(6.0);
                                        let secs = left.as_secs();
                                        ui.label(
                                            RichText::new(format!(
                                                "Mã QR tự làm mới sau {}:{:02}",
                                                secs / 60,
                                                secs % 60
                                            ))
                                            .size(12.0)
                                            .color(pal.text_muted),
                                        );
                                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                                    }
                                }

                                ui.add_space(14.0);
                                let help_title = format!(
                                    "{} Điện thoại báo “không có kết nối với máy chủ”?",
                                    if self.qr_help_open { lucide::CHEVRON_DOWN } else { lucide::CHEVRON_RIGHT }
                                );
                                if ui
                                    .add(
                                        egui::Label::new(RichText::new(help_title).size(12.5).color(pal.primary_hover))
                                            .sense(Sense::click()),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.qr_help_open = !self.qr_help_open;
                                }
                                if self.qr_help_open {
                                    ui.add_space(6.0);
                                    egui::Frame::none()
                                        .fill(pal.bg_input)
                                        .rounding(Rounding::same(8.0))
                                        .inner_margin(Margin::same(12.0))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                                ui.spacing_mut().item_spacing.y = 6.0;
                                                for step in [
                                                    "1. Thoát hẳn Zalo trên điện thoại (vuốt tắt khỏi danh sách ứng dụng đang chạy), mở lại rồi quét lại.",
                                                    "2. Bấm “Tạo / Làm mới mã QR” ở trên để lấy mã mới — mã cũ có thể đã hết hạn hoặc bị máy chủ huỷ.",
                                                    "3. Kiểm tra mạng của điện thoại (Wi-Fi / 4G), tắt VPN hoặc trình chặn quảng cáo nếu có.",
                                                    "4. Sau khi quét, bấm “Đăng nhập” trên điện thoại trong vòng vài phút.",
                                                ] {
                                                    ui.add(
                                                        egui::Label::new(RichText::new(step).size(12.5).color(pal.text_secondary))
                                                            .wrap(),
                                                    );
                                                }
                                            });
                                        });
                                }
                                                    }
                    });
                });
        });
    }

    /// Ask macOS for notification permission once per launch, as soon as the worker is up.
    /// macOS shows the prompt only while the status is `notDetermined`; later calls just
    /// report the stored decision, which also refreshes the Settings panel.
    fn request_notification_permission_at_startup(&mut self) {
        #[cfg(target_os = "macos")]
        {
            if self.startup_notification_request_sent {
                return;
            }
            let Some(tx) = WORKER_TX.get() else {
                return;
            };
            self.startup_notification_request_sent = true;
            if let Some(request_id) = self.notification_authorization.begin() {
                if tx
                    .send(WorkerCmd::RequestNotificationAuthorization { request_id })
                    .is_err()
                {
                    self.notification_authorization.finish(
                        request_id,
                        Err(crate::native_notifications::NotificationError::Io),
                    );
                }
            }
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        let text = msg.into();
        self.status_msg = text.clone();
        self.toast_notice = Some((text, std::time::Instant::now()));
    }

    fn delete_quick_message_image_if_unreferenced(&self, path: &str) {
        if self
            .quick_message_editor
            .as_ref()
            .and_then(|editor| editor.image_path.as_deref())
            == Some(path)
            || self
                .settings
                .quick_messages
                .iter()
                .any(|item| item.image_path.as_deref() == Some(path))
        {
            return;
        }
        if let Some(tx) = WORKER_TX.get() {
            let _ = tx.send(WorkerCmd::DeleteQuickMessageImage {
                path: path.to_string(),
            });
        }
    }

    fn open_quick_message_editor(&mut self, index: Option<usize>) {
        self.quick_message_editor = index
            .and_then(|index| {
                self.settings
                    .quick_messages
                    .get(index)
                    .map(|item| QuickMessageEditor::edit(index, item))
            })
            .or_else(|| index.is_none().then(QuickMessageEditor::create));
    }

    fn cancel_quick_message_editor(&mut self) {
        if let Some(editor) = self.quick_message_editor.take() {
            if editor.image_path != editor.original_image_path {
                if let Some(path) = editor.image_path {
                    self.delete_quick_message_image_if_unreferenced(&path);
                }
            }
        }
    }

    fn reset_history_writes(&mut self) {
        self.stop_open_video();
        self.thread_persist_pending = None;
        self.pending_catch_up = rush::CatchUp::default();
        self.thread_persist_ready = false;
        self.thread_persist_epoch = self.thread_persist_epoch.wrapping_add(1);
        self.clear_failed_sends();
        self.history_pages.reset();
        self.shared_archive_cache = None;
        self.reaction_inbox = Default::default();
    }

    fn reset_account_editors(&mut self) {
        self.thread_state_sync.reset();
        self.link_metadata_cache.clear();
        self.loading_link_previews.clear();
        self.reset_history_writes();
        self.member_lookup_cache = None;
        self.group_members_map.clear();
        self.fetching_group_members.clear();
        self.mention_member_retry_at.clear();
        self.unread_counts.clear();
        self.own_profile.close();
        self.group_poll.reset();
        self.contact_card_picker = None;
        self.schedule_modal_open = false;
        self.schedule_time = None;
        self.schedule_editing_id = None;
        self.schedule_text.clear();
        self.pending_attachment_downloads.clear();
        self.lock_hidden_chats();
        self.cancel_quick_message_editor();
        self.quick_message_manager_open = false;
        self.quick_message_delete_confirm = None;
        self.telex_state.invalidate();
    }

    fn toggle_composer_keyboard(&mut self) {
        self.settings.keyboard.enabled = !self.settings.keyboard.enabled;
        if !self.settings.save() {
            self.settings.keyboard.enabled = !self.settings.keyboard.enabled;
            self.show_toast("Chưa thể lưu kiểu gõ. Hãy thử lại.");
        }
        self.telex_state.invalidate();
        self.composer_focus_pending = true;
    }

    fn local_profile_display_name(&self) -> &str {
        self.settings
            .local_profile_names
            .get(&self.user_uin)
            .map(String::as_str)
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(&self.user_name)
    }

    fn open_direct_chat(
        &mut self,
        uid: String,
        name: String,
        avatar: Option<String>,
        preview: String,
    ) {
        if uid.is_empty() || uid == self.user_uin {
            return;
        }
        if let Some(index) = self
            .threads
            .iter()
            .position(|thread| thread.id == uid && !thread.is_group)
        {
            self.selected_thread_index = index;
        } else {
            self.threads.insert(
                0,
                Thread {
                    id: uid,
                    name,
                    avatar,
                    preview,
                    time: crate::ui::clock(),
                    is_group: false,
                    presentation: Default::default(),
                    unread: Default::default(),
                    messages: Vec::new(),
                },
            );
            self.selected_thread_index = 0;
            self.persist_threads_async();
        }
        self.contacts_view_open = false;
        self.search_query.clear();
    }

    fn save_local_profile_name(&mut self, name: String) {
        if self.user_uin.is_empty() || !self.is_logged_in {
            return;
        }
        if name.chars().count() > 80 || name.chars().any(char::is_control) {
            self.own_profile.local_name_error =
                Some("Tên riêng tối đa 80 ký tự và không chứa ký tự điều khiển.".into());
            return;
        }
        let owner = self.user_uin.clone();
        let old = self.settings.local_profile_names.remove(&owner);
        if !name.is_empty() {
            self.settings
                .local_profile_names
                .insert(owner.clone(), name);
        }
        if self.settings.save() {
            self.own_profile.local_name_error = None;
            self.show_toast("Đã lưu tên riêng trong Zalite");
        } else {
            self.settings.local_profile_names.remove(&owner);
            if let Some(old) = old {
                self.settings.local_profile_names.insert(owner, old);
            }
            self.own_profile.local_name_error = Some("Chưa thể lưu tên riêng. Hãy thử lại.".into());
        }
    }

    fn open_own_profile(&mut self) {
        let owner = self.user_uin.clone();
        if !self.own_profile.open || self.own_profile.owner_uid != owner {
            self.own_profile.local_name = self
                .settings
                .local_profile_names
                .get(&owner)
                .cloned()
                .unwrap_or_default();
            self.own_profile.local_name_error = None;
        }
        self.own_profile.begin_load(owner.clone());
        let request_id = self.own_profile.request_id;
        if !WORKER_TX.get().is_some_and(|worker| {
            worker
                .send(WorkerCmd::LoadOwnProfile {
                    owner_uid: owner.clone(),
                    request_id,
                })
                .is_ok()
        }) {
            self.own_profile.accept_loaded(
                &owner,
                request_id,
                Err("Chưa thể tải hồ sơ. Hãy thử lại.".into()),
            );
        }
    }

    fn render_own_profile(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if self.own_profile.open && self.own_profile.owner_uid != self.user_uin {
            self.own_profile.close();
        }
        match profile_editor::render(ctx, &mut self.own_profile, pal) {
            profile_editor::EditorAction::None => {}
            profile_editor::EditorAction::Reload => self.open_own_profile(),
            profile_editor::EditorAction::SaveLocalName(name) => self.save_local_profile_name(name),
            profile_editor::EditorAction::Save(draft) => {
                let owner = self.user_uin.clone();
                let request_id = self.own_profile.request_id;
                if !WORKER_TX.get().is_some_and(|worker| {
                    worker
                        .send(WorkerCmd::SaveOwnProfile {
                            owner_uid: owner.clone(),
                            request_id,
                            draft,
                        })
                        .is_ok()
                }) {
                    self.own_profile.accept_saved(
                        &owner,
                        request_id,
                        Err("Chưa thể lưu hồ sơ. Hãy thử lại.".into()),
                    );
                }
            }
        }
    }

    fn pick_quick_message_image(&mut self) {
        self.request_quick_message_image(false);
    }

    fn paste_quick_message_image(&mut self) {
        self.request_quick_message_image(true);
    }

    fn request_quick_message_image(&mut self, clipboard: bool) {
        let Some(editor) = self.quick_message_editor.as_mut() else {
            return;
        };
        self.quick_message_image_request_id = self.quick_message_image_request_id.wrapping_add(1);
        let request_id = self.quick_message_image_request_id;
        editor.image_loading = true;
        editor.image_request_id = Some(request_id);
        editor.error = None;
        if WORKER_TX.get().map_or(true, |tx| {
            let command = if clipboard {
                WorkerCmd::PasteQuickMessageImage {
                    owner_uid: self.user_uin.clone(),
                    request_id,
                }
            } else {
                WorkerCmd::PickQuickMessageImage { request_id }
            };
            tx.send(command).is_err()
        }) {
            editor.image_loading = false;
            editor.image_request_id = None;
            editor.error = Some("Chưa thể thêm ảnh. Hãy thử lại.".into());
        }
    }

    fn commit_quick_message_editor(&mut self) -> Result<(), String> {
        let Some(mut editor) = self.quick_message_editor.take() else {
            return Err("Không có tin nhắn nhanh đang chỉnh sửa".into());
        };
        editor.shortcut = editor.shortcut.trim().to_string();
        if let Err(error) = crate::quick_messages::validate_shortcut(
            &editor.shortcut,
            &self.settings.quick_messages,
            editor.editing_index,
        ) {
            editor.error = Some(error.clone());
            self.quick_message_editor = Some(editor);
            return Err(error);
        }
        if editor.content.trim().is_empty() && editor.image_path.is_none() {
            let error = "Hãy nhập nội dung hoặc đính kèm một ảnh".to_string();
            editor.error = Some(error.clone());
            self.quick_message_editor = Some(editor);
            return Err(error);
        }
        if editor.editing_index.is_none()
            && self.settings.quick_messages.len() >= crate::quick_messages::MAX_ITEMS
        {
            let error = format!(
                "Chỉ lưu tối đa {} tin nhắn nhanh",
                crate::quick_messages::MAX_ITEMS
            );
            editor.error = Some(error.clone());
            self.quick_message_editor = Some(editor);
            return Err(error);
        }
        if editor
            .editing_index
            .is_some_and(|index| index >= self.settings.quick_messages.len())
        {
            let error = "Tin nhắn nhanh đã bị thay đổi, hãy mở lại trình chỉnh sửa".to_string();
            editor.error = Some(error.clone());
            self.quick_message_editor = Some(editor);
            return Err(error);
        }
        editor.content = editor
            .content
            .trim()
            .chars()
            .take(crate::quick_messages::MAX_CONTENT_CHARS)
            .collect();
        editor.group = editor
            .group
            .trim()
            .chars()
            .filter(|ch| !ch.is_control())
            .take(crate::quick_messages::MAX_GROUP_CHARS)
            .collect();
        let item = crate::quick_messages::QuickMessage {
            shortcut: editor.shortcut,
            content: editor.content,
            image_path: editor.image_path,
            group: editor.group,
        };
        let old_path = if let Some(index) = editor.editing_index {
            let Some(slot) = self.settings.quick_messages.get_mut(index) else {
                return Err("Tin nhắn nhanh đã bị thay đổi, hãy mở lại trình chỉnh sửa".into());
            };
            let old = slot.image_path.clone();
            *slot = item;
            old
        } else {
            self.settings.quick_messages.push(item);
            None
        };
        self.settings.save();
        if let Some(path) = old_path {
            self.delete_quick_message_image_if_unreferenced(&path);
        }
        Ok(())
    }

    fn remove_quick_message(&mut self, index: usize) {
        if index >= self.settings.quick_messages.len() {
            return;
        }
        let removed = self.settings.quick_messages.remove(index);
        self.settings.save();
        if let Some(path) = removed.image_path {
            self.delete_quick_message_image_if_unreferenced(&path);
        }
    }
}

impl ZaloGuiApp {
    /// Ask the worker for a fresh login QR (manual button, expiry or a failed scan).
    fn request_new_qr(&mut self, status: &str) {
        self.login_in_progress = true;
        self.qr_status = status.to_string();
        self.qr_expires_at = None;
        self.qr_scanned = false;
        self.qr_last_auto_refresh = Some(std::time::Instant::now());
        if let Some(tx) = WORKER_TX.get() {
            let _ = tx.send(WorkerCmd::RequestQr);
        }
    }
}

#[cfg(test)]
mod tests {
    fn history_fixture(chat_count: usize, rows: usize, text_size: usize) -> Vec<super::Thread> {
        (0..chat_count)
            .map(|chat| super::Thread {
                id: format!("fixture-chat-{chat}"),
                messages: (0..rows)
                    .map(|row| super::ChatMessage {
                        id: (chat * 100_000 + row + 1).to_string(),
                        ts: (row + 1) as i64,
                        text: format!("{row} {}", "a".repeat(text_size)),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn saving_one_live_chat_preserves_the_other_chat_and_the_startup_cache() {
        let mut threads = history_fixture(2, 40, 16);
        let mut store = crate::store::MessageStore::open(":memory:").unwrap();
        crate::store::persist_threads(&mut store, &threads).unwrap();

        threads[0].messages.push(super::ChatMessage {
            id: "41".into(),
            ts: 41,
            text: "new arrival".into(),
            ..Default::default()
        });
        let updated = threads[0].id.clone();
        let (rows, cache) = super::ThreadPersistScope::Changed(
            [(updated.clone(), ["41".to_owned()].into())].into()
        )
            .into_snapshot(&threads);
        let cache = cache.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].messages.len(), 1);
        assert_eq!(rows[0].messages[0].id, "41");
        assert_eq!(cache.len(), 2);
        assert_eq!(cache[0].messages.last().unwrap().id, "41");
        assert_eq!(cache[1].messages.last().unwrap().id, "100040");
        assert!(cache.iter().all(|thread| {
            thread.messages.len() == crate::store::MessageStore::PRELOAD_MSGS
        }));
        crate::store::persist_threads(&mut store, &rows).unwrap();
        assert_eq!(store.messages_for(&updated, 100).unwrap().len(), 41);
        assert_eq!(store.messages_for(&threads[1].id, 100).unwrap().len(), 40);
    }

    #[test]
    #[ignore = "process memory probe, run in a separate test process for each snapshot scope"]
    fn process_memory_while_staging_history_snapshot() {
        let scope = match std::env::var("ZALITE_SNAPSHOT_PROBE").as_deref() {
            Ok("full") => super::ThreadPersistScope::All,
            Ok("changed") => super::ThreadPersistScope::Changed(
                [("fixture-chat-0".into(), ["500".to_owned()].into())].into()
            ),
            _ => panic!("set ZALITE_SNAPSHOT_PROBE to full or changed"),
        };
        let threads = history_fixture(64, 500, 1024);
        println!("snapshot-probe source_ready");
        std::thread::sleep(std::time::Duration::from_secs(3));
        let (updated, cache) = scope.into_snapshot(&threads);
        let rows = updated.iter().map(|t| t.messages.len()).sum::<usize>()
            + cache.as_ref().map_or(0, |cache| cache.iter().map(|t| t.messages.len()).sum());
        println!("snapshot-probe staged {rows}");
        std::thread::sleep(std::time::Duration::from_secs(4));
        std::hint::black_box((threads, updated, cache));
    }

    #[test]
    fn renamed_member_updates_cached_lookup_without_changing_member_count() {
        let ctx = super::egui::Context::default();
        let mut app = super::ZaloGuiApp::test_stub(&ctx);
        app.is_logged_in = true;
        app.user_uin = "owner".into();
        let group = "group_test";
        app.threads.push(super::Thread { id: group.into(), is_group: true, ..Default::default() });
        let member = |name: &str, avatar: &str| crate::chat::SidebarMember {
            id: "member".into(), name: name.into(), avatar: Some(avatar.into()), role: String::new(),
        };
        app.group_members_map.insert(group.into(), vec![member("Tên cũ", "old.png")]);
        let first = app.cached_group_member_maps(group);
        assert!(std::rc::Rc::ptr_eq(&first, &app.cached_group_member_maps(group)));
        let _ = app.event_tx.send(super::GuiEvent::GroupMembersLoaded {
            owner_uid: "owner".into(), group_id: group.into(), members: vec![member("Tên mới", "new.png")],
        });
        let _ = ctx.run(super::egui::RawInput::default(), |ctx| app.check_events(ctx));
        let second = app.cached_group_member_maps(group);
        assert_eq!(second.name_by_uid["member"], "Tên mới");
        assert_eq!(second.avatar_by_key["member"], "new.png");
        app.group_members_map.clear();
        let _ = app.event_tx.send(super::GuiEvent::GroupMembersLoaded {
            owner_uid: "owner".into(), group_id: group.into(), members: Vec::new(),
        });
        let _ = ctx.run(super::egui::RawInput::default(), |ctx| app.check_events(ctx));
        assert_eq!(app.group_members(group)[0].name, "Tên mới");
    }

    #[test]
    fn shared_archive_reuses_contents_until_history_changes() {
        let ctx = super::egui::Context::default();
        let mut app = super::ZaloGuiApp::test_stub(&ctx);
        app.threads.push(super::Thread {
            id: "room".into(), messages: vec![super::ChatMessage { id: "1".into(), ..Default::default() }],
            ..Default::default()
        });
        let first = app.shared_archive_for("room");
        assert!(std::rc::Rc::ptr_eq(&first, &app.shared_archive_for("room")));
        app.threads[0].messages[0].text = "https://example.invalid".into();
        app.persist_threads_async();
        assert!(!std::rc::Rc::ptr_eq(&first, &app.shared_archive_for("room")));
    }

    use super::{is_newer_semver, phone_sync_completion_message, video_position_seconds};

    #[test]
    fn background_close_defaults_on_for_legacy_settings_and_preserves_choice() {
        let legacy: super::AppSettings = serde_json::from_str("{}").unwrap();
        assert!(legacy.run_in_background_on_close);
        for enabled in [false, true] {
            let settings: super::AppSettings = serde_json::from_value(serde_json::json!({
                "run_in_background_on_close": enabled
            }))
            .unwrap();
            let restored: super::AppSettings =
                serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
            assert_eq!(restored.run_in_background_on_close, enabled);
        }
    }

    #[test]
    fn phone_platform_requires_a_choice_and_preserves_both_platforms() {
        let settings: super::AppSettings = serde_json::from_str("{}").unwrap();
        assert!(serde_json::to_value(&settings).unwrap()["phone_sync_platform"].is_null());
        for platform in ["Android", "Ios"] {
            let settings: super::AppSettings =
                serde_json::from_value(serde_json::json!({"phone_sync_platform": platform}))
                    .unwrap();
            let restored: super::AppSettings =
                serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
            assert_eq!(
                serde_json::to_value(restored).unwrap()["phone_sync_platform"],
                platform
            );
        }
    }

    #[test]
    fn legacy_appearance_migrates_once_then_preserves_explicit_light() {
        let mut settings: super::AppSettings =
            serde_json::from_str(r#"{"theme_mode":"light"}"#).unwrap();
        assert!(settings.migrate_appearance());
        assert_eq!(settings.theme_mode, "dark");
        settings.theme_mode = "light".into();
        let mut reopened: super::AppSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert!(!reopened.migrate_appearance());
        assert_eq!(reopened.theme_mode, "light");
    }

    #[test]
    fn legacy_green_accent_migrates_to_pink_while_custom_color_is_preserved() {
        // Legacy v1 setting with neon green migrates to default pink #CBA6F7.
        let mut green: super::AppSettings = serde_json::from_value(serde_json::json!({
            "appearance_version": 1,
            "neon": { "enabled": true, "color_rgb": [0, 167, 2], "brightness": 35 }
        }))
        .unwrap();
        assert!(green.migrate_appearance());
        assert_eq!(green.appearance_version, 2);
        assert_eq!(green.neon.color_rgb, [203, 166, 247]);

        // Dark theme keeps black bubbles while primary decoration is #CBA6F7.
        let pal = super::ThemePalette::dark().with_neon(green.neon);
        assert_eq!(pal.primary, super::Color32::from_rgb(0xcb, 0xa6, 0xf7));
        assert_eq!(
            pal.bg_chat_canvas,
            super::Color32::from_rgb(0x06, 0x06, 0x08)
        );
        assert_eq!(
            pal.bubble_out_bg,
            super::Color32::from_rgb(0x14, 0x14, 0x1b)
        );
        assert_eq!(pal.bubble_in_bg, super::Color32::from_rgb(0x10, 0x10, 0x15));

        // Legacy v1 setting with a user-chosen non-green custom color (Sapphire) is preserved.
        let mut custom: super::AppSettings = serde_json::from_value(serde_json::json!({
            "appearance_version": 1,
            "neon": { "enabled": true, "color_rgb": [116, 199, 236], "brightness": 40 }
        }))
        .unwrap();
        assert!(custom.migrate_appearance());
        assert_eq!(custom.appearance_version, 2);
        assert_eq!(custom.neon.color_rgb, [116, 199, 236]);

        // Explicit green chosen AFTER migration (appearance_version == 2) is preserved.
        let mut post_v2_green: super::AppSettings = serde_json::from_value(serde_json::json!({
            "appearance_version": 2,
            "neon": { "enabled": true, "color_rgb": [0, 167, 2], "brightness": 35 }
        }))
        .unwrap();
        assert!(!post_v2_green.migrate_appearance());
        assert_eq!(post_v2_green.neon.color_rgb, [0, 167, 2]);
    }

    #[test]
    fn archive_queues_thumbnails_only_when_their_tiles_are_visible() {
        let ctx = super::egui::Context::default();
        super::setup_custom_fonts(&ctx);
        let mut app = super::ZaloGuiApp::test_stub(&ctx);
        app.is_logged_in = true;
        app.info_drawer_open = true;
        let pal = super::ThemePalette::dark();
        pal.apply_to_ctx(&ctx);

        let photos = 52;
        let url_for = |index| format!("https://f45-zpg-r.zdn.vn/fixture/workload-{index}.jpg");
        app.threads.push(super::Thread {
            id: "archive-test".into(),
            name: "Nhóm thử kho ảnh".into(),
            is_group: true,
            messages: (0..1000)
                .map(|index| super::ChatMessage {
                    id: index.to_string(),
                    sender: "Thành viên".into(),
                    text: if index < photos {
                        "[Hình ảnh]"
                    } else {
                        "Tin thử nghiệm"
                    }
                    .into(),
                    link_url: (index < photos).then(|| url_for(index)),
                    ts: 1760000000000 + i64::from(index) * 1000,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });

        let screen = super::Rect::from_min_size(super::Pos2::ZERO, super::Vec2::new(1500.0, 900.0));
        let draw = |app: &mut super::ZaloGuiApp, events| {
            let _ = ctx.run(
                super::egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| app.render_chat_workspace(ctx, &pal),
            );
        };
        let keys: Vec<_> = (0..photos)
            .map(|index| format!("thumb_{}", crate::crypto::md5_hex(&url_for(index))))
            .collect();

        draw(&mut app, Vec::new());
        let initially_queued = keys
            .iter()
            .filter(|key| app.loading_stickers.is_pending(key))
            .count();
        println!("archive-initial: {initially_queued}/{photos} thumbnail requests");
        assert!(
            app.loading_stickers.is_pending(&keys[keys.len() - 1]),
            "the newest visible tile must request a thumbnail"
        );
        assert!(
            initially_queued <= 12,
            "off-screen tiles must not request thumbnails"
        );
        assert!(
            !app.loading_stickers.is_pending(&keys[0]),
            "the oldest tile starts below the viewport"
        );

        for _ in 0..20 {
            draw(
                &mut app,
                vec![
                    super::egui::Event::PointerMoved(super::Pos2::new(1340.0, 440.0)),
                    super::egui::Event::MouseWheel {
                        unit: super::egui::MouseWheelUnit::Point,
                        delta: super::Vec2::new(0.0, -340.0),
                        modifiers: super::egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(
            app.loading_stickers.is_pending(&keys[0]),
            "scrolling must admit a newly visible thumbnail"
        );
    }

    #[test]
    fn catch_up_merges_overlapping_snapshots_without_widening_the_open_chat() {
        let ctx = super::egui::Context::default();
        super::setup_custom_fonts(&ctx);
        let mut app = super::ZaloGuiApp::test_stub(&ctx);
        app.is_logged_in = true;
        let snapshot = |from: i64, to: i64| super::Thread {
            id: "reconnect-fixture".into(),
            name: "Nhóm thử khi có mạng lại".into(),
            is_group: true,
            messages: (from..to)
                .map(|number| super::ChatMessage {
                    id: (100000 + number).to_string(),
                    ts: 1760000000000 + number * 1000,
                    text: format!("Tin thử {number}"),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        app.threads.push(snapshot(0, 1));
        app.chat_render_window = ("reconnect-fixture".into(), super::CHAT_RENDER_STEP);
        for thread in [snapshot(0, 600), snapshot(400, 1000)] {
            app.event_tx
                .send(super::GuiEvent::ThreadsHydrated(vec![thread]))
                .unwrap();
        }
        for _ in 0..3 {
            let _ = ctx.run(super::egui::RawInput::default(), |ctx| app.check_events(ctx));
        }

        let active = &app.threads[app.selected_thread_index];
        assert_eq!(active.id, "reconnect-fixture");
        assert_eq!(active.messages.len(), 1000);
        assert_eq!(active.messages.first().unwrap().id, "100000");
        assert_eq!(active.messages.last().unwrap().id, "100999");
        assert!(
            app.unread_counts.is_empty(),
            "replayed history is not new unread activity"
        );
        println!(
            "reconnect: {} unique messages, {} timeline rows in render window",
            active.messages.len(),
            app.chat_render_window.1
        );
        assert_eq!(app.chat_render_window.1, super::CHAT_RENDER_STEP);
    }

    #[test]
    fn pagination_and_catch_up_grow_the_window_when_needed_for_existing_rows() {
        let ctx = super::egui::Context::default();
        super::setup_custom_fonts(&ctx);
        let mut app = super::ZaloGuiApp::test_stub(&ctx);
        app.is_logged_in = true;
        let sample = |thread: &str, number: i64| super::Thread {
            id: thread.into(),
            name: thread.into(),
            is_group: true,
            messages: vec![super::ChatMessage {
                id: number.to_string(),
                ts: 1760000000000 + number * 1000,
                text: format!("Tin thử {number}"),
                ..Default::default()
            }],
            ..Default::default()
        };
        app.threads = vec![sample("a", 2), sample("b", 2)];
        let initial_limit = super::CHAT_RENDER_STEP;
        app.chat_render_window = ("a".into(), initial_limit);
        let apply = |app: &mut super::ZaloGuiApp, event| {
            app.event_tx.send(event).unwrap();
            let _ = ctx.run(super::egui::RawInput::default(), |ctx| app.check_events(ctx));
            app.chat_render_window.1
        };

        assert_eq!(apply(&mut app, super::GuiEvent::HistoryPageLoaded(sample("b", 1))), initial_limit);
        assert_eq!(apply(&mut app, super::GuiEvent::HistoryPageLoaded(sample("a", 1))), initial_limit);
        app.history_auto_load_inflight = Some(("a".into(), 2));
        assert_eq!(apply(&mut app, super::GuiEvent::HistoryPageLoaded(sample("a", 0))), initial_limit + 1);
        assert_eq!(app.history_prepend_anchor, Some(("a".into(), "1".into())));

        app.history_auto_load_inflight = None;
        app.history_prepend_anchor = None;
        app.chat_reading_history = true;
        assert_eq!(apply(&mut app, super::GuiEvent::ThreadsHydrated(vec![sample("a", 3)])), initial_limit + 2);
        assert_eq!(app.history_prepend_anchor, None);
        assert_eq!(apply(&mut app, super::GuiEvent::ThreadsHydrated(vec![sample("a", -1)])), initial_limit + 3);
        assert_eq!(app.history_prepend_anchor, Some(("a".into(), "0".into())));
    }

    #[test]
    fn repeated_chat_switches_keep_avatars_cached_and_measure_frame_time() {
        let ctx = super::egui::Context::default();
        super::setup_custom_fonts(&ctx);
        let mut app = super::ZaloGuiApp::test_stub(&ctx);
        app.is_logged_in = true;
        app.user_name = "Nguyễn Văn Minh Khang".into();
        app.user_uin = "900012345678901234".into();
        app.cached_palette = super::ThemePalette::dark();
        app.cached_palette.apply_to_ctx(&ctx);

        let mut avatar_keys = Vec::new();
        for i in 0..12 {
            let ava_url = format!("https://s120-ava-talk.zadn.vn/switch_bench_{i}.jpg");
            let file_key =
                crate::chat::avatar_file_key(Some(&ava_url)).unwrap_or_else(|| ava_url.clone());
            let tex_key = format!("ava_{}", crate::crypto::md5_hex(&file_key));
            let tex = ctx.load_texture(
                &tex_key,
                super::egui::ColorImage::new([48, 48], super::Color32::from_rgb(203, 166, 247)),
                super::TextureOptions::LINEAR,
            );
            app.sticker_textures.insert(tex_key.clone(), tex);
            avatar_keys.push(tex_key);

            let messages = (0..80)
                .map(|m| super::ChatMessage {
                    id: format!("t{i}-m{m}"),
                    sender: format!("Thành viên {}", m % 5),
                    text: format!("Tin nhắn thử nghiệm số {m} trong hội thoại {i}"),
                    is_outgoing: m % 3 == 0,
                    time: "09:42".into(),
                    ts: 1760000000000 + (m as i64) * 1000,
                    ..Default::default()
                })
                .collect();
            app.threads.push(super::Thread {
                id: format!("bench-thread-{i}"),
                name: format!("Nhóm thử nghiệm {i}"),
                avatar: Some(ava_url),
                is_group: i % 2 == 0,
                messages,
                ..Default::default()
            });
        }

        // Inject 20 large 1024x1024 chat photos (~80 MiB total, exceeding the 64 MiB photo LRU).
        for p in 0..20 {
            let key = format!("msg_bench_photo_{p}");
            let tex = ctx.load_texture(
                &key,
                super::egui::ColorImage::new([1024, 1024], super::Color32::DARK_GRAY),
                super::TextureOptions::LINEAR,
            );
            app.sticker_textures.insert(key, tex);
        }

        let screen = super::Rect::from_min_size(super::Pos2::ZERO, super::Vec2::new(1280.0, 800.0));
        let mut frame_us = Vec::with_capacity(50);
        for step in 0..50 {
            app.selected_thread_index = step % app.threads.len();
            app.chat_render_window = (
                app.threads[app.selected_thread_index].id.clone(),
                super::CHAT_RENDER_STEP,
            );
            let started = std::time::Instant::now();
            let pal = app.cached_palette;
            let _ = ctx.run(
                super::egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| {
                    app.render_chat_workspace(ctx, &pal);
                },
            );
            frame_us.push(started.elapsed().as_micros());
        }

        for key in &avatar_keys {
            assert!(
                app.sticker_textures.contains_key(key),
                "avatar texture {key} was evicted after 50 chat switches"
            );
        }
        let avg_us: u128 = frame_us.iter().sum::<u128>() / frame_us.len() as u128;
        let max_us: u128 = *frame_us.iter().max().unwrap_or(&0);
        frame_us.sort_unstable();
        let p95_us = frame_us[(frame_us.len() * 95).div_ceil(100) - 1];
        println!(
            "chat-switch-50: avg_frame_ms={:.2}, p95_frame_ms={:.2}, max_frame_ms={:.2}, avatars_retained={}/{}",
            avg_us as f64 / 1000.0,
            p95_us as f64 / 1000.0,
            max_us as f64 / 1000.0,
            avatar_keys.len(),
            avatar_keys.len()
        );
    }

    #[test]
    fn theme_defaults_to_catppuccin_dark_and_preserves_saved_choice() {
        let settings: super::AppSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.theme_mode, "dark");
        for mode in ["light", "dark"] {
            let settings: super::AppSettings =
                serde_json::from_value(serde_json::json!({"theme_mode": mode})).unwrap();
            let restored: super::AppSettings =
                serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
            assert_eq!(restored.theme_mode, mode);
        }
    }

    #[test]
    fn quick_messages_roundtrip_and_legacy_call_replies_are_ignored() {
        let settings: super::AppSettings = serde_json::from_value(serde_json::json!({
            "quick_messages_enabled": false,
            "quick_messages": [{
                "shortcut": "github",
                "content": "Hồ sơ GitHub",
                "image_path": "quick-message-images/github.png"
            }],
            "quick_reply_enabled": true,
            "quick_reply_items": ["Mẫu cũ"]
        }))
        .unwrap();
        assert!(!settings.quick_messages_enabled);
        assert_eq!(settings.quick_messages.len(), 1);
        assert_eq!(settings.quick_messages[0].shortcut, "github");

        let saved = serde_json::to_value(&settings).unwrap();
        assert!(saved.get("quick_reply_enabled").is_none());
        assert!(saved.get("quick_reply_items").is_none());
        assert_eq!(
            saved["quick_messages"][0]["image_path"],
            "quick-message-images/github.png"
        );
    }

    #[test]
    fn settings_load_sanitizes_quick_messages_from_disk() {
        let temp = crate::data_dir::PrivateTempDir::new("quick-message-settings-test").unwrap();
        let path = temp.path().join("app_settings.json");
        crate::data_dir::write_private_file(
            &path,
            br#"{
                "quick_messages": [
                    {"shortcut":"valid","content":"Xin chao","image_path":null},
                    {"shortcut":"bad shortcut","content":"Bo qua","image_path":null},
                    {"shortcut":"empty","content":"","image_path":"../outside.png"}
                ]
            }"#,
        )
        .unwrap();

        let settings = super::AppSettings::load_from(&path);
        assert_eq!(settings.quick_messages.len(), 1);
        assert_eq!(settings.quick_messages[0].shortcut, "valid");
    }

    #[test]
    fn sent_message_reconciles_when_server_push_arrives_first() {
        let mut thread = crate::chat::Thread::default();
        let server = crate::chat::ChatMessage {
            id: "server-a".into(),
            client_message_id: "client-a".into(),
            text: "Server push".into(),
            is_outgoing: true,
            delivery: crate::message_model::DeliveryState::Delivered,
            ..Default::default()
        };
        super::merge_sent_message(&mut thread, server.clone());
        for local_id in ["out_client-a", "server-a"] {
            super::merge_sent_message(
                &mut thread,
                crate::chat::ChatMessage {
                    id: local_id.into(),
                    client_message_id: "client-a".into(),
                    text: "Local echo".into(),
                    is_outgoing: true,
                    ..Default::default()
                },
            );
            assert_eq!(thread.messages.len(), 1);
            assert_eq!(thread.messages[0].id, "server-a");
            assert_eq!(thread.messages[0].delivery, server.delivery);
        }
    }

    #[test]
    fn delayed_local_ack_preserves_server_chronology() {
        let mut thread = crate::chat::Thread::default();
        for (id, client, ts) in [
            ("server-a", "client-a", 1000),
            ("server-b", "client-b", 2000),
        ] {
            thread.messages.push(crate::chat::ChatMessage {
                id: id.into(),
                client_message_id: client.into(),
                ts,
                time: ts.to_string(),
                is_outgoing: true,
                ..Default::default()
            });
        }
        for ack_id in ["out_client-a", "server-a"] {
            super::merge_sent_message(
                &mut thread,
                crate::chat::ChatMessage {
                    id: ack_id.into(),
                    client_message_id: "client-a".into(),
                    ts: 3000,
                    time: "3000".into(),
                    is_outgoing: true,
                    ..Default::default()
                },
            );
            let chronology: Vec<_> = thread
                .messages
                .iter()
                .map(|message| (message.id.as_str(), message.ts, message.time.as_str()))
                .collect();
            assert_eq!(
                chronology,
                [("server-a", 1000, "1000"), ("server-b", 2000, "2000")]
            );
        }
    }

    #[test]
    fn semver_comparison_handles_v_prefix_and_prerelease() {
        assert!(is_newer_semver("v0.0.2", "0.0.1"));
        assert!(is_newer_semver("0.1.0", "0.0.9"));
        assert!(is_newer_semver("V1.0.0-beta.1", "0.9.9"));
        assert!(!is_newer_semver("v0.0.1", "0.0.1"));
        assert!(!is_newer_semver("0.0.1", "0.0.2"));
    }

    #[test]
    fn phone_sync_completion_reports_only_observed_phone_insertions() {
        let text = phone_sync_completion_message(15, 3, false, None, 12, true);
        assert!(text.contains("12 tin từ điện thoại"));
        assert!(text.contains("3 tin mới từ Cloud/Nhóm"));
        assert!(!text.contains("chưa được tải"));
    }

    #[test]
    fn phone_sync_completion_does_not_claim_phone_messages_were_imported() {
        let none = phone_sync_completion_message(0, 0, false, None, 0, false);
        assert!(none.contains("Lịch sử điện thoại chưa được tải vào ứng dụng"));
        assert!(none.contains("0 tin mới từ Cloud/Nhóm"));
        assert!(!none.contains("hoàn tất"));

        let cloud = phone_sync_completion_message(12, 3, false, None, 0, false);
        assert!(cloud.contains("12 tin mới từ Cloud/Nhóm (3 hội thoại)"));
        assert!(cloud.contains("Lịch sử điện thoại chưa được tải vào ứng dụng"));

        let failed = phone_sync_completion_message(0, 0, false, Some("network"), 0, false);
        assert!(failed.contains("Đồng bộ thất bại: network"));
    }

    #[test]
    fn video_position_advances_only_while_playing_and_clamps_to_duration() {
        assert_eq!(video_position_seconds(4.0, 3.5, Some(16.0)), 7.5);
        assert_eq!(video_position_seconds(14.0, 4.0, Some(16.0)), 16.0);
        assert_eq!(video_position_seconds(4.0, 0.0, None), 4.0);
    }
}

/// Construct a synthetic workspace with no session worker or outbound requests.
///
/// # Errors
/// Returns an error if the local HTTP client cannot be initialized.
#[cfg(feature = "ui-preview")]
pub fn offline_compact_preview(cc: &eframe::CreationContext<'_>) -> anyhow::Result<ZaloGuiApp> {
    let mut app = ZaloGuiApp::new_with_worker(
        cc,
        Session::new(false, false, false)?,
        false,
        Vec::new(),
        false,
    );
    app.startup_maximized = true;
    if std::env::args().any(|a| a == "--appearance") {
        app.settings_modal_open = true;
        app.settings_tab = SettingsTab::Appearance;
    }
    app.settings.enable_notifications = false;
    app.is_logged_in = true;
    app.user_name = "Minh".into();
    app.user_uin = "preview-user".into();
    app.status_msg = "Dữ liệu giả · Không kết nối mạng".into();
    app.friend_status_map.insert(
        "preview-thread".into(),
        crate::chat::FriendshipStatus::Friend,
    );
    app.dark_mode = true;
    app.cached_palette = ThemePalette::dark();
    app.threads = vec![Thread {
        id: "preview-thread".into(),
        name: "Thiết kế sản phẩm".into(),
        avatar: None,
        is_group: true,
        presentation: crate::chat::SidebarPresentation {
            member_count: Some(8),
            ..Default::default()
        },
        unread: Default::default(),
        preview: "Mình xem lại giao diện nhé.".into(),
        time: "09:42".into(),
        messages: [
            (
                false,
                "Linh",
                "Mình vừa cập nhật bản thiết kế. Bạn xem giúp phần hội thoại nhé.",
            ),
            (
                true,
                "Minh",
                "Mình xem rồi. Ô nhập gọn hơn sẽ dễ theo dõi tin nhắn.",
            ),
            (
                false,
                "Linh",
                "Màu tím nhạt và nền tối này đọc khá dễ chịu.",
            ),
            (
                true,
                "Minh",
                "Mình kiểm tra thêm lúc có nhiều tin nhắn đến cùng lúc.",
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(n, (out, name, text))| ChatMessage {
            id: format!("preview-{n}"),
            sender: name.into(),
            text: text.into(),
            is_outgoing: out,
            time: format!("09:{:02}", 40 + n),
            delivery: if std::env::args().any(|a| a == "--failed") {
                crate::message_model::DeliveryState::Failed
            } else if std::env::args().any(|a| a == "--pending") {
                crate::message_model::DeliveryState::Pending
            } else {
                crate::message_model::DeliveryState::Read
            },
            ts: 1760000000000 + n as i64 * 60000,
            ..Default::default()
        })
        .collect(),
    }];
    if std::env::args().any(|a| a == "--long") {
        app.threads[0].name = "Thiết kế sản phẩm · Nhóm nghiên cứu trải nghiệm và phát triển ứng dụng tiếng Việt có dấu rất dài".repeat(2);
        app.threads[0].preview =
            "Mẫu tin nhắn dài với tiếng Việt và emoji 👩‍💻 🌙 để kiểm tra giới hạn sidebar".repeat(3);
        app.threads[0].messages[0].text = format!("Đây là tin nhắn dài kiểm tra khả năng xuống dòng với tiếng Việt. https://example.invalid/{}", "abcdefghij".repeat(50));
        app.unread_counts.insert("preview-thread".into(), 999);
    }
    if std::env::args().any(|a| a == "--media") {
        for (n, text) in [
            "[Hình ảnh]",
            "[Tập tin] tai_lieu_thiet_ke_tieng_Viet_rat_dai.pdf",
            "Cuộc gọi đi (42s)",
        ]
        .into_iter()
        .enumerate()
        {
            app.threads[0].messages.push(ChatMessage {
                id: format!("media-{n}"),
                text: text.into(),
                is_outgoing: true,
                time: "09:45".into(),
                ts: 1760000400000 + n as i64 * 60000,
                delivery: crate::message_model::DeliveryState::Read,
                ..Default::default()
            });
        }
    }
    if std::env::args().any(|arg| arg == "--timeline") {
        if std::env::args().any(|arg| arg == "--one-message") {
            app.threads[0].messages.truncate(1);
        }
        if let Some(last) = app.threads[0]
            .messages
            .last_mut()
            .filter(|msg| msg.is_outgoing)
        {
            last.reactions = vec!["❤️".into()];
            last.delivery = crate::message_model::DeliveryState::Delivered;
        }
        app.threads[0].messages.push(ChatMessage {
            id: "metadata-only-preview".into(),
            time: "17:36".into(),
            is_outgoing: true,
            delivery: crate::message_model::DeliveryState::Delivered,
            ..Default::default()
        });
        app.unread_counts.insert("preview-thread".into(), 1);
    }
    if std::env::args().any(|arg| arg == "--input-demo") {
        app.settings.quick_messages = vec![
            crate::quick_messages::QuickMessage {
                shortcut: "chao".into(),
                content: "Chào bạn, mình đã nhận được tin.".into(),
                ..Default::default()
            },
            crate::quick_messages::QuickMessage {
                shortcut: "camon".into(),
                content: "Cảm ơn bạn!".into(),
                ..Default::default()
            },
        ];
        app.settings.neon.color_rgb = [116, 199, 236];
        app.settings.keyboard.enabled = true;
    }
    if std::env::args().any(|arg| arg == "--qa-0310") {
        app.user_name = "Nguyễn Văn Minh Khang".into();
        app.user_uin = "900012345678901234".into();
        // Pre-configure synthetic hidden-chat PIN "1234"
        if let Ok(verifier) = ctdozlite_security::Verifier::create_hidden_chat("1234") {
            let verifier_json = serde_json::json!({
                "900012345678901234": verifier
            });
            if let Ok(pins) = serde_json::from_value(verifier_json) {
                app.settings.hidden_chat_pins = pins;
            }
        }
        // Build 6 synthetic threads with distinct pre-loaded avatar textures (`ava_*`)
        let palette_colors = [
            Color32::from_rgb(203, 166, 247),
            Color32::from_rgb(137, 180, 250),
            Color32::from_rgb(166, 227, 161),
            Color32::from_rgb(249, 226, 175),
            Color32::from_rgb(243, 139, 168),
            Color32::from_rgb(148, 226, 213),
        ];
        let thread_specs = [
            ("qa-thread-0", "Nhóm Lớp Hóa 11", true, false),
            ("qa-thread-1", "Trần Quốc Bảo", false, false),
            ("qa-thread-2", "Lê Hoàng Anh", false, false),
            ("qa-thread-3", "Nhóm Đọc Sách Cuối Tuần", true, false),
            ("qa-thread-4", "Phạm Minh Châu", false, false),
            ("qa-thread-5", "Cloud của tôi (Lưu trữ)", false, false),
            ("qa-thread-hidden", "Hội thoại bí mật", true, true),
        ];
        app.threads.clear();
        for (i, (tid, name, is_group, hidden)) in thread_specs.into_iter().enumerate() {
            let ava_url = format!("https://s120-ava-talk.zadn.vn/synthetic_{i}.jpg");
            let file_key =
                crate::chat::avatar_file_key(Some(&ava_url)).unwrap_or_else(|| ava_url.clone());
            let tex_key = format!("ava_{}", crate::crypto::md5_hex(&file_key));
            let col = palette_colors[i % palette_colors.len()];
            let img = egui::ColorImage::new([48, 48], col);
            let tex = cc
                .egui_ctx
                .load_texture(&tex_key, img, TextureOptions::LINEAR);
            app.sticker_textures.insert(tex_key, tex);

            let mut messages = vec![
                ChatMessage {
                    id: format!("{tid}-m0"),
                    sender: "Linh".into(),
                    text: format!("Xin chào @Linh trong {name}!"),
                    is_outgoing: false,
                    time: "09:30".into(),
                    ts: 1760000000000 + (i as i64) * 10000,
                    delivery: crate::message_model::DeliveryState::Read,
                    ..Default::default()
                },
                ChatMessage {
                    id: format!("{tid}-m1"),
                    sender: app.user_name.clone(),
                    text: "Đã gửi tài liệu cho @Linh rồi nhé!".into(),
                    is_outgoing: true,
                    time: "09:32".into(),
                    ts: 1760000005000 + (i as i64) * 10000,
                    delivery: crate::message_model::DeliveryState::Read,
                    ..Default::default()
                },
            ];
            if i == 0 {
                messages.push(ChatMessage {
                    id: "qa-doc-1".into(),
                    sender: "Cô giáo".into(),
                    text: "[Tập tin] DAP_AN_DE_ON_TAP_HKI_HOA_11.pdf".into(),
                    link_url: Some("https://example.zdn.vn/DAP_AN_DE_ON_TAP_HKI_HOA_11.pdf".into()),
                    is_outgoing: false,
                    time: "15:03".into(),
                    ts: 1760000020000,
                    delivery: crate::message_model::DeliveryState::Read,
                    ..Default::default()
                });
                messages.push(ChatMessage {
                    id: "qa-kahoot-1".into(),
                    sender: app.user_name.clone(),
                    text: "https://play.kahoot.it/v2?quizId=test".into(),
                    is_outgoing: true,
                    time: "15:05".into(),
                    ts: 1760000030000,
                    delivery: crate::message_model::DeliveryState::Read,
                    ..Default::default()
                });
                messages.push(ChatMessage {
                    id: "qa-zalo-link-1".into(),
                    sender: "Linh".into(),
                    text: "https://zalo.me/g/testgroup".into(),
                    is_outgoing: false,
                    time: "15:06".into(),
                    ts: 1760000040000,
                    delivery: crate::message_model::DeliveryState::Read,
                    ..Default::default()
                });
            }
            if i == 1 {
                // Media-heavy thread for #7 avatar eviction testing
                for m in 0..16 {
                    let photo_key = format!("msg_qa_photo_{m}");
                    let photo_img =
                        egui::ColorImage::new([256, 256], Color32::from_rgb(40, 42, 60));
                    let photo_tex =
                        cc.egui_ctx
                            .load_texture(&photo_key, photo_img, TextureOptions::LINEAR);
                    app.sticker_textures.insert(photo_key, photo_tex);
                    messages.push(ChatMessage {
                        id: format!("qa-media-{m}"),
                        sender: "Trần Quốc Bảo".into(),
                        text: "[Hình ảnh]".into(),
                        is_outgoing: m % 2 == 0,
                        time: format!("10:{:02}", m),
                        ts: 1760000100000 + m as i64 * 1000,
                        delivery: crate::message_model::DeliveryState::Read,
                        ..Default::default()
                    });
                }
            }
            if i == 2 {
                // Core 0.3.10 visual QA thread: #2 poll card, #3 failed/retryable photo, #4 parsed msgTypes.
                let poll_raw = serde_json::json!({
                    "msgId": "qa-poll-1",
                    "msgType": "group.poll",
                    "dName": "Lê Hoàng Anh",
                    "content": {
                        "poll_id": 3101,
                        "question": "Chiều thứ 7 đi liên hoan ở đâu?",
                        "num_vote": 7,
                        "is_anonymous": false,
                        "closed": false,
                        "options": [
                            { "option_id": 1, "content": "Lẩu nướng", "votes": 5, "voted": true },
                            { "option_id": 2, "content": "Cà phê sách", "votes": 2, "voted": false }
                        ]
                    }
                });
                let failed_photo_url = "https://f45-zpg-r.zdn.vn/jxl/synthetic_failed_0310.jxl";
                let failed_key = format!("thumb_{}", crate::crypto::md5_hex(failed_photo_url));
                if app.loading_stickers.insert(failed_key.clone()) {
                    let ticket = app.loading_stickers.ticket(&failed_key);
                    app.loading_stickers.complete(&failed_key, &ticket, false);
                }
                messages = vec![
                    ChatMessage {
                        id: "qa-msgtype-todo".into(),
                        sender: "Lê Hoàng Anh".into(),
                        text: "Nộp báo cáo thực hành Hóa 11 trước 20h".into(),
                        is_outgoing: false,
                        time: "14:01".into(),
                        ts: 1760000201000,
                        delivery: crate::message_model::DeliveryState::Read,
                        ..Default::default()
                    },
                    ChatMessage {
                        id: "qa-msgtype-loc".into(),
                        sender: "Lê Hoàng Anh".into(),
                        text: "Thư viện Khoa học Tổng hợp, Quận 1".into(),
                        kind: crate::message_model::MessageKind::Location,
                        is_outgoing: false,
                        time: "14:02".into(),
                        ts: 1760000202000,
                        delivery: crate::message_model::DeliveryState::Read,
                        ..Default::default()
                    },
                    ChatMessage {
                        id: "qa-poll-1".into(),
                        sender: "Lê Hoàng Anh".into(),
                        text: "[Hình ảnh]".into(), // proves legacy bad cached text still renders as poll card
                        kind: crate::message_model::MessageKind::System,
                        wire_ref: crate::message_model::WireMessageRef::from_raw(&poll_raw),
                        is_outgoing: false,
                        time: "14:05".into(),
                        ts: 1760000205000,
                        delivery: crate::message_model::DeliveryState::Read,
                        ..Default::default()
                    },
                    ChatMessage {
                        id: "qa-failed-photo-1".into(),
                        sender: app.user_name.clone(),
                        text: "[Hình ảnh]".into(),
                        link_url: Some(failed_photo_url.into()),
                        is_outgoing: true,
                        time: "14:06".into(),
                        ts: 1760000206000,
                        delivery: crate::message_model::DeliveryState::Read,
                        ..Default::default()
                    },
                ];
            }
            let mut thread = Thread {
                id: tid.into(),
                name: name.into(),
                avatar: Some(ava_url),
                is_group,
                presentation: crate::chat::SidebarPresentation {
                    hidden,
                    member_count: if is_group { Some(12) } else { None },
                    ..Default::default()
                },
                unread: Default::default(),
                preview: messages.last().map(|m| m.text.clone()).unwrap_or_default(),
                time: "15:06".into(),
                messages,
            };
            if hidden {
                thread.presentation.hidden = true;
                app.settings
                    .hidden_chat_threads
                    .entry(app.user_uin.clone())
                    .or_default()
                    .insert(tid.into());
            }
            app.threads.push(thread);
        }
        app.selected_thread_index = if std::env::args().any(|arg| arg == "--qa-0310-core") {
            2
        } else {
            0
        };
    }
    if std::env::args().any(|arg| arg == "--settings-account") {
        app.settings_modal_open = true;
        app.settings_tab = SettingsTab::Account;
    }
    if std::env::args().any(|arg| arg == "--settings-privacy") {
        app.settings_modal_open = true;
        app.settings_tab = SettingsTab::Privacy;
    }
    if std::env::args().any(|arg| arg == "--doc-preview") {
        app.open_doc_preview_synthetic(
            "DAP_AN_DE_ON_TAP_HKI_HOA_11.pdf",
            "https://example.zdn.vn/DAP_AN_DE_ON_TAP_HKI_HOA_11.pdf",
            Some("unsupported"),
        );
    }
    if std::env::args().any(|arg| arg == "--search-pin") {
        app.search_query = "1234".into();
    }
    if std::env::args().any(|arg| arg == "--light") {
        app.dark_mode = false;
    }
    app.cached_palette = if app.dark_mode {
        ThemePalette::dark()
    } else {
        ThemePalette::light()
    }
    .with_neon(app.settings.neon);
    app.cached_palette.apply_to_ctx(&cc.egui_ctx);
    if std::env::args().any(|arg| arg == "--workload") {
        app.seed_workload_preview(&cc.egui_ctx);
    }
    Ok(app)
}

#[cfg(feature = "ui-preview")]
impl ZaloGuiApp {
    /// Enqueue synthetic realtime events through the actual UI receiver, without networking.
    pub fn preview_burst(&self, ctx: &egui::Context, count: usize) {
        for n in 0..count.min(10000) {
            let thread = Thread {
                id: "preview-thread".into(),
                name: "Thiết kế sản phẩm".into(),
                is_group: true,
                messages: vec![ChatMessage {
                    id: format!("burst-{n}"),
                    sender: "Linh".into(),
                    text: format!("Tin đến thử nghiệm số {n}"),
                    ts: 1760000300000 + n as i64 * 1000,
                    ..Default::default()
                }],
                ..Default::default()
            };
            if self
                .event_tx
                .send(GuiEvent::ThreadsUpdated(vec![thread]))
                .is_err()
            {
                break;
            }
        }
        ctx.request_repaint();
    }
    /// Fixture-only retained message count and measured composer stack height.
    pub fn preview_metrics(&self) -> (usize, f32) {
        (
            self.threads.iter().map(|t| t.messages.len()).sum(),
            self.chat_bottom_stack_h,
        )
    }
}

/// Render the bundled icon audit sheet using synthetic labels and the dedicated font.
#[cfg(feature = "ui-preview")]
pub fn render_preview_icon_atlas(ctx: &egui::Context) {
    egui::CentralPanel::default().show(ctx, |ui| {
        ui.heading("Zalite · Kiểm tra biểu tượng");
        ui.label("Font Lucide đóng gói · Tên chức năng và glyph thực tế");
        egui::ScrollArea::vertical().show(ui, |ui| {
            if let Ok(entries) = serde_json::from_str::<Vec<serde_json::Value>>(include_str!(
                "assets/fonts/lucide-map.json"
            )) {
                egui::Grid::new("preview-icon-atlas")
                    .spacing([12.0, 10.0])
                    .show(ui, |ui| {
                        for (index, entry) in entries.iter().enumerate() {
                            if let Some(glyph) = entry["codepoint"]
                                .as_str()
                                .and_then(|code| u32::from_str_radix(code, 16).ok())
                                .and_then(char::from_u32)
                            {
                                let (rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                                icons::paint_glyph(
                                    ui.painter(),
                                    rect,
                                    &glyph.to_string(),
                                    20.0,
                                    Color32::from_rgb(203, 166, 247),
                                );
                                ui.label(entry["constant"].as_str().unwrap_or("?"));
                                if index % 3 == 2 {
                                    ui.end_row();
                                }
                            }
                        }
                    });
            }
        });
    });
}
