# Kế hoạch thực thi và phân vai

Nguồn chuẩn: [spec](spec.md), [contracts](contracts.md). Trạng thái: kế hoạch;
chưa có thay đổi production cho business MVP. Nền mã `22748b8`, Rust1.100.1.

## 1. Phân vai và chuẩn bị

| Vai trò | Làm gì | Chuẩn bị/bàn giao | Quyền sửa |
| --- | --- | --- | --- |
| Chủ dự án | Tự đăng nhập, mô tả bug, xác nhận đúng kỳ vọng UI | Máy Windows/phiên quan sát thực sự kết nối được; tình huống và người nhận mẫu nếu sau này test gửi thật | Tài khoản do chủ dự án kiểm soát; không giao cookie/token cho agent. |
| Điều phối/tích hợp (tôi) | Giữ spec, khóa contract, chia task, tích hợp và review | Base SHA, git status, whitelist, fixture ownership, kết quả build | Chỉ điều phối viên sửa các điểm nối chung `src/gui.rs`, `src/gui/worker.rs`, `src/lib.rs`. |
| Phân tích REA/UX | Kiểm kê Zalo đúng version, quan sát flow, tách local/server | Evidence IDs, vị trí/hash, bảng trạng thái và unknown; không chuyển code/tài nguyên Zalo vào source | Research ngoài repo; spec và báo cáo bằng chứng. |
| Domain/storage | Validate/preview, bảo toàn dữ liệu, typed error | Contract đã khóa, fixture in-memory/temp, đường rollback | Quick-message/catalog/productivity domain trong whitelist. |
| UI/state | Loading/error/dirty/saved, recipient binding, editor revision | State machine và event contract có test | Các vùng business cụ thể trong GUI, không sửa renderer/theme toàn app. |
| QA/review | Tái hiện lỗi, failure injection, async interleaving, native acceptance | Bug ledger, fake clock, fixture giả, build/hash, bộ test hồi quy | Test/báo cáo; góp ý cho người sở hữu code thay vì sửa chồng cùng file. |

Đây là phân công cho triển khai; không phải tuyên bố các agent đã được khởi chạy.
Chỉ chạy song song sau khi B01/B02 khóa contract: domain có thể làm chuẩn bị
fixture độc lập; QA có thể tái hiện trên build nền. Các task cùng file hoặc phụ
thuộc output nhau luôn làm tuần tự. Nếu chỉ một agent, giữ các vai trò thành
các lượt riêng và gọi review là tự review, không giả làm review độc lập.

Trước code: xác định bug cụ thể; chốt tài khoản/profile dùng mẫu; có bản sao
dữ liệu thử; ghi commit/compiler/OS; đọc AGENTS, WORKLOG, standards tương ứng.
Không lấy logins/session của người dùng làm fixture. Login chưa cần cho domain tests.

## 2. Whitelist cấp file

### Tạo mới khi tới bước tương ứng

| File | Trách nhiệm |
| --- | --- |
| `src/business_contracts.rs` | DTO, scope, request metadata, lỗi an toàn, snapshot recipient/preview; không I/O. |
| `src/business_request_state.rs` | RequestTracker, deadline, pending mutation, revision/epoch guards; clock được inject. |
| `tests/business_async_regressions.rs` | Chuỗi callback đảo thứ tự, đổi owner, timeout/ACK muộn trên state boundary; không gọi Zalo. |
| `tests/quick_message_workflows.rs` | Validation/preview và dữ liệu mẫu; không dựng fake network thành bằng chứng gửi thật. |
| `tests/catalog_business_workflows.rs` | Catalog storage/image/query round-trip với fixture giả. |
| `tests/productivity_business_workflows.rs` | Note/reminder persistence, unit thời gian và rollback. |
| `docs/verification/business-mvp-manual.md` | Checklist native thực tế, build/hash/OS, kết quả và lỗi còn mở; không tick trước. |

### Sửa có giới hạn

