# Hội thoại ẩn và thông báo chưa đọc

## Hành vi

- Theo hướng dẫn Zalo, mã PIN gồm đúng bốn chữ số và dùng chung cho các hội thoại ẩn của cùng tài khoản. Chọn **Ẩn trò chuyện** lần đầu để đặt và xác nhận mã. Có thể đặt mã từ **Cài đặt → Quyền riêng tư** nếu đã có hội thoại ẩn từ phiên bản trước.
- Với cửa sổ rộng, nhập mã vào ô **Tìm kiếm** của trang Tin nhắn rồi nhấn Enter. Với cửa sổ hẹp, dùng nút **Hội thoại ẩn** cạnh tìm kiếm. Sau khi xác thực, danh sách chỉ hiện hội thoại ẩn. Nút **Ẩn lại**, Escape, mất tiêu điểm hoặc đổi tài khoản sẽ đóng danh sách và che hội thoại đang ẩn.
- Hội thoại đang khóa ẩn khỏi danh sách Tin nhắn, tìm kiếm thường và Danh bạ. Mã PIN được xác minh cục bộ, lưu dạng verifier có salt và giới hạn thử lại. Không gửi PIN vào API tìm số điện thoại hay máy chủ. Cơ chế này kiểm soát hiển thị trong Zalite.
- Bỏ ẩn dùng lệnh hiện có và chỉ xuất hiện khi đã mở khóa. Danh sách kế thừa cả trạng thái ẩn cục bộ lẫn trạng thái ẩn đã biết từ Zalo.
- Tin đến ở hội thoại đang hiển thị trong cửa sổ đang dùng sẽ không tạo badge, chuông hoặc thông báo hệ điều hành. Có thể gửi trạng thái đã xem theo cài đặt quyền riêng tư.
- Snapshot lúc mở ứng dụng, tải thêm lịch sử và đồng bộ điện thoại cập nhật nội dung cuộc trò chuyện nhưng không tạo tin chưa đọc. Chỉ những tin đến mới sau khi phiên hiện tại bắt đầu mới được tính. Tôn trọng mã tin đã đọc, tin gửi từ chính mình và các bản gửi lại.

## Kế hoạch thực hiện

1. `src/gui/incoming.rs`, `src/gui.rs`, `src/gui/worker.rs` phân biệt cập nhật realtime và snapshot. Dùng mốc bắt đầu phiên để loại bản phát lại. Dùng chung điều kiện đang xem để chặn badge và thông báo. Kiểm thử lịch sử, tin đến đang xem, cửa sổ nền và tin thật ở hội thoại khác bằng fixture.
2. `crates/ctdozlite-security/src/lib.rs` và `src/gui/hidden_chat.rs` bổ sung xác minh PIN bốn chữ số cho hội thoại ẩn. Giữ quy tắc của khóa ứng dụng. Giữ một tác vụ xác minh cùng lúc, ràng buộc kết quả với phiên tài khoản và chặn thử lại liên tục. Kiểm thử mã đúng, sai và định dạng.
3. `src/gui.rs`, `src/gui/workspace.rs`, `src/gui/modals.rs` nối luồng đặt PIN, tìm kiếm, danh sách ẩn và khóa lại. Dùng chung bộ lọc cho Danh bạ và Tin nhắn. Thử dữ liệu ẩn có từ bản cũ, màn hình hẹp và đi qua tài khoản khác.

[Hướng dẫn Ẩn trò chuyện của Zalo](https://help.zalo.me/huong-dan/chuyen-muc/nhan-tin-va-goi/nhan-tin/an-tro-chuyen/)
