# 0022 · Khóa màn hình ứng dụng Windows

Ngày 02/12/2026. Người dùng có thể đặt PIN trong Cài đặt → Quyền riêng tư, khóa ngay bằng Ctrl+L và chọn thời gian tự khóa. Đổi hoặc tắt PIN cần xác minh PIN hiện tại. Đóng cửa sổ để ẩn ứng dụng cũng kích hoạt khóa.

Lõi Rust kiểm tra 6–12 chữ số ASCII và lưu giá trị kiểm chứng Argon2id với salt ngẫu nhiên 16 byte, 19 MiB bộ nhớ, hai lượt và một làn. Tham số do mã chương trình ấn định. Quy tắc kiểm tra và định dạng bản ghi có thể dùng lại trên Android. Giao diện Android chưa tích hợp PIN.

Trên Windows, DPAPI bảo vệ bản ghi theo tài khoản hệ điều hành. Một luồng riêng giữ quyền ghi độc quyền, kiểm tra phiên bản trước khi thay đổi rồi đọc lại kết quả. Thử sai kích hoạt thời gian chờ tăng dần, tối đa năm phút. Thời hạn tồn tại sau khi mở lại ứng dụng. Bản ghi hỏng hoặc ở dạng văn bản khiến màn hình tiếp tục khóa.

Trong khi chờ xác minh, cửa sổ chính che nội dung. Kết quả mở khóa đến muộn bị bỏ qua nếu người dùng đã khóa lại. Ứng dụng chặn việc tạo thông báo mới khi khóa. Các thông báo hệ điều hành đã phát và các cuộc gọi đang chạy nằm ngoài phạm vi này.

PIN bảo vệ thao tác xem trong giao diện ứng dụng. Người có quyền truy cập cùng tài khoản Windows vẫn có thể đọc dữ liệu chat chưa mã hóa, thay thế chương trình hoặc xóa bản ghi PIN khi ứng dụng đã thoát. Việc chống chụp màn hình và mã hóa kho chat là các tính năng riêng.
