# Zalite0.3.5 — input, profile and appearance reliability

Living spec13/12/2026. Continues timeline-fix.md and implements additional user
reports; no release until source-matched verification and artifact checks.

## Research decisions

- Apply repository research-before-build/search-first and verification-loop.
  ECC4adeee6732a12d1540f49a4d50a38ce8c97f9a53, MIT; project skills only.
- Official UniKey source https://www.unikey.org/source.html is GPL. Use independently
  licensed bamboo-core=0.7.0 MIT (VCS7421ff1add1ac1ce1b8aed18487363e02bd6cfae),
  default-features=false; no UniKey source, system hook or global keyboard capture.
  vi0.8.0 MIT spike converted async incorrectly; uvie3.1.8 adds cbindgen/build.rs.
- Profile protocol corroborated by MIT zca-js2.4.0 commit7d514b9c1b761521d5763a391858efe64b291430,
  fetchAccountInfo/updateProfile/getBizAccount.ts. Zalux83b1996 corroborates only;
  no GPL code reuse. Existing Session encryption/signing/allowlist remains required.

## Scope and atomic steps

1. Existing timeline patch: layout.rs/messages.rs/workspace.rs + preview gui.rs,
   timeline-fix.md. Tests432Linux passed/3ignored; native and Windows still pending.
2. theme.rs/appearance.rs: ordinary strong/button foreground contrast in dark/light;
   selected RGB affects active/focus/search and static bubble/composer outline.
   gui.rs caches style application only when appearance changes. No timer/blur.
3. gui.rs/modals.rs/workspace.rs: actual avatar launcher Rect + popup Rect outside
   click check, not parent hovered; valid clicks top/center/bottom, Escape/outside.
4. workspace.rs/quick_messages.rs: Tab takes FIRST suggestion, Enter current one,
   only focused composer/not composing; insertion only, never auto-send. Empty
   list does not intercept Tab. Hint text documents both.
5. gui.rs/worker.rs/quick_messages.rs: clipboard image→worker→validated managed
   image copy for quick-message editor; no download/upload prerequisite. Bounded
   dimensions/bytes, request ID guard, owner/path validation and inline errors.
6. New vietnamese_input.rs + gui/keyboard.rs pure adapter; lib.rs/gui.rs exports;
   Cargo files pinned dependency + compatible license notice. Root owns Cargo.
7. gui.rs/workspace.rs/modals.rs: VI·Telex/EN indicator beside composer tools,
   toggle button/shortcut (defaultCtrl+Shift+Space), configurable in Settings;
   serde field fallback, existing worker settings persistence. App-local only.
8. New profile.rs + lib.rs; worker.rs/gui.rs typed commands/events with owner and
   request guards; modals.rs editor name/DOB/gender loading/error/save/retry.
   Protocol evidence in re-notes/2026-12-13-profile-update.md, fixture-only tests.
9. Full tests, Clippy comparison, native screenshot/click tests, independent review;
   actual Windows build/probes/zip hashes before prerelease, README/CAI_DAT/WORKLOG.

No wholesale refactor, socket/crypto/DB/session schema/Android changes. Worker
scope limited to clipboard import and explicit profile reads/saves; hosts still
come from endpoints/session domains. Never use a real account in tests.

## Telex contract

`InputSource::{Keyboard,Paste,Ime,Restore}`; `TelexState::insert(&mut self,
text:&mut String,cursor:usize,input:&str,source:InputSource)->usize` returns new
Unicode-scalar cursor. `invalidate()` clears only active token state. One composer
engine, Config.extended_onsets=false; full-text tracking disabled. Bound raw token
history; commit before inserting literal punctuation/space so boundaries never
remove prior text. Handle committed delta, very long tokens, selection/backspace,
cursor movement, undo/redo and existing Unicode text. Retain current raw token for
restoring literal email at@; URL/slash/code bypass. Paste/OS IME text stays literal.

`ComposerTelexBuffer` implements egui TextBuffer, overriding insert_text_at and
replace_with for exact Unicode cursor and undo. Ignore empty selection deletion.
Root integrates only composer, excludes modal fields and pending OS IME commit.
Default VI·Telex on, explicit EN toggle; English ambiguity is documented, no claim
of perfect language or external UniKey-hook autodetection. No sending on IME keys.

## Profile contract

`ProfileDraft {name:String,birthday:String,gender:Option<u8>}`;
`EditableSelfProfile {owner_uid,name,birthday:Option<NaiveDate>,gender:Option<u8>,
private business preservation snapshot}`; validated payload separate type.
`validate_profile_draft(draft,today)->Result<ValidatedProfileUpdate,String>` accepts
DD/MM/YYYY or ISO, real/leap/not future date, no fabricated DOB/age rule; nonblank
Unicode name without fabricated server whitelist. Missing gender requires user choice.
`fetch_editable_self(&Session)->anyhow::Result<EditableSelfProfile>` timeout25s;
`update_self(&Session,&snapshot,&draft)->anyhow::Result<()>` timeout20s.

Read me-v2 and get-bizacc first; preserve all business fields including cate and
unknown keys. Missing/uncertain business data blocks writing. Write profile/update
once via Session.post_form+encoded_params, no transport failover replay. profile
and biz are JSON strings, languagevi. Same-owner guard; only server code0 ACK means
saved. Refetch failure after ACK is reported as saved-but-refresh-failed, not resend.
UI retains draft on failure and ignores stale account/request results. No automatic
actual account changes. Server governs real profile names; an app-only alias is
separate and must not be advertised as bypassing Zalo server policy.

## Appearance and verification

Strong text must resolve to readable foreground on Surface0 in both themes. Raw
RGB may be corrected for contrast in control accents; keep bubble body/text contrast.
Neon on: visible static edge plus restrained halo; brightness changes edge/halo;
zero/off removes neon edge/halo but retains accessible normal focus indication.
Light mode keeps a normal thin outline, no dark halo artifact. Apply/Cancel stay
preview/commit semantics, no save per-frame/slider tick.

Tests: real egui rectangles/galleys and event clicks, not screenshots alone; real
Unicode insertion+undo/paste/IME/URL/cursor fixtures; profile payload/error/business
preservation fixtures; clipboard bounds/stale requests. Test each coherent group,
review diff, fix actual failures and recheck before moving on. Report GUI/DPI and
Windows CPU/RAM/account acceptance separately; don't force10/10 or infer target
acceptance from green build.

## Tên riêng trong Zalite

Trong **Hồ sơ của tôi**, có thể đặt tên riêng tối đa 80 ký tự Unicode cho mỗi
tài khoản, hoặc để trống để hiện tên Zalo. Tên riêng lưu qua cấu hình hiện có
và xuất hiện trên thanh tiêu đề, avatar và menu tài khoản. Trường này độc lập
với tên gửi lên máy chủ. Đổi phiên hủy các yêu cầu giao diện đang chờ, kể cả
khi phiên mới có cùng UID.

Clipboard dùng lại bộ đọc PNG/DIB và ảnh sao chép từ Explorer. Mẫu lưu ảnh
riêng trong thư mục dữ liệu ứng dụng sau bước kiểm tra định dạng/dung lượng.
