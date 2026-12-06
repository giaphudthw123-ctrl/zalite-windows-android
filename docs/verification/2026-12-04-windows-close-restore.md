# Đóng cửa sổ và mở lại Zalite trên Windows

Người dùng báo rằng sau khi bấm X, lần mở tiếp theo yêu cầu quét QR. Có ba điều cần kiểm tra riêng: tiến trình còn chạy sau khi đóng cửa sổ, lần mở thứ hai đưa đúng cửa sổ cũ trở lại, và phiên đã lưu vẫn dùng được.

Đính chính ngày 06/12: kịch bản ban đầu dùng MainWindowHandle và đã chọn nhầm lớp Winit Thread Event Target. Hết hạn chờ 20 giây ở phép thử này không chứng minh cửa sổ giao diện bị lỗi. Kịch bản đã sửa lọc đúng PID, lớp Window Class, tiêu đề ctdozlite-next và trạng thái hiển thị trước khi gửi WM_CLOSE.

Ứng dụng trước đây lấy cửa sổ đang hoạt động trên luồng giao diện. Bản sửa lấy trực tiếp định danh cửa sổ chính từ eframe khi tạo giao diện và kiểm tra cửa sổ còn thuộc tiến trình hiện tại trước khi gọi hiển thị.

[Kịch bản thử trên Windows](../../scripts/test-windows-close-restore.ps1) tạo một thư mục mới, sử dụng tệp đánh dấu được DPAPI bảo vệ và đặt proxy về localhost. Bài thử gọi lệnh đóng của hệ điều hành, kiểm tra cùng cửa sổ được hiện trở lại, đối chiếu tệp và chỉ kết thúc tiến trình do chính nó tạo. Tệp đánh dấu không chứa thông tin đăng nhập hợp lệ. Bài kiểm thử thư viện riêng tạo một phiên với tài khoản giả, lưu qua DPAPI rồi dùng một Session mới đọc lại.

Chưa kiểm chứng bằng cú bấm chuột trên nút X tự vẽ, quan sát số biểu tượng trong khay hoặc xác nhận một tài khoản thật còn được máy chủ chấp nhận. Hai luồng đóng (nút X tự vẽ và yêu cầu đóng từ Windows) cùng gọi hàm ẩn cửa sổ. Không dùng tài khoản thật trong các phép thử này.


Ngày 06/12, bản release mở lại cùng cửa sổ sau 142 ms. Tệp đánh dấu được bảo vệ giữ nguyên, cửa sổ vẫn phản hồi sau 10,01 giây. Working set là 114.606.080 byte, bộ nhớ riêng 62.689.280 byte, CPU 2,50% của một lõi và thư mục thử 78.101 byte. Chưa đo byte mạng. Bản debug trước thay đổi (6CEA0112…) cũng qua cùng phép thử sau 174 ms. Không dùng hai phép đo khác cấu hình build này để kết luận cải thiện tốc độ. Bộ kiểm thử Windows đạt 398 bài, bỏ qua 2 bài. Tệp EXE mới có 83.369.273 byte, SHA-256 D0DBCBAEE8F69582C6DF131DC642C139A0D1876AD964A916CD6914911E48D94D.
