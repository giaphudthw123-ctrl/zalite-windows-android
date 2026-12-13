# Thực thi, ranh giới file và review

Kế hoạch triển khai sau spec; runtime0.3.4 đã chốt tại3643cbb. Mỗi bước dự kiến
≤3file runtime/test. Các ghi
chép verification/WORKLOG đi kèm không được dùng để lén tăng phạm vi runtime.

## 1. File-level scope

| File | Trách nhiệm thay đổi |
|---|---|
| `src/gui/appearance.rs` (mới) | Neon settings, parse/normalize, paint glow tĩnh và unit tests |
| `src/gui/icons.rs` (mới) | Typed icon mapping, family riêng, centered painter/button |
| `src/gui/layout.rs` (mới) | Phân Rect/sidebar/header, đo ellipsis, giới hạn bubble; tests |
| `src/assets/fonts/lucide-map.json` (mới) | Manifest tên/codepoint theo font bundle để audit |
| `src/gui.rs` | Khai báo3module, field neon/settings editor, cache style; không sửa event loop |
| `src/gui/theme.rs` | Token Mocha, dedicated icon family, typography, legacy icon wrappers |
| `src/gui/workspace.rs` | Row/header/composer geometry, semantics icon và gọi callback hiện có |
| `src/gui/messages.rs` | Style bubble/metadata/wrap, thay icon text trong renderer; giữ BubbleAction |
| `src/gui/modals.rs` | Card neon trong Appearance, icon đúng nghĩa ở settings/contacts |
| `examples/compact-chat-preview.rs` | Fixture tùy chọn width/content/neon settings, vẫn offline |
| `docs/specs/minimal-cyberpunk-ui/*.md` | Living spec/contracts/plan và cập nhật quyết định |
| `docs/verification/2026-12-13-minimal-cyberpunk-ui.md` (khi triển khai) | Ảnh, measurements, rubric, lỗi còn mở |
| `.agents/WORKLOG.md` | Bằng chứng và trạng thái sau mỗi mục tiêu |

Không sửa: `src/chat.rs`, `src/session.rs`, `src/socket.rs`, `src/store.rs`,
`src/crypto.rs`, `src/param_cipher.rs`, `src/endpoints.rs`, `src/gui/incoming.rs`,
`src/gui/media_cache.rs`, `src/gui/app_lock_ui.rs`, `crates/`, `android/`,
`src/assets/fonts/*.ttf`. `worker.rs` giữ nguyên; dùng SaveAppSettings lỗi có sẵn.
Không sửa Cargo/lock, packaging/release workflow ở mốc UI. Bump version và giao
hàng sau nghiệm thu là bước riêng, ghi phạm vi trước. Không refactor toàn module.

## 2. Atomic steps

| Bước | File (≤3) | Công việc và điều kiện qua |
|---|---|---|
| A00 |3file spec | Root chốt scope/contract; reviewer độc lập tìm thiếu sót, sửa spec trước code |
| A01 |appearance.rs,gui.rs | Type/default/adapter/editor state; test JSON cũ, neon lỗi chỉ fallback neon, HEX/RGB/brightness; cargo test --locked --lib appearance |
| A02 |icons.rs,lucide-map.json,gui.rs | Cmap manifest và module typed; test coverage/aliases; lập atlas semantic; cargo check --locked --lib |
| A03 |theme.rs,icons.rs | Đăng ký family riêng; sửa wrapper legacy và token/font; kiểm tra dấu Việt, icon không mượn PUA của font khác |
| A03b |examples/compact-chat-preview.rs | Atlas icon từ manifest qua dedicated font; ảnh có semantic label, reviewer đối chiếu hình với chức năng; không worker mạng |
| A04 |layout.rs,gui.rs | Pure geometry/galley helpers; tests rect disjoint/contained/zero/narrow/DPI; cargo test --locked --lib layout |
| A05 |workspace.rs,layout.rs | Sidebar row elide theo width, trailing reserve; screenshot dài/emoji/badge999/resize; không thay sort/unread |
| A06 |workspace.rs,icons.rs | Header action strip/Zavi pill/overflow menu; callback cũ; không overlap ở drawer/narrow |
| A07 |workspace.rs,appearance.rs | Floating composer/tool groups/send/focus; IME/1–5dòng/reply+file, không feedback height, action cũ vẫn tới |
| A08 |messages.rs,theme.rs | Bubble70%, text tối trên mauve, corners/spacing/metadata; long URL/quote/file/reactions/selection không overflow; grouping rule cũ không đổi |
| A09 |modals.rs,appearance.rs | Neon controls và icon settings/contacts; preview/validation/Apply đúng1lệnh/reset-cancel/light-mode; không save theo frame |
| A10 |workspace.rs,messages.rs,modals.rs | Chuyển các icon mixed-text còn lại trong3file UI sang icon component; grep phát hiện PUA/RichText còn sót, audit chức năng |
| A10b |gui.rs,theme.rs,icons.rs | Audit chrome/shell và wrapper; chuyển mixed icon/text trong shell, kiểm tra font fallback; ghi rõ màn phụ ngoài MVP còn legacy nếu có, không tuyên bố toàn app đã chuyển |
| A11 |example,verification doc | Fixture long strings/empty/error/neon modes; full library tests và so Clippy baseline; capture nhiều kích thước |
| A12 |verification doc,WORKLOG | Reviewer độc lập2vòng, sửa từng nhóm≤3file rồi retest affected; ghi score thật và lỗi còn mở |