| File hiện có | Chỉ được sửa |
| --- | --- |
| `src/lib.rs` | Export hai module business mới. |
| `src/quick_messages.rs` | Validate items/preview, bảo toàn dữ liệu tải lỗi, reuse image guards và tests liên quan. |
| `src/business_catalog.rs` | Chỗ có bug tái hiện trong CRUD/query/image; giữ Product/schema4/APIs hiện có, không đổi schema trong mốc này. |
| `src/productivity.rs` | Note/reminder error/persistence đúng scope và đơn vị; không refactor toàn bộ search/draft. |
| `src/gui.rs` | Business event/state, AppSettings revision/load-write guard, QuickMessageEditor revision, dispatch và business Dirty guard trước thoát hẳn; không sửa điều kiện QR/expiry/PIN/close-to-tray. |
| `src/gui/worker.rs` | Business command adapter, persist_app_settings atomic/ACK, request-bound image callback; auth/crypto/socket/call handlers giữ nguyên. |
| `src/gui/modals.rs` | Chỉ `render_quick_message_overview`, `render_quick_message_manager`, `render_quick_message_editor` và helper business mới nếu cần. |
| `src/gui/workspace.rs` | Chỉ popover business, chèn mẫu/sản phẩm vào composer, nhãn cục bộ; không viết lại chat renderer hay send transport. |
| `src/gui/productivity.rs` | Catalog form/request states, note/reminder UI, adapter gọi legacy domain; bảo toàn draft/quit flow. |
| `.github/workflows/windows-preview.yml` | Bổ sung các test business mới và báo cáo artifact; giữ contents:read, pin action, không bật Release. |
| `docs/FEATURE_STATUS_2026-11-29.md` | Ghi cập nhật có ngày và bằng chứng, không đổi unknown thành supported. |
| `.agents/WORKLOG.md` | Ghi thay đổi, test thực tế, giới hạn và task tiếp theo. |

### Không được sửa trong các task này

`src/session.rs`, `src/session_storage.rs`, `src/login.rs`, `src/qr.rs`,
`src/param_cipher.rs`, `src/crypto.rs`, `src/socket.rs`, `src/chat.rs`,
`src/endpoints.rs`, `src/text_transport.rs`, `src/photo_transport.rs`,
`src/account_manager.rs`, `src/app_lock.rs`, `src/single_instance.rs`,
`src/scheduler.rs`, `src/store.rs`, `src/updater.rs`, `src/gui/theme.rs`,
`src/gui/app_lock_ui.rs`, `src/gui/tray.rs`, `src/gui/background.rs`, `src/assets/**`,
`vendor/**`, `android/**`, `crates/ctdozlite-security/**`, `crates/ctdozlite-core/**`,
`Cargo.toml`, `Cargo.lock`, workflow phát hành, licensing files.

Được đọc và test các file này. Nếu tái hiện bug đòi sửa vùng cấm, ghi root cause,
mở một bước có whitelist/contract/ADR mới trước khi chạm mã. Không tự refactor
hoặc đổi dependency để làm test xanh. Không đụng thay đổi chưa commit của chủ dự án.

## 3. Các bước nguyên tử

Mỗi hàng tối đa3 file code/test. Spec, bug ledger và WORKLOG cập nhật theo bước
bằng chứng riêng; không lén sửa module ngoài danh sách. Mỗi bước phải compile,
test liên quan đạt và diff sạch trước khi sang bước phụ thuộc.

