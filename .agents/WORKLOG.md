# Agent Work Log

Shared, append-only log for every AI agent (Claude, Codex, ...) working in this repo.
**Read the latest entries before starting. Append a new entry after every task.**
Newest entry at the bottom. Keep entries short and factual.

Entry template:

```
## YYYY-MM-DD — <short title>  (agent: <name/model>)
- Request: what the user asked
- Context / root cause: what was found (with evidence)
- Changes: files + what changed
- Verification: what was run and the result; what is NOT verified
- Status: done / partial / blocked — and any open follow-ups
```

---

## 2026-11-11 — Conversation sidebar (danh sách hội thoại) cannot be resized  (agent: Claude Code, claude-opus-5-5)

- Request: Sidebar still could not be resized after an earlier agent's fix, when running
  `cargo run --release -- --gui --dev --data-dir ~/.ctdozlite-personal`.
- Earlier attempt (uncommitted on `personal-hardened`): added `conversation_sidebar_width` state,
  fixed `width_range` to 200..=520, `ui.set_width(ui.available_width())` in the panel, and removed
  the tab counter / "Đã ghim (n)" label so the header could not force the panel wider. That did not
  address the real cause.
- Root cause: egui 0.29.1 `SidePanel` stores the *content* rect as its width every frame
  (`PanelState { rect }`, egui `containers/panel.rs`). In `src/gui/workspace.rs` the thread-list
  row width was measured **outside** the `ScrollArea` as `available_width() - 8`, but the app uses
  `ScrollStyle::solid()` (`src/gui/theme.rs`: bar_width 6 + inner margin 4 = 10px reserved). Rows
  were therefore 2px wider than the viewport; a vertical-only `ScrollArea` with
  `auto_shrink([false,false])` grows to fit, so the panel re-stored a width +2px larger on every
  repaint. After a drag, the sidebar crept back toward the 520px max, so resizing looked broken.
- Evidence: headless egui 0.29.1 repro (scratchpad, not in repo) — with the old measurement the
  stored width went 280 → 287 with no input and drifted 242 → 254 after a drag to 240; with the
  fix it stays at 280 and holds at 240 after the drag.
- Changes: `src/gui/workspace.rs` — `row_target_w` is now computed inside the
  `threads_list_scroll` `ScrollArea` closure (used by thread rows and message-search hit rows).
- Verification: `cargo check` passes. Headless repro confirms the behaviour. NOT yet verified by
  the user in the real GUI.
- Status: done, pending user test. Rule for future edits: inside a resizable `SidePanel`, never
  allocate widgets wider than the space measured in their own `ui` (especially inside a solid
  `ScrollArea`), or the panel will fight manual resizing.

## 2026-11-11 — Replace self-drawn new-message popup with native macOS notifications  (agent: Claude Code, claude-opus-5-5)

- Request: Disable the self-drawn in-app new-message notification; send every new incoming message
  as a native macOS notification (title = sender / group, body = preview) via
  `src/native_notifications.rs`; DailyNotifier helper in `.app`, `osascript` fallback when the helper
  binary is missing (e.g. `cargo run`), text passed safely; no notification for outgoing messages;
  request permission at startup.
- Context found:
  - The "toast" for new messages was `incoming_popup` (`IncomingPopupState`), a separate egui
    corner viewport with quick-reply, drawn in `render_toast_overlay` (`src/gui/modals.rs`).
    `show_toast` / `toast_notice` is a different thing: short action feedback ("Đã tải thêm…",
    "Đã gửi tự động…"). **It was kept on purpose**: it isn't a message notification, and sending it
    to the OS would flood Notification Center.
  - `native_notifications.rs` previously did authorization only (no delivery). `DailyNotifier.swift`
    `--notify` existed but only accepted the generic payload `"Zalo"/"You have a new message."`
    (privacy design). It now accepts sender/preview text because the owner asked for it.
- Changes:
  - `src/native_notifications.rs`: new `pub async fn notify(title, body)`. It flattens control
    characters, caps title at 120 / body at 240 chars, and falls back to "ctdozlite" / "Tin nhắn mới"
    when empty. If the helper binary exists → `--notify` with JSON on stdin (opaque random sha256 id,
    `sound:false` because the GUI plays its own chime); `notAuthorized` → `NotificationError::NotAuthorized`,
    no osascript bypass. Else → `/usr/bin/osascript -e 'on run argv' -e 'display notification (item 2 of argv)
    with title (item 1 of argv)' -e 'end run' -- <title> <body>`, so the text is argv, never code.
    The spawn/collect helpers were refactored to support stdin. Five new tests were added.
  - `src/gui/worker.rs`: `WorkerCmd::PostNativeNotification { title, body }`. Delivery is
    fire-and-forget on tokio; failures go to `logger::log_error` (dev mode only, variant name only).
  - `src/gui.rs`: where the popup used to be created (incoming, not muted, not outgoing, and thread ≠ active or
    window unfocused), it now sends `PostNativeNotification` if `settings.enable_notifications`.
    `IncomingPopupState` and the `incoming_popup` field were removed. A one-shot
    `request_notification_permission_at_startup()` (macOS only) sends `RequestNotificationAuthorization`
    on the first frame after the worker is up.
  - `src/gui/modals.rs`: the corner popup viewport and `get_desktop_bottom_right_pos` were removed from
    `render_toast_overlay` (only the action-feedback toast remains). The Settings note text was updated.
  - `native/macos/DailyNotifier.swift`: `Payload.validate()` now accepts non-empty single-line text
    (title ≤120, body ≤240 graphemes; rejects Unicode `Cc` control chars, allows emoji ZWJ) plus the
    64-hex id. The self-test was updated.
- Verification: `cargo check --message-format=short` OK; `cargo test --lib` 247 passed / 0 failed.
  The helper was rebuilt into the scratchpad (not `native/macos/build`) and `--self-test` PASSES. NOT verified:
  real notification delivery/permission prompt in the GUI (osascript path under `cargo run`, and the
  helper path inside a packaged `.app`); the user must test.
- Status: done, pending user GUI test. Follow-ups / caveats:
  - Under `cargo run`, notifications come from `osascript` (attributed to Script Editor); macOS may
    need Script Editor allowed in System Settings › Notifications. The startup permission request
    returns `HelperUnavailable` in that mode (no helper) — expected.
  - Brand-new threads (first message from a contact not yet in the list) still do not notify,
    same as the old popup did.
  - Removing the popup also removed its quick-reply box.
  - Packaged builds must rebuild DailyNotifier (`native/macos/build-native-helpers.sh`) to pick up the
    relaxed validation; an old helper will reject the payload (exit 2 → `InvalidResponse`).
  - `cargo fmt --check` still reports pre-existing diffs in untouched code (build.rs, call_probe.rs,
    gui.rs, modals.rs); I didn't change them.

## 2026-11-11 — Message bubble alignment, bare-URL links, link-share copy, large emoji  (agent: Claude Code, claude-opus-5-5)

- Request: (1) align incoming bubbles without avatar; (2) blue, hover-underlined, clickable URL when
  there is no preview; (3) "Copy tin nhắn" copies the original URL for link shares; (4) emoji-only
  messages rendered large / in colour.
- Root causes:
  1. In egui 0.29, `allocate_exact_size` (avatar) adds `item_spacing.x` after the widget, but
     `add_space(30.0)` does not. Follow-up bubbles therefore sat `item_spacing.x` further left.
  2. Every message containing `http(s)://` becomes a link card. When there was no thumb/title/desc,
     the card drew the URL as a bold title in normal text colour.
  3. The context menu copied `msg.text`, which for attached link shares holds title/desc preview text.
  4. egui ships only a monochrome emoji font. The app bundles only the 6 reaction PNGs (`assets/emojis`).
- Changes (`src/gui/messages.rs` only):
  - Placeholder is now `add_space(30.0 + item_spacing.x)`.
  - Link card: if it has no thumb, title (≠url/domain) or desc, it renders the URL as a label in
    `url_link_color` (#388BFD dark / #1E88E5 light). The label underlines on hover (hover state kept in
    egui temp data, one frame behind), opens the URL on click, and drops the domain line.
  - `render_markdown_inline_rich`: bare URLs (`http(s)://`, `www.`, `docs.google.com/`,
    `drive.google.com/` at a word boundary) are blue, underlined on hover and clickable. Scheme-less
    URLs get `https://`.
  - New `message_copy_text`: for messages with `link_url` (not photo/file/sticker) it copies the
    URL, or "comment\nurl". Otherwise it copies `msg.text` unchanged.
  - New `emoji_only_clusters` (ZWJ, skin-tone, VS16, flag aware, ≤8 clusters) and `render_emoji_only`
    at 36px. It uses the bundled colour PNG when the emoji is one of the 6 reactions, else the glyph.
    The width pre-measure mirrors this. `render_message_body` gained an `emoji_textures` param.
  - 3 new unit tests.
- Verification: `cargo check --message-format=short` clean; `cargo test --lib` 250 passed / 0 failed.
  NOT verified in the real GUI.
- Caveats:
  - Emoji other than the 6 reactions (e.g. 🐧) are still monochrome glyphs (now 36px). Full colour
    needs a colour emoji atlas (e.g. Twemoji PNGs) or CoreText rasterisation, which isn't done.
  - **Mistake:** I ran `cargo fmt -- src/gui/messages.rs`, which formats the WHOLE crate. Files that were
    clean before the task now carry formatting-only diffs. My attempt to `git checkout` them was blocked
    by the permission classifier; the owner should decide. Files that were already dirty
    (gui.rs, modals.rs, theme.rs, worker.rs, workspace.rs, store.rs, api_mcp.rs,
    native_notifications.rs, zproto_host.rs) were also reformatted on top of the owner's
    uncommitted edits. The changes are semantically neutral, but they make diffs noisy.
    Use `rustfmt --edition 2021 <file>` for single-file formatting.

## 2026-11-11 — Colour emoji from the system font (follow-up)  (agent: Claude Code, claude-opus-5-5)

- Request: finish colour emoji (e.g. 🐧, 💌); owner asked why emoji can't render as plain text.
- Why text can't do it: egui/epaint 0.29 rasterises glyphs via ab_glyph into a single-channel
  coverage atlas tinted by the text colour. Colour glyph tables (Apple `sbix`, Noto `CBDT`,
  Windows `COLR`) are never read. So egui text can only show monochrome emoji; colour emoji must
  be drawn as textures.
- Changes:
  - Deps: `rustybuzz 0.20` (shaping, shares the existing `ttf-parser 0.25`) and `memmap2 0.9`
    (already in the lock tree).
  - New `src/emoji_raster.rs`: memory-maps `/System/Library/Fonts/Apple Color Emoji.ttc`
    (Linux Noto paths as fallback; Windows unsupported → None). It shapes the cluster with
    rustybuzz so ZWJ sequences, flags and skin tones resolve to the combined glyph, takes the
    PNG strike via `glyph_raster_image(gid, 96)`, pads it to a square and caps it at 160px.
    No network and no bundled assets. Unsafe `Mmap::map` has a SAFETY note.
  - `WorkerCmd::RasterizeEmoji { key, cluster }` runs on `spawn_blocking` (INV-3) and replies with
    the existing `StickerImageReady` / `StickerImageFailed` events. Textures live in
    `sticker_textures` under `emoji_<hex codepoints>`. In `gui.rs`, a failed `emoji_` key stays in
    `loading_stickers` as a negative cache, so it is not re-requested every frame.
  - `messages.rs`: new `scan_emoji_clusters` (byte ranges); `emoji_only_clusters` is rebuilt on it.
    Emoji-only messages use system texture → bundled reaction PNG → glyph, at 36px.
    For inline text, `render_markdown_inline_rich` / `render_chat_markdown_block` now take
    `textures` + `loading`. `split_emoji_sections` turns each ready emoji into a transparent
    placeholder section (first codepoint only). The galley is laid out manually and
    `paint_emoji_marks` overdraws the texture at each placeholder glyph. Only Emoji_Presentation
    / ≥U+1F000 / VS16 clusters are converted, so `©`, `→`, `✓` stay text.
  - Tests: 4 in `emoji_raster` (real font: 🐧 💌 ❤️ 👍🏽 🇻🇳 👨‍👩‍👧, combined ≠ component) and 1 for
    section splitting.
- Verification: `cargo check` clean; `cargo test --lib` 255 passed / 0 failed. NOT verified visually
  in the GUI.
- Caveats: the first frame shows the monochrome glyph until the texture arrives. Selecting and copying
  label text yields only the first codepoint of a ZWJ sequence (the "Copy tin nhắn" menu still copies
  the full `msg.text`). Thread list previews, composer, quote snippets and reactions still use glyphs.
  Formatting this time used `rustfmt` on the touched files only.

## 2026-11-11 — @mention popover regressions + real group tagging  (agent: Claude Code, claude-opus-5-5)

- Request: (1) the @ features stopped working (seen with `--release --gui --dev --data-dir
  ~/.ctdozlite-personal`); (2) picking a member only inserted plain text, with no real tag.
- Root causes found (in code; NOT reproduced in the live GUI, no runtime logs available):
  - `extract_active_mention_query` stopped suggesting at more than 3 words, so typing a full
    Vietnamese name ("@Nguyễn Hoàng Hải Đăng", 4 words) closed the popover mid-name.
  - `GroupMembersLoaded` with an empty list (failed `getmg-v2`/`group/members`) was cached in
    `group_members_map` forever and never refetched. The popover then offered only "@All".
  - No send path ever carried `mentionInfo` (always `""` / `"[]"` / absent) → tags impossible.
  - `suggest_mentions` is `true` in the owner's `app_settings.json`, so settings were not the cause.
- Changes:
  - `chat.rs`: `MentionPick`, `build_mention_info` (UTF-16 pos/len incl. `@`, type 1 for `-1`,
    longest-name-first, word boundary, drops picks no longer in text), and
    `send_group_mention_message_with_client_id` → `/api/group/mention`. On a non-expiry error it
    falls back to `sendmsg`. Evidence and caveats are in `re-notes/38_group_mentions.md`
    (zca-js shape + our incoming `mentions` parser; NO capture).
  - `worker.rs`: `WorkerCmd::SendMessage` gained `mentions`. Group texts with tags skip
    `sendlink` and go through the mention sender. Callers in `modals.rs` pass `Vec::new()`.
  - `workspace.rs`: query limit raised to 6 words (`MENTION_QUERY_MAX_WORDS`).
    `mention_name_matches` helper added. An empty member list re-fetches every 20 s at most
    (`mention_member_retry_at`). Fallback candidates come from incoming senders' `uidFrom`
    (`mention_fallback_from_messages`). `insert_composer_mention` records the pick, sets the
    caret at the end, and dismisses the "Name " query so Enter sends instead of re-inserting.
    Picks are sent via `composer_mentions` and cleared when the draft is empty. The popover now
    returns `MentionCandidate`.
  - `gui.rs`: two new state fields.
  - Tests: 2 in `chat.rs`, 2 in `workspace.rs`.
- Verification: `cargo check` clean; `cargo test --lib` 259 passed / 0 failed. NOT verified: live
  send to Zalo (endpoint and response unconfirmed), popover behaviour in the GUI, and whether the
  owner's group member fetch actually fails at runtime.
- Formatting: `rustfmt` on touched leaf files only (chat.rs, workspace.rs, worker.rs, modals.rs,
  messages.rs). The crate-wide `cargo fmt` churn from earlier today is still in the tree.

## 2026-11-11 — Blue @tag text + @ popover keyboard navigation  (agent: Claude Code, claude-opus-5-5)

- Request: (1) render @tags blue in group messages (incoming and outgoing), using `mentions`
  metadata and falling back to text parsing; (2) ↑/↓/Tab/Enter navigation in the @ popover:
  Enter/Tab pick without sending or moving focus, clear highlight, caret after the name.
  (Owner confirmed group tag sending via `/api/group/mention` works → re-notes/38 evidence.)
- Root causes:
  - `render_markdown_inline_rich` only checked `@` when it sat exactly at the start of `rest`.
    `@` was not one of the "next marker" positions, so mid-text `@Name` was bulk-appended as
    plain text.
  - Popover keys were read AFTER the TextEdit had run: ↑/↓ moved the caret, and Tab moved focus
    (egui `Focus::begin_pass` reads Tab from raw input at frame start; TextEdit's filter has
    `tab: false`). Escape clears focus at frame start, so the old focus-gated Esc check failed.