Sau từng bước: xem git diff, kiểm tra ngoài scope, chạy check/test có ý nghĩa,
sửa lỗi trước bước phụ thuộc kế tiếp. Không chấp nhận TODO placeholder/hàm stub.
Nếu phát hiện lỗi nghiệp vụ có sẵn: ghi reproduction riêng, không lén sửa trong
PR UI. Chủ trì giữ hợp đồng; reviewer không sửa file implementation để giữ độc lập.
Ước lượng sơ bộ4–7ngày công gồm25%buffer; phụ thuộc Windows thật/DPI có thể dài hơn,
không cam kết thời gian dựa trên build runner không có OpenGL.

## 3. Chủ trì và review độc lập

- Root: sở hữu spec/contracts, triển khai tuần tự, kiểm tra diff/tests và tổng hợp
  bằng chứng; không tự cho điểm thay reviewer.
- `ui_independent_review`: audit spec trước code; khi có ảnh/app, review độc lập
  theo rubric bên dưới. Không yêu cầu reviewer nâng điểm để đạt10/10.
- Người dùng: xác nhận gu từ ảnh đã gửi và tùy chọn neon đã trả lời; tài khoản
  thật chỉ do người dùng đăng nhập nếu sau này cần quan sát, không agent gửi tin.

Rubric10điểm: dễ đọc/phân cấp2; không overlap/clipping2; icon đúng nghĩa1.5;
spacing/alignment1.5; màu/tương phản/neon tiết chế1.5; responsive/focus/error1.5.
Hai vòng: V1 sau geometry/icons; V2 sau fixes+regression đầy đủ. Mỗi vòng ghi
viewport/DPI, ảnh, điểm từng mục, lỗi và bằng chứng fix. Không dùng cùng ảnh
để tuyên bố kiểm tra nhiềuDPI.10/10 là mục tiêu thẩm mỹ, không kết quả định trước.
Điều kiện merge: không còn lỗi blocker overlap/mấtaction/icon sai/chữ khó đọc;
review mục tiêu≥9, không coi điểm đủ thay thế test. Nếu chưa đạt thì tiếp tục
sửa hoặc ghi rõ hạn chế, không báo hoàn tất giả.

## 4. Verification matrix và Definition of Done

- Tự động: lib tests, helper rect tests, settings load/roundtrip/validation,
  contrast>=4.5:1 cho body và>=3:1 cho focus/icon thiết yếu; kiểm tra font atlas.
- Native offline: sidebar dài, chat nhóm/cá nhân, Zavi hẹp/rộng, drawer, reply,
  attachments,5dòng/IME/emoji, long URL/file/quote/media/reaction, error/empty.
- Neon off/default/max/custom RGB: không ảnh hưởng text contrast/action,
  không sinh wakeup định kỳ, không giữ texture/mesh theo số message tích lũy.
- Regression0.3.3: burst1000giữ count/order, frame p50/p95 cùngfixture/máy; báo
  min5lượt và sai số; không tăng polling hoặc vô hiệu budget/caches cũ.
- Windows thật100/125/150/200% nếu có: đo và chụp từng mức. Cloud Linux không
  thay thế acceptance này; runner thiếuOpenGL ghi not verified/failure rõ.
- Handoff: source/spec/review report + ảnh có nội dung giả. Khi build giao app:
  preview riêng, ZIPzalite.exe+BUILD_INFO+SHA256; không ghi đè0.3.3 hoặc phát hành
  stable chỉ vì UI đẹp. Không đụng session/db/thông tin riêng của người dùng.

## 5. Kết quả review spec A00

Reviewer `ui_independent_review` đã đọc độc lập hai lượt. Đã sửa: HeaderMetrics
và enum4mode thay booleans; căn icon theo mesh_bounds và parent clip; adapter
clamp brightness trướcu8 và fallback riêng neon; draft/last_committed+Apply
thay dựa drag_stopped của picker; A10b bao gồm shell/chrome; adapter pub(super)
để serde parent gọi được. Reviewer xác nhận không còn blocker hành vi/spec
sau các chỉnh sửa này. Đây là review tài liệu, chưa có điểm UI hay xác nhận
implementation chạy được. V1/V2 cho ảnh và ứng dụng vẫn là nghiệm thu tương lai.

## 6. Trạng thái thực thi13/12/2026

A01–A12 đã có implementation và bằng chứng trong
[verification](../../verification/2026-12-13-minimal-cyberpunk-ui.md).
Root library424passed/3ignored, Clippy113diagnostic có sẵn (0thêm),
review độc lập V1/V2/V3=8.0/8.8/9.1. Các gate WindowsDPI/keyboard đầy đủ và
matched whole-app performance vẫn mở, không ghi passed. A13 dùng source3643cbb trên Windows run49105735477; 429test qua/3bỏ qua, version/build đạt; artifact/hash/PE đã xác minh.
GUI probe chưa đạt vì runner thiếu OpenGL2.0+; xem báo cáo.
Run49079543433 cho source trước đó không được giao.