| Bước | Chủ trì/phụ thuộc | File chính xác | Việc làm | Kiểm chứng cần đạt |
| --- | --- | --- | --- | --- |
| B00 | Điều phối; đầu tiên | `docs/specs/business-mvp/spec.md`, `docs/specs/business-mvp/contracts.md`, `docs/specs/business-mvp/execution-plan.md` | Kiểm kê có thật; khóa MVP/guardrails/contracts và ghi unknown. | Đường dẫn hợp lệ, schema khớp mã nền; không tuyên bố bug runtime chưa tái hiện. |
| B01 | Domain; B00 | `src/business_contracts.rs`, `src/lib.rs` | Types, lỗi an toàn, scope, recipient/preview và unit thời gian; chưa nối UI. | `cargo check --locked --lib`; unit tests validate scope/ID/time không chứa secrets. |
| B02 | UI/state; B01 | `src/business_request_state.rs`, `src/lib.rs` | RequestTracker, fake-clock deadlines, pending ledger, revision/epoch. | Test callback đảo thứ tự, A→B→A, overflow, Busy, timeout/ACK muộn; không sleep thật. |
| B03 | QA; B02 | `tests/business_async_regressions.rs` | Đóng bộ test state boundary từ contract; có oracle trạng thái mong đợi độc lập. | `cargo test --locked --test business_async_regressions`; các chuỗi lỗi không clear form mới. |
| B04 | Điều phối; B03 | `src/gui.rs`, `src/gui/worker.rs`, `src/gui/productivity.rs` | Thêm Business command/reply và bridge legacy; owner/epoch/request guard trước apply. | Check library; tests worker nội bộ dùng fake storage chứng minh owner, terminal event cả lỗi; draft/quit cũ vẫn qua. |
| B05 | Storage; B04 | `src/gui/worker.rs`, `src/gui.rs` | Settings atomic/ACK, quick revision merge, không overwrite file parse lỗi; fault injection tại helper I/O. | Ghi lỗi giữ bytes cũ; theme snapshot cũ không đè mẫu mới; close settings/draft/PIN/Session hồi quy đạt. |
| B06 | Domain; B05 | `src/quick_messages.rs`, `tests/quick_message_workflows.rs` | Validate toàn item, preview immutable theo recipient; không silently truncate lúc persist. | Boundaries100/101, Unicode, duplicate shortcut, placeholder một lượt, ảnh sai/path traversal; chèn không phát command Send. |
| B07 | UI; B06 | `src/gui.rs`, `src/gui/modals.rs` | Quick editor loading/dirty/saving/saved/error, ACK và revision; hủy picker đúng state. | Test helper/UI-state có edit sau Save; đóng/mở editor và callback cũ; file lỗi có hiển thị thay vì mất dữ liệu. |
| B08 | UI; B07 | `src/gui/workspace.rs`, `tests/quick_message_workflows.rs` | Xem trước người nhận và chèn đúng draft; đổi thread/account thì yêu cầu xem lại. | State/preview tests + checklist native; không tự gửi, không xóa ảnh/attachment cũ do callback muộn. |
| B09 | Domain; B04 | `src/business_catalog.rs`, `tests/catalog_business_workflows.rs` | Tái hiện và sửa có chọn lọc catalog CRUD/image; giữ schema v4. | Save/edit/delete/reopen; SKU trùng; giá âm; 201 sản phẩm và tìm bản ngoài200; query literal, image quotas và ownership. |
| B10 | UI; B09 | `src/gui/productivity.rs`, `src/gui/worker.rs` | Catalog list/save/delete/picker có metadata; commit cũ không clear form mới; empty/error/retry. | Old-query response bị bỏ, owner đổi bị bỏ, duplicate click không thêm bản mới; không auto retry mutation timeout. |
| B11 | Domain; B04 | `src/productivity.rs`, `tests/productivity_business_workflows.rs` | Note/reminder validation và lỗi có kiểu tại boundary; giữ DB schema và đơn vị thời gian. | Đúng message/thread/account, note byte-bound, due seconds, quá khứ/now/future, rollback, reload giữ nhắc chưa claim. |
| B12 | UI; B11 | `src/gui/productivity.rs`, `src/gui/workspace.rs` | State note/reminder; hồi quy nhãn profile; Tick2s không nhanh hơn và không chạy trên UI disk. | Snapshot business không restore đè draft; nhắc chỉ cục bộ; labels/saved/reminder đúng target và restart. |
| B13 | QA/điều phối; B08+B10+B12 | `tests/business_async_regressions.rs`, `src/gui/worker.rs`, `src/gui.rs` | Bổ sung regression đúng bug đã tái hiện và fake integration boundary; test private đặt trong module, không export internals chỉ để test. | Full library + integration tests; worker file-write failure, canceled/closed channel, late events; không gọi mạng thật. |
| B14 | Điều phối; B13 | `.github/workflows/windows-preview.yml`, `docs/verification/business-mvp-manual.md` | Windows test/build artifact; checklist GUI trên máy có OpenGL và hồ sơ giả. | Test/build/--version + native GUI từng flow. Job xanh không đủ: đọc actual outcome, metadata và raw log. |
| B15 | QA; B14 | `docs/verification/business-mvp-manual.md` | Chủ dự án tự login khi cần, đối chiếu flow thực tế và ghi bugs; không tự gửi/thay settings Zalo. Đo hồi quy tài nguyên theo spec cũ. | Mỗi BIZ-ID có pass/fail/blocked, build/hash/máy/dữ liệu; gửi thật chỉ có bằng chứng khi được thực hiện trong phạm vi riêng. |
| B16 | Điều phối; B15 | `docs/FEATURE_STATUS_2026-11-29.md`, `docs/verification/business-mvp-manual.md`, `.agents/WORKLOG.md` | Review độc lập nếu có; tự review phải gọi đúng tên. Cập nhật trạng thái và bàn giao link artifact. | Không dấu pass giả, không secrets, không tài nguyên Zalo trong diff; các cổng chưa đạt vẫn mở, không tạo Release ổn định. |

