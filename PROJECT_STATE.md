# PROJECT_STATE

- **Ứng dụng:** ZaLite, ứng dụng Zalo nhẹ trên Windows và Android.
- **Mốc Windows:** `v0.3.10-windows-preview.2` (`ab8d7bb`), nhánh vá cục bộ `fix/chat-stability-0310`.
- **Windows:** Rust, egui/eframe, worker Tokio và SQLite. `src/gui/` xử lý hiển thị và tương tác. `src/chat.rs` và `src/poll.rs` xử lý tin nhắn và bình chọn.
- **Android:** Java, JNI và Rust. `android/app/` xử lý màn hình và vòng đời, `android/native/` nối ứng dụng với Rust.

## LOCKED

- [x] Giao diện Mocha, theme, cài đặt, font và bố cục ngoài phần hành vi lỗi được nêu trong phiếu QA.
- [x] Đăng nhập, khóa PIN, lưu phiên, mã hóa, cập nhật, thông báo và cơ chế đồng bộ.
- [x] Schema lịch sử, giao thức gửi tin/ảnh, giải mã media và giới hạn cache hiện hành.

## ĐANG XỬ LÝ

- [ ] Windows 22/12 · **ZaLite v1.0.0 x64** tại `target/ZaLite-1.0.0/zalite.exe`. SHA-256 `828F1148B194A51A6A5A51BBB490F971F3406FB8F4B20AA4A8E70A1CA7A1C970`. [Video V1–V4](docs/verification/windows-native-video.md) và [media M1–M6](docs/verification/windows-shared-media.md) đã kiểm ngoại tuyến. Đạt 624 ca thư viện, bỏ qua 4 và đạt 52 tích hợp. Check và Clippy thường đạt. Clippy nghiêm ngặt còn cảnh báo cũ ở build.rs dòng 132. Cần xác nhận trên máy thật với cùng video, âm thanh, tải dồn, RAM và DPI. Giữ riêng bản thử video và Win21 Safe.

- [ ] Windows 21/12 · [Win21 Safe: đổi nhóm và lưu lịch sử](docs/verification/2026-12-21-win21-safe.md). Đạt 598 ca thư viện, bỏ qua 4, đạt 19 ca tích hợp. Hai bài kiểm thử SQLite đã đóng kết nối trước khi dọn thư mục. Còn kiểm chứng bằng tài khoản thử và đo tải thật.
- [ ] Windows 21/12 · [Cloud, đổi nhóm và ảnh](docs/verification/2026-12-21-cloud-switch.md). Đã kiểm tra khung hình egui và SQLite giả. Còn xác nhận ở DPI thật và khi đồng bộ về muộn. [Bản đo hàng đợi](docs/verification/2026-12-21-rush-probe.md) tách riêng theo [kế hoạch của Lộc](docs/superpowers/plans/2026-12-21-zalite-rush-hour.md).
- [ ] BUG-01/02: mã đã vá, kiểm thử dữ liệu giả đạt. Còn xác nhận bình chọn trong nhóm Zalo thử.
- [ ] BUG-03/04: mã đã vá, kiểm thử layout giả đạt. Còn đo CPU, GPU và RAM trên hai bản Windows release cùng điều kiện.
- [ ] PC01-01/PC02-01: đã vá vùng vẽ khi tải bù và yêu cầu thumbnail ngoài vùng nhìn thấy. Còn benchmark đổi chat bằng EXE Release và xác nhận tài khoản thật.
- [ ] PC02-02/03/05/06: yêu cầu ảnh đã có đường phục hồi tự động và khóa xem trước chung. Còn xác nhận lại bằng tài khoản thật và đo đổi chat 30 lần trên Release.
- [ ] SYNC-02–06: cache thành viên, trạng thái đọc/ghim, ghi lịch sử và Kho đã có bản vá. Còn kiểm tra hai thiết bị và đo trước–sau.
- [ ] SYNC-07: tin gửi đã xác nhận được giữ khi làm mới trên Android. Còn kiểm trên APK và tài khoản thử.
- [ ] RAM Windows: tin mới ghi theo hội thoại bị cập nhật sau snapshot đầu. Ca 32.000 tin giảm 58,5 MiB Private Bytes lúc chuẩn bị ghi. Còn nghiệm thu RAM toàn app trong khay.
- [ ] RAM Windows: đã có Release phân trang và nhả lịch sử qua xác nhận SQLite. Đo hai phút trong khay trên hồ sơ thật đạt khoảng 3,10% RAM riêng, Private Bytes giảm 86,63 MiB và Working Set tăng. Còn đo lại đồng điều kiện khởi động.
- [ ] Windows G3 thử nghiệm trong `target/ZaLite-0.3.10-g3-hai/zalite.exe`. Sau mốc lưu đầu, 30 lần gửi mô phỏng có ID ổn định giảm từ 30 lần chụp toàn bộ lịch sử xuống 0. Đã kiểm tra nháp, ghi theo hàng, reaction, phân trang và danh mục WebSocket. Còn đo RAM/CPU khi dùng thật, độ trễ khung đầu và nháp khi đóng app. Xem [bảng QA 14 mục](docs/verification/2026-12-20-g3-qa.md).
- **Kiểm thử:** Thư viện Windows G3 đạt 563, lỗi 0, bỏ qua 4. Rust Android đạt 8 ca hội thoại gần đây và Java đạt 2 ca hòa giải tin trên máy phát triển ở đợt trước.
- [ ] Android: nghiệm thu dữ liệu mẫu trước, sau đó kiểm thử tài khoản và thiết bị thật trong đợt riêng.

## QUY TẮC

- Một nhóm lỗi mỗi lượt QA/Coder, lưu nhánh gốc và ghi nguy cơ hồi quy trước khi vá.
- QA độc lập xuất phiếu. Coder bàn giao diff cục bộ và các bước kiểm thử.
- Chỉ chuyển một mục sang LOCKED khi các tiêu chí nghiệm thu tương ứng đã được kiểm chứng.
