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

- [ ] BUG-01/02: mã đã vá, kiểm thử dữ liệu giả đạt. Còn xác nhận bình chọn trong nhóm Zalo thử.
- [ ] BUG-03/04: mã đã vá, kiểm thử layout giả đạt. Còn đo CPU, GPU và RAM trên hai bản Windows release cùng điều kiện.
- [ ] PC01-01/PC02-01: đã vá vùng vẽ khi tải bù và yêu cầu thumbnail ngoài vùng nhìn thấy. Còn benchmark đổi chat bằng EXE Release và xác nhận tài khoản thật.
- [ ] PC02-02/03/05/06: yêu cầu ảnh đã có đường phục hồi tự động và khóa xem trước chung. Còn xác nhận lại bằng tài khoản thật và đo đổi chat 30 lần trên Release.
- [ ] SYNC-02–06: cache thành viên, trạng thái đọc/ghim, ghi lịch sử và Kho đã có bản vá. Còn kiểm tra hai thiết bị và đo trước–sau.
- [ ] SYNC-07: tin gửi đã xác nhận được giữ khi làm mới trên Android. Còn kiểm trên APK và tài khoản thử.
- **Kiểm thử:** Windows đạt 538, lỗi 0, bỏ qua 3. Rust Android đạt 8 ca hội thoại gần đây và Java đạt 2 ca hòa giải tin trên máy phát triển.
- [ ] Android: nghiệm thu dữ liệu mẫu trước, sau đó kiểm thử tài khoản và thiết bị thật trong đợt riêng.

## QUY TẮC

- Một nhóm lỗi mỗi lượt QA/Coder, lưu nhánh gốc và ghi nguy cơ hồi quy trước khi vá.
- QA độc lập xuất phiếu. Coder bàn giao diff cục bộ và các bước kiểm thử.
- Chỉ chuyển một mục sang LOCKED khi các tiêu chí nghiệm thu tương ứng đã được kiểm chứng.