- Changes:
  - `messages.rs`: `message_mention_texts` maps wire `mentions` / archive `meta.mentionsList`
    UTF-16 `pos/len` onto `msg.text` → exact `@Name` strings. It returns `Some(empty)` when the
    message is known to have no tags, and `None` → heuristic when entries are unmappable.
    `find_mention_start` (word-boundary `@`) was added to the marker scan. Metadata spans match
    longest-first. The old `@All`/`@Name` guess runs only without metadata. Style:
    `mention_link_color` (#0068FF light / #4DA3FF dark), no chip background or underline. The
    renderers gained a `mentions: Option<&[String]>` param.
  - `GuiEvent::MessageSent` gained `mentions`. The SendMessage worker path fills it with
    `build_mention_info`, and gui.rs stores it in the local outgoing message's
    `wire_ref.fields["mentions"]` so our own bubble highlights exactly. Other emitters
    (worker ×3, call.rs ×5) pass `Vec::new()`.
  - `workspace.rs`: keys are consumed before the TextEdit with `consume_key` (↓/↑ clamp,
    Tab/Enter pick, Enter's `\n` text event dropped). The TextEdits use
    `.lock_focus(popover open)` so Tab doesn't leave. Esc is handled without a focus gate and
    restores focus. Selection resets to 0 when the query changes (`mention_last_query`). The
    selected row gets a primary tint plus a left accent bar, and is scrolled into view.
  - Tests: +2 in messages.rs.
- Verification: `cargo check --message-format=short` clean; `cargo test --lib` 261 passed /
  0 failed. NOT verified in the live GUI. Caveat: if `group/mention` falls back to `sendmsg`, our
  local bubble still shows blue tags even though recipients get plain text.

## 2026-11-11 — Redesign GUI to match Zalo PC (chat.zalo.me) look  (agent: Claude Code, claude-opus-5-5)

- Request: inspect chat.zalo.me with BrowserSkill (owner's logged-in account, permission given to
  open chats) and make ctdozlite look like it.
- Evidence gathered (scratchpad only, nothing committed): computed CSS custom properties for dark
  mode, the `:root .light` token block from Zalo's public stylesheet, and DOM measurements of nav
  rail, conversation rows, header, bubbles and composer. Only colour values and metrics were reused;
  no Zalo CSS, icons, fonts or images were copied. The Lucide icon set was kept.
- Changes:
  - `theme.rs`: dark/light palettes replaced with Zalo tokens (dark: rail #121416, panels #22262B,
    in-bubble #282D33, out-bubble/selected #1F344D, text #DFE2E7/#9FACBC, accent #0068FF/#66A6FF;
    light: blue rail #005AE0, white panels, canvas #E5E7EB, out-bubble/selected #E5F1FF, text
    #081B3A/#5A6981). New tokens `nav_icon`, `nav_icon_active`, `nav_selected_bg`, `nav_hover_bg`
    (the first two can be overridden in theme.json). Widget rounding 8 → 6.
  - `workspace.rs`: nav rail 64px wide with 48px tiles, 6px corners, tinted selection tile (pill
    removed); sidebar search is a borderless 32px well with 5px corners and "Tìm kiếm" hint; tabs
    14px; conversation rows 70px card in a 78px slot, 48px avatar, 16/14/12px text, no left bar, no
    group icon prefix; chat header 68px with 48px avatar and 18px title; composer input 15px.
  - `messages.rs`: bubbles borderless with a 1px soft shadow (`bubble_shadow`), 6px corners, 12px
    padding, 15px body text, 12px time, 13px secondary-colour sender name, 40px incoming avatar.
  - `gui.rs`: default sidebar width 280 → 344.
- Verification: `cargo check` clean; `cargo test --lib` 261 passed / 0 failed. rustfmt run on the
  three touched gui files only. NOT verified visually in the running GUI (not launched).
- Status: done, pending the owner's visual check. Not done: Zalo's right-hand group info panel
  layout, the pinned-message bar and the separate "Đã nhận" status pill under the last bubble.
  Text truncation still uses character counts, so very wide glyphs may need tuning after the
  larger fonts.

## 2026-11-11 — Blue @tags inside the composer + first-use @ popover keys dead  (agent: Claude Code, claude-opus-5-5)

- Request: (1) picked @tags in the composer should be blue like in sent bubbles (they were white);
  (2) the first @ pick in a session only worked with the mouse; keyboard worked afterwards.
- Root cause (2), from code (not reproduced live): `gui.rs` IME pre-pass set `ime_active = true`
  on `ImeEvent::Enabled`, which macOS/winit sends when a TextEdit gains focus. Enabled has no
  preedit, so the flag stayed true until the first IME commit. While it was true, `is_ime_busy`
  skipped the popover's ↑/↓/Tab/Enter handling and the pre-pass stripped every Enter key. After
  the first commit (e.g. after a mouse pick) the flag cleared, which matches "works from the
  second time".
- Changes:
  - `gui.rs`: `ImeEvent::Enabled` no longer marks composing; only a non-empty Preedit does.
  - `workspace.rs`: `composer_mention_spans` (longest-first, word boundary, no overlap) and
    `composer_mention_layout_job`; both composer TextEdits use a `.layouter` that paints
    `composer_mentions` names in `mention_link_color`. `COMPOSER_FONT_SIZE` = 15. +1 test.
  - `messages.rs`: `mention_link_color` made `pub(super)`.
- Verification: `cargo check` clean; `cargo test --lib` 262 passed / 0 failed. NOT verified in the
  live GUI (Telex IME behaviour in particular). If keys still fail while a Telex preedit is open,
  that is intended: Enter then commits the IME text first.

## 2026-11-11 — Paste images from the clipboard on macOS (Cmd+V)  (agent: Claude Code, claude-opus-5-5)

- Request: allow pasting images straight from the clipboard. Upstream only had it working on Windows.
- Root cause: egui-winit 0.29.1 `on_keyboard_input` swallows `Cmd+V` (`is_paste_command`) and
  pushes `Event::Paste` only when the clipboard has non-empty text. With an image-only clipboard
  egui saw no input at all, so `is_clipboard_paste_triggered` never fired on macOS; the old
  osascript `«class PNGf»` reader was never reached. That reader also missed TIFF-only images and
  would have pasted the file *icon* for files copied in Finder.
- Changes:
  - `Cargo.toml`: macOS-only deps `objc2 0.5`, `block2 0.5`, `objc2-foundation 0.2`,
    `objc2-app-kit 0.2`. These are the same versions winit already pulls in, so no new crates
    (Cargo.lock only gained dependency-list entries).
  - New `src/gui/macos_clipboard.rs`: a local `NSEvent` key-down monitor (no Accessibility or
    Input Monitoring permission needed) records `Cmd+V` (no Ctrl/Option, not a repeat) with a
    timestamp and requests a repaint. `take_cmd_v()` consumes it once, with a 1.5 s staleness
    window. `read_image()` reads NSPasteboard in-process: (1) Finder file URLs with image
    extensions, ≤64 MB, never the icon TIFF; (2) `public.png`; (3) `public.tiff`. Formats the
    `image` crate can't decode (TIFF/HEIC/BMP/WebP) are re-encoded to PNG through
    `NSBitmapImageRep`. 2 unit tests.
  - `src/gui/messages.rs`: on macOS, `is_clipboard_paste_triggered` installs the monitor (once)
    and ORs in `take_cmd_v()`. The macOS branch of `read_clipboard_image_to_png` now calls
    `macos_clipboard::read_image()`. The osascript script and its test were removed, so there is
    no longer a subprocess on every text paste.
  - `src/gui.rs`: `#[cfg(target_os = "macos")] mod macos_clipboard;`.
- Verification: `cargo check` clean; clippy shows no warnings in the touched code;
  `cargo test --lib` 263 passed. A temporary live test (removed afterwards) put a PNG, a TIFF and
  a Finder file copy on the real pasteboard: all decoded to 37×21. A text-only clipboard returned
  None. NOT verified: the Cmd+V key monitor in the running GUI (needs a manual try in a chat).
- Status: done, pending the owner's GUI test. UI hint strings still say "Ctrl+V".

## 2026-11-11 — Zalo-style "who reacted" tooltip and dialog  (agent: Claude Code, claude-opus-5-5)

- Request: rework the UI/UX for viewing who reacted. The owner sent two Zalo PC screenshots as
  references: a blue hover tooltip naming the reactor ("Trí"), and a "Biểu cảm" modal with emoji
  tabs on the left and reactors on the right.
- Before: hovering the pill showed only emoji + counts. Clicking opened an `egui::Window`
  "Cảm xúc" (340×380) with horizontal tab buttons.
- Changes:
  - `messages.rs`: `render_chat_bubble` / `render_reactions` take
    `reactor_name: &dyn Fn(&str) -> String`. New `reaction_tooltip_lines` builds the tooltip text
    from the ledger only (`reactor_ids`, deduplicated, most-used emoji first, max 8 names, then
    "và N người khác", which also absorbs unexplained counts). With no ledger it shows
    "N lượt thả cảm xúc". New `paint_reaction_tooltip` paints the solid blue card (#1A3F94 dark /
    #0052CC light), 14px white text and a down arrow centred on the pill, clamped to the screen,
    on the Tooltip layer. +2 tests.
  - `workspace.rs`: the caller builds the resolver from the existing per-frame
    `member_name_by_uid`, mapping self to "Bạn" and a 1:1 peer to `thread_name`.
  - `reactions_dialog.rs`: rewritten as a modal: dimmed backdrop (click outside or Esc closes) and
    a 440×350 card (clamped to the window) with a 52px header "Biểu cảm" + X button and a divider.
    The 120px left column has 36px tab rows ("Tất cả N", then emoji N), the selected one tinted.
    The right column scrolls 56px rows: 40px avatar, ellipsized 15px name, and emoji + count
    right-aligned. Data and row-building logic are unchanged.
- Verification: `cargo check` clean; clippy reports nothing new in the touched code (one existing
  `sort_by` lint at reactions_dialog.rs:108 remains); `cargo test --lib` 265 passed. rustfmt was
  run on reactions_dialog.rs and messages.rs only. NOT verified visually in the running GUI.
- Status: done, pending the owner's visual check.

## 2026-11-11 — Double-click to reply with an auto @tag; Esc leaves reply mode  (agent: Claude Code, claude-opus-5-5)

- Request: double-clicking a message enters reply mode and tags the sender at the start of the
  composer as a visible `@Name` the user can delete. Esc exits reply mode.
- Context: double-click → `BubbleAction::Reply` already existed, but it only set `replying_to`.
  There was no Esc handling for reply mode. `SendQuote` sent no tags at all
  (re-notes/38 "Not covered").
- Changes:
  - `workspace.rs`:
    - `reply_mention_for` resolves the sender uid from `sidebar_sender_id`, a numeric `sender`,
      or a unique member-name match. The name comes from `member_name_by_uid`. It never tags
      us. +1 test.
    - `start_reply` drops any previous auto tag and prefixes `@Name ` (only in groups and only
      for others' messages). The tag is added to `composer_mentions`, so it renders blue and is
      sent as a real tag. It also dismisses the @ popover for that query and puts the caret at
      the end.
    - `cancel_reply` / `remove_reply_auto_mention` strip the auto tag only if it is still
      untouched at the start.
    - Used by: double-click/menu Reply, the banner X, thread switch, and Esc. Esc is consumed
      after the @ popover's Esc and skipped while IME is composing or any modal is open
      (image viewer, reactions, forward, settings, schedule, phone lookup, profile menu).
    - Sending clears `reply_auto_mention` and passes `composer_mentions` to `SendQuote`.
  - `gui.rs`: `reply_auto_mention` state. `QuoteSent` carries `mentions` and stores them in
    `wire_ref.fields["mentions"]` so our own reply bubble highlights the tag.
  - `worker.rs`: `SendQuote { mentions }` calls the new `chat::send_quote_message_with_mentions`.
  - `chat.rs`: `send_quote_message_with_mentions`; `send_quote_message_with_client_id` delegates
    with `&[]`, so the TUI and old callers are unchanged. A group quote adds `mentionInfo` only
    when tags resolve. The group fallback now goes through
    `send_group_mention_message_with_client_id`, which equals plain sendmsg when there are no tags.
  - `re-notes/38_group_mentions.md`: documents quote + mentionInfo (zca-js evidence, NOT
    capture-verified) and the manual check.
- Verification: `cargo check` clean; `cargo test --lib` 266 passed; clippy reports nothing new
  in the touched code. NOT verified live: the GUI behaviour, or whether Zalo honours
  `mentionInfo` on `group/quote`.
- Status: done, pending the owner's live test (see the re-notes/38 manual check).

## 2026-11-11 — Drag & drop files: "Gửi nhanh" vs "Xem trước khi gửi" zones  (agent: Claude Code, claude-opus-5-5)

- Request (with a Zalo web screenshot as reference): while dragging a file over the app, show
  two clearly drawn drop zones and highlight the one under the cursor. Dropping on the message
  area sends immediately; dropping on the composer attaches the file to the draft for review.
- Before: any drop anywhere sent every file at once (handler inside the composer frame), with
  no hover UI.
- Key finding: during an AppKit drag session the window receives no mouse-move events, and
  winit 0.30 only forwards `HoveredFile` with no position, so egui's pointer stays frozen. New
  `src/gui/macos_drag.rs::cursor_in_window` reads `NSEvent.mouseLocation` and maps it into
  egui points: it flips the y axis using the primary `NSScreen` height, subtracts the
  viewport's `inner_rect`, and corrects for egui zoom (`pixels_per_point / native`). Other
  OSes use `pointer.latest_pos()`. Cargo features added: foundation `NSGeometry`, app-kit
  `NSScreen` (same crate versions).
- Changes (`workspace.rs`, `gui.rs`):
  - After the composer, a `4b` block: while `hovered_files` is non-empty,
    `drop_zone_rects(messages inner_rect, composer rect)` gives the quick zone over the message
    area and the preview zone over the composer (min 96px). `paint_drop_zones` draws on the
    Foreground layer: a covered background, a dashed border, title + hint. The active zone gets
    a primary tint, primary border and primary title. Repaint runs every 16ms while hovering.
    `drop_zone_last` is the fallback when no position is known.
  - `drop_zone_at`: only the message area means QuickSend; anywhere else (composer, sidebar,
    unknown) means Preview, so an imprecise drop never sends.
  - `handle_dropped_files`: directories are skipped with a toast. QuickSend sends one
    `PickAndSendAttachment` per file. Preview pushes `PendingDropFile` entries (dedup, max 30);
    size and a 112px thumbnail (png/jpg/gif ≤40 MB) are read on a `std::thread` and returned
    via the `drop_thumb_tx/rx` mpsc channel.
  - `render_pending_drop_files` strip (above the scheduled banner): a header showing the count
    plus "Hủy tất cả", and horizontally scrolling 210×52 cards (thumbnail or icon, ellipsized
    name, size / "Đang đọc…", ✕). `picker_reserve` +96 while the strip is non-empty.
  - Send: `can_send` also counts pending drops. Enter/send sends the pasted image first, then
    the dropped files; the typed text is the caption of the first file only.
  - +1 test (zone split / default).
- Verification: `cargo check` clean; `cargo test --lib` 267 passed; clippy reports nothing new
  in the touched code. rustfmt was run on workspace.rs and macos_drag.rs. NOT verified live:
  hover highlighting during a real Finder drag (especially the coordinate mapping on
  multi-monitor setups or with a non-1.0 UI zoom), and the GUI look.
- Status: done, pending the owner's live test.

## 2026-11-11 — Investigation: "Tìm kiếm GIF" setting does nothing  (agent: Claude Code, claude-opus-5-5)

- Request: Settings → "Gợi ý @" lists name suggestions, GIF search and sticker search, but in
  practice only @-tagging works. Check GIF search (wanted as a real feature).
- Findings:
  - `AppSettings::enable_gif_search` is only stored and drawn as a toggle
    (`modals.rs` ~2594). No code reads it, and the app has no GIF search, picker or send path.
  - `enable_sticker_keyword_search` ("Tìm sticker") only AND-gates the contextual sticker
    suggestions together with `suggest_stickers_while_typing` (`stickers.rs:1809`). There is
    no "@sticker"-style command.
  - Protocol evidence available offline: Zalo config has
    `apiGifDomain = https://sticker-wpa.<domain>`,
    `gif:{search_by_kw_limit:50, get_trending_limit:50, chat_box_gif_trending_limit:50}`,
    `maxGifSize: 3` (MB, overridable by `settings.sharefile.max_size_gif`), message types
    `MSG_GIF` / `CLI_MSG_TYPE_GIF` / `MSG_SUBTYPE_GIF` (photo-like `params` with
    width/height), and the `chat.gif` msgType (23), which the store already parses.
    `chat.rs` sticker suggest sends `gif:1` but only reads `sugg_sticker`.
  - The captured `web-bundle/` does NOT contain the GIF search or GIF send request code
    (lazy chunk not captured): no `/api/...gif...` paths at all.
- Changes: none (investigation only).
- Status: blocked on protocol evidence. Implementing search/send would mean guessing endpoints,
  which AGENTS.md forbids. Proposed next step (needs owner OK): capture on chat.zalo.me the
  request made when searching GIFs, and the one made when sending a GIF (e.g. to My
  Documents); record them in re-notes/39; then implement.

## 2026-11-11 — History lost after restart / re-login; phone sync "has no effect"  (agent: Claude Code, claude-opus-5-5)

- Request: after quitting, reopening and logging in again, all old messages were gone, unlike
  Zalo web; data sync seemed to do nothing. (Also: owner approved capturing the GIF protocol on
  chat.zalo.me; see Status.)
- Root cause (code + on-disk evidence): history was split between two databases.
  - Writes: live messages go to `zalo_history.db` (`PersistThreads`, group/cloud sync).
  - Reads: startup (`main.rs`), the worker reloads after login, workspace refresh, and phone
    sync (`history_sync.rs:472/1193`, writes too) all used `store::db_path_for_account(uin)`,
    i.e. the parked `accounts/<uin>_history.db`, which is refreshed only by
    `save_current_account_snapshot`.
  - Logout snapshots the live DB, then deletes it. Login never restored the parked copy, so a
    fresh, empty live DB was created, and the next snapshot overwrote the good parked copy.
    Phone-synced messages written to the parked DB were also clobbered by the next snapshot.
  - On disk: `~/Library/Application Support/ctdozlite` live 1909 msgs vs parked 1824 (47 threads,
    2026-11-02..11). `~/.ctdozlite-personal` live 422 vs parked 421 (22 threads); that data dir
    was only created at 21:44 today, so the older history lives in the default dir, not the
    personal one.
- Changes:
  - `store.rs`: `db_path_for_account` always returns `zalo_history.db` (the active account's DB).
  - `account_manager.rs`: `activate_account_data(uin)` with an `active_account` owner marker.
    Live files owned by another account are parked first. A missing live DB is restored from
    `accounts/<uin>_*`. Legacy layout (no marker, both exist): the parked DB is merged into
    live via `import_history_from_path` (INSERT OR IGNORE, so no loss). `switch_to_account`
    writes the marker. +3 tests (temp dirs).
  - `main.rs`: `activate_logged_in_account` runs before the threads cache / DB are read (GUI and
    TUI paths). `worker.rs`: activation runs before the snapshot on QR and password login.
- Caveat: the one-time legacy merge upserts thread rows from the older parked copy, and
  `last_read_msg_id` may move back, so a few threads can show stale unread badges once.
- Verification: `cargo test --locked` all pass (270 lib); clippy reports nothing new in the
  touched code. rustfmt was run on main.rs and account_manager.rs. NOT verified live: a real
  logout → login cycle, and phone sync (`sync_phone_messages`) end to end (needs the phone).
- GIF (still blocked): no browser automation was available in this session (no Claude in Chrome /
  built-in browser tools), so nothing was captured. Asked the owner to save the lazy JS chunk
  that loads when opening the GIF panel on chat.zalo.me into `web-bundle/`.

## 2026-11-11 — GIF search & send via the composer `@gif` command  (agent: Claude Code, claude-opus-5-5)

- Request: make Settings → "Tìm kiếm GIF" real; the owner approved capturing the protocol on
  chat.zalo.me with BrowserSkill (Main Chrome) and sending one test GIF to "My Documents".
- Evidence (re-notes/39_gif_search_send.md, capture-verified):
  - `GET {sticker}/api/message/giphy/trending` params `{offset,limit,imei}`.
  - `GET {sticker}/api/message/giphy/search` params `{keyword,offset,limit}`.
  - `POST {file}/api/{message|group}/gif` with an EMPTY body; params in the query string:
    `{thumb,width,height,msg:"",type:0,href,contentId,[visibility],src,toid|grid,clientId:"<str>"}`.
  - Results arrive as `data.data_list[{id, original{url,w,h}, normal{url,w,h}}]` on
    `zgif-v2.zdn.vn`. src 7 = composer `@gif` command.
  - The test send returned error_code 0 and showed "Bạn: GIF" in My Documents. The source chunk
    was saved as `web-bundle/lazy-1.c72c0957b455ab70b73c.js` (16 MB).
- Changes:
  - `chat.rs`: `GifItem`, `parse_gif_list` (drops untrusted hosts / id-less items),
    `gif_trending`, `gif_search`, `gif_send_body`, `send_gif_with_client_id` (local echo is a
    photo-style `ChatMessage`, text `[GIF]`). Hosts come from `s.domains.*` with an
    `endpoints::service` fallback. +2 tests.
  - `worker.rs`: `WorkerCmd::SearchGifs{query,seq}` (empty → trending, limit 30) and
    `WorkerCmd::SendGif` (→ `AttachmentSent` / `SendFailed`). `gui.rs`: `GuiEvent::GifResults`
    (stale seq ignored) plus gif_* state.
  - `workspace.rs`: `gif_command_query` (`@gif` + whitespace, case-insensitive), 350 ms
    debounced `update_gif_search`, a `render_gif_popover` 4-column grid above the composer
    (thumbnails via `FetchStickerImage`, key `thumb_<md5>`), keys ←→↑↓ / Enter (Enter
    swallowed while there are no results, so "@gif…" is never sent as text) / Esc (dismiss for
    that text). Click sends. Mention suggestions are off in GIF mode. Gated by
    `settings.enable_gif_search`. +2 tests.
  - `messages.rs`: `[GIF]` is not shown as a photo caption. `modals.rs`: setting hint now says
    "Gõ @gif + từ khóa…".
- Verification: `cargo test --locked` all pass (274 lib); clippy reports nothing new in the
  touched code. A read-only live probe (temporary example, deleted afterwards) could NOT run:
  both saved sessions (`~/.ctdozlite-personal` and Application Support) return 600 even for
  get_friends, i.e. they are expired. So search/send from ctdozlite itself is NOT verified live;
  only the wire format is (from the web capture plus the source).
- Status: done, pending a live test after re-login.

## 2026-11-11 — Turn off Claude co-author attribution in commits/PRs  (agent: Claude Code, claude-opus-5-5)

- Request: Stop adding "Co-Authored-By: Claude" to GitHub commits.
- Changes: user-global `~/.claude/settings.json` (outside the repo) — added
  `"attribution": {"commit": "", "pr": "", "sessionUrl": false}`. No repo files changed besides this log.
- Verification: `jq -e '.attribution'` parses the file and shows the block. Commits already in
  history are NOT rewritten (only new ones are affected).
- Status: done.

## 2026-11-11 — Release all fork work to `main`, delete `personal-hardened`  (agent: Claude Code, claude-opus-5-5)

- Request: commit and push everything to `main` of github.com/minhkhang1008/ctdozlite, delete
  the `personal-hardened` branch, and make the docs professional.
- Pre-commit audit: scanned the diff and the new files for UIN/IMEI/tokens/emails/personal paths;
  none found. A captured Giphy id in a test was swapped for a dummy. The local-only files are
  now git-ignored: `.claude/`, `.agents/skills/` (machine symlinks), `active_account` (holds the
  UIN), and `web-bundle/lazy-*.js` (16 MB Zalo JS, referenced by URL in re-notes/39 and not
  redistributed, per the README disclaimer). `.agents/WORKLOG.md` is tracked as AGENTS.md
  requires.
- Docs:
  - CHANGELOG `[Unreleased]` (Security/Added/Changed/Fixed).
  - README fork notice and module tree (new files; updater and REST/MCP marked disabled).
  - TINH_NANG matrix: ⌘V paste ✅; GIF, mentions, reply-by-double-click, reactions viewer,
    drag & drop zones; updater and REST/MCP 🚫; the Cyrillic "Авто-Reply" typo fixed.
  - HUONG_DAN_SU_DUNG §2.2 interactions. re-notes/39 now says where the chunk lives.
- Commits: chore(harness) worklog/ignore → feat(ui) code batch → docs. `main` is
  fast-forwarded from `personal-hardened` (which carries the security commit 1c691ae).
- Verification: `cargo build --locked` and `cargo test --locked` pass. Not split per feature:
  the features share workspace.rs / gui.rs / worker.rs hunks, so per-feature commits would
  not build on their own.

## 2026-11-11 — Rebrand docs as ctdozlite-next; drop upstream-team material  (agent: Claude Code, claude-opus-5-5)

- Request: README and other .md files belong to the original team; ctdozlite-next is the owner's
  personal build and needs simple docs. Owner has enabled GitHub Actions.
- Removed (upstream-only): `ctdozlite_landing/` (site, contributors, issue feeds); `docs/i18n/`;
  `docs/KE_HOACH_PRODUCTION.md`; `docs/DA_BIET.md` (auto-generated from upstream issues);
  the mdBook site (`docs/README.md`, `docs/SUMMARY.md`, `book.toml`, `.github/workflows/docs.yml`,
  `scripts/build-docs.sh`, `scripts/gen-known-issues.sh`); `.github/ISSUE_TEMPLATE/`; and
  `docs/assets/demo-windows.png`.
- Rewritten short: README (fork intro, differences, install, quick use, attribution + licence
  kept), `docs/CAI_DAT.md` (macOS install, local build, release-by-tag steps),
  `docs/TINH_NANG.md` (no upstream issue column), `docs/KHAC_PHUC_SU_CO.md`.
- Edited: HUONG_DAN (binary name `zalo-rust` → `ctdozlite`); AGENTS.md (fork repo URL, correct
  `--bin ctdozlite`); CHANGELOG (note that ≤0.1.0 is upstream history); ADR 0002 marked
  superseded; issue-tracker standard now points at the fork; DESIGN.md landing reference
  removed. `Cargo.toml` homepage/repository → fork; the Settings "Tìm hiểu" link → fork docs.
- Kept on purpose: upstream copyright in `build.rs` Windows metadata and the licences; the
  engineering docs (standards, ADRs, re-notes, KIEN_TRUC, GIAO_THUC, DESIGN, GLOSSARY,
  SESSION_SECURITY); the binary/bundle name `ctdozlite` (renaming it would move user data dirs).
- CI: the release step's hardcoded v0.0.7 title/body (upstream links, auto-update claims) was
  replaced by a generic `ctdozlite-next vX.Y.Z` with links built from `github.repository`.
  YAML validated with Ruby.
- Verification: `cargo build --locked` and `cargo test --locked` pass.

## 2026-11-12 — Release ctdozlite-next v0.2.0  (agent: Claude Code, claude-opus-5-5)

- Request: do the release (the owner enabled Actions and pushed the docs/CI commits).
- Steps: a dry run of CI on `main` (2879f98) built every platform. Two Ubuntu jobs first failed
  with apt "Temporary failure resolving" (runner network, 31 min at 1.3 KB/s); a rerun of only
  the failed jobs passed. Then `chore(release): v0.2.0` (7d66bee): version 0.2.0 in
  Cargo.toml/lock, CHANGELOG `[0.2.0] - 2026-11-12`. Tag `v0.2.0` was pushed. Run 43064924907
  passed every job and published "ctdozlite-next v0.2.0" with 14 assets.
- Verification: downloaded `ctdozlite-0.2.0-macos-arm64.dmg`. SHA256SUMS OK;
  `codesign --verify --deep --strict` OK (ad-hoc); Info.plist 0.2.0; arm64 Mach-O;
  `--version` prints v0.2.0. The release body links resolve to the renamed repo.
- Note: the owner renamed the GitHub repo to `minhkhang1008/ctdozlite-next` (GitHub redirects the
  old name). Local `origin` still uses the old URL (changing it was blocked, so it is left for the
  owner). Docs/Cargo/in-app links still say `minhkhang1008/ctdozlite`; update them in a follow-up.

## 2026-11-12 — Rename to ctdozlite-next, re-enable updater, hover bar, share dialog, reply layout, darker theme  (agent: Claude Code, claude-opus-5-5)

- Requests: (1) header "ctdozlite" → "ctdozlite-next"; (2) reply banner pushes the composer
  off-screen; (3) re-enable auto update and rename "Zalo Lite"; (4) Zalo hover bar (Trả lời /
  Chia sẻ / "…" menu as in the owner's screenshot); (5) Zalo-style share dialog; (6) darker
  background, gray bubbles. Plus a question about release turnaround.
- BrowserSkill: the chat.zalo.me agent tab kept losing "active tab" to the owner's own Zalo tab
  ("Bạn đang mở Zalo trên một Tab khác"). Stopped rather than fight the owner's session; worked
  from the owner's screenshots of the "…" menu and the share dialog.
- Changes:
  - `lib.rs` `APP_DISPLAY_NAME = "ctdozlite-next"` is used for the window/notification titles, the
    header, the Settings card, the macOS notification fallback and `--version`. Info.plist
    CFBundleName/DisplayName follow it. The binary, bundle id, data dir and eframe storage key
    stay `ctdozlite`, so data and notification permissions carry over. The integration test
    expectation was updated.
  - Updater: removed `AUTO_UPDATER_ENABLED`; `GITHUB_REPO = minhkhang1008/ctdozlite-next`.
    Restored the startup check (`gui.rs`) and the 30-min periodic check (`worker.rs`); the update
    notification goes through `PostNativeNotification` (`updater::new_update_notification`).
    New macOS in-place install in `updater.rs` (`current_app_bundle`,
    `install_macos_app_from_dmg`, `relaunch_app_bundle_after_exit`): it runs only when running
    from a .app and the DMG SHA-256 was supplied/verified. Steps: hdiutil attach -readonly
    (detached on drop) → codesign --verify --deep --strict → ditto to a staging .app → rename swap
    with a backup and rollback → strip quarantine. Relaunch waits for this PID to exit. Any
    failure falls back to the old "open the DMG" path. AGENTS.md rule #1 was rewritten: REST/MCP
    stays off; the updater may only use the fork repo.
  - Reply banner: `msg_area_height` now uses the measured height of everything below the list
    (`chat_bottom_stack_h`, measured from the scroll inner bottom to the composer bottom on the
    previous frame, with a repaint on change) instead of the 48px estimate. The reply preview is
    flattened to one truncated line.
  - `messages.rs` `hover_action_bar`: 28px circles (quote, forward, three dots), left of outgoing
    and right of incoming bubbles, bottom-aligned. Shown when hovering the bubble or bar (same
    layer, inside the clip) or while its menu is open. "…" opens the existing menu in
    `compact` mode (no emoji row, no reply/share; separator after Copy; "Tuỳ chọn khác ›" flyout
    holding reminder / open photo / save file via the new `message_extra_menu_items`). The
    outside-click close ignores the flyout and the "…" toggle. Shared `menu_frame` /
    `style_menu_ui`. Right-click keeps the full menu.
  - Share dialog (`modals.rs::render_forward_dialog`) rewritten: modal card with "Chia sẻ" + ✕,
    accent-insensitive search, tabs Gần đây / Nhóm trò chuyện / Bạn bè, a checkbox list with
    avatars (posting-restricted groups greyed), a preview box (link / photo / file / sticker /
    text), an optional note, Hủy / Chia sẻ (n). `WorkerCmd::Forward` gained `note`, sent after a
    successful forward in the same task (keeps order) and echoed as `MessageSent`.
  - Theme (dark): canvas #121417, sidebar #1B1E22, input #101215, border #2E3237, in-bubble gray
    #30343A, out-bubble blue-gray #343D4A.
  - Docs: README, TINH_NANG, CAI_DAT (auto update), ADR 0002 re-activated, CHANGELOG
    [Unreleased]; every `minhkhang1008/ctdozlite` link → `-next` (repo was renamed).
- Verification: `cargo build --locked` and `cargo test --locked` all pass; clippy reports nothing
  new in the touched code (the remaining warnings predate this work). NOT verified in the
  running GUI (no live session available here): hover bar, menus, share dialog, reply layout,
  colours. The macOS in-place update is untested end to end; it needs a newer release (v0.2.1+)
  installed over v0.2.x.

## 2026-11-12 — Faster CI; BrowserSkill pass: multi-select, message details, share "Phân loại", "Copy link"  (agent: Claude Code, claude-opus-5-5)

- Request: apply the CI speed-up, re-run BrowserSkill and do what was skipped last time.
- CI (`ci-release.yml`): the four installer jobs now run only for `v*` tags, workflow_dispatch,
  or PRs labelled `ci:full-package`. A push to main runs just `test`. `paths-ignore`
  (`**.md`, `docs/**`, `.agents/**`, `re-notes/**`, `LICENSE-*`) skips docs-only pushes and PRs
  (path filters do not apply to tags). YAML validated.
- BrowserSkill (My Documents only, nothing sent or deleted): this time the tab activated. Observed:
  - Hover bar = quote / forward / "Thêm" (bottom-aligned, left of own bubble), plus a reaction
    row.
  - The "…" menu on an own link message in My Documents = Copy link / Đánh dấu tin nhắn /
    Chọn nhiều tin nhắn / Xóa. It opens upward near the bottom. In groups it also has Ghim,
    Xem chi tiết and Tuỳ chọn khác (owner's screenshot).
  - "Chọn nhiều tin nhắn" shows a bar above the composer: "[n] Đã chọn · Sao chép · Chia sẻ ·
    Xóa (red) · Hủy". Cancelled afterwards.
  - The share dialog's "Phân loại" is a checkbox dropdown of the account's conversation labels
    with colour tags. Closed with Hủy.
- Code:
  - `chat.rs`: `ConvLabel`, `parse_conv_labels`, `fetch_conv_labels`
    (`GET label-wpa/api/convlabel/get`, read-only; source evidence in re-notes/40). +1 test.
  - `worker.rs` `FetchConvLabels` → `GuiEvent::ConvLabelsLoaded`, fetched lazily when the share
    dialog first opens.
  - Share dialog: a "Phân loại ▾" dropdown filter (ARGB/RGB colours parsed safely);
    `forward_more` lets one share carry several messages (the note only follows the last
    message per target).
  - `messages.rs`: `BubbleAction::{StartMultiSelect, ToggleSelect, ShowDetails}`;
    `multi_select_overlay` (temp-data keys `MULTI_SELECT_ACTIVE/KEYS` set by the workspace before
    the list; when active, each bubble is a toggle with tint, border and check badge, and
    hover/menus/double-click are skipped). Menus gained "Chọn nhiều tin nhắn" and
    "Xem chi tiết". Copy is labelled "Copy link" for link messages.
  - `workspace.rs`: `open_share_dialog`, `multi_selected_messages`, `render_multi_select_bar`
    (Sao chép joins `message_copy_text`, Chia sẻ opens the dialog with all selected, Xóa sends
    DeleteForMe for each, Hủy). Esc exits; switching thread clears the selection.
    `modals.rs::render_message_details`: sender, local full time, type, delivery state,
    reactions, id + copy.
  - Docs: CHANGELOG, TINH_NANG, HUONG_DAN, CAI_DAT (CI timing), re-notes/40.
- Verification: `cargo test --locked` all pass (275 lib); no clippy warnings inside the new
  functions. rustfmt was run on messages/modals/workspace/chat only. NOT verified in the running
  GUI. `convlabel/get` is not live-tested (no valid local session); the parser follows the
  source and zca-js.

## 2026-11-12 — Light-mode chrome, QR auto-refresh + help, no phone login, start maximized, sidebar labels, drop .mailmap  (agent: Claude Code, claude-opus-5-5)

- Requests: (1) remove phone login; (2) QR: phone sometimes says "không có kết nối với máy chủ";
  guide the user, and auto-refresh/expire like Zalo PC; (3) header still says "ctdozlite"; (4) is
  .mailmap needed?; (5) light mode: title bar text/icons, version pill and info panel unreadable;
  (6) open full screen; (7) implement "Phân loại" fully.
- Findings:
  - (3) The owner's screenshots show "Native v0.1.0", an old binary. Current code renders
    `APP_DISPLAY_NAME` and the version from Cargo.toml (0.2.0). Verified by launching a fresh build
    with a temp data dir: the title shows "ctdozlite-next v0.2.0". A second Zalo icon in the Dock
    was the owner's running old copy.
  - (5) Light `bg_app` is Zalo blue, but the title bar used `text_*` colours; the drawer footer
    used `bg_app` as a panel fill.
  - (2) `wait_for_scan` / `confirm` errors were silently dropped, so an expired QR stayed on
    screen forever.
  - (6) `ViewportBuilder::with_maximized(true)` with `decorations(false)` made the window never
    appear on macOS (reproduced: process running, no window). Fixed by sending
    `ViewportCommand::Maximized(true)` on the first frame (verified: window opens maximized).
- Changes:
  - theme.rs: chrome tokens (`chrome_fg`, `chrome_fg_muted`, `chrome_hover`, `chrome_pill_bg`,
    `chrome_pill_fg`) are white-on-blue in light and match the old look in dark. The title bar
    uses them; the pill now reads `v0.2.0`. The drawer footer uses `bg_hover`.
    `label_color()` helper (RGB/ARGB).
  - gui.rs: the login screen is QR only (LoginTab/phone/password state removed; the worker
    `LoginPassword` and the CLI `--phone/--pass` remain). QR countdown from
    `qr_login.qr_timeout` (minus 5 s), auto `request_new_qr` on expiry, `GuiEvent::QrExpired`
    (from worker scan/confirm errors) triggers auto refresh, capped at 3 failures within 20 s
    each. Collapsible help: quit/reopen Zalo, refresh QR, check network/VPN, confirm in time.
  - Sidebar labels: server labels replace the hard-coded local categories. Colour tag on rows,
    "Phân loại ▾" filter next to the tabs (refetches on open), and a read-only label list in the
    right-click menu. `SetLabel` action removed; `settings.thread_labels` is left unused for
    settings compatibility. Labels are fetched at startup (if logged in) and on LoginSuccess.
  - Removed `.mailmap` (only merges upstream contributor identities in git log/shortlog).
  - Docs: TINH_NANG, HUONG_DAN (QR help), CHANGELOG, re-notes/40 (why there is no write path).
- Verification: `cargo test --locked` all pass; no clippy warnings in the new code. Launched a
  debug build in light mode with a temp data dir: the title bar is readable, there is no phone
  tab, the countdown and help link render, and the window starts maximized. NOT verified: a
  logged-in session (sidebar labels, the drawer in light mode) and real QR expiry auto-refresh
  end to end.

## 2026-11-12 — Update dialog shows the actual changes, not just links  (agent: Claude Code, claude-opus-5-5)

- Request: the in-app "Cập nhật phần mềm" card listed only CHANGELOG/CAI_DAT links; show a short
  list of the changes instead.
- Cause: the CI release body was a fixed pointer text, and the app lists every `- ` bullet of the
  release body (`extract_concise_changelog`).
- Changes:
  - New `scripts/release_notes.py <ver> [CHANGELOG] [owner/repo]`: takes the `## [ver]` section
    and emits one short line per bullet (the bold title, minus "(`src/…`)" refs), with headings
    mapped to Vietnamese and a non-bullet "Chi tiết / Cài đặt" line at the end.
  - `ci-release.yml` release job: sparse-checks out CHANGELOG + script, builds
    `release_notes.md`, uses `body_path` with `generate_release_notes: false` (GitHub's commit
    list leaked "by @user in https://…" bullets into the dialog).
  - `modals.rs`: `short_changelog_title` trims long "**Title:** text" bullets. The extractor
    skips link-only bullets ("Có gì mới:", "Cài đặt:") and GitHub auto commit lines. +1 test.
  - The published v0.2.0 release body was regenerated from the tagged CHANGELOG and updated
    with `gh release edit`, so the installed app shows the list now.
- Verification: the script output was checked for 0.2.0; workflow YAML validated; the new test
  passes along with the full `cargo test --locked`.

## 2026-11-12 — Release ctdozlite-next v0.2.1  (agent: Claude Code, claude-opus-5-5)

- Request: tag and release (the owner pushed the five feature commits plus a README edit, f2f2df4).
- Before tagging, the CI on main for f2f2df4 passed (tests only, 1m36s, thanks to the new
  workflow).
- `chore(release): v0.2.1` (8347d1a): Cargo.toml/lock 0.2.1, CHANGELOG `[0.2.1] - 2026-11-12`.
  The "Changed" bullets were rewritten as `**Title:** detail` so `scripts/release_notes.py`
  yields short lines. Tag v0.2.1 was pushed; run 43078053535 passed every job (~9 min) and
  published "ctdozlite-next v0.2.1" with 14 assets and a body generated from the CHANGELOG.
- Verification: downloaded the arm64 DMG. SHA256SUMS OK; codesign --deep --strict OK;
  CFBundleShortVersionString 0.2.1; CFBundleDisplayName ctdozlite-next;
  `--version` → "ctdozlite-next v0.2.1"; `--check-update` reached the fork's releases and reported
  it is the latest.
- Note: v0.2.0 has no updater, so the owner installs v0.2.1 by hand once. From v0.2.1 on the in-app
  updater handles it (the macOS in-place swap is first exercised by v0.2.2).

## 2026-11-12 — Free way to install on macOS without the Gatekeeper block  (agent: Claude Code, claude-opus-5-5)

- Request: no paid Apple Developer account; find a free way so users do not have to approve the app
  in Privacy & Security. Owner pasted a reference listing (1) a curl installer, (2) a Homebrew tap
  with postflight `xattr -cr`, (3) a `.command` fixer inside the DMG.
- Assessment: (1) works because Gatekeeper only blocks files carrying `com.apple.quarantine`, which
  browsers add and curl does not. (2) works for a personal tap. (3) is not viable: a `.command` file
  inside a browser-downloaded DMG is itself quarantined and unsigned, so Gatekeeper blocks it too.
  CI already ad-hoc signs with `--deep`, which avoids "app is damaged".
- Changes:
  - `scripts/install-macos.sh`: finds the latest version via the `/releases/latest` redirect (no
    API rate limit), or `CTDOZ_VERSION`. Picks the arm64/x86_64 DMG, checks SHA-256 against
    SHA256SUMS.txt, mounts read-only, quits only an app running from the target path, then
    `ditto` + `xattr -cr` (sudo only if the dir is not writable) and opens the app.
    `CTDOZ_APP_DIR` / `CTDOZ_NO_OPEN` exist for testing. Variables are braced before Unicode text:
    the system bash 3.2 otherwise reads "$APP_DIR…" as a different variable (hit during the test).
  - `packaging/homebrew/ctdozlite-next.rb`: per-arch cask with the v0.2.1 SHA256s, postflight
    `xattr -cr`, `auto_updates true`, zap of the data dir. Not published (needs the owner to
    create `minhkhang1008/homebrew-tap`).
  - README / CAI_DAT: installer first, explanation of why, manual DMG path
    (`xattr -cr` / Open Anyway). `release_notes.py` adds the one-liner to future release bodies
    (in a code block, which the in-app dialog ignores). CHANGELOG [Unreleased].
- Verification: ran the installer against v0.2.1 into a temp dir with CTDOZ_NO_OPEN. Download and
  SHA-256 OK, the app was installed with 0 quarantine attributes, codesign verify OK, version
  0.2.1. `ruby -c` on the cask is OK; brew install is not tested (no tap). The one-liner URL only
  works once `scripts/install-macos.sh` is on main.

## 2026-11-12 — Make the free macOS install look and be trustworthy; Homebrew tap  (agent: Claude Code, claude-opus-5-5)

- Request: go ahead (tap + install path), but design it so users do not suspect malware.
- Changes:
  - `scripts/install-macos.sh` rewritten for transparency. A Vietnamese header lists exactly the 5
    steps and what it does NOT do. It prints version, source URL and target, and numbers each step
    [1/5]…[5/5]. It verifies SHA-256 and `codesign --verify --deep --strict`, asks Y/n via /dev/tty
    (works under `curl | bash`; `CTDOZ_YES=1` skips), uses sudo only if needed with an explanation,
    and removes only `com.apple.quarantine` from this app (`xattr -dr`, not `-cr`). It ends with
    uninstall instructions. Tested into a temp dir: OK, 0 quarantine xattrs.
  - CI release job: `actions/attest-build-provenance@v2` over the installer files
    (`id-token`/`attestations: write`), so `gh attestation verify <file> --repo …` works from
    v0.2.2. A new optional "Update Homebrew tap" step bumps version + per-arch SHA-256 in the tap
    and pushes, gated on secret `HOMEBREW_TAP_TOKEN` (the sed bump was tested on a copy).
  - Created public repo `minhkhang1008/homebrew-tap` (owner approved) with an English README
    explaining exactly what the cask does, and `Casks/ctdozlite-next.rb`. Current Homebrew
    required `depends_on macos: :big_sur` (not the string form) and `postflight_steps { run
    "/usr/bin/xattr", args: ["-cr", "{{appdir}}/ctdozlite.app"] }` (old `postflight` is deprecated;
    `run` args expand `{{appdir}}`, checked in Homebrew's install_steps.rb). `brew info` is clean;
    `brew fetch` downloaded and matched SHA-256. The tap was untapped/untrusted afterwards.
    `brew style` shows only generic Sorbet/frozen-string-literal sigil notes.
  - Homebrew now refuses third-party taps until `brew trust <tap>`; the docs show
    `brew tap … && brew trust … && brew install --cask ctdozlite-next` and explain why.
  - README "An toàn & minh bạch" section (open source, public CI build, SHA256SUMS, attestation from
    v0.2.2, exactly what the installer does, uninstall) plus a "read first, then run" option.
    CAI_DAT, release_notes.py footer and CHANGELOG updated.
- Not done: brew install itself (it would replace the owner's /Applications app);
  `HOMEBREW_TAP_TOKEN` must be created by the owner.

## 2026-11-12 — Shared phone sync action, history bootstrap, remembered theme (agent: Codex)
- Request: make rail sync behave like Settings phone sync; investigate Group/Cloud `-69`; default to light and remember the last theme after reopening.
- Context / root cause: both phone-sync buttons already emitted the same worker command in this checkout, so a command mismatch was not reproduced. Quick theme toggles changed only runtime state. Group/Cloud paging always requested old mode, even without a SQLite cursor, and substituted `9223372036854775808` for zero; checked-in Zalo bundle `getCM` defaults to recent mode and cursor `0`. Screenshot confirms `-69` rejection, not its exact server-side cause.
- Changes: shared `start_phone_sync`; rail opens Settings sync progress, existing Settings button retained. All theme controls update persisted settings, default light; settings snapshots write in worker order off the UI thread. History starts recent when no cursor, then pages old; errors omit URLs, report incomplete sync, and failed threads receive a 400 ms interval. Added protocol evidence/manual checks in `re-notes/42_history_sync_entrypoints.md` and Unreleased changelog.
- Verification: reproduced failing default-theme and initial-history-mode tests before fixing. `cargo test --locked --lib gui::` 36 passed; `cargo test --locked --lib history_sync::tests` 9 passed; `cargo test --locked --lib chat::tests` 25 passed. GUI tests include writing/reopening theme settings in a temporary file. `cargo check --message-format=short` exit 0; `git diff --check` exit 0. Formatted touched Rust files only. No live Zalo requests, phone confirmation, GUI relaunch, installed-app replacement or release performed; server-side `-69` resolution remains unverified.
- Status: done for source changes and offline checks; live phone/server verification pending. No commit or push.

## 2026-11-12 — Review upstream v0.1.1 for selective integration (agent: Codex)
- Request: check the 66 upstream commits and v0.1.1 for changes worth merging.
- Context / root cause: fetched upstream main and v0.1.1, both `7ed3408`; local HEAD `cb2cd66`, common base `3d9e690`. Upstream has 257 commits total, 66 exclusive to upstream; fork has 17 exclusive commits. Existing uncommitted sync/theme changes preserved.
- Changes: added `docs/UPSTREAM_REVIEW_2026-11-12.md` with candidates, dependencies, source SHAs, security/privacy concerns and integration order. No application code changed in this task.
- Verification: merge-tree simulation exit 1, 18 conflicted files (committed HEAD only; no real merge). Patch applicability: `efe708d` exit 0; `5e6b98b`, `1203b97`, `1889923`, Linux IME commits exit 1/context differences. Reviewed source for sync key permissions, destructive key test, unbounded Office XML extraction, updater source, REST/MCP, and missing recent-first history fix upstream. No upstream builds/tests/live requests performed. GitHub page checked; code conclusions use fetched Git objects.
- Status: done for review; recommend selective ports starting with clamp/WASM discovery and passive ringing. No merge, cherry-pick, commit or push performed.

## 2026-11-12 — First upstream integration batch, video-tool installation and prioritised Sync V2 (agent: Codex)
- Request: begin implementing upstream improvements sequentially, add automatic video dependencies; owner selected phone Sync V2 as the next priority after fixes/video tools.
- Context / root cause: FFmpeg was probed once through PATH (Finder could miss Homebrew; a failed probe stayed cached forever). Video controls did device I/O in rendering paths. Narrow link/call cards retained unsafe clamp bounds. Incoming calls probed relay before acceptance. Actual upstream WASM reproduced identical consecutive generated public keys; metadata glue also passed 13 arguments to an 11-argument export.
- Changes: ported narrow clamps and app-bundle WASM search; passive ringing from `efe708d` with an acceptance claim, target-call checks and orphan-probe cleanup. Added worker-only FFmpeg detection/installation/refresh/cancellation and native settings controls; video action starts setup automatically when missing. macOS uses app-local, pinned SHA-256-verified 9.0.2 builds, Windows WinGet, Debian/Ubuntu pkexec+apt-get. All media spawns use the discovered absolute path; UI reads cached devices/readiness. No system FFmpeg was installed/replaced during this task.
- Sync V2: corrected WASM typed-array entropy and metadata ABI; private atomically persisted identity, fresh ephemeral keys, cryptographic base62 IDs, manual empty tempKey, real znoise partitions, one 590 request/no competing V1/592 and 591 cleanup. Shared ordered batch handling waits for metadata and pending imports, validates request/session, maps real thread IDs and persists idempotently in an atomic batch. Malformed lengths fail closed; counts reflect committed insertions. Account-file changes wait for phone sync/decoding, and stale account completion events are ignored. Kept URL trust, 256 MiB download / 512 MiB decompression caps, fork-only updater and disabled REST/MCP. No upstream raw-key logging or destructive key-file test ported.
- Verification: final relevant module totals 116 passed, 0 failed, 1 pre-existing ignored live-call test: GUI 39, chat 26, history_sync 13, call 19 (+1 ignored), video_tools 5, param_cipher 8, zproto_host 6. Incremental runs included reproduced failing clamp/default-theme/entropy tests before fixes. WASM tests ran with an actual upstream module extracted to `/tmp`, not silently skipped; key uniqueness, agreement and metadata ABI passed. Offline installer tests cover activation/hash rejection/private modes/cancellation; headless UI covers both themes/loading/ready/narrow widths. Downloaded ARM64 FFmpeg hash matched publisher and real synthetic H.264 encode/decode passed (64x64 RGB, 12,288 decoded bytes). Intel hash computed from publisher HTTPS download; binary not executed on ARM hardware. Cargo check and git diff --check pass. Impeccable detector reported only existing color advisories outside changed controls.
- Not verified: real phone confirmation/znoise response/import; real voice/video call; installed GUI app relaunch; Windows/Linux installers; release packaging or installed-app replacement. Snapshot WASM stays outside Git. Notes: `re-notes/43_sync_v2_lifecycle.md`, `docs/VIDEO_TOOLS.md`, `tasks/plan.md`, `tasks/todo.md`.
- Status: first four source slices complete with offline/runtime-component checks; live phone/call checks pending. Drafts/Saved/reminders/search and document-preview/voice/Markdown remain later slices. Preserved prior uncommitted work; no commit, push or release.

## 2026-11-12 — Explain the Zalo PC dependency of phone Sync V2 (agent: Codex)
- Request: why syncing from a phone asks for Zalo PC.
- Context: verified `ZprotoHost::load` and `find_wasm_path`: the client needs `libzproto_wasm_bg.*.wasm` for local key generation/decryption and currently discovers it in an installed Zalo PC, bundled resources, a developer copy or an explicit path. The phone remains the requested message source; the Zalo PC application itself need not run.
- Changes: explanation only; no application behavior changed. Acknowledged that automatic provisioning/packaging of this dependency remains incomplete.
- Verification: source inspection; no tests or live phone actions needed for this explanation.
- Status: explanation complete; standalone provisioning and live phone verification remain open.

## 2026-11-12 — Manual acceptance checklist for the current integration batch (agent: Codex)
- Request: explain what still needs testing.
- Changes: provided prioritised manual scenarios for actual phone-message import, cancellation/retry, separate Group/Cloud paging, FFmpeg detection/installation, incoming/outgoing voice/video, theme persistence, narrow UI and account isolation. Distinguished the missing standalone WASM dependency from the phone-transfer test itself.
- Verification: checked current worklog, task status and video-tool verification boundaries. No application changes or live calls/phone requests performed.
- Status: checklist delivered; manual acceptance must use a build containing these source changes. Current installed app has not been replaced by this work.

## 2026-11-13 — Separate manual phone sync and restore native Android selection (agent: Codex)
- Request: main-screen sync finished without a phone prompt/history, retry failed on missing zproto WASM; owner confirmed Android and asked to continue.
- Context / root cause: automatic server refresh shared the manual command/running/cancel state and phone completion events, so it could prevent a manual click from sending a request. The preceding integration selected V2 for every manual attempt. Existing native backup import also contained a hardcoded sender account, swallowed SQLite/parser failures and invented Maps text. These are source findings; the actual phone/server response was not captured.
- Changes: distinct RefreshMessageQueues command/state/account-scoped event; manual intent yields background refresh and never receives its phone completion. Settings persist Android/iPhone (default Android), both buttons retain one shared action. Android selects one native GET pull with empty manual temp_key and actual device name, without WASM; phone requests wait for committed import, reject/busy/timeout remain errors, cancel/retry/account changes wait for decoding and clear request keys. Both transports share typed account/key-gated, single-receipt handling. New history_sync/android.rs keeps native RSA/CBC/XZ/SQLite work in the blocking pool, bounded/private extraction, real sender mapping through the standard profile znoise GET, atomic/idempotent writes and hydration of new conversations. Removed fallback second POST and literal znoise host. Incomplete phone requests no longer say completed; V2 timeout also fails instead of falling through to cloud success. Updated changelog/features/protocol notes/tasks; no runtime binary or JS/WASM downloaded into the app.
- Evidence: checked-in lazy-1.c72c0957b455ab70b73c.js static pullMobileMsg uses file GET command 12000 with the existing payload; static getNoisedUids uses profile GET command 12390. Existing native crypto/container contract retained. New re-notes/44_android_phone_sync.md records changes and manual checks.
- Verification: completion regression assertion failed before the fix. Relevant modules: history_sync 19 passed (6 native Android tests including synthetic encrypted XZ/SQLite, mapping/hydration/idempotency/rollback/account gating/rejection), GUI 40 passed, chat 26 passed: 85 passed total. Re-ran the 6 Android tests after tightening timeout cancellation; all passed. Final cargo check --message-format=short exit 0; git diff --check exit 0. Preserved previous uncommitted changes; no commit/push.
- Status: source fix and offline checks complete. Not verified: real Android prompt/approval, current phone backup schema/live znoise mapping, actual old-message/media coverage, cancellation/account switching against a real transfer, or installed GUI replacement/relaunch. iPhone V2 still needs its existing local WASM runtime; standalone provisioning remains incomplete. No release build/install or authenticated live phone request performed.

## 2026-11-13 — Require an explicit phone platform instead of defaulting to Android (agent: Codex)
- Request: clarify Android default because the owner's relatives also use iPhones.
- Context / root cause: the prior GUI setting selected Android for every installation with no saved choice, based only on the owner's phone. That was an inappropriate product-wide assumption; iPhone support must remain selectable.
- Changes: unset platform is now None; the first sync opens Settings and requests Android/iPhone without sending a transfer. Both explicit choices are remembered and can be changed; existing string preferences remain compatible. Removed the enum's implicit default, updated changelog/protocol clarification. Existing Android and iPhone worker paths retained.
- Verification: new unset-preference assertion failed before the correction; cargo test --locked --lib gui::tests passed 7 tests, including default/roundtrip of both choices. cargo check --message-format=short and git diff --check exit 0.
- Status: source correction complete; no installed-app change, commit or push. Actual phone transfers remain unverified; iPhone Sync V2 still requires the existing local WASM runtime and is not claimed complete.

## 2026-11-13 — Finish remaining source implementation groups in the integration plan (agent: Codex)
- Request: complete every remaining item in the existing plan, including the standalone iPhone/Sync V2 dependency; owner asked to continue after interruptions.
- Context / root cause: tasks/plan.md still deferred drafts/Saved/reminders/advanced search and document preview/voice/Markdown. Sync V2 discovery did not provision a missing runtime. Upstream UI mixed SQLite work with rendering and scanned parked account data; the port therefore uses worker-owned local operations instead of copying that UI. Upstream PDF stream decompression is unbounded in-process, motivating a separate parser process.
- Changes — runtime: new sync_runtime prepares the pinned public Zalo module before a phone request, credential-free with app User-Agent/public Referer, no redirects, 2 MiB cap, SHA-256, actual-host key generation and private atomic cache activation. A default urllib request returned 403; the production public headers returned 200/287049 bytes with SHA-256 398a2016ede72d1e604a6ac13bc7c62f2c44a43f0c1d7b996e968427380fc739. Preserve explicit overrides; unknown modules from another Zalo installation are not modified and do not replace the known runtime. No WASM blob redistributed or put in Git.
- Changes — productivity: new productivity module + native GUI controls for per-thread drafts (quote/mention/auto-mention), Saved notes, local reminders and bound-parameter advanced SQLite search. Transactional additive schema migration 2 preserves upstream-compatible text drafts/notes/reminders; test fixtures remain private. Saved flag writes are atomic. Worker terminal events are account-scoped, stale search results are generation-filtered and search is debounced; old-message lookup loads bounded context for exact-reference navigation. Reminder ticks claim once and never send into the conversation. Draft writes precede quit acknowledgement/account changes; ordered PersistThreads removes the new mutation/snapshot race. Removed the directly related UI-thread account snapshot call; Logout already owns that operation.
- Changes — documents/Markdown: explicit preview for supported PDF/Office/text attachments only, allowlisted bounded downloads, Office item/count/aggregate actual-read caps and text limits. PDF uses the same Rust executable's early internal helper, bounded stdin/stdout, a deadline and Unix CPU/data limits; no session initialization in helper. Added pinned quick-xml/pdf-extract dependencies. Markdown ports pure code/table/list parsing and copy/plain-text/star preferences while retaining the fork's mention/emoji/font/quote rendering.
- Changes — voice: new native capture thread with advertised F32/I16/U16 input, phase-preserving mono 16 kHz resampling, five-minute cap, explicit stop/send/cancel and fixed destination. Managed FFmpeg encodes private AAC ADTS; a process guard, cancellation token, generation/account checks and cleanup-on-drop cover normal error/stale-result paths. Output is owner-only before encoding starts. Voice upload retains the standard Session cipher/sign/trust path and upstream 12060/12063 voice/upload contract. Incoming voice takes precedence over generic fileSize metadata and normalizes even short millisecond duration; missing duration is not invented. No live message or call was sent by the agent.
- Verification: 151 relevant module tests passed, 0 failed, 1 existing live-call test ignored: productivity 7, document 9, voice 4, GUI 44, store 10, chat 27, history 19, runtime 1, zproto 6, video tools 5, call 19 (+1 ignored). Relevant reruns followed new changes only. Actual pinned WASM was supplied via CTDOZLITE_ZPROTO_WASM and activated in a private fixture; this was not a silent missing-module skip. Actual publisher-hash-verified ARM64 FFmpeg encoded/decoded synthetic audio and checked temporary permissions/cleanup. File-based temporary DB fixture proves quit acknowledgement follows draft persistence and a reopened connection retains quote/mention metadata. Synthetic PDF/Office, archive expansion, SQL literal/injection/boolean/date bounds, atomic rollback and exact old-message context tests passed. Final cargo check --message-format=short exit 0, no warnings; git diff --check exit 0. No real session/history files used as test inputs.
- Documentation: tasks plan/todo updated; docs/HOAN_THIEN_PLAN_2026-11-13.md describes entry points, limits and acceptance checks; re-notes/45_remaining_integration.md records protocol/source evidence. Feature table/changelog and earlier sync-note follow-ups updated. Preserved all pre-existing uncommitted work; no commit, push, release or installed-app replacement.
- Status: all agreed source implementation groups delivered. Still explicitly unverified: actual Android/iPhone confirmation/import/current phone backup schema, real Zalo voice/video send/receive, microphone permission/device behavior, native GUI relaunch/layout of the new controls, PDF helper through a packaged executable, and Windows/Linux runtime/install paths. Tasks requiring these devices/packages stay unchecked; offline codec/parser tests do not establish live interoperability. Existing app process/binary has not been replaced.

## 2026-11-13 — Inline playback for received Zalo videos (agent: Codex)
- Request: distinguish received videos from generic files and play them directly in the native app, with careful loading and memory handling.
- Context / root cause: `parse_chat_message` classified `chat.video` payloads that contained `fileName`/`fileSize` as generic `Tập tin Zalo` before its video fallback ran, so the UI exposed an opaque storage key without an extension. The current native egui client had image textures but no message-video playback path. Public Zalo help documents Photos/Videos separately from Files, but does not publish payload, buffering or codec internals.
- Changes: video payloads now preserve video kind, usable filename/extension and trusted thumbnail/source URLs. Message bubbles show a bounded 16:9 poster and explicit play affordance; clicking opens one native modal player. The worker downloads only after the click into an account-isolated private cache, reports progress, supports cancellation and validates the Zalo allowlist. A managed local FFmpeg process decodes a fixed 960x540 RGBA stream and native audio; only one video is active, only one unconsumed frame can cross to the UI, audio is capped at two seconds, and close/replacement kills and reaps both processes. Preview encoded bytes, decoded image allocation, original-video cache and timeouts are bounded. Added parser/UI/resource/decoder tests, protocol note, docs and changelog entries.
- Verification: reproduced the parser failure first (`Tập tin Zalo` instead of `Video Zalo`), then fixed it. `cargo check --message-format=short` passed. Focused video tests: 11 passed. Full `cargo test --locked`: library 334 passed / 2 ignored / 0 failed; integration suites 6 + 9 + 14 + 20 passed; doc tests passed. A real local FFmpeg synthetic MP4 produced exactly one 2,073,600-byte RGBA frame and 384,000 bytes of float audio. Full Clippy remains red on the existing dirty worktree with many unrelated warnings; its two findings in the new player were fixed and check/tests rerun. `git diff --check` is clean for this task's files but still reports the pre-existing `AGENTS.md:98` trailing space. NOT verified: an authenticated live Zalo video, expired source URL, HEVC/vertical media, native GUI interaction, packaged app playback, or Windows/Linux behavior.
- Status: source implementation and offline verification complete; live Zalo/packaged-GUI acceptance remains pending. Existing uncommitted work was preserved; no commit, push, release or installed-app replacement.

## 2026-11-13 — Finish live-regression batch left by Codex: Android sync errors, Group/Cloud -69, video/voice CDN, notification avatar, phone lookup (agent: Claude Code, claude-sonnet-5-5)
- Request: continue Codex's interrupted work on 7 live issues (Android sync failure, Group/Cloud error -69, video shown as file, voice must play in-app, remove 4 bottom buttons + broken recording, blank notification logo, phone lookup code 212).
- Context / root cause (from Codex evidence + checks): real videos use hosts `*-zvc.dlmd.me` / `video-stal-*.dlmd.me` and a generic wire type, so the earlier fixture-based fix missed them; `getrecentv2`/`getoldv2` sent `src` 1/3 while the checked-in Zalo PC bundle defaults to -1 (strong -69 candidate, not live-verified). Android failure text was a fixed string that hid the failing step. Codex's notification avatar was cached at a RELATIVE path while `helper_payload` only accepts absolute paths, so the attachment was silently dropped.
- Changes: `src/history_sync/android.rs` — `AndroidStage` enum + `android_failure_message` (user sees the failing step: URL / key / download+HTTP status / decode / identity mapping / DB write, never URLs or content); backup URL may now be on a media CDN via cookie-free client (cookies still only to core Zalo domains). `src/gui/worker.rs` — `notification_avatar_dir()` now absolute. `src/chat.rs` — `phone_lookup_error_message` (212/216 explained; no protocol change, bundle params match). `src/gui.rs` — `#[allow(dead_code)]` on dormant `voice_ui` (no entry point after bottom bar removal). Kept Codex's changes: src=-1 for cloud history, `is_trusted_zalo_media_url`, in-app audio playback, video kind detection, DailyNotifier attachment/icon, bottom toolbar removal.
- Verification: `cargo test --locked` 341 lib passed / 2 ignored / 0 failed + integration 6+9+14+20; `cargo check --all-targets` clean; DailyNotifier built via build-helper.sh into scratchpad, `--self-test` PASS, AppIcon.icns present. New tests: android failure message, absolute avatar dir, phone lookup 212/216. `cargo clippy -D warnings` already fails crate-wide with ~105 pre-existing lints (unchanged by this work).
- NOT verified: real phone/Android backup import (the actual failing stage is unknown until the next run shows the new message), live Group/Cloud paging with src=-1, live CDN video/voice playback, notification showing the sender avatar in Notification Center, phone-lookup 212 root cause (server answer; likely unregistered/hidden number). Voice recording stop/cancel bug undiagnosed — hypothesis: VoiceStop queued behind a long-running command in the worker loop; feature is now unreachable.
- Status: partial — source complete and offline-verified; needs a rebuilt app + live retest. No commit/push/release.

## 2026-11-13 — Second live-test round: -69, Android 404, toast, video bubble, fType, search button, forward order (agent: Claude Code, claude-sonnet-5-5)
- Request: owner's live results — notification still shows blank logo + avatar; search-by-phone button shifts left while typing; video/voice UI should follow Zalo (inspect Cloud in browser); Android sync HTTP 404 not visible in --dev; Group/Cloud still -69 on getoldv2; dropped video shows as "Thư mục" on phone and bubbles drift right; forward list should be recent-first.
- Root causes / evidence: (1) `fType == 2` is "folder" in the Zalo bundle (`STR_DOWNLOAD_FOLDER_WEB`); `send_attachment_ext` set 2 for videos. (2) Video bubble width was measured from the title (min 135) but the poster card drew `clamp(220,340)`, overflowing the frame by a per-message amount. (3) `ui.put(edit_rect)` rewinds the horizontal layout cursor, so the add-friend button moved left by the 26px clear-button gap while typing. (4) -69 in the bundle: cloud API controller caches -69 per (cursor,isOld,conv) as "stop retry"; message search treats -69 as "no more" — not a global failure. (5) macOS native banners always draw the app icon; avatar can only be an attachment, so a self-drawn toast is needed.
- Changes: `chat.rs` fType=1 (`ASYNC_FILE_TYPE_FILE`); `gui/messages.rs` `video_card_width`/`is_video_card` shared by measure+draw; `gui/workspace.rs` add-friend button pinned to search box rect; `gui/modals.rs` forward targets sorted by `forward_recency_ms`; `history_sync.rs` -69 on an OLD page ends that thread's history (first/recent page -69 stays an error); `history_sync/android.rs` dev-log of download host+path+status (query redacted); `native/macos/DailyNotifier.swift` new `--toast` mode (avatar circle or lettered fallback, stacking, 6s auto-dismiss, click opens app, rounded shadow mask); `native_notifications.rs` tries toast first, native `--notify` fallback.
- Verification: `cargo test --locked` 345 lib passed / 0 failed + integration 6+9+14+20; `cargo check --all-targets` clean; helper built, `--self-test` PASS; toast rendered and screenshotted with avatar, lettered group fallback and stacked toasts. New tests: -69 end-of-history, fType, video card width, forward recency, redacted download target.
- NOT verified: live -69 behaviour (treating it as end-of-history is evidence-based but unproven; if it is really a rate limit, history may be incomplete), Android 404 cause (host/path now visible in --dev), real video playback layout, search button after fix in the running app, real toast click-to-open. Video sent as file (asyncfile); Zalo's dedicated `/api/message/video` flow not implemented. NOT done: video/voice player UI redesign — Agent Chrome had no connected browser, so Zalo's real UI could not be inspected.
- Status: partial. No commit/push.

## 2026-11-13 — Zalo Cloud-matched video and voice playback UI (agent: Codex)
- Request: use BrowserSkill with Chrome profile `f8e97645` to inspect the Zalo Cloud media UI that the previous agent could not access, then implement the omitted video/voice UX work.
- Context / root cause: live Zalo Cloud showed video posters preserving source aspect ratio and opening a dark viewer with play/pause, elapsed/total time, seek and volume. Voice messages use one compact bubble with a circular play/pause control, waveform, elapsed time and played/unplayed colors. The Rust UI instead forced every poster to 16:9, rendered voice as a label plus ordinary button, and the video window exposed no playback controls or duration.
- Changes: `src/gui/messages.rs` now preserves loaded poster ratios, adds a duration badge, and renders voice playback as a waveform card with live progress. `src/gui.rs`, `src/gui/modals.rs`, `src/gui/workspace.rs`, `src/gui/worker.rs` and `src/video_player.rs` now provide a dark full-screen viewer with play/pause/replay, current/total time, seek and live volume; seeking restarts bounded FFmpeg decoders at the requested offset, duration is probed from the private cached file, stale generations are ignored, and voice elapsed state is read through a short mutex guard. `CHANGELOG.md` and `docs/TINH_NANG.md` describe the current boundary.
- Verification: BrowserSkill session `takm` used the requested signed-in profile and inspected actual video/voice states in My Documents, then closed cleanly. TDD RED first failed on missing layout/waveform/time helpers; focused media tests then passed (16). `cargo fmt --all -- --check`, `cargo check --message-format=short`, and `cargo build --release --locked --bin ctdozlite` pass. Full `cargo test --locked` passes outside the filesystem sandbox: 349 passed, 0 failed, 2 intentionally ignored, plus all integration binaries (6 + 9 + 14 + 20 tests). The first sandbox run had one expected loopback-bind denial, which passed outside sandbox.
- Status: source and release binary complete; live Zalo Cloud was observed, but the rebuilt native app has not yet been exercised against a real received portrait video/voice message, so visual/playback acceptance in ctdozlite-next remains pending. No commit, push, installed-app replacement or Zalo message send performed.

## 2026-11-14 — Fix live voice controls and video viewer geometry (agent: Codex)
- Request: remove the redundant voice-loading toast, vertically center the active pause control, and fix video playback that had audio but no visible image while the seek bar extended outside the app.
- Context / root cause: a real cached Zalo `.media` file was probed as AAC + H.264 (1280x720, 16.15 s), produced a visible frame, and the exact player FFmpeg filter emitted one 960x540 RGBA frame, so download and decoding were healthy. The viewer nested centered horizontal layouts and derived control widths from the remaining cursor width; this displaced/covered the frame and let the seek bar consume the screen. The pause state used a font glyph with baseline-dependent vertical placement.
- Changes: removed the voice-loading toast in `src/gui/workspace.rs`; replaced the voice play/pause glyph with centered vector geometry in `src/gui/messages.rs`; rebuilt `render_video_player_modal` in `src/gui/modals.rs` around bounded absolute rectangles, direct aspect-fit texture painting, and constrained play/seek/time/volume controls. Added pure layout/aspect-fit helpers and regression tests. Updated `CHANGELOG.md`.
- Verification: TDD RED first failed because the new pause/layout helpers did not exist. Focused video tests passed 18/18; `cargo fmt --all -- --check` and `cargo check --message-format=short` passed. Full `cargo test --locked -q` passed: library 351 passed / 2 ignored / 0 failed, integration 6 + 9 + 14 + 20 passed. `cargo build --release --locked --bin ctdozlite` passed; scoped `git diff --check` passed. NOT verified: the corrected layout in a relaunched native app against the user's received video; the currently running PID still uses the older binary.
- Status: source and release binary complete; owner should quit the current app, relaunch `target/release/ctdozlite`, and visually retest voice/video. Existing unrelated uncommitted changes were preserved; no app process was stopped and no commit/push/install was performed.

## 2026-11-14 — Prepare v0.3.0 release snapshot (agent: Codex)
- Request: after confirming the corrected voice and video playback works in the relaunched app, commit the accumulated implementation, push `main`, and publish a new version tag.
- Context / root cause: the tree contains backward-compatible user-visible additions since v0.2.1 (phone sync/runtime work, productivity/document/voice features, inline video/voice playback and notification/UI fixes), so SemVer requires a minor release rather than a patch. `main` and `origin/main` were even after fetching tags. The stray `ppp` line in `AGENTS.md` was excluded. Ignored local `session.json` and SQLite databases remain untracked.
- Changes: bumped the crate and lockfile to 0.3.0; moved the curated Unreleased notes to `2026-11-14`; prepared one integrated release snapshot because the accumulated GUI/worker/protocol changes overlap across files. User explicitly authorized commit, push and tag creation.
- Verification: live acceptance by the owner covers the final voice/video regression. Final `cargo fmt --all -- --check`, `cargo check --all-targets --message-format=short`, full `cargo test --locked -q` (351 passed / 2 ignored plus integration 6 + 9 + 14 + 20) and `cargo build --release --locked --bin ctdozlite` passed at version 0.3.0. Release-note extraction produced the expected v0.3.0 section; `git diff --check` passed. Crate-wide strict Clippy still has the previously documented legacy lint backlog and was not weakened.
- Status: v0.3.0 release snapshot is verified and ready for the explicitly authorized `main` push plus annotated `v0.3.0` tag; GitHub Actions will perform cross-platform packaging after the tag reaches origin.

## 2026-11-14 — Fix v0.3.0 macOS packaging test and add landing page (agent: Claude Code, claude-sonnet-5-5)
- Request: check the v0.3.0 release, then build a landing site for ctdozlite-next modelled on ctdozlite.ctdo.net but with its own design.
- Root cause: `tests/native_packaging.py` synthetic bundle lacked `DailyNotifier.app/.../AppIcon.icns`, which `validate-native-bundle.py` requires, so the macOS job failed and "Publish GitHub Release" was skipped. Fixed the fixture, pushed `main`, force-moved tag `v0.3.0` (no release existed yet; owner approved).
- Changes: `tests/native_packaging.py`; landing page `site/` was drafted then deleted at owner's request (never committed).
- Verification: icon assertion gone locally; full arch matrix only runs in CI (local build is arm64-only). The CI run on the tag was still in progress.
- Status: partial. No site remains.

## 2026-11-14 — Run in background when the window is closed (agent: Claude Code, claude-sonnet-5-5)
- Request: pressing X exited the app, so message/call notifications stopped; keep the app running.
- Changes: new `src/gui/background.rs` (`hide_app` = macOS `NSApp hide:`, else minimise; `show_app`
  = unhide + activate + focus). `src/gui.rs`: X button and `close_requested` now `CancelClose` +
  hide (quit only via Ctrl+Q or updater `allow_quit`); incoming call calls `show_app`; a 500ms
  `request_repaint_after` keeps `check_events` draining worker events while hidden.
  `Cargo.toml`: objc2-app-kit features `NSApplication`, `NSResponder`, `NSRunningApplication`.
- Verification: `cargo check` passes. NOT verified at runtime: that egui keeps updating while the
  app is hidden (if notifications stop after hiding, move event draining off the UI loop), and
  that Dock click restores the window. No tray icon / "quit" menu yet; Ctrl+Q is the only quit.
- Status: partial, pending user test. No commit.

## 2026-11-14 — Tray icon for background mode (agent: Claude Code, claude-sonnet-5-5)
- Request: X should hide the window but leave a tray icon (Windows "^" area) with the app still receiving messages/calls; same on other OSes.
- Changes: new `src/gui/tray.rs` (tray-icon 0.26, Windows+macOS only; menu "Mở Zalo"/"Thoát", left click restores; events set atomics consumed in `update`). `background.rs`: with tray → `Visible(false)`; `show_app` also `Visible(true)`. `gui.rs`: `_tray` field, tray show/quit handling. `Cargo.toml`/`Cargo.lock`: tray-icon dep (win/macOS only).
- Verification: `cargo check --locked` on macOS only. NOT verified: Windows build/behaviour, that egui keeps updating while hidden on Windows, macOS menu-bar icon. Linux has no tray (needs GTK/appindicator libs) and falls back to minimise.
- Status: partial, pending user test. No commit.

## 2026-11-14 — Release v0.3.1: build warnings + background mode (agent: Claude Code, claude-sonnet-5-5)
- Request: fix the small v0.3.0 build warnings, then publish v0.3.1 with the background-run feature.
- Changes: removed redundant `package.homepage`; `src/chat.rs` `fetch_update` → CAS loop (`try_update` needs Rust 1.95, MSRV is 1.75); `.github/workflows/ci-release.yml` actions bumped to Node 24 lines (checkout@v5, upload-artifact@v6, download-artifact@v7, attest-build-provenance@v4, action-gh-release@v3); version 0.3.1; CHANGELOG. The "ubuntu-latest → Ubuntu 26" and "macOS arm64 queue" annotations are informational, left alone.
- Verification: `cargo check --locked`, `cargo test --locked` (351 pass). `cargo clippy -D warnings` already fails with 121 pre-existing errors (not touched). CI action major bumps NOT verified until the tag workflow runs.
- Status: tagged v0.3.1 and pushed (see git log).
## 2026-11-14 — Tin nhắn nhanh (zlite#2)  (agent: Codex, GPT-5)

- Request: Implement Kanzo task `zlite#2`: remove quick replies attached to rejecting calls and add configurable slash-command quick messages with optional images.
- Context / root cause: the existing feature was coupled to the incoming-call rejection overlay and could automatically send a fixed text. The requested flow instead stores reusable messages in Settings and inserts a selected `/shortcut` result into the composer without sending it.
- Changes: added the bounded, validated quick-message model and private managed-image storage in `src/quick_messages.rs`; added Settings management/editor UI and persisted settings in `src/gui.rs` and `src/gui/modals.rs`; added background image import/delete commands in `src/gui/worker.rs`; added slash filtering, keyboard/mouse selection, and draft insertion in `src/gui/workspace.rs`; removed the call-rejection quick-reply UI; updated `src/lib.rs`, `CHANGELOG.md`, and `docs/TINH_NANG.md`.
- Verification: `cargo fmt --all -- --check`, `git diff --check`, and `cargo check --message-format=short` pass. `cargo test --locked quick_messages --lib` passes (13/13). Full `cargo test --locked` passes (413 passed across unit/integration suites, 2 repository-declared ignored, 0 failed). NOT visually verified in a running native GUI and not committed or pushed.
- Status: done, pending owner GUI review. Kanzo status update may still require connector write approval.

## 2026-11-14 — Release v0.3.2 with quick messages  (agent: Codex, GPT-5)

- Request: after the owner confirmed the feature works in the native GUI, commit and push the implementation, tag it, and publish `v0.3.2`.
- Context / root cause: `main` and `origin/main` were even at `v0.3.1`; `v0.3.2` did not exist locally or remotely. The release workflow requires the tag, `Cargo.toml`, `Cargo.lock`, and a versioned CHANGELOG section to agree.
- Changes: bumped the crate and lockfile to `0.3.2`; moved the curated quick-message notes from Unreleased into the `0.3.2` section. The release includes configurable slash-command quick messages with an optional managed image and removes call-rejection quick replies.
- Verification: owner confirmed the feature works in the native GUI. `cargo fmt --all -- --check`, `git diff --check`, `cargo metadata --locked --no-deps`, release-note extraction, `cargo check --locked --all-targets --message-format=short`, full `cargo test --locked` (413 passed, 2 repository-declared ignored, 0 failed), and `cargo build --release --locked --bin ctdozlite` all pass at version `0.3.2`.
- Status: release snapshot verified; owner explicitly authorized commit, push, tag, and publication. GitHub Actions will build and publish the cross-platform artifacts after `v0.3.2` reaches origin.

## 2026-11-15 — Windows and Android local prototype (agent: Codex, GPT-6)
- Request: Continue the Windows-first Rust client, build two Android APK update variants, and publish source to the owner's repository after checking the attached master prompt.
- Context / root cause: the fork v0.3.2 already had slash quick messages and several local tools; Android cannot package the desktop egui UI directly. Source review found no personal GIF gallery in the fork and no Android UI. No real Zalo account was used.
- Changes: added an Android JNI prototype using `ctdozlite-core`, fork/internal flavors and a manual GitHub updater; added Android GIF import/share and local template management; improved Windows quick-message groups, search and local variables, mention deletion and long-text wrapping; documented capability limits and benchmark results.
- Verification: Android unit tasks and both debug APK builds passed; both APKs installed on Android 36 x86_64 emulator and local GIF/template flows were exercised. Windows `cargo test --locked --offline --lib`: 363 passed, 2 repository-declared ignored, 0 failed. Windows release rebuild passed; final no-login 30-second run measured 78.82 MiB EXE, 122.07 MiB peak working set, 45.32 MiB peak private memory, 0.27% average of one CPU core and 60 KiB data. Full Windows test hit an EXE access error because an older debug app is open. Source changes have not been tested with a real Zalo account; Android cannot chat with Zalo yet.
- Status: partial; the curated 201-file source snapshot was pushed to the owner's public repository as commit `22250d9` and read back via the GitHub plugin. Windows RAM target and security gates remain open. No installer or APK release has been published.

## 2026-11-15 — Session persistence behavior review (agent: Codex, GPT-6)
- Request: Clarify whether closing the Windows app preserves login.
- Context / root cause: `data_dir::initialize` selects `%APPDATA%/ctdozlite-next` by default; startup loads `session.json`. The window close button hides/minimizes, full quit exits the process, and explicit Logout removes `session.json`. A failed session save is currently ignored in the QR login worker, so a future login could appear successful without persistent storage.
- Changes: no product code changed; reviewed the close, quit, logout, startup load and QR save paths without reading a live session file.
- Verification: static code review plus file existence/metadata check only. No real-account login, logout, or session contents were accessed. The reason for any reported QR prompt on restart remains unconfirmed until the exact user action is known.
- Status: behavior explained; follow up on save-error reporting and a no-account reproduction if QR is required after full quit.

## 2026-11-15 — Windows Zalo-style UI and hidden-window restore (agent: Codex, GPT-6)
- Request: Match the supplied Zalo PC layout more closely; enlarge the composer, expose working local tools, fix duplicate tray icons, folder selection, session persistence feedback, and add a Windows capture option.
- Context / root cause: the composer shared one row with action buttons; the download setting used a file picker; the QR worker ignored session-save failures. A no-account GUI test showed that X hid the window but a second launch only set an egui repaint flag and did not reveal the hidden window.
- Changes: moved the toolbar above a full-width multiline editor, added local tools and bottom settings menus, unread tab, group-title sizing, symbol-font fallback and missing-photo card; added a Windows named mutex and native HWND restore, a directory picker, a QR-save error path, and a capture-affinity setting. See `docs/verification/2026-11-15-windows-ui-followup.md`.
- Verification: final source passed `cargo check --locked --offline --bin ctdozlite`, release build, formatting/diff checks and all 364 active library tests (2 ignored) using a synthetic loopback fixture; a same-shell second GUI process exited immediately; the capture setting returned Windows affinity `0x11`. A separate 30-second no-account run measured 113.41 MiB peak working set, 52.46 MiB peak private memory, 1.04% mean one-core CPU, 78.91 MiB EXE and 60 KiB profile files. Final restore and authenticated chat UI are NOT visually verified: the user stopped Computer Use with Esc during the retest. Network bytes were not measured.
- Status: partial. No real account login or message send, no installer/APK publication. Source and build remain local pending review and the interrupted UI retest.

## 2026-11-21 — Empty-profile Windows reopen retest (agent: Codex, GPT-6)
- Request: Continue the Windows-first Zalo client and verify the last hidden-window fix.
- Context / root cause: the prior visual retest ended before the native HWND change could be observed. The local release executable had already passed build and library tests.
- Changes: updated the verification record after testing the same release executable; no product code changed.
- Verification: launched the release GUI from a new empty test profile, clicked X through Computer Use, confirmed the window became unusable/hidden, launched a second instance with the same profile, observed exit code 0 and the original login window visibly reappear. No QR scan, session file, or message was used.
- Status: X → reopen passed without an account. Tray menu, real-session persistence, authenticated chat UI, and per-process network measurement remain open.

## 2026-11-21 — Local product catalog checkpoint (agent: Codex, GPT-6)
- Request: Continue implementing working local business tools on the Windows Rust client.
- Context / root cause: the business menu exposed quick messages, GIFs, stars and reminders but had no product catalog; existing account-local SQLite and productivity worker provided the right ownership boundary.
- Changes: added migration 3 and a local products table; added bounded CRUD/search, SKU validation, a private stock note and plain-text composer card; connected the business menu to an editor/list and confirmed delete. See `docs/adr/0004-local-product-catalog.md` and `docs/verification/2026-11-21-local-catalog.md`.
- Verification: final source passed 6 catalog tests and the full library suite (370 passed, 2 ignored) with the synthetic loopback fixture allowed; formatting/diff checks and final release build passed. The preceding catalog build opened an empty-profile login screen. The final guard build was not visually observed because the user stopped Computer Use with Esc. Thirty-second steady no-login sample on the preceding build: 116.36 MiB peak working set, 52.06 MiB peak private, 2.58% one-core CPU, 79.11 MiB EXE and 76 KiB profile; final EXE is 79.10 MiB. No network-byte measurement or authenticated catalog UI/send test.
- Status: partial. Product images, encrypted local storage/backup, final-build UI verification and Android catalog remain open. No real account or message send was used.

## 2026-11-21 — Local product images checkpoint (agent: Codex, GPT-6)
- Request: Continue the Windows-first Zalo client with working local business features.
- Context / root cause: the existing product catalog stored only text, so an image could not be imported, previewed or attached from its product card.
- Changes: migration 4 adds a managed image path; a background worker imports/decodes PNG, JPEG and GIF, hashes and privately copies images with per-file and directory limits, and returns a bounded preview. The catalog editor can attach the image and text to the composer for manual review. Updated the ADR, zBusiness matrix, README and verification record at `docs/verification/2026-11-21-local-catalog-images.md`.
- Verification: `cargo check --locked --offline --bin ctdozlite`, 8 targeted catalog tests, 372 full-library tests (2 ignored), release Windows build, formatting and diff checks passed. The release EXE is 79.11 MiB, SHA-256 `7C93C7A8FEF1FC7CE4B57C4CCC71350B8496DE3D7A9EE1B98955C23E402AD60C`. Fresh empty-profile 30-second sample: 114.02 MiB peak working set, 51.73 MiB peak private, 2.29% mean one-core CPU, 76 KiB profile. No per-process network-byte sample.
- Status: partial. Authenticated catalog UI, actual image send, account-switch race, encrypted storage/backup and Android catalog remain unverified or incomplete. No real account login or message send; no installer or APK release.

## 2026-11-21 — Reject stale product image import on account switch (agent: Codex, GPT-6)
- Request: Continue the Windows client and review the newly added image flow before release.
- Context / root cause: the native picker previously imported its result in a detached task after the main worker resumed; a queued account switch could replace the live history database first. The UI also retained the prior account's catalog editor and message draft after a switch.
- Changes: the picker now returns its selected path to the serialized worker, which checks the active account and holds the session guard through import; account-switch completion clears the catalog editor, draft and pending attachments. Updated the verification record.
- Verification: final `cargo check`, all 372 active library tests (2 ignored), formatting/diff checks and Windows release build passed. Final EXE 79.13 MiB, SHA-256 `B4B55077F041640285A43E6709FE35388F09030D0AA031F0F71EACC6571BFD8B`. A 30-second fresh no-login sample: 114.41 MiB peak working set, 52.02 MiB peak private memory, 0.36% mean one-core CPU, 76 KiB profile. No network-byte sample or authenticated multi-account UI test.
- Status: partial. A real multi-account regression, actual image send, encryption/backup and Android catalog remain open. No real account or message send was used; no installer or APK release.

## 2026-11-22 — Account storage isolation and consistent snapshots (agent: Codex, GPT-6.1)
- Request: Continue the Windows client with verifiable protection against data loss.
- Context / root cause: shared image cleanup could remove another account's image; account switching removed live files before validating the target and used raw SQLite copies that could omit WAL data.
- Changes: account-scoped product-image directories with no deletion during import; target account/session validation; snapshot error propagation; atomic Session/cache copies and SQLite VACUUM INTO snapshots; removed the image import's Session lock across await. Added ADRs 0005/0006 and `docs/verification/2026-11-21-account-storage.md`.
- Verification: 379 library tests passed, 2 ignored; compiler, formatting, diff and release build passed. Tests include cross-account images, legacy paths, invalid target, two-account roundtrip, WAL snapshot, failed-snapshot preservation and wrong history owner. EXE 79.16 MiB, SHA-256 `81D3CE37098B85DEF658A9E6EE8E07F1CF8C2D6CF5807504E97419FE95CC6523`. Final empty-profile sample: 114.64 MiB peak working set, 52.50 MiB private, 1.77% mean one-core CPU, 76 KiB profile. No network-byte measurement.
- Status: partial. Target-file rollback, Windows ACL hardening, encryption, user-controlled image cleanup, authenticated UI/send and Android catalog remain open. No real account was used and no installer/APK was released.

## 2026-11-22 — Runtime rollback and 1,024 adversarial scenarios (agent: Codex, GPT-6.1)
- Request: Continue the client and add at least 1,000 difficult, detailed test cases.
- Context / root cause: account switching could partially replace live files after an I/O error; the existing tests did not cover all replacement boundaries or broad hostile input matrices.
- Changes: stage target and rollback files; restore attempted replacements on failure and preserve backups if rollback fails. Added ADR 0007, rollback evidence and `tests/security_matrix.rs` with 1,024 deterministic scenarios across URL trust, image paths, control characters and Unicode field boundaries.
- Verification: 380 active library tests passed (2 ignored); the four new integration test functions passed all 1,024 scenarios. Windows release build passed, 83,087,524-byte EXE, SHA-256 `9FEEF4F38B0A7E7012681216FB1A42494AA38A967CB03EFDE05DC779A147E739`. No new performance sample; prior numbers are not attributed to this binary. See `docs/verification/2026-11-22-security-matrix.md` and `2026-11-22-account-rollback.md`.
- Status: partial. Runtime error recovery tested with injected failures; crash/power-loss recovery, authenticated UI/send, encryption, Android and per-process network evidence remain open. No live account used or installer released.

## 2026-11-22 — Windows user-bound Session protection (agent: Codex, GPT-6.1)
- Request: Continue protecting local login Sessions while preserving old-session compatibility.
- Context / root cause: Session save and parked account copies still contained plaintext credentials; multiple readers assumed JSON bytes directly.
- Changes: versioned DPAPI current-user envelope for new Windows Session writes and account snapshots; bounded compatible reader for legacy JSON; updated account listing/validation, chat owner lookup, offline capture tool and Session tests. Added ADR 0008 and verification record.
- Verification: native synthetic DPAPI legacy/roundtrip, differing ciphertext and modified-file rejection passed; 381 active library tests passed (2 ignored), plus all 1,024 security-matrix scenarios. Windows release build passed; EXE 83,067,017 bytes, SHA-256 `2A38917572659B62B7D179D88212D1C8EB6B1D8991958C45EB6A70B37C7F2F57`. Formatting/diff checks passed. No new performance sample.
- Status: partial. Old plaintext copies persist until saved, same-user malware can decrypt DPAPI, chat/images remain unencrypted, cross-user/portable-backup and authenticated restart remain unverified. Account-list synchronous I/O remains existing architecture debt. No live Session accessed or installer/APK released.

## 2026-11-22 — Move saved-account panel I/O off UI (agent: Codex, GPT-6.1)
- Request: Continue Windows Session work and remove synchronous DPAPI/file access from account-panel rendering.
- Context / root cause: every frame called list_saved_accounts and deletion ran on the UI thread, violating the worker boundary and potentially freezing the panel.
- Changes: worker refresh/delete command with account-scoped terminal event, cached profiles/loading/manual refresh, stale result rejection and switch invalidation. Deletion now propagates filesystem failures and rejects the active account through the worker.
- Verification: compiler check, 381 active library tests (2 ignored), formatting/diff checks and final release build passed. Static review shows account-list/deletion calls only in the worker, under spawn_blocking. Final EXE 83,101,509 bytes, SHA-256 `B33E3F09DED3A02D247B8B40FB36C75DB3D289CBC71FADA59AB8FE9AC29E30EE`.
- Status: partial. Authenticated refresh/delete/switch click-through and worker-failure UI remain unverified; existing directory-read failure reporting and explicit deletion confirmation remain open. No real Session accessed, no new performance sample and no installer/APK released.

## 2026-11-22 — Shared template variables and two Android APKs (agent: Codex, GPT-6.1)
- Request: Continue shared Rust/mobile development with working end-to-end local features.
- Context / root cause: Android inserted raw templates without recipient variables or preview; Windows had a separate one-pass expansion implementation.
- Changes: moved one-pass expansion to portable core, delegated Windows implementation and added bounded JNI expansion; Android recipient entry, expanded preview and confirmation to append to local draft. Both variants now version code 2.
- Verification: 3 core tests, 13 Windows quick-message matching tests and one Android UpdateClient test per variant passed. Native ARM64/x86_64 and both debug APKs built; both APKs installed/launched in emulator-5554. Internal synthetic template produced `Hello_Alice_19:24_22/11/2026` and exact draft insertion; screenshots in verification/assets. Windows release build passed, EXE 83,104,238 bytes, SHA-256 `0B93F1959F4AD30499C29DABE142DAC091A23B02A41353AE7001F2168203C31F`. See `docs/verification/2026-11-22-android-template-preview.md` for APK hashes and limitations.
- Status: partial. Android remains a local prototype, no Zalo login/send or release distribution; fork full preview path, native device, failure/cancel UI, performance and network measurements remain open. No real account used.

## 2026-11-22 — Correct Android UI priority and gallery navigation (agent: Codex, GPT-6.1)
- Request: Continue GIF work; user corrected that Android must resemble Zalo mobile rather than a utility form and explicitly requested web research.
- Context / root cause: Android opened on a long tools form, had no mobile chat navigation, and showed only the first 24 GIFs.
- Changes: researched official Play/help and indexed screenshots; mobile search header, five-tab shell, honest disconnected screens, local draft workspace and tool navigation; drawn glyphs and system-inset handling. Gallery background index, search/tags/favorites/pagination/edit/confirmed delete with pure selection tests.
- Verification: both version-code-4 debug APKs built/installed, 4 JVM tests per variant passed (3 gallery + 1 updater). Internal home rendered and tool navigation observed; bottom overlap found/fixed/rechecked. Final screenshot and APK hashes in `docs/verification/2026-11-22-android-shell.md`.
- Status: partial. This is initial shell work, not a complete Zalo-like UI or Android login/send. Populated chat, full gallery UI, fork parity, keyboard/device/performance/network gates remain open. No real account or APK release used. Windows unchanged.

## 2026-11-22 — Compile shared authentication for both Android ABIs (agent: Codex, GPT-6.1)
- Request: Continue toward actual Android account/chat transport instead of additional disconnected screens.
- Context / root cause: root library drags desktop/audio/WASM dependencies; Session depends on the call module only for device identity.
- Changes: repository-internal ctdozlite-auth crate compiles exact shared protocol sources through module paths; moved unchanged device identity to protocol_identity with desktop delegation. Added standalone lockfile, ADR 0009 and verification record.
- Verification: host auth check and 57 auth-source tests passed; final NDK release builds passed for ARM64 and x86_64; dependency tree excludes eframe/egui/cpal/wasmtime/rusqlite. Desktop 381 active library tests passed (2 ignored) and release build passed, EXE 83,068,404 bytes, SHA-256 `15213207847FC80D50916D525E88E647D86940A379EC922D88E12A28C0F26737`. No performance sample.
- Status: partial. Android JNI/lifecycle, Keystore persistence, QR display and actual login/chat still incomplete. No real network login/QR request/account or updated APK used. Non-Windows plaintext storage must not be used for live Android credentials. See `docs/verification/2026-11-22-portable-auth.md`.

## 2026-11-22 — Wire Android QR owner and protected Session output (agent: Codex, GPT-6.1)
- Request: Continue toward real Android account transport and secure persistence.
- Context / root cause: portable auth compiled but was not linked into JNI; no Session owner or Android protected-storage adapter existed.
- Changes: generation-scoped cancellable native companion QR flow, typed progress/no raw errors, bounded QR matrix, one-shot credential export and retained in-memory Session. Added Keystore AES-GCM/AtomicFile vault, synthetic self-test and QR screen. Extracted in-memory Session serialization without changing desktop file protection. Build script configures NDK CC/AR for TLS.
- Verification: native lifecycle fixture passed; desktop 381 active tests passed (2 ignored); both mobile native ABIs and APKs built; 4 JVM tests per variant passed. Both APKs installed; internal idle QR screen and cancel navigation observed, small-screen clipping fixed, synthetic Keystore roundtrip/randomization/tamper tests passed and own test artifacts removed. Windows release passed. Full hashes/size evidence in `docs/verification/2026-11-22-android-qr-vault.md`.
- Status: partial. No QR request or real account used. Actual server authentication, cancellation under network load, restart restore, chat sync/send, fork runtime parity and performance/network tests remain open. APKs grew to about 14.1 MB with dual-ABI TLS; no release published.

## 2026-11-23 — Restore protected Session bytes and test unscanned QR (agent: Codex, GPT-6.1)
- Request: Continue Android account work, preserving login across app starts without plaintext files.
- Context / root cause: vault writing was wired but no startup/resume path restored it; the prior source push remained unconfirmed after server/review-quota errors.
- Changes: bounded in-memory Session restore API, fresh native candidate validation, JNI byte adapter, background vault read on Activity start/resume, explicit local-unverified label, .bak existence handling. Failed restore keeps existing state/file. Version code 6.
- Verification: native 2 tests passed; root 381 active tests passed (2 ignored); both Android native libraries/APKs built and installed, 4 JVM tests per flavor passed. Internal actual QR request reached waiting-scan, then was cancelled without scan/confirmation; no_backup remained empty. No-vault app restart observed. Emulator System UI ANR recovered with Wait. Windows release passed; hashes and limits in `docs/verification/2026-11-23-android-restore.md`.
- Status: partial. Real authentication, actual saved-Session restart, server validation, chat sync/send and performance/network measurements remain open. No real account or release. Previous public-source `6f3311a` push succeeded on retry; no force push used.

## 2026-11-23 — Recent conversation transport and mobile chat projection (agent: Codex)
- Request: Continue actual Android client development with Zalo-like navigation/chat and meaningful difficult tests.
- Context / root cause: mobile shell had no recent-message request or populated chat renderer; keyboard testing found default pan hid the chat header. Incremental APK packaging left roughly 6 MB stale bytes in the fork artifact.
- Changes: shared existing encrypted preview transport with desktop delegation and fail-closed missing-key guard; bounded mobile DTO projection; generation-scoped JNI request, local accent-insensitive search, visibly synthetic debug conversations, two-sided bubbles and memory-only multiline drafts. Cancelled owners cannot yield Session snapshots. Added adjustResize, ADR 0012 and protocol/evidence notes; clean-packaged both version-code-7 variants.
- Verification: Windows 382 tests passed (2 ignored); 4 integration functions passed 1,024 adversarial scenarios; shared auth 65 tests passed; native 2 passed including cancellation snapshot regression; 7 JVM tests per flavor passed. Both ABIs/APKs built and installed; both apps launched. Internal sample search `gia dinh`, chat and two-line draft exercised. Real soft keyboard confirmed visible; header and composer remain onscreen after fix. Three synthetic screenshots recorded. Windows release passed, 83,074,488 bytes, SHA-256 `77559CF44B5E78ABE634077E1498010AA49E37FC1F2343682754A73FA42117BD`. Single emulator chat memory sample PSS 49,568 KiB/RSS 180,428 KiB, not an idle benchmark; no new CPU/network/cache comparison. Full APK hashes and limitations in `docs/verification/2026-11-23-android-recent-conversations.md`.
- Status: partial. Actual authenticated preview schema/read, real Session restart, contacts/full history/socket/send/media, real-device tests, independent review and release gates remain open. A build attempt overlapped source additions and failed; reruns on final source passed. No real account, QR scan, message or APK release used.

## 2026-11-23 — Keep completed Android Sessions and reject stale lifecycle work (agent: Codex)
- Request: Continue toward a usable, secure Windows/Android client; previous turn made concrete progress with conversation transport, UI and verified builds.
- Context / root cause: QR success retained a cancellation handle that back/onStop could use to remove its Session; late vault restore could replace an installed identity. A new synthetic assertion failed before the fix. Code inspection also found missing QR UI cleanup on stop; an immediate Home/return was not sufficient lifecycle evidence.
- Changes: completed-auth navigation keeps the Session; restore uses expected revision/empty-owner guards and requires credentials; separate read cancellation and UI lifecycle tickets; worker-side cross-instance vault serialization with current-Session save guard; clear/redraw cached views; immediate native QR cancellation ignores late progress and reenables UI retry. Explicit native target-dir and clean APK packaging. ADR 0013 and evidence/metrics record added.
- Verification: native 3 tests passed; 9 JVM tests per flavor passed; ARM64/x86_64 and both version-code-8 APKs built and installed, both apps launched. Keystore self-test including stale-save preservation passed with no artifacts left. Actual unscanned QR reached waiting-scan; after independently confirming Launcher foreground, resumed app cleared QR and enabled retry. A retry reached waiting-scan and was cancelled; no_backup remained empty. Foreground PSS 45,111 KiB, background 38,828 KiB; two roughly 20-second CPU windows observed no added ticks at 100 Hz. Not a comparison or always-zero claim. Full hashes/limits in `docs/verification/2026-11-23-android-session-lifecycle.md`. One screenshot before confirmed cancellation was deleted and never committed; only reviewed non-QR screenshots retained.
- Status: partial. No real account, completed QR authentication, real-session restart/read/send, independent review, release signing or APK distribution. Network bytes and matched workload baseline remain unmeasured. Windows sources/artifact unchanged; prior Windows test/build results are not claimed as fresh runs.

## 2026-11-23 — Shared text POST and confirmed Android send intents (agent: Codex)
- Request: Continue the full Windows/Android goal; previous goal turn was progress (Session lifecycle fixes, measured emulator samples and published source), not an impasse.
- Context / root cause: Android had no send transport/composer action. Desktop text sends depended on chat.rs formatting and duplicated protocol code. Session's synthetic zero-code empty keepalive could be falsely treated as a mobile send acknowledgement; a new assertion failed before its stricter identity check.
- Changes: shared text_transport and client-ID allocator with desktop delegation and unchanged packet fields; native bounded single-use send ledger, explicit account/recipient/content confirmation, 30-second POST deadline, uncertain/no-auto-retry state and account-scoped status retrieval. Sanitize recipient preview controls/bidi/Unicode line separators; preserve edited drafts, cap previews at 100 messages, and avoid jumping into old chats on callback. A separately labelled debug sample send never calls JNI send. ADR 0014/protocol note/evidence and version-code-9 APKs added.
- Verification: Windows 383 active tests passed (2 ignored), including the existing nine-POST reconciliation fixture; 4 integration functions passed all 1,024 security scenarios. Auth/protocol 74 tests passed, including 7 ledger tests and an exact four-POST localhost contract; native 3 owner tests passed; both native ABIs/APKs built, 14 JVM tests per flavor passed, both final APKs installed/launched. Internal sample preview/cancel/confirm exercised, draft retained on cancel and cleared on sample append, screenshot labels verified. Fixture initially hit production allowlist from an integration crate; moved it to existing cfg(test) loopback scope without weakening production. Final EXE 83,104,909 bytes, SHA-256 `B1ADA5E2A9D355B104EE9A52206410C0060A67015F7642AE36840A3844A2FC11`. Final emulator foreground/background PSS 45,876/45,929 KiB; background sample 1 tick/20.174s at 100 Hz ≈0.05% one core. Full APK hashes/metric limitations in `docs/verification/2026-11-23-android-text-send.md`.
- Status: partial. Real login/recipient sync/send/echo and true send-dialog/lifecycle failure cases remain unverified. No real account, Zalo message or APK release used. Persistent encrypted outbox, active-chat template/GIF insertion/send, desktop response-state audit, independent review, actual device and matched resource/network benchmarks remain open. UI sample and localhost requests are not server-interoperability evidence.

## 2026-11-23 — Android protected templates and visual correction (agent: Codex)
- Request: Continue local templates and prioritize Android appearance close to Zalo; user explicitly requested searching Zalo Android.
- Context / root cause: composer template button opened generic tools, templates were plaintext preferences, and large default buttons made mobile UI look like utility forms. White system icons vanished on the white inset background.
- Changes: encrypted TemplateStore over a separate Keystore/AtomicFile vault, verified legacy migration and revision protection on a background executor; in-chat searchable create/edit/preview and guarded insertion through shared Rust expansion. Pure insertion rules and tests, ADR 0015. Searched official Play screenshots and older indexed Android examples; compact drawn search/back/GIF/template/emoji/status/send controls, larger rounded multiline composer, system-icon contrast. Existing confirmation and demo separation kept.
- Verification: clean version-code-10 APK builds passed; 17 JVM tests per flavor passed. Both final APKs installed; internal sample list/chat/emoji/keyboard and template picker exercised. Visible soft keyboard verified, settings restored. Earlier template migration/create/edit/restart/background-abort and separate synthetic vault/tamper/stale/conflict tests passed, including fork vault diagnostic before UI refinement. Reviewed seven synthetic PNGs. Final PSS sample 46029 KiB/RSS 176968 KiB; no verified new CPU/network/cache comparison. Reports record final APK hashes and distinguish pre-refinement screenshots. Windows/Rust unchanged, no new claims about previous test runs.
- Status: partial. UI is closer but not 1:1; contacts/profile/feed remain preliminary. Template cap100/120 codepoints, categories/import/export/backups, GIF composer send, full fork UI parity, font scaling/rotation/device/independent review and live Zalo interoperability remain open. No real account/message, QR scan or APK release. Overall goal remains active.

## 2026-11-23 — Android Personal utility routes and secure capture (agent: Codex)
- Request: Continue the full goal, prioritizing usable Android UI close to Zalo after the previous turn made verified code/build/UI progress.
- Context / root cause: Personal/Discover were mostly empty pages and all utilities led to one long form. Runtime direct navigation exposed missing tool-page system insets and a back button hidden by scrolling. Android had no capture toggle, and Activity flags alone would miss separate dialog windows.
- Changes: scrollable utility rows with direct GIF/template/update/privacy destinations, visible flavor-specific update repo and fixed inset-safe tools back bar. FLAG_SECURE bootstrap, UI-thread weak dialog registry/custom Builder for all existing app dialog constructors, worker-only versioned AtomicFile setting; invalid data stays protected and disabling waits for verified persistence. Added three policy-format tests, ADR 0016 and evidence/metric record; versionCode11 for both variants. No new library dependency or Rust/Windows changes.
- Verification: final clean builds passed and 20 JVM tests per flavor passed. Both final APKs installed; internal tool routes and fork protection toggle/update repo observed. Before the final unrelated tools-bar adjustment, internal screenshots, protected template dialog, on/off restart and malformed-policy preservation/reload passed. Fork final screenshot black when on; off restored. Reviewed nine synthetic PNGs. Measured final internal PSS44581/RSS173184 KiB, files/cache/no_backup24/8/24 KiB, 656-to-656 ticks at100Hz over20.166s in background. No new matched baseline or network bytes. Details and exact hashes in docs/verification/2026-11-23-android-personal-privacy.md.
- Status: partial. UI still not 1:1; tools manager needs further visual work. Physical devices, recording/casting/OEM behavior, complete fork fault/lifecycle parity, independent review, live Zalo interoperability, large template library, GIF composer send, encrypted backup and release gates remain open. No real account, QR scan, real message or APK release. Overall goal remains active.

## 2026-11-23 — In-chat Android GIF selection and bounded file storage (agent: Codex)
- Request: Continue the full goal after verified Personal/privacy source, APK and screenshot progress; bring personal GIFs into the active conversation path.
- Context / root cause: GIF toolbar opened generic tools; files were only validated on import, imports lacked a total-byte budget, and each tool preview started a separate unbounded thread. Desktop personal GIF upload/send remains coupled to the chat.rs photo branch and is not in the Android crate.
- Changes: protected local GIF picker, metadata search/favorites/paging, explicit animated preview and account/composer-scoped metadata-only draft selection/removal, with a guard against sending only the text while GIF transport is absent. GifFiles adds bounded/hash-checked non-symlink reads, serialized deduplicated atomic imports and 100-item/256MiB new-write quotas including orphan bytes. Reuse existing Rust header/dimension JNI; bounded Android decoder and stopped/cleared generation-scoped previews. ADR0017, fixture/evidence/metric record, versionCode12. No Rust/protocol or Windows source change.
- Verification: clean builds passed, both final APKs installed; 28 JVM tests/flavor passed including eight new storage cases and a real two-adapter quota race. Synthetic 48x48 two-frame GIF imported via document picker, animation colors captured, selected into draft; send guarded; tampered file rejected/preserved and restored hash verified; Home/confirmed Launcher return cancelled pending picker without changing prior choice. Final internal remove retained typed draft; final fork old-GIF preview and favorite-empty reset passed. Eight PNGs reviewed. Final PSS46724/RSS179396 KiB, files/cache/no_backup32/8/24 KiB; no new CPU/network baseline. Full hashes and candidate/final verification boundaries in docs/verification/2026-11-23-android-gif-composer.md.
- Status: partial. GIF upload/send is still unimplemented on Android, not a subscription restriction; next required step is porting the actual photo transport/acknowledgement safely. Selected GIF drafts are RAM only and GIF bytes/metadata are unencrypted. Full codec/frame budgets, folder/WebP/sticker packs, real-device/live-account/independent-review and release gates remain open. No real QR/account/message or APK release. Overall goal remains active.

## 2026-11-23 — Shared photo transport and desktop upload-rejection fix (agent: Codex)
- Request: Continue actual GIF delivery work after verified in-chat local selection/storage progress; port the desktop transport into the shared Rust core without pretending Android already sends.
- Context / root cause: desktop photo uploads were mixed with message/cache formatting and ignored upload error envelopes before falling back. The new regression first hit the fixture allowlist, then with test-only localhost support correctly failed with two POSTs after error114 instead of one. Full-suite execution also exposed inherited nonblocking fixture sockets on Windows.
- Changes: src/photo_transport.rs shared by desktop/auth, immutable payload and bounded/typed target inputs, original chunk/dispatch packet fields, per-upload fail-closed checks, explicit desktop fallback compatibility, stricter companion URL/ack policy and between-chunk/before-dispatch Session ownership checks. Desktop delegates; fallback host centralized. cfg(test)-only multipart localhost support; fixture sockets explicitly blocking with timeouts. Added ADR0018/protocol evidence. Android0.13 compiles both ABIs; photo JNI intents are not wired and GIF guard remains.
- Verification: Windows386 active library tests passed (2 ignored), security matrix4 functions/1024 scenarios passed, auth82 tests passed including six photo contracts/35 synthetic POSTs and encrypted inner-error propagation. Clean Android native ARM64/x86_64 and both APK builds passed; 28 JVM tests/flavor passed; both final APKs installed. Internal GIF picker/old48x48 preview and fork startup observed. Release Windows build passed; isolated unauthenticated/proxy-localhost GUI opened/responded and was stopped after metric capture, no user Session used. WS105381888/private47378432 bytes; 0.09375CPU seconds/20.023s (~0.47% one core), isolated files77824bytes; no network-byte/matched baseline. Exact hashes, earlier fixture failures and runtime scope are in docs/verification/2026-11-23-shared-photo-transport.md.
- Status: partial. Actual Android photo JNI intent/confirmation/status/deadline wiring, real server acceptance/recipient animation, desktop delivery-state audit beyond this upload bug, independent review, physical devices and release gates remain open. No real QR scan/account/message or APK/installer release. Overall goal remains active.

## 2026-11-29 — Android immutable GIF intents and guarded confirmation (agent: Codex)
- Request: Continue the Windows/Android goal using the current code/build; previous milestone made progress, not an impasse.
- Context / root cause: Shared photo transport existed, but Android composer still rejected selected GIFs. Older callbacks could clear newer drafts; receipt hash alone could consume a newly selected copy of the same GIF. Review found cancelling sample text left newly disabled toolbar controls off.
- Changes: shared typed PhotoSnapshot/ledger with hash, 8MiB per image/16MiB retained ledger budget, terminal byte release, single-flight/account/expiry/unknown-retry gates; bounded JNI prepare and 60s confirmed photo dispatch using existing Session transport. Protected account/recipient/file confirmation, ticket-bound GIF receipts, actual-model draft checks, local bubble preview and lifecycle cleanup; sample remains local. Fixed sample-text cancel controls, added debug-only logged-out JNI probe, ADR0019/report/metrics; version14 for both flavors.
- Verification: auth87 passed (including seven photo contracts/39 fake localhost POSTs), native host3 passed, ARM64/x86_64 compiled. Final clean Java/APK build passed and 30 JVM tests/flavor passed; installed both final APKs and both offline JNI probes passed without confirm/network send. Internal final UI text cancel retained draft/re-enabled controls/opened GIF picker; GIF confirm added exactly one synthetic bubble, preview worked, observed Launcher then return closed dialog/preserved bubble. Eight synthetic screenshots reviewed or retained as explicitly labelled checkpoints; four final screenshots are report evidence. Final PSS48352/RSS180600KiB/swap0; background922→922 ticks/100Hz over20.2708905s; directories32/8/24KiB. No matched/network benchmark. Cold emulator System UI ANR recovered with Wait; initial Gradle local-daemon restriction resolved by authorized build execution. Null UI dump and wrong Activity component were retried with fresh evidence; not treated as app success. rustfmt/check diff passed; existing unused_mut/deprecation/strip warnings remain.
- Status: partial. Authenticated server acceptance/recipient animation, independent code review, physical ARM64/device lifecycle cases, encrypted persistent outbox/GIF storage, full decoder frame budgets, folder/WebP/sticker packs and release gates remain open. No real Zalo account/QR/message used; no APK/installer release. Windows product/artifact unchanged this milestone. Overall goal remains active.

## 2026-11-29 — GIF animation budgets; Windows CPU gate discovered (agent: Codex)
- Request: Continue the full goal from the verified GIF intent milestone.
- Context / root cause: compressed-byte/header bounds permitted excessive frame/compositing work. A new real Windows encoder regression accepted301frames before the fix. Android import rejection was hidden beneath a long tools page. During Windows smoke the isolated app retained96–97% of one core; user stopped Computer Use with physical Escape before the next input.
- Changes: allocation-free shared GIF structural scan,300frames/64million canvas-pixels cumulative and block bounds, applied before Windows import decoder/publication, Android decode/preview and Rust photo snapshot; preview JNI size-before-copy. Protected lifecycle-scoped import error dialog, version15; actual grammar-valid8MiB ledger fixture; ADR0020, synthetic301-frame fixture, Android screenshots/metrics. Further CPU investigation/backport is recorded separately and not presumed complete at this checkpoint.
- Verification: core3unit+8integration functions passed (1024rectangle positions and3551truncations included, not thousands of independent functions); auth87/native3 passed; Windows387active tests passed2ignored; both native ABIs and final APKs built,30JVM tests/flavor passed; installed both final APKs and both JNI probes passed. Internal final DocumentsUI import of4535-byte301-frame GIF rejected visibly; old2files preserved, valid48x48 GIF still displayed. AndroidPSS45343/RSS174916KiB/swap0, directories32/8/24KiB. Whole-core all-target Clippy retained existing items-after-test-module failure; production/new integration target passed warnings-denied after fixing a test-only useless_vec warning. No real Zalo account/message/QR or artifact release.
- Status: partial. Windows CPU gate remains under investigation at this checkpoint; no source commit/push yet. No Computer Use input after user's Escape. Independent review, Windows old-library revalidation/manual lifecycle, decoder/LZW/OEM/live-Zalo, GIF encryption/persistent outbox and release gates remain open. Overall goal active.

## 2026-11-29 — Backport and verify sleeping Windows event loop (agent: Codex)
- Request: Continue after the GIF milestone exposed high CPU and Computer Use was stopped; no new mouse/keyboard automation.
- Context / root cause: same isolated PID8836 retained97.06% of one core. Hot-thread instruction samples mapped mainly to winit new-events/message dispatch and Instant code. eframe0.29.1 retained Poll after an exhausted repaint schedule; official upstream issue8326/current implementation describes the same mechanism. Plain fresh launch of before-EXE used0.156%; second-launch restore used10.694%, so high CPU is state-dependent and baselines are kept separate.
- Changes: vendor exact existing eframe source/data/manifest/README plus official licenses/provenance, narrow backport removing Poll and explicitly selecting Wait/WaitUntil; root lock changes only eframe source. Add Windows event-loop regression with NoWindow adapter, standalone test lockfile, ADR0021, fresh feature-status matrix (including unimplemented PIN/tier/API distinctions) and resource reports. Existing dated zBusiness table now points to current implementation status; official site HTML/JS checked read-only but rendered tier cells not presumed reverified.
- Verification: after dependency patch Windows387active tests passed2ignored; release built and revalidated after adding tests. Actual-wrapper/no-window event-loop test passed, then passed again locked/offline. First same-name before-copy shared a target artifact and its pass was not accepted as valid control; renamed private before package/test failed exactly Poll vs Wait. No cache source edited; src/data comparison shows only run.rs changed plus new test file. Controlled restore sample before10.694% vs patched0.616%; final rebuild sample2.263%/20.020s, WS99340288/private46911488bytes, storage77824bytes, second process exit0. Final EXE83035830bytes SHA256 E134E240218B2EE32FF27EE5BAC98B6D5F4E8E7B458E972098A73E200E6029BC. Final two v15 APK hashes rechecked; no new Android production edits after its final clean build. Diff/format checks passed. Existing unused_mut/deprecations/strip warnings and local eframe DummyStorage warning remain. All own GUI test PIDs stopped; no real account/QR/message or artifact release.
- Status: partial overall. Resource fixes have test/runtime evidence, but independent review, original mouse-interaction high-CPU state after user's Escape, close/minimize/maximize/capture/device/live-Zalo gates remain open. PIN is still an unimplemented hidden-chat toggle, GIF/chat/backup encryption and other requested feature groups remain incomplete; feature table states these explicitly. Source publishing is authorized; no installer/APK release is authorized by these results. Goal remains active.

## 2026-12-04 — Windows PIN screen lock and native title repaint (agent: Codex)
- Request: Continue the Windows and Android client, including a real PIN lock, guarded Session access and measured CPU.
- Root cause: The hidden-chat preference stored a boolean without verifying a PIN. Checking the first implementation found that CLI logout could delete a locked Session. The initial debug lock screen also used 104.67% of one core over 5.03 seconds. egui send_viewport_cmd requests a repaint, and the locked UI reissued a title command on every frame.
- Changes: Shared Argon2id verification/policy, bounded DPAPI-only record, background writer and persistent retry limits. Windows PIN editor, idle/focus/hide/manual locking, notification and child-window handling. CLI refuses protected logout/TUI before opening a Session. Removed account identifiers from the startup restore message. Emit the private title on entry only and suppress incoming title/sound updates under the lock.
- Verification: Core 6 tests and warnings-denied Clippy passed. Core library built for ARM64 and x86_64 Android. Pre-title-fix library suite passed 397 with 2 ignored, CLI integration passed 5, and a separate debug-EXE probe denied three CLI combinations and retained synthetic Session bytes each time. The title regression and final runtime measurements are tracked in docs/verification/2026-12-04-windows-pin.md.
- Status: Partial. No live account, real send or installer/APK release. Manual multi-window/hide/sleep/recording, independent review, chat database encryption, backups and Android PIN integration remain open.
- Final evidence: 398 Windows library tests passed, 2 ignored, 5 CLI integration tests passed, 4 security tests with 1024 cases passed. Matched 5s debug lock sample dropped from 104.67% of a core to no measurable CPU tick. Final release EXE built, 83,370,762 bytes, SHA-256 CEA997998A1335FBA0ABBFFCEFDF018DD9A4BC4D03C43E006B7DBCB8059AA0CC. Locked release responded at 3.43% of one core over 20.017s, WS 108109824/private 44974080 bytes, fixture data 78309 bytes. Second launch exited zero. All three release CLI denial probes preserved synthetic Session. No per-process network byte figure or manual interaction claim.

## 2026-12-04 — Working Android recent-contact and group directory (agent: Codex)
- Request: Continue toward a recognizable Android Zalo layout and useful end-to-end routes.
- Context: Contacts was an empty page linking to unrelated tools. Typing in search always switched to Messages.
- Changes: selectable people/group directory over loaded recent conversations, Vietnamese name sorting and accent-insensitive search, recycled rows, typed recipient routing and header return retaining search/filter. Version 16 in both variants. Added an isolated-emulator UI test, screenshots and verification report.
- Verification: clean Gradle build, 30 JVM tests passed per variant. First build correctly rejected by Android for signer mismatch. Rebuilt with original debug signing configuration. Both final signed APKs verified and both installed over v15. API 36 x86_64 temporary user, both flavors passed sample directory/search/open/return/no-results checks. Reviewed four synthetic screenshots. Internal background PSS 42519 KiB/RSS 176172 KiB, 3 CPU ticks in 15.174s at 100Hz; files/cache/no_backup 8 KiB each. No per-UID network-byte figure.
- Status: directory works locally on recent conversations. Official friend sync, real login/delivery, physical device and release gates remain open. No real account/message or APK release.

## 2026-12-04 — Reproduce Windows close/restore failure (agent: Codex)
- Request: Investigate the reported QR prompt after closing and reopening Zalite, without authenticating a real account.
- Evidence before change: the previous release kept the process alive and did not change a DPAPI-protected synthetic Session marker on OS close. A second launch exited but the original window failed to become visible and restored within 20 seconds.
- Changes: obtain the root HWND from the eframe creation context instead of guessing with GetActiveWindow, and validate window ownership before revealing it. Extend the isolated Session round-trip test with a synthetic account. Add a native OS close/restore probe which checks both window identity and preserved bytes.
- Scope: the protected marker in the native probe cannot authenticate. A separate storage test exercises the Session decoder. Neither establishes acceptance by a real Zalo server. Final replay and build status are recorded separately.

## 2026-12-06 — Correct Windows close/restore probe and verify release (agent: Codex)
- Correction to the earlier entry: MainWindowHandle could select Winit Thread Event Target during startup. The timeout on that helper window does not establish a product restore failure. The probe now locates the visible root by fixture PID, known class and title, posts WM_CLOSE to that handle and checks the same window after the second launch.
- Verification: final release root restored in 142ms, marker bytes retained, responsive after 10.01s, WS 114606080/private 62689280 bytes, CPU 2.50% of one core, data 78101 bytes. Previous debug build also passed in 174ms. 398 Windows tests passed, 2 ignored, including the extended synthetic authenticated Session save/restore check. No real credentials or release distribution. The actual account QR problem remains unverified.

## 2026-12-06 — Preserve active login across stale expiry and QR events
- Bound four expiry handlers and the profile write to the originating login. Serialized account switch/logout with expiry writes and discarded obsolete QR results.
- Windows library tests: 399 passed, 2 ignored. Final release restored the same root window in 166 ms and preserved the protected fixture. No real login tested.
- Android conversation search: 1,000 parameterized cases plus 30 existing JVM tests passed for each flavor. APKs unchanged. Measurements and limitations in docs/verification/2026-12-06-windows-session-ownership.md.

## 2026-12-06 — Android v17 personal draft migration
- Migrated the plaintext personal draft to a dedicated Keystore-backed vault with round-trip verification before deleting the legacy preference. Added worker-side autosave and visible save status.
- Both v16 → v17 in-place upgrades, ciphertext checks, edits and process restarts passed on the API 36 emulator in the dedicated secondary user. Both flavors passed 1,030 JVM tests each. Report: docs/verification/2026-12-06-android-private-draft.md.

## 2026-12-06 — Windows no-account network and resource comparison
- Measured both release binaries twice, reversing order. Fresh profiles, non-forwarding loopback proxy, 30 s visible plus 30 s minimized. Candidate sent 448 bytes over two startup connections vs 722 over five for upstream. No further proxy traffic in either interval. Minimized RAM and CPU were higher for the candidate in both runs.
- Report and raw measurements: docs/verification/2026-12-06-windows-idle-network.md. No real account or agent-wide traffic capture.

## 2026-12-08 — Cloud handoff
- Collected the interrupted scheduler optimization and resident-page measurement tool for source publication. Confirmed the saved logs report 400 tests passed, 2 ignored and a completed release build.
- Added docs/CLOUD_HANDOFF_2026-12-08.md. Scheduler performance after the change remains unmeasured. Local signing material and build artifacts stay outside source control.

## 2026-12-08 — Spec-driven Windows performance milestone (agent: Codex)
- Request: implement the agreed Windows optimization milestone using a living spec before code; UI redesign follows later.
- Context: cloud checkout main de121a7 already contains the interrupted poll optimization. Listing schedules still bootstrapped SQLite on startup/refresh, defeating the unused-queue guard. No Windows runtime or previous EXE is available here.
- Changes: docs/specs/windows-performance spec/plan/verification with acceptance IDs. Read-only listing avoids creating unused DB/schema. Windows close-to-background toggle defaults on for legacy settings. Explicit quit waits for the worker's final settings write then uses the existing authenticated draft-save path; write failure keeps the app open. Native close probe covers Default/On/Off; resource probe adds root-window timing and process I/O. Standalone scheduler probe compiles the actual module and benchmarks source hashes in reversed order.
- Verification: new listing test failed before the fix; all 4 scheduler tests now pass. Linux library 398 passed/2 ignored; scheduler probe Clippy warnings-denied passed. Main library Clippy remains red on 115 identical primary diagnostic signatures in base/candidate. Two controlled Linux release microbenchmark rounds recorded: unused list no longer creates 16KiB DB; history-only DB stays 8KiB rather than growing to20KiB. Full results/limits in the living verification doc. Python parse and diff checks pass.
- Status: partial. No Windows release/resource/lifecycle claim, no RAM-cause attribution, no real Zalo account or installer release. Source changes remain uncommitted on perf/windows-idle-lifecycle. Windows native acceptance and the whole-app RAM/CPU target remain open; do not start the UI milestone as if this one passed.

## 2026-12-08 — Publish the Windows performance source update (agent: Codex)
- Request: upload the completed source changes to the owner's GitHub repository.
- Checks: origin matches giaphudthw123-ctrl/zalite-windows-android; freshly fetched main is de121a7, identical to the local base. Reviewed the source/doc/fixture file list and diff; no release workflow, account files, signing material or installer artifacts are included. Existing verification results remain applicable; only publication wording changed.
- Changes: package the living spec, scheduler read optimization, configurable close behavior, probes and measured evidence in one source milestone commit; use a normal fast-forward push to main, never force-push.
- Status: source-only update. Windows runtime/performance acceptance remains open; no artifact release or real-account testing is authorized by this publication.

## 2026-12-09 — Windows preview download through Actions (agent: Codex)
- Request: replace the irrelevant inherited macOS installation instructions and provide a downloadable Windows application through Actions or a download link.
- Changes: DELIVERY-01 added to the living spec before workflow implementation. Windows-only workflow pins checkout/upload actions, installs Rust1.100.1, runs library tests, builds release x64, probes version and synthetic close/restore, and uploads an unsigned preview with SHA256/commit/test metadata. Only contents:read, no secrets, no Releases/tags; failed native lifecycle probe remains explicit in metadata. README/CAI_DAT now explain Windows downloads, AppData, extraction and local build; macOS refers to upstream separately.
- Verification: actionlint1.7.7 passes; YAML structure/permissions and diff checks pass. GitHub previously had zero workflow runs, hence no Windows artifact link existed. Native build/probe results will be checked after the workflow runs.
- Status: experimental Windows artifact delivery authorized by the latest user request, superseding the earlier source-only limit for this purpose. Stable release, real-account testing and whole-app performance acceptance remain outside this delivery.

## 2026-12-09 — Verify and link the Windows preview (agent: Codex)
- Request: continue until the Windows download is available.
- Evidence: Actions48113945547 at ca88585 passed403 Windows library tests/2ignored, built release in12m17s and passed --version. GUI probes actually failed because the runner lacks OpenGL2.0+. Continue-on-error makes the overall job/step conclusion green; BUILD_INFO correctly preserves lifecycle_probe=failure. An initial chat statement based on the step summary was corrected after inspecting metadata/raw logs.
- Delivery: artifact16193502089, ZIP19904007bytes, EXE45605888bytes. Downloaded through the connected GitHub artifact tool, verified the ZIP digest and matching EXE SHA256 in BUILD_INFO/SHA256SUMS, and confirmed x64 PE. Normal CLI artifact redirect was forbidden; the connected download succeeded. No installer or credentials were bundled.
- Changes: README/CAI_DAT direct download link and OpenGL requirement; dated verification report with hashes, real results and limitations; living acceptance table updated.
- Status: preview download delivered. Native GUI lifecycle, matched resource benchmarks and real-account acceptance remain open. No stable Release created.

## 2026-12-11 — REA inventory and business MVP implementation plan (agent: Codex)
- Request: inspect the official Zalo PC download with REA, then prepare a detailed spec-driven business plan with owners, exact file scope, schemas/contracts, edge cases, atomic steps and verification before code. The owner will log in for UI observation; this does not authorize agent-driven real sends or account-setting changes.
- Research: official Windows x64 download resolved to26.12.10 (PE version26.12.10.3817),252452240bytes,SHA25653c14f32d2de6db3ae686ba5430b0787f1057a62ea751ab7fabd9beaec8d876a. REA7.1.0 CLI/Node24.22.3 installed outside source; static desktop/ASAR/certificate inventory performed after 7-Zip extraction, no target execution/login. Installer/extracted files/raw Evidence remain under /workspace/research/zalo-pc, not in the repo. Signature decoding is not trust validation; Session behavior remains unresolved.
- Plan: docs/specs/business-mvp/{spec,contracts,execution-plan}.md defines local quick messages/catalog/existing notes-reminders MVP, profile-vs-account ownership, request/epoch/editor-revision contracts, typed safe errors, durable settings ACK/merge, UI/DB/network error policy, forbidden modules and17 atomic B00–B16 steps. Preserves schema4 and existing transport/auth/crypto; later server features/migrations require their own scope. Roles are planned ownership, not a claim that parallel agents ran.
- Verification: planning-only changes; checked existing models/signatures/Cargo.lock/schema guards and known tests. Windows403/2ignored remains historical build evidence, not newly rerun business verification. Risk cases from code are hypotheses until reproduced; no business runtime bug has been certified fixed. Evidence and unresolved target questions are recorded in docs/verification/2026-12-11-zalo-pc-static-inventory.md.
- Status: detailed plan prepared. Need concrete bug steps and a genuinely observable Windows session for logged-in UI comparison. Offline domain/contract tasks do not require live login. Prior RAM/CPU and native GUI acceptance gates remain open; no production business code, stable release, target source/assets or account secrets added.

## 2026-12-12 — Bound desktop media cache and cancel stale image loads (agent: Codex)
- Request: implement the agreed spec-driven Windows media optimization plan after Plan Mode ended; publish source and prepare an Actions preview under the existing authorization.
- Changes: update living spec first; UI-owned texture LRU64MiB/4096entries with16MiB preview cap;128 pending tickets and failed-key retry control. Cancel HD on viewer close and all media on account reset. Four owned permits bound both decoding and queued image buffers. Bounded input/decode, no upscale, HD2048px previews; original file save unchanged. Replace unsolicited sticker thumbnail prefetch with ticketed on-demand loading; live call frames remain separate. Tray trims immediately16MiB because hidden repaint is unreliable; minimized trims after45s, with background event processing and app-lock gate retained.
- Verification: Linux library407passed/2ignored; media integration10passed. Stale/cancel/admission/buffer ownership/real texture release/decoder and accounting tests pass. Base a46542b and candidate Clippy both115 identical file+message diagnostic signatures, no additions; lint remains failing. Metadata accounting120x4MiB for3rounds stays64MiB then16MiB vs480MiB unbounded first-round footprint; not OS RAM/CPU evidence. See docs/verification/2026-12-12-windows-media-cache.md.
- Status: local implementation verified; Windows GUI, matched resource benchmark and preview build results pending. No GPL code, protocol/schema/dependency/security migration, real credentials or stable Release added.

## 2026-12-12 — Bound per-frame texture uploads (agent: Codex)
- Review finding: limiting decoded buffers alone does not limit egui upload deltas accumulated within one frame.
- Change: living spec updated first; accept at most four successful managed image uploads per frame, request the next repaint to continue queued events. No frame-driven image retry or transport change.
- Verification: library407passed/2ignored and media integration10passed again. Clippy base/candidate115 signatures, no additions. Prior Windows run48945806207 cancelled so the preview will build the final source instead of the earlier commit.


## 2026-12-13 — Verify Windows media-cache preview and publish download (agent: Codex)
- Request: continue implementation delivery after the Windows build wait.
- Evidence: Actions48946112166 builds d16a330; Windows412passed/2ignored, release and version probe pass. Native lifecycle Default/On/Off fails for missing OpenGL2.0+, despite green step/job summary. BUILD_INFO correctly records failure/performance pending.
- Verification: downloaded app artifact16605419802 and logs16605589509 through GitHub connector; verified both archive digests, EXE SHA256 against BUILD_INFO/SHA256SUMS, source commit and AMD64 PE. ZIP19866768bytes, EXE45554688bytes, EXE SHA256 a98e4ce939993d8dad3dc0ed3e7b77195ba2c22e386528d8ce7f02db1f25f5fd. Local delivery /workspace/Zalite-Windows-x64-media-cache.zip.
- Changes: updated README/CAI_DAT download links and milestone verification after documenting delivery scope. Code remains at tested d16a330; this follow-up is documentation only.
- Status: source and experimental Windows download delivered. Real Windows GUI/resource acceptance and real-account testing remain open; no stable Release or merge into main.

## 2026-12-13 — Prepare direct Release downloads and Zalux attribution (agent: Codex)
- Request: publish to Releases because Actions downloads are confusing, and update the description to include Zalux.
- Changes: authorized preview Release targets tested d16a330, with direct EXE/ZIP, licenses, BUILD_INFO and checksums. README/CAI_DAT now give direct download instructions; attribution accurately identifies Zalux as design/API reference, without claiming GPL integration.
- Upload finding: repository API confirms admin/push and draft creation succeeds, but uploads.github.com returns401. Added manual-only GitHub-native upload workflow with actions:read/contents:write; it verifies immutable artifact/source/EXE hashes and pending acceptance before uploading to the draft. No rebuild, auto-publication or clobber.
- Status: preparing upload and public link verification. Stable/latest status and actual GUI/performance acceptance remain unchanged.


## 2026-12-13 — Publish Windows prerelease with direct EXE and Zalux credit (agent: Codex)
- Request: provide a Releases download instead of Actions and add Zalux to the description.
- Delivery: v0.3.2-windows-preview.1 published as prerelease, not latest/stable, targeting tested d16a330. Six assets uploaded; API digests/sizes for EXE and ZIP match verified originals. Tag target and draft=false confirmed. GitHub-native upload workflow49014095220 succeeded after Cloud upload endpoint401; workflow actionlint passed.
- Documentation: README/CAI_DAT use direct EXE/ZIP links and explain private-repo login. README and Release notes accurately credit Zalux as resource/API design reference, without claiming copied GPL code. Main was fast-forwarded normally to include verified implementation/docs/manual release workflow; no forced push or new build.
- Limits: repo remains PRIVATE; anonymous asset URL returns404, so chat EXE download is also provided at /workspace/Zalite-Windows-x64.exe (hash verified). Editing GitHub About metadata returned403; that field remains unchanged. Native OpenGL probe and measured performance gates remain open.


## 2026-12-13 — Rename delivered executable to zalite.exe (agent: Codex)
- Request: clarify which download to select and rename ctdozlite.exe inside the complete ZIP to zalite.exe.
- Changes: spec updated first. Added checked repackage script preserving the tested EXE hash; ZIP README/checksum/BUILD_INFO now use zalite.exe. Release rename workflow replaces only requested packaging and removes old standalone name after successful upload; future Windows packaging also emits zalite.exe. Cargo target/probes keep the internal build name. README/CAI_DAT recommend one ZIP download, extract, then open zalite.exe.
- Verification: local repack contains zalite.exe with original a98e4ce9 EXE hash and no ctdozlite.exe entry; new ZIP digest261146b615b58aa43ef2ecb6a57a1bcb6fd9e43daf05d5fb6f88201bdb62f052. Both workflows pass actionlint; diff whitespace passes. No code/binary rebuild or new runtime claim.
- Status: preparing the updated Release assets; Task Manager screenshot is Zalo at about12.6% RAM, not a completed Zalite measurement.


## 2026-12-13 — Verify renamed ZIP delivery (agent: Codex)
- Release repack workflow49015072643 succeeded; published asset set now includes zalite.exe, and removes old standalone filename. API ZIP/EXE digests match locally opened/verified package; archive has zalite.exe and no ctdozlite.exe entry, inner checksum names zalite.exe. Release notes recommend one ZIP download followed by Extract All and zalite.exe.
- Local delivery: /workspace/Zalite-Windows-x64.zip and /workspace/zalite.exe. Byte-identical tested EXE; only packaging/name/docs changed. Source/metadata/performance acceptance are preserved.

## 2026-12-13 — Compact Catppuccin workspace and coalesce realtime bursts (agent: Codex)
- Request: finish current realtime/composer/theme milestone before semantic icon redesign and formal independent scoring. User hardware8GB RAM/Intel12400; do not infer a leak from Task Manager percentages.
- Changes: living compact-chat spec first; coalesce consecutive ThreadsUpdated with64event/512message soft limits, FIFO control barriers, raw message updates reconciled once against loaded history; metadata-only selected-thread identity;8ms between-event frame budget. Cache theme palette, remove global500ms repaint, retain app-lock idle deadline with unchanged policy/security. Catppuccin Mocha, compact typography/sidebar/rail, bounded1–5line composer with explicit min scroll height and fixed30pt send row. One-time dark appearance migration; settings descriptions omit technical endpoints. Product displayZalite0.3.3; feature-gated synthetic native fixture without network worker.
- Verification: Linux412passed/3ignored; explicit debug benchmark10k history+1k incoming:51,875,789us baseline vs541,871us candidate,16batches,11kordered IDs equal. Single isolated measurement, partially concurrent Clippy; not a Windows CPU result. Clippy115 baseline/candidate file+message signatures,0new. Native fake burst retained1004messages, composer116pt at7/15/30s; observed real window and saved screenshot outside repo. Independent reviewer flagged send contrast; dark foreground applied. Recall test additionally verifies actual marker and sequential equivalence. See docs/verification/2026-12-13-compact-realtime.md.
- Status: preparing Windows preview build; real Windows GUI/resources and account tests remain pending. Icon/font redesign and repeated formal scoring explicitly deferred to the next milestone. No new dependency, protocol/schema change, secrets or real account actions.

## 2026-12-13 — Prepare verified upload for the compact realtime preview (agent: Codex)
- Request: retain the authorized Release ZIP delivery for the current milestone; keep icon redesign queued.
- Changes: replace the consumed0.3.2 one-off rename workflow with a manual draft uploader. Validate preview-tag/input format, successful Windows workflow/run/source, artifact membership+digest, exact archive entries/size bounds, BUILD_INFO, AMD64 PE and EXE/checksum match. Upload unchanged ZIP only to an empty prerelease draft; no clobber or auto-publication. Spec updated first.
- Verification: actionlint passes; Python syntax passes. Synthetic valid package accepted byte-identically; wrong source/digest/checksum and path-traversal extra entry rejected. No credentials in fixtures and no account/network action in validation tests.
- Status: Actions49021763750 is building runtime commit6fd8067. Final asset verification/publication waits for its actual results; source/spec publishing does not imply Windows GUI/performance acceptance.

## 2026-12-13 — Validate draft lookup and repeat isolated burst measurement (agent: Codex)
- Finding: GitHub tag endpoint returns404 for an unpublished draft. Manual upload workflow now enumerates authenticated releases and requires exactly one matching draft; confirmed draft479809236 targets6fd8067 with no assets. Uses jq slurp for compatibility with Cloud's older gh CLI.
- Verification: actionlint and whitespace pass. Repeat isolated benchmark without simultaneous Clippy:45,915,987us baseline vs586,971us candidate;16batches and ordered11kIDs equal. Report keeps sample/OS/scope limits. Windows build remains pending.

## 2026-12-13 — Publish compact realtime Windows preview (agent: Codex)
- Evidence: Actions49021763750 builds runtime6fd8067;417Windows tests pass/3ignored, release and --version pass (Zalite v0.3.3). Default/On/Off GUI probes fail because runner lacks OpenGL2.0+; BUILD_INFO correctly retains failure/performance pending. Logs16636609881 archive digest verified before reading.
- Delivery: artifact16637910974, ZIP19899015bytes SHA25650ce66351cfc5849b8fcf5ae914176a43904c645567a6c6b7b1906e53dab2c6f; EXE45640192bytes SHA256feb6a3ca39ea606f5bb82978168943c965927d39410c34b6a61b889c646bcaf3. ZIP/BUILD_INFO/checksum/source/AMD64 PE verified locally. Native upload49052174666 succeeded; all7draft asset API hashes/sizes matched local package before publish. Tag points exactly6fd8067.
- Changes: published v0.3.3-windows-preview.1 as prerelease, not latest/stable. README/CAI_DAT now link it and report actual417/3ignored results; retained Zalux attribution. Chat ZIP /workspace/Zalite-Windows-x64-0.3.3.zip contains zalite.exe.
- Status: current realtime/composer/Catppuccin milestone source and preview delivered. Repo remains private; Windows GUI/user hardware CPU-RAM and real account acceptance remain open. Icon semantics/font fixes and repeated formal independent UI scoring remain next milestone as requested; no10/10 claimed.

## 2026-12-13 — Specify Minimalist Cyberpunk UI and static neon controls (agent: Codex)
- Request: write the next UI/icon spec before code, using Catppuccin Mocha, soft rounded geometry, restrained neon and robust text layout while preserving existing app actions/state. User explicitly selected static RGB/HEX color, brightness and on/off; no cycling animation.
- Changes: docs/specs/minimal-cyberpunk-ui/{spec,contracts,execution-plan}.md defines palette/contrast/glow limits, icon family/cmap audit, measured ellipsis and independent header/control rects, bounded composer/bubbles, existing cluster semantics, backward-compatible neon settings with per-field fallback and existing worker persistence. Exact allowed/forbidden file scope, atomic≤3file steps, Windows DPI and burst regression matrix, independent repeated review rubric without predetermined10/10.
- Verification: inspected current egui0.29.1/font/assets/layout/SaveAppSettings and grouping paths; whitespace passes. Independent read-only spec review requested from ui_independent_review. No runtime code, dependency, protocol/schema, login or Release change in this planning task.
- Status: spec drafted; independent findings will be resolved before handoff. Windows/DPI/performance numbers and visual scores are future acceptance gates, not existing evidence.
- A00 independent review resolved: header measured variants/enum and glyph mesh centering; per-field adapter clamps integer beforeu8; preview-only draft+single explicit Apply (no picker drag_stopped dependence); shell PUA audit step. Second pass found only adapter visibility for parent serde; changed contract to pub(super). Reviewer found no remaining behavioral/spec blocker. No UI score was assigned because runtime is unchanged.

## 2026-12-13 — Implement Mocha cyberpunk UI, semantic icons and static neon (agent: Codex)
- Request: implement the reviewed spec, preserving chat/business state and functions; continue through independent reviews and Windows preview delivery.
- Changes: appearance settings/editor with typed validation and per-field fallback; dedicated icon font/cmap56mapping + ink-centered glyphs + mixed text font sections; measured sidebar/header layout, menu fallback and CtrlF; compact floating composer,70%rounded bubbles, readable status/media, static configurable neon with clip culling/no timer. Avatar sidebar below760logical, gear directly opens settings. Existing worker/DB/transport/auth/cache/coalescer untouched. Root version bump0.3.4 separately recorded in living spec delivery scope.
- Verification: Linux423pass/3ignored before version-only bump; real narrow-media/contrast/font/halo tests added after independent findings. Clippy115base/113candidate signatures,0new. Native fake wide600x632/menu/CtrlF/settings/invalidHEX/media captures reviewed. V1=8.0, V2=8.8, V3=9.1/10; reviewer reports no remaining P0/P1 in supplied states, with P2 and Windows/perf limits explicit. Report docs/verification/2026-12-13-minimal-cyberpunk-ui.md.
- Status: source being finalized; version-bump checks and Windows build/release pending. No forced score, actual-account sending, dependency/font binary/schema/protocol change or stable Release. Full Windows DPI and matched CPU/RAM/frame acceptance remain open.

## 2026-12-13 — Align bubble measurement and rendered text size (agent: Codex)
- Finding: native1000message burst retained1004messages/composer130pt, but short messages wrapped early because premeasurement14pt and normal Markdown rendering15pt differed.
- Change: share CHAT_BODY_FONT_SIZE14pt for measurement and ordinary/list body rendering; keep heading hierarchy. Added a render-level galley regression proving a short Vietnamese message stays one row.
- Verification: targeted regression passed; full Linux424passed/0failed/3ignored. Preliminary Windows49079543433 completed for6d264a1; it will not be delivered as the final candidate because this UI fix needs its own source-matched build. Living spec/contracts/status updated; runtime transport/state unchanged.
- Status: preparing the final source-matched Windows build; existing0.3.4 draft remains unpublished until new artifact verification. Native Windows/DPI/performance gates remain open.

## 2026-12-13 — Verify final UI source and synthetic burst (agent: Codex)
- Evidence: final3643cbb Linux424pass/3ignored; Clippy113existing diagnostics versus115baseline, no added signature. Native final-source burst injected1000, retained1004at7/15/30s, composer130pt; observed short messages stay one row. Saved final default and burst captures outside repo, with fake data only.
- Appearance controls: live preview/Sapphire, failed save with absent worker retains draft and inline error; Cancel restores Mauve and clears dirty state.56glyph atlas observed. Independent reviewer found no new blocker in final font diff; prior visual score9.1 remains, no invented10.
- Delivery: final Windows run49105735477 building3643cbb; earlier6d264 build will not ship. No real account, Windows CPU/RAM or DPI claim.

## 2026-12-13 — Verify Windows0.3.4 package before publication (agent: Codex)
- Run49105735477 source3643cbb:429Windows tests pass/3ignored, release and --version pass (Zalite v0.3.4). Default/On/Off GUI probes fail due missing OpenGL2.0+; BUILD_INFO keeps failure and pending performance/real-account acceptance.
- App artifact16673409293, log16673633373; archive hashes verified against API. ZIP19942319bytes SHA256486dcb756b9d9705174d4be8e11d70574ce531dba5d3ed065f9a84424369dacc; EXE SHA256008e9b231f94539969ef0e7856309a1b88b541d3154e1b1b563849223becbc30. Exact6entries, renamed zalite.exe, source/target/checksum/AMD64 PE verified.
- README/CAI_DAT prepared for new prerelease, CtrlQ old app→extract ZIP→zalite.exe. Source frozen; draft remains unpublished pending native upload and all7asset verification.

## 2026-12-13 — Publish verified Mocha Windows prerelease (agent: Codex)
- Native uploader49108547432 succeeded. All7draft asset API digest/size pairs matched locally verified ZIP and extracted files before publication. Published Release480170882 as v0.3.4-windows-preview.1, prerelease with make_latest=false. Confirmed tag points exactly3643cbb5cf6581802fc07079bede674434d250e3; assets remain unchanged after publication.
- Delivery: /workspace/Zalite-Windows-x64-0.3.4.zip,19942319bytes, contains zalite.exe. README/CAI_DAT point to new Release and explain CtrlQ old instance before extracting/running. Repo stays private; chat ZIP provides direct download without GitHub access.
- Verification: Windows429pass/3ignored, Linux424pass/3ignored, UI review9.1/10. Windows GUI probe lacks OpenGL; real-account, DPI and measured Windows CPU/RAM acceptance remain open. No new source changes during packaging, force push or stable/latest promotion.

## 2026-12-13 — Fix timeline, reaction and unread geometry (agent: Codex)
- Request: short conversation bottom alignment, timestamp-only bubbles, unread badge protruding selected row; move reaction/delivery outside bubble while retaining time inside.
- Evidence: initial egui regression failed (last row bottom48 vs viewport358). Measured single active timeline cache + bounded sizing retry compensates stale spacer offset. Renderer filters metadata-only text stubs before clustering/dividers/latest-outgoing, retains unknown nonmetadata payload and fallback; no DB/protocol deletion. Footer reserves height, keeps reaction click/tooltip; delivery enum no longer labels Unknown as Delivered. Sidebar badge derives from title/preview/trailing rectangles.
- Verification:432Linux tests pass/3ignored. Includes one/three rows, media/composer height, short→long, control-matched wheel inertia with append, one-click despite sizing retry, opaque raw/media preservation, footer and reaction click incoming/outgoing. Native/build/Windows verification still pending; no real account action.
- User then expanded scope: research-first Telex, clipboard quick-image, Tab quick pick, profile popup/editing, dark text contrast, visible Sapphire/neon and ECC skills. These are being researched before implementation; UI fixes above remain active scope, not abandoned.

## 2026-12-13 — Integrate requested project research/verification skills (agent: Codex)
- Added repository-local ECC Codex skills snapshot4adeee6732a12d1540f49a4d50a38ce8c97f9a53 with MIT license/source manifest; canonical verification/search/retrieval/eval/TDD guides; user-uploaded research-before-build and worker-orchestrator. Existing AGENTS preserved with project-specific Rust verification guidance. No global config, installer, hook or MCP activation.
- Applied research-before-build/search-first and verification-loop: inspected actual repo paths; official UniKey source is GPL (HTML theme's MIT notice is unrelated). Research agents evaluating permissive Telex engines and evidence-backed profile API. UI reviewer identified Area.hovered close bug, active strong-text color, and neon palette not updating focus/accent. No fake UI score or target acceptance claim.

## 2026-12-14 — Connect Telex, profile, quick replies and accent fixes (agent: Codex)
- Research: ran project research-before-build and ECC search-first/verification-loop. Tested Bamboo, vi and other candidates for license/input behaviors. Pinned bamboo-core0.7.0 with default features off and included its MIT notice. Core profile update evidence in re-notes/2026-12-13-profile-update.md.
- Behavior: app-local VI/EN with configurable Ctrl+Shift+Space default, first quick reply on Tab, image clipboard copied by the worker into bounded managed storage, and real profile editor with owner/request guards and Business preservation. Added a per-account local display name. Fixed avatar/popup containment and dark/light strong text, accent ink, search focus and static outlines.
- Verification: final library suite 465 passed, 0 failed, 3 ignored on Linux. Fixed intermediate compile failures and real modifier/undo fixture issues. Independent reviews caught profile/clipboard stale results, contrast, and modal gating gaps. Code addressed them before this run. This is synthetic verification, with no real profile mutations. Native preview and Windows build verification pending.

## 2026-12-14 — Deliver the Windows 0.3.5 preview (agent: Codex)
- Request: resume delivery after GitHub access was restored. Four newly reported chat issues are queued separately.
- Source: `feature/windows-input-polish` at `9ad2c0cb62f6d60d20fa360f5702089ea198e991`, including Telex, Tab quick replies, clipboard image import, profile editing and the later light-theme fixes.
- Verification: Windows run `49181414451` passed library tests, the release build and the `--version` probe. The native close/restore probe failed as recorded in `BUILD_INFO.json`. Upload run `49230280459` validated the archive and executable against the source and Actions artifact. Downloaded the Release ZIP and matched all seven uploaded asset sizes and hashes. ZIP SHA-256 `3e67191fd6fa5b5b3042fc37f1b1aed8283b9f43022bd4dfe30ab9db1b328c3d`.
- Status: published `v0.3.5-windows-preview.1` as a prerelease and confirmed its tag matches the build commit. Direct chat ZIP contains `zalite.exe`. Real-account testing, Windows DPI, measured performance and native close/restore acceptance remain open.

## 2026-12-14 — Fix remaining chat reports and Windows update lookup (agent: Codex)
- Request: resolve reported profile card JSON, missing copy-image action, unread inflation, small link thumbnails and failing Windows update lookup. Re-read the shared Zalite chat and reconciled earlier reports with 0.3.3–0.3.5 in the workspace TODO.
- Changes: hide profile QR metadata and retain the share action, fit link previews to the available width, copy bounded Zalo CDN images as native DIBV5 on Windows, and count only newly inserted incoming messages. Match the active account's wire UID for synced self-messages. Check Zalite's own Windows Release feed and open downloads in the browser. Updated a stale CLI test to expect the existing Zalite version label.
- Verification: Linux workspace 523 passed, 3 ignored. Clippy completed with existing warnings and none on changed lines. Windows run `49233947647` at source `2421830857abbf8cb7b50707608c71852f08b7c3` passed 476 library tests, release build and version probe. The native close/restore checks could not start the GUI because the runner lacks OpenGL 2.0+. Verified the ZIP against Actions artifact `16727816167`, the AMD64 EXE checksum and `BUILD_INFO.json`.
- Status: test ZIP delivered via this chat and Actions. RustSec audit reported the same 31 vulnerabilities and 8 warnings on the base and candidate; prior advisories remain open under `docs/standards/security-and-cryptography.md`. No GitHub Release created. Actual user-account, Windows clipboard/UI and performance acceptance remain open.

## 2026-12-14 — Consolidate Windows 0.3.7 fixes and 0.3.8 composer updates (agent: Codex)
- Request: fix chat media and attachment UX, in-app contact cards, profile settings, hidden conversations, false unread counts, composer tools, quick emoji and date/time scheduling. Inspect short network spikes in the user's Windows samples.
- Changes: split startup/history hydration from incoming notifications, added the four-digit hidden-conversation PIN, retained thin accent outlines with larger proportional media, and reorganized profile settings. File cards and failed previews keep download and Explorer actions visible. The app remembers saved locations per account and message. Added native contact sharing from pinned protocol evidence, a formatting menu using existing rich text, and quick emoji aliases after @mentions. Scheduling uses the current local date and time, a calendar and hour/minute controls, plus a relative day/hour/minute/second option. Presets require confirmation.
- Verification: 538 workspace tests passed on Linux, 3 ignored. Fixtures cover 301 restored October messages, unread suppression for the visible conversation, file-action routing and persistent paths, native contact routing, exact emoji shortcuts after mentions, calendar interaction and date rollover. Local CLI reports 0.3.8. RustSec reported 31 existing vulnerabilities and 8 warnings, identical to 0.3.7.
- Network: identified independent WebSocket and HTTP receive paths and attachment/image loads. Dev logs include successful preview/full-image response byte counts without CDN URLs. User Task Manager snapshots cannot identify the source of a particular spike. No authenticated traffic or comparable live performance run was measured here.
- Delivery: pushed `b338d5af63927247d47e059b3fbdb5427bbe989b` to `fix/windows-chat-release` and started Windows run `49290843297`. Packaging verification follows when the run completes. Real-account and Windows desktop acceptance remain open.
- Windows delivery complete: run `49290843297` passed 491 library tests (3 ignored), the optimized x64 build and the version probe. The native close/restore check could not create a window on the runner because it lacks OpenGL 2.0+. Verified artifact `16755040155` against its SHA-256, the ZIP manifest, the AMD64 PE header and the executable checksum in `BUILD_INFO.json`. ZIP SHA-256 `223ce23f08b30bf899619f73c126764dc18c5a5e1b51126cc5be584ff2d4902f`. Published as an Actions artifact and provided a local copy. The existing RustSec findings still block a public Release.

## 2026-12-14 — Publish 0.3.8 update-channel preview (agent: Codex)
- Request: publish a GitHub Release for testing the update check in Zalite 0.3.6.
- Cause: the 0.3.6 Windows selector only considers published releases with a matching Windows ZIP. The previous public feed stopped at 0.3.5. Actions-only 0.3.8 was invisible to it.
- Delivery: on explicit request, published `v0.3.8-windows-preview.1` as a prerelease at `b338d5af63927247d47e059b3fbdb5427bbe989b`. Upload workflow `49294950671` validated the CI provenance. Downloaded the draft ZIP and matched it byte-for-byte to the verified Actions ZIP before publication. Published ZIP and EXE digests match the original CI package. Release notes disclose 31 vulnerabilities, 8 advisory warnings and 7 yanked version warnings. This preview is an exception to the production release gate.
- Verification: ran the exact 0.3.6 Rust selection and asset validation code against the public GitHub feed before and after publication. It selected 0.3.5 with `has_update=false` before publication and 0.3.8 preview with `has_update=true` afterward. The updater resolves to the release page in the browser. The installed Windows UI was not exercised.

## 2026-12-16 — Consolidate Zalite v0.3.9 Windows UI/UX fixes and polish (agent: coder-3)
- Request: land D-01 through D-15 bug fixes plus P1/P2 audit polish for Zalite v0.3.9 on `fix/windows-chat-release`, verify formatting and tests, and commit locally.
- Context / root cause: Windows users hit 15 issues across updater CTA visibility, recall reordering/duplication, low-res photo previews and unsupported WebP/AVIF `Accept` headers, contact cards missing `qrCodeUrl` and external Zalo link routing, PUA icon hijacking and monochrome Windows emoji, masked hidden-chat PIN defaults, search filter-only mode vs jump, 9-photo-only media grid, wrapped sender names, non-black dark chat canvas, left-rail chat icon not resetting views, profile editor layout/height collapse, dark quote-block contrast, missing scroll-up history auto-load, and avatar edge-click misfires.
- Changes:
  - `Cargo.toml`, `Cargo.lock`: bumped root `ctdozlite` package version to `0.3.9`.
  - `src/chat.rs`: aligned recall `wire_ref` IDs, preserved original `ts`/`time` in `merge_thread_messages`/`merge_previews` so recalls update in place without duplicates, and set `MessageKind::Contact` for `chat.contact`.
  - `src/emoji_raster.rs`, `src/gui/theme.rs`: added pure-Rust Windows COLR/CPAL color glyph rasterizer + `seguiemj.ttf` loading, prioritized `lucide_font` ahead of Windows fonts, and shifted dark chat canvas (`#060608`) and bubbles (`#14141B` / `#101015`) to deep black/charcoal with accent reserved for UI highlights.
  - `src/gui/messages.rs`, `src/gui/worker.rs`: preferred full `link_url` over `link_thumb`, Lanczos3 preview decode up to 1280px, `png,jpeg,gif` `Accept` header, retryable photo placeholders, clickable dark-mode bare URLs, `SharedZaloProfile` without `qrCodeUrl` + `profile.phone` `LookupPhone` routing, single-line `display_sender` width measurement, `draw_lucide_icon` hover bar, and dark `render_quote_block` contrast with `pal.primary` bar and `#1E1E29`/`#191922` fills.
  - `src/gui.rs`, `src/gui/hidden_chat.rs`, `src/gui/profile_editor.rs`, `src/gui/modals.rs`, `src/gui/workspace.rs`: unified Windows updater CTA/branding (`Zalite`) while keeping SHA-256/no-EXE-staging invariants; unmasked 4-digit PIN default (`mask_hidden_pin: false`) with persisted toggle and non-collapsing centered 360px modal; centered 430px profile editor with `max_height` (`85%` screen); search-hit `quote_jump` + `in_chat_search_cursor` sync + `Lọc tin nhắn` toggle; tabbed scrollable `Kho lưu trữ` with `LookupPhone` routing for `zalo.me/<phone>` links; left-rail `Tin nhắn` full state reset; near-top scroll-up auto-load with `history_prepend_anchor`; full-width avatar hit-box with same-frame dismissal guard; member role badge spacing.
- Verification: `rustfmt --edition 2021` on all 10 touched `.rs` files; `git diff --check` clean; `cargo test --locked --lib` passed (491 passed, 0 failed, 3 ignored); `cargo test --locked --tests` passed (52 integration tests: `data_directory_cli` 4, `media_resources_regressions` 10, `message_identity_integration` 14, `security_matrix` 4, `updater_regressions` 20; 0 failed). NOT verified: live Windows GUI/DPI, Windows `seguiemj.ttf` rendering, or real-account network flows on this Linux host.
- Status: done (local commit on `fix/windows-chat-release`, not pushed); pending QA and auditor sign-off.

## 2026-12-16 — Consolidate Zalite v0.3.10 UI + core fixes (#1–#11) (agent: coder-0310)
- Request: finish `core/0310`, merge `ui/0310` (`555d98b`) and `core/0310` (`97669eb`) onto `fix/windows-chat-release`, wire cross-branch hooks (`PendingImages::is_pending`/`retry` and `open_zalo_link_in_app`), extend `--qa-0310` synthetic fixture for full 11-item visual QA, bump version to `0.3.10`, verify tests + clippy, and commit locally (no push).
- Context / root cause:
  - #1 attachment preview clipped/uncentered; #2 `group.poll` had empty `href`/`thumb` keys misclassified as `[Hình ảnh]`; #3 photo URL extraction missed `normalUrl`/`hdUrl`/`oriUrl`/`.jxl`, worker lacked `Referer` + raw URL fallback, and `PendingImages::contains` kept failed keys stuck in `"Đang tải hình ảnh…"`; #4 missing `normalize_msg_type` numeric codes and `params` extractors for `chat.todo`, `chat.ecard`, `chat.location.new`, `chat.webcontent`/`chat.list.action`; #5 bare links like Kahoot had no compact link card (Decision 1a: ZERO external HTTP fetches); #6 sidebar search masked PIN as `••••` and lacked Settings Privacy controls; #7 shared 64 MiB LRU evicted `ava_*` textures and group chat rebuilt member maps every frame; #8 default accent migrated from legacy neon green to `#CBA6F7` pink/mauve (Decision 2) keeping dark canvas/bubbles black; #9 dark outgoing `@mentions` rendered white instead of link blue; #10 Settings Account action buttons overlapped UIN; #11 `open_zalo_link_in_app` sent `/g/` and bare `zaloapp.com` links into the phone-search error modal.
- Changes:
  - Merged `ui/0310` (`555d98b`) and `core/0310` (`97669eb`: `src/poll.rs`, `src/zalo_link.rs`, `src/chat.rs`, `src/gui/messages.rs`, `src/gui/worker.rs`).
  - `src/poll.rs`: removed hardcoded Zalo group host fallback in `fetch_poll_detail` (uses `endpoints::service("group")`).
  - `src/gui/media_cache.rs`, `src/gui/messages.rs`: wired `PendingImages::is_pending` and `PendingImages::retry` so failed photos leave loading state and support click-to-retry.
  - `src/gui/workspace.rs`: wired `open_zalo_link_in_app` through `crate::chat::zalo_link::classify_zalo_link` + `WorkerCmd::ResolveZaloGroupLink` / `LookupPhone` / `LookupUsername` / external open for OA/QR/bare `zaloapp.com`.
  - `src/gui.rs`: extended `--qa-0310` (and added `--qa-0310-core`) with synthetic-only poll card, pre-failed retryable photo, parsed `chat.todo`/`chat.location.new` messages, and outgoing blue `@Linh` mention.
  - `Cargo.toml`, `Cargo.lock`: bumped root `ctdozlite` version to `0.3.10`.
- Verification: `git diff --check` clean; `cargo test --locked --lib` passed (**511 passed, 0 failed, 3 ignored**); `cargo test --locked --tests` passed (**52 passed, 0 failed**: `data_directory_cli` 4, `media_resources_regressions` 10, `message_identity_integration` 14, `security_matrix` 4, `updater_regressions` 20); `cargo check --locked --features ui-preview --examples` passed; `cargo clippy --locked --all-targets` 133 total warnings vs 134 baseline (**0 new warnings on touched files**). NOT verified yet: Xvfb visual QA on merged commit (`@qa-0310`), auditor cross-check (`@auditor-0310`), live Windows GUI/DPI, or real-account Zalo endpoints.
- Status: done (committed locally on `fix/windows-chat-release`, not pushed); handed off to `@qa-0310` and `@auditor-0310`.

## 2026-12-19 — Stabilize Windows chat scrolling and repair group poll actions (agent: Codex)
- Request: fix false poll cards and inert voting, remove repeated jumps when switching chats or loading images, reduce avoidable work, and write Windows and Android plans.
- Context: the installed EXE and the poll implementation match `v0.3.10-windows-preview.1` (`642edf9`). Independent QA found overbroad title-based poll detection, a disconnected poll detail getter, image requests outside the viewport, and a history anchor based on any content-height change.
- Changes: scope poll detection to the wire type and require an ID for numeric archive notices. Connect the existing card to detail and vote requests with confirmed options and account/request guards. Reserve stable image geometry, admit inline photo loads only in the viewport, snap to the bottom on chat switches, anchor older messages by row identity, and scan only the rendered tail in ordinary chats. Record the local state, QA tickets and roadmaps in `PROJECT_STATE.md` and `docs/ZA_LITE_ROADMAP.md`.
- Verification: the unmodified 0.3.10 parser failed the synthetic photo/title regression. The isolated Windows x64 GNU candidate ran 524 passing library tests, zero failures and three ignored. The authenticated Zalo vote handshake and matched Windows release resource measurements remain open.
- Status: local working-tree patch on `fix/chat-stability-0310`.

## 2026-12-19 — Publish Windows 0.3.10 Preview 2 (agent: Codex)
- Request: push the patch, run Windows Actions, publish a downloadable EXE, and open version 0.3.10 on the user's PC.
- Delivery: `fix/chat-stability-0310` source `ab8d7bbf5147453a49c7470001de3dd60ab9d04c` built in Actions `50466623447`. Verified upload run `50468348182` and published prerelease `v0.3.10-windows-preview.2` with ZIP and standalone EXE.
- Verification: Actions returned 524 Windows library tests passed, zero failed, three ignored, an x64 MSVC release build, and a passing `--version` probe. The hosted runner lacks OpenGL 2.0+, so all three native close/restore probes failed. The downloaded EXE matches `BUILD_INFO.json` and release SHA-256 `6a44a84df66e9cd32a865a4abd9fc11541f49df154308c594fca1aefb3d4b35e`.
- Correction: the regular EXE ignores the offline example's QA flags. Earlier native idle measurements were from the QR login screen with a disposable profile. The local demonstration was relaunched with the normal ZaLite profile and a responsive window was verified. No live vote was sent for verification.
- Status: published as a preview. The release tag pins the verified runtime source. This subsequent follow-up only corrects and records the verification evidence.

## 2026-12-19 — Bound chat catch-up rendering and archive thumbnails (agent: Codex)
- Request: implement the first ZaLite PC/Web performance cluster in Rust and run independent Windows UX checks with large simulated message traffic.
- Context / root cause: archive tiles requested thumbnails before clipping. Background hydration also grew the active render window by the entire insertion count even at the latest message. REA found a dedicated sync worker in Zalo PC 26.11.12. Its runtime batching parameters were unverified.
- Changes: admit archive thumbnails after clipping. Distinguish explicit timeline history pages from background hydration, keep the recent window at the latest message, and reuse the row anchor when reading history. Add regression tests and an offline native fixture with simulated chat, uploads-free media and group polls.
- Verification: 527 library tests passed, 3 ignored. Isolated archive fixture queued 12 of 52 thumbnails instead of 52. Paired native Debug catch-up CPU was 0.19–0.22 CPU seconds versus 0.95–1.55, with all 1,000 messages retained. Independent QA exercised archive, send/reply and vote. Coder verified visible photo retry. Details in `docs/verification/2026-12-19-pc-chat-workload.md`.
- Status: local patch validated on synthetic Windows data. Release switch benchmark, live account and candidate PDF metadata fixture remain open.

## 2026-12-20 — Photo recovery and state consistency audit (agent: Codex)
- Request: document other state mismatches across ZaLite and push the existing candidate and report.
- Context / root cause: QA reproduced a preview that recovered in chat while the archive used the failed canonical key. The review traced member cache freshness, read state, pins, persistence, archive rendering and Android send confirmations.
- Changes: publish the previous image recovery work and record the read-only findings in `docs/verification/2026-12-20-zalite-state-consistency.md`.
- Verification: Windows library suite passed 531 tests, with 3 ignored. The optimized photo executable reported ZaLite v0.3.10. The 30-switch Release result and a live-account photo retry were not available at handoff.
- Status: candidate and audit ready for the existing remote fix branch.

## 2026-12-20 — Reconcile ZaLite cached conversation state (agent: Codex)
- Request: address the seven state findings, with cached member profiles, read state and pins.
- Changes: retain the existing shared preview key for SYNC-01. Reuse member data and invalidate lookups when profiles change. Confirm read and pin commands, accept newer authoritative snapshots, batch thread writes, retain monotonic read cursors and reuse the archive projection. Reconcile confirmed Android sends by exact client ID within the account and conversation. Reuse the existing UTC formatting in the shared logger so the mobile Rust crate compiles.
- Verification: Windows library suite passed 538 tests with 3 ignored. All 8 mobile Rust recent snapshot tests and both Android host JUnit tests passed. The patch passed the whitespace and apply checks. Live Zalo, an installed APK and a matched CPU/RAM benchmark remain open.
- Status: source patch for the local Windows and Android checkout.

## 2026-12-20 — Reduce transient Windows history memory (agent: Codex)
- Request: investigate background RAM, compare public Zalux lifecycle code and implement an independent ZaLite reduction.
- Changes: stage only changed conversations for the usual realtime SQLite write after the full snapshot succeeds. Keep the startup projection separate and fall back to the existing full write for migrations, catch-up, reaction replay and after failures. Drop derived archive/member views on the existing background media trim.
- Verification: 539 Windows library tests passed with 4 ignored. The isolated 64-chat probe ran both modes twice. Private Bytes increased 61.86–61.87 MiB for all 32,000 rows and 3.31–3.32 MiB for 1,780 staged rows. A matched signed-in tray benchmark remains open.
- Status: local Windows RAM candidate.

## 2026-12-20 — Design a smaller Windows background footprint (agent: Codex)
- Request: download and study Zalux, explain the current Windows runtime, investigate reported 6–8% RAM and prepare a detailed design before coding.
- Findings: cloned Zalux Mod at 2d0b2a7 and upstream Zalux-R at 7e24072. ZaLite keeps the root window and loaded timelines when hidden. The Mod closes the main window and releases reloadable UI state. A Windows sample of the current ram-test binary with a visible inactive window had medians of 376.57 MiB Working Set, 275.39 MiB private working set and 285.69 MiB Private Bytes.
- Deliverable: docs/specs/windows-performance/background-memory-design.md covers current data flow, lifetime separation, SQLite-backed chat pages, a staged rollout and A/B gates. The 101-second observation did not capture the tray or the reported 6–8% sample.
- Status: design and evidence only. The app source already present in this checkout was left in its previous working state.

## 2026-12-20 — Page Windows chat history and release saved tray data (agent: Codex)
- Request: implement local chat paging and lower tray RAM, retain the existing UI and use the user's real Windows application to compare.
- Changes: load SQLite chat pages by time and message ID, retain existing drawer and search access to released history, persist typed metadata for replay, and release cold rows only after the latest successful write. Reduce hidden texture retention.
- Verification: Windows Release built and passed the version probe. Windows library suite passed 541 cases with 4 ignored. The user-profile baseline was observed after 121 seconds. The report records the baseline and the local EXE identity.
- Status: release and before/after traces completed on the real profile. At about 2 minutes in the tray, private working set went from 148.77 to 249.44 MiB (3.10% on the candidate). Private Bytes went from 354.96 to 268.33 MiB. Final-minute CPU went from 1.01% to 0.70%. The candidate had an observed 1,334.23 MiB startup peak. A matched cold-start run remains open.

## 2026-12-20 — Write changed ZaLite message rows and batch startup cache (agent: Codex)
- Request: retain the existing UI and reduce Windows worker writes for real-profile catch-up and chat switching.
- Changes: stage exact changed message IDs when the history baseline is established, skip equivalent SQLite updates, and coalesce startup cache writes in a 900 ms window.
- Verification: 543 Windows library tests passed and 4 were ignored. Release x64 passed the version probe and checksum verification. Real-profile comparison is tracked in docs/verification/2026-12-20-windows-worker-delta.md.
- Status: local Release in target/ZaLite-0.3.10-worker-delta/zalite.exe.

## 2026-12-20 — Plan Windows performance and visual changes for three-group messaging (agent: Codex)
- Request: prepare a handoff for 6.2 Soul covering RAM, CPU, core, sync, calls, PC integration options and the reference notification design.
- Context: sending a text still requests a full history snapshot. A failed send can restore text without checking the original thread. Cache and DB write timestamps changed 26 times each in 31.94 seconds. Per-event attribution needs instrumentation.
- Changes: docs/superpowers/plans/2026-12-20-zalite-windows-soul.md defines the three-group send-and-switch workload, correctness tests, per-module work, acceptance gates and rollback.
- Verification: checked 23 referenced source paths, 15 existing Rust test names, local links and the EXE hash. Passive process observations on the real worker-delta binary found a short 11.48% CPU sample. The three-group workload and reported RAM peak were not confirmed during those samples.
- Status: planning and measurements completed. Implementation and controlled A/B remain open.

## 2026-12-20 — Cross-check three-group sending on Windows (agent: Hải / Codex and three reviewers)
- Request: continue Huy's work, split coding and UX QA, cross-review the reported issues and run check and Clippy after each round.
- Context / root cause: a separate copy of the original event handler reproduced an A failure in B and 30 full snapshots for 30 stable sends. SQLite hydration also merged distinct IDs by text and time. The older-page cursor shadowed the chat ID.
- Changes: recover composer failures by account, epoch and chat. Keep draft collisions available in-session. Use a single send identity index, persist changed IDs and reconcile outgoing provisional rows. Skip unchanged poll writes and track reaction replay. Scope history reads, defer roster copies and deduplicate push contacts. Add G3 fixtures, PROJECT_STATE and docs/verification/2026-12-20-g3-qa.md.
- Verification: three rounds of cargo check and ordinary all-target Clippy passed. Strict Clippy still stops at the pre-existing build.rs:132 warning. Discarded a shared-cache run against the baseline and verified a freshly linked 567-test candidate. 563 passed, 4 ignored, 14 identity integration tests passed. Seven G3 tests passed including 30 sends with zero full snapshots after baseline. Staging Private Bytes delta for the isolated 32k-row fixture was 61.86–61.87 MiB full and 2.35–2.39 MiB for one changed row plus cache. Patch checks and x64 Release version/hash passed.
- Status: local candidate target/ZaLite-0.3.10-g3-hai/zalite.exe. Live messaging, signed-in CPU/RAM, DPI, persistent failure queue and remaining QA findings are open. No real chats sent.

## 2026-12-21 — Separate busy incoming traffic from idle recovery in G3 (agent: Lộc / Codex)
- Request: align with Hải on the corrected 3% after 120 seconds at rest, ~6% during busy messaging and outstanding group calls.
- Context / root cause: ACK staging tests did not cover live incoming traffic. The GUI can still construct a startup snapshot before worker coalescing. The cache timestamp changed 47 times in both the first and last observation windows despite different resident memory. The cause of the reported peak remains open.
- Changes: exchanged findings with Hải in the designated Codex thread. Added docs/superpowers/plans/2026-12-21-zalite-rush-hour.md and linked it from the previous plan. No product or UI edits by Lộc.
- Verification: rechecked G3 EXE SHA-256 and recalculated 160 historical samples over 181.07 seconds, CPU mean 1.76%, observed PWS max 200.58 MiB, PB max 285.29 MiB. Checked 14 local links. No phase markers in this trace. No ZaLite process available at the follow-up check.
- Status: plan and handoff done. Pending instrumented real-profile comparison, independent group call checks with consenting testers and verification of previous bugs. No messages sent via ZaLite and no calls placed.

## 2026-12-21 — Cloud text and first painted frame after switching  (agent: Hải / Codex and reviewers)
- Request: continue G3 with independent UX and code review, inspect the local recording, run Cargo check and Clippy each round.
- Context / root cause: one-frame flash at ~1.30 s and repeated placeholders. Four pre-fix failures reproduced a 26-point tail offset, missing pin on drawer reload and a discarded duplicate carrying a valid body. No attribution to a specific private message.
- Changes: retain composer measurement and snap on eligible local page completion. Repair matching blank text in merge, cache, page and SQLite paths. Protect special or conflicting records on replay. Bound photo recovery after invalidated remote cache. Add synthetic UX checks and docs/verification/2026-12-21-cloud-switch.md.
- Verification: check, ui-preview and ordinary all-target Clippy passed. Strict Clippy stopped at existing build.rs:132. 25 focused tests passed, 577 library tests passed and 4 ignored. Release x64 version and SHA-256 verified. Cloud patch checked both ways against local G3.
- Status: local target/ZaLite-0.3.10-cloud-switch/zalite.exe, SHA-256 4462E0F8B2F5C3404BB79F422CEBF0AC8C8DC2B8A62291E298B37A27D1CC7A2D. Signed-in replay and real DPI unverified. Separate group-call review identified possible simultaneous individual dialing after group setup failure. No calls, real messages or protocol changes.

## 2026-12-21 — Isolated opt-in rush-hour counters  (agent: Hải / Codex and reviewers)
- Request: give Lộc a separate measurement build for busy traffic and verify the path from GUI events to the cache writer.
- Context / root cause: the GUI can copy startup rows before the worker batches writes. A file timestamp cannot distinguish direct writes, skipped revisions and deferred flushes. Busy RAM cause remains unproven.
- Changes: added fixed aggregate counters, a bounded off-UI CSV sampler disabled by default, owner and revision outcomes, drop accounting and synthetic event-to-writer tests. Independent review caught a swallowed blocking task error and missing batch discard accounting. Updated PROJECT_STATE and docs/verification/2026-12-21-rush-probe.md.
- Verification: check and ordinary all-target Clippy passed every round with the G3 warning set. Strict Clippy stops at pre-existing build.rs:132. ui-preview passed, 580 library tests passed with 4 ignored, 14 integration and 6 focused reruns passed. Separate recorder test verified no output when off, numeric-only samples and balanced pending rows. Both patches apply and reverse cleanly. Verified x64, version and SHA-256 on both executables.
- Status: target/ZaLite-0.3.10-rush-probe/zalite.exe SHA-256 7C82FF7CCCE675D1CAAB27040A4A34F29CF69A39EFD35151EF75C4E576C79F0C. Real load, end-to-end catch-up markers and signed-in R0–R5 measurements remain open. No changes to protocol, timer cadence or cache limits.

## 2026-12-21 — Hand off outstanding Windows fixes and regression checks (agent: Lộc / Codex)
- Request: ask the existing group-switch coding chat to reconcile completed, ongoing and remaining work, fix new bugs and protect prior features.
- Context / root cause: Cloud/Switch and Rush Probe were already built. The group setup error path in src/call.rs can still reach individual dialing with a nonempty list. No live reproduction or root-cause attribution for the reported call issue.
- Changes: sent the owner-authorized follow-up to “Sửa lỗi gửi tin khi đổi nhóm” with priorities, regression cases, release and real-profile acceptance criteria. No source edits by Lộc.
- Verification: checked both local Release hashes against their reports. The recipient acknowledged the expanded request and started with group call safety. No live calls or ZaLite messages sent.
- Status: handoff complete. Implementation is in progress in the designated chat. Signed-in acceptance, busy RAM and actual group calls remain unverified.

## 2026-12-21 — Finish Win21 Safe and close SQLite fixtures before cleanup (agent: OpenCode)
- Request: resume the group-switch chat's Windows build and explain repeated history databases.
- Context / root cause: the previous Release was interrupted and its external Rust cache was absent. Two tests suppressed Windows error 32 when removing directories with live SQLite handles. The matching Temp databases held synthetic rows. Read-only comparison showed the two older document/photo databases shared all 722 message keys with the default database; content equality was not checked.
- Changes: drop the stores before checking directory removal in src/account_manager.rs and src/store.rs. Keep Win21 changes and the optional notification patch separate. Update PROJECT_STATE and docs/verification/2026-12-21-win21-safe.md. Restored build tools under ignored target. No existing history files removed or merged.
- Verification: both cleanup checks failed before the fix and passed after with zero leftover directories. 37 focused tests, 598 library tests (4 ignored), 19 integration tests, check, ui-preview, ordinary Clippy and diff checks passed. Strict Clippy still fails at build.rs:132. Verified Release PE x64, version and SHA-256 5FDC343DE83D72A5D3751F836BA94DAD261B9C6917668B4CB72C167B6552CE7D.
- Status: local build complete at target/ZaLite-0.3.10-win21-safe/zalite.exe. Live messaging, group calls, DPI, real load and coverage unverified. No real messages or calls placed.

## 2026-12-21 — Plan native video playback and consistent media actions for Lộc (agent: Codex)
- Request: plan only, work sequentially, compare Zalux-R and keep ordinary web link handling and the existing session.
- Context / root cause: the earlier drawer directly opened the browser. The local draft routes both entry points to open_video. The V1 failure selected a poster as video in a fixture. The actual 00:00 cause is unverified. The two temporary image paths no longer exist.
- Changes: docs/specs/zalo-pc-behavior/2026-12-21-shared-media.md and docs/superpowers/plans/2026-12-21-native-video.md followed by 2026-12-21-shared-media-loc.md. V1–V4 and M1–M6 cover media, files, link behavior, late layout and release checks.
- Verification: compared local source, saved pre-change snapshot, V1/B2 logs and Zalux-R b9cbe38. Rechecked the Win21 Safe SHA-256, 81 local references and 7 upstream references. No builds, runtime tests, changes to app code or login, or new agent runs.
- Status: specification and sequential handoff ready. Implementation and verification on a signed-in Windows Release remain open.

## 2026-12-21 — Transfer sequential ZaLite 1.0.0 media implementation to Hải (agent: Lộc / Codex)
- Request: send Hải all three documents, prioritize in-app chat and drawer video, then remaining media with old features and UI preserved. Target Windows 1.0.0.
- Context: package and lockfile were 0.3.10 before handoff. The GUI, CLI and Windows resource builder consume the package version.
- Changes: sent the owner-authorized summary to the existing group-switch chat, including version checks, regression cases and separate build directories. No source edits or additional workers by Lộc.
- Verification: Hải acknowledged the 1.0.0 target, sole ownership and V1–V4 before M1–M6. No new binary or test result claimed at handoff.
- Status: handoff complete. Implementation and signed-in verification remain with Hải.

## 2026-12-21 — Plan G1/G2, audit I/O thread và write amplification (agent: OpenCode)
- Request: đọc dự án, tranh luận hướng Rust+GPUI / Rust backend + C++/Qt, lập plan G1 G2 và ghi lại lỗi phát hiện để giao chat agent sửa.
- Context / root cause (audit tĩnh, chưa sửa code, chưa chạy tài khoản thật):
  - Owner đo trên máy 4C/8T @ 2,1 GHz: idle ~1% tổng; có tin đến 6–7% rồi ổn định 5,2% tổng
    (~42% một logical core), disk 1,4 MB/s, net 3,0 Mbps; đổi chat nhảy; rush 3 chat 9–10%.
  - Nghi phạm chính: poll refresh (`src/chat.rs` ~5861) gọi `persist_threads` toàn bộ
    (store.rs:883–966) + `save_threads_cache_from` ghi hai bản JSON
    (`accounts/{owner}_threads.json` và `threads_cache.json`, chat.rs:1499–1600) mỗi lần flush,
    không fingerprint; mỗi lần ghi cache gọi `active_uin_from_session()` (DPAPI read, chat.rs:1462).
  - `store.rs:53–136` không bật WAL/synchronous/busy_timeout.
  - Poll gọi `get_cloud_messages(..., 50)` cho mọi group mỗi vòng (~chat.rs:5845–5856).
  - Blocking DPAPI/file I/O trên thread Tokio tại worker.rs:1571, 1612–1614 (giữ session lock
    xuyên qua `switch_to_account`), 1969–1972, 2160, 4310–4313, 190, 112–116 và chat.rs ~5861.
  - I/O đồng bộ trên UI thread còn ở gui/stickers.rs:165,179; gui/theme.rs:377; gui/modals.rs:3866
    (theme/font startup tại theme.rs:287,1250–1290 là allowlist).
  - Panel tài khoản đã off UI từ 2026-11-22 (modals.rs:2038,2100 + worker.rs:1588–1604 spawn_blocking) — giữ nguyên.
  - Tài liệu lệch: README tải 0.3.5, PROJECT_STATE 0.3.10, Cargo 0.3.10, mục tiêu worklog 1.0.0;
    AGENTS.md mô tả fork macOS ctdozlite trong khi README/Cargo là Zalite Windows-first.
- Changes: thêm `docs/plans/zalite-master-plan-g1-g2.md`, `prompt-1-io-cleanup.md`,
  `prompt-2-g1-write-path.md`, `prompt-3-g2-qt-proto.md`, `bugs-found-2026-12-21.md`.
  Không sửa mã nguồn.
- Verification: chỉ đọc code + grep + đếm dòng; chưa build, chưa chạy test, chưa đo lại sau sửa.
  Số dòng theo working tree hiện tại (nhiều file chưa commit) nên có thể lệch.
- Status: plan + audit xong, chờ chat agent thực thi prompt-1 → G0/prompt-2 → (gate) prompt-3.

## 2026-12-21 — Tóm tắt chẩn đoán 30 phút cho owner (agent: OpenCode)
- Request: gom lại vấn đề đã tổng hợp và cách xác định nguyên nhân nhanh, đặt vào thư mục plan của repo.
- Context: owner cần một file ngắn để tự chẩn đoán trước khi giao agent; tránh kết luận sai "không thấy lỗi thì đổi C++".
- Changes: thêm `docs/plans/tom-tat-chan-doan-va-viec-can-lam.md` (số đo thật, 3 bước chẩn đoán:
  rush-probe với `ZALITE_RUSH_PROBE=1`, Resource Monitor tab Disk xem file nào ghi 1,4 MB/s,
  Process Explorer Threads xem UI thread hay tokio worker nóng; bảng quyết định write path vs render;
  cách giao việc/tránh planner bỏ sót; ngưỡng G1). Link file này trong master plan.
- Verification: chỉ viết tài liệu; không sửa mã, không build, không chạy app.
- Status: xong; chờ owner chạy 3 bước chẩn đoán và gửi kết quả.

## 2026-12-22 — ZaLite v1.0.0 · Video Windows V1–V4 (agent: Hải / Codex)
- Request: Mở cùng video trong chat và Kho, truy nguyên trạng thái 00:00.
- Context / root cause: Kho chuyển ra ngoài, còn đường đọc nguồn có thể lấy nhầm ảnh bìa. Chưa có phản hồi mạng từ clip thật để kết luận nguyên nhân tải lỗi.
- Changes: src/chat.rs, src/gui.rs, src/gui/{messages,workspace,worker,modals}.rs, src/video_player.rs. Dùng chung luồng mở, tách bìa, kiểm tra cache và khung đầu, hủy theo thế hệ. Cập nhật phiên bản gói và tên hiển thị.
- Verification: V4 đạt 11/11, check và Clippy thường đạt. Đối chiếu FFmpeg với hai clip tự tạo và tệp hỏng. Bản thử x64 target/ZaLite-1.0.0-native-video/zalite.exe và SHA-256 ghi trong docs/verification/windows-native-video.md.
- Status: Đã kiểm ngoại tuyến. Chờ lượt thử tài khoản thật, âm thanh và thời điểm lỗi tải.

## 2026-12-22 — Bàn giao ZaLite v1.0.0 Windows x64 · Media M1–M6 (agent: Hải / Codex)
- Request: Dùng chung hành vi mở nội dung, giữ tính năng cũ và bản Win21 Safe.
- Context / root cause: Kho thiếu định danh, tệp dùng khóa khác, ảnh lỗi bật web, username đoán theo tên, kích thước khung phụ thuộc ảnh đến muộn. Kiểm tra chéo phát hiện thêm lỗi với GIF, lưu ghi âm, ảnh web và nguồn tải tệp.
- Changes: src/gui.rs, src/gui/{workspace,messages,doc_preview_ui,modals,worker}.rs và bộ thử cô lập PIN chỉ khi test. Đã cập nhật PROJECT_STATE.md, docs/verification/windows-shared-media.md và kiểm tra hoàn tác bản sao bằng target/hai-win21/ZaLite-1.0.0.patch.
- Verification: 40 ca mục tiêu, 624 thư viện đạt và 4 bỏ qua, 52 tích hợp đạt. Check thường, ui-preview, Clippy thường và git diff --check đạt. -D warnings còn vướng build.rs:132 như trước. AMD64 target/ZaLite-1.0.0/zalite.exe, SHA-256 828F1148B194A51A6A5A51BBB490F971F3406FB8F4B20AA4A8E70A1CA7A1C970.
- Status: Đã bàn giao cục bộ. Chờ kiểm tra clip thật, loa, DPI, mạng chậm, CPU và RAM khi bận. Không thay ứng dụng, đăng nhập, gọi, nhắn hay phát hành.

## 2026-12-22 — Commit and push ZaLite Windows 1.0.0 (agent: Hải / Codex)
- Request: Commit and push the tested Windows changes to GitHub.
- Context / root cause: The tracked branch and origin both started at 27cf68e. Keep the tested Windows milestones separate and leave unrelated G1/G2 drafts local.
- Changes: 9559555 captures Win21 stability work and eb3026d captures native media and the package version. Include QA reports and project state. Remove a private machine path from the planning notes.
- Verification: Compared the staged sources with both local snapshots. Checked changed paths, credential patterns and whitespace. The release binary and local profile data are excluded.
- Status: Prepared for a normal push to origin/fix/state-consistency-audit without tags or a GitHub release.