**Luồng phụ thuộc:** B00→B01→B02→B03→B04; sau B04 có ba nhánh domain B05–08,
B09–10, B11–12. Chúng có thể chuẩn bị test song song nhưng GUI/worker là file
chung nên điều phối viên tích hợp tuần tự; B13 chỉ bắt đầu khi cả ba nhánh đạt.

## 4. Kế hoạch test và tự sửa

1. Ghi bug và expected output trước; tạo fixture/test làm hiện đúng lỗi. Không
   chỉ chụp cấu trúc implementation hoặc đếm hàng nghìn assert như hàng nghìn case.
2. Sửa nhóm1–3 file, chạy test module/target tương ứng. Chỉ red→green trong cùng
   bước; không đẩy nhánh đang gãy rồi gọi bước đó hoàn tất.
3. Đọc lại diff: scope, state owner, queue ordering, error handling, dữ liệu cũ,
   ảnh có còn người tham chiếu, callback nào có thể đến muộn. Không chỉ nhìn exit0.
4. Check output thực tế: row/file trước và sau, request/event IDs, hình chụp mẫu
   đã ẩn dữ liệu nếu UI. Lỗi thì giữ fixture, sửa nguyên nhân và chạy lại test đó.
5. Nếu cùng lỗi lặp lại sau hai lần sửa, dừng bước phụ thuộc để xem lại giả thuyết,
   contract và boundary; không bỏ test hoặc tăng timeout tùy tiện để pass.
6. Sau khi module đạt mới chạy full suite/lint theo repo. Ghi lint nền hiện có
   riêng: trước đây115 diagnostics ở base và candidate, không coi đã lint sạch.
7. Build preview từ đúng SHA. GUI runner cũ thiếu OpenGL2.0+, nên phải chuẩn bị
   máy có driver phù hợp hoặc giải pháp test renderer riêng đã review. Không
   đóng gói DLL đồ họa lạ vào app để che lỗi CI.

Lệnh chuẩn (dùng toolchain/dependency của môi trường phù hợp):

```text
cargo +1.100.1 test --locked --lib business_request_state
cargo +1.100.1 test --locked --lib quick_messages
cargo +1.100.1 test --locked --lib business_catalog
cargo +1.100.1 test --locked --lib productivity
cargo +1.100.1 test --locked --test business_async_regressions
cargo +1.100.1 test --locked --test quick_message_workflows
cargo +1.100.1 test --locked --test catalog_business_workflows
cargo +1.100.1 test --locked --test productivity_business_workflows
cargo +1.100.1 test --locked --lib
cargo +1.100.1 clippy --locked --lib -- -D warnings
cargo +1.100.1 build --locked --release --bin ctdozlite
```

Các test target mới chỉ chạy sau bước tạo file tương ứng. Format chỉ vùng sửa,
không tạo diff toàn bộ GUI. Benchmark dùng trước/sau cùng máy, config, profile và
thứ tự đảo; ưu tiên business đóng không phát sinh DB scan/wake mới, CRUD async
không làm nghẽn nhập tin. Chưa chốt con số RAM mới trước khi có baseline đo lại.

## 5. Ước lượng và rủi ro

Ước lượng công, không phải lịch hẹn: khảo sát/tái hiện1–2 ngày công; contract/state
và storage1–2; ba luồng business2–4; tích hợp/native test/báo cáo1–2. Tổng5–10
ngày công, cộng khoảng30% dự phòng. Task nhỏ thường1–4 giờ; task vượt nửa ngày
phải chia tiếp trước code. Không nhân tốc độ theo số agent vì nhiều điểm nối
phải tích hợp tuần tự. Thời gian chờ môi trường/login/bug chưa tái hiện ghi riêng.

Rủi ro mở: chưa có bug steps cụ thể; GUI Windows runner thiếu OpenGL; quyền/gói
Zalo ở tài khoản đối chiếu chưa biết; profile templates chưa riêng account;
notification bị crash sau claim có thể cần thiết kế durable hơn. Nếu đòi bảo đảm
giao nhắc đúng một lần qua crash thì cần tiểu mốc schema/ACK riêng trước, không
được suy từ claim/delete hiện có. Auto-reply và gửi nhiều người chưa có transport
contract đủ tin cậy nên chưa vào MVP.

Rollback: revert commit logic của bước nếu chưa đổi dữ liệu; giữ schema4 nên bản
cũ vẫn đọc DB. JSON trường revision mới phải được đọc mặc định0 và bỏ qua an toàn
bởi bản cũ; không cho hai phiên bản cùng sửa một profile. Giữ bản gốc settings
khi sửa lỗi; không rollback bằng xóa DB/đăng xuất tài khoản.
