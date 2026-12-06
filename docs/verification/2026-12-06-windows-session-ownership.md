# Windows giữ phiên khi yêu cầu cũ trả kết quả muộn

Khi tải hội thoại, nhận tin nền, gửi văn bản hoặc gửi sticker, một yêu cầu có thể nhận phản hồi hết hạn sau khi người dùng đã chuyển tài khoản hoặc đăng nhập lại. Trước bản sửa, cả bốn luồng đều có thể đánh dấu hết hạn vào tệp phiên đang dùng và đưa giao diện về QR.

Bản sửa đối chiếu tài khoản, bộ cookie của lần đăng nhập và khóa phiên trước khi ghi. Lệnh tạo QR đến muộn được bỏ qua nếu đã có phiên hoạt động. Khi chuyển tài khoản, việc thay tệp phiên và thay phiên trong bộ nhớ dùng chung một khóa để phản hồi hết hạn không thể chen vào giữa hai bước.

### Kiểm thử bằng dữ liệu tổng hợp

Trên Windows, `cargo test --locked --lib` chạy thành công với 399 bài đạt và 2 bài được cấu hình bỏ qua. Bài mới `stale_expiry_and_queued_qr_preserve_the_current_login` kiểm tra hai lần đăng nhập độc lập có cùng mã tài khoản và khóa, một yêu cầu dùng khóa cũ, một lệnh QR muộn và một phản hồi hết hạn đúng phiên. Ba trường hợp đầu giữ nguyên nội dung tệp đã bảo vệ. Trường hợp cuối ghi được trạng thái hết hạn, đọc lại được từ đĩa và cho phép tạo QR mới.

Đây là kiểm thử ứng xử phía client. Việc Zalo có chấp nhận phiên tài khoản thật sau khi thoát hẳn Windows vẫn chưa được xác nhận.

### Chạy bản release trên Windows

EXE 83.324.353 byte, SHA-256 `B0D62EC514FAD40BE419DD03CF8B69981B8B51596D4ECB70B9359D13C703F3B1`. Với hồ sơ tạm và proxy loopback, lệnh đóng cửa sổ của Windows ẩn cửa sổ chính. Khởi chạy lần hai đưa đúng cửa sổ cũ trở lại trong 166 ms. Nội dung tệp đánh dấu DPAPI giữ nguyên sau cả hai thao tác.

| Trạng thái | Thời gian mẫu | CPU (% một lõi) | Working set (byte) | Private bytes |
| --- | ---: | ---: | ---: | ---: |
| Ẩn sau khi đóng | 10,02 s | 1,25 | 116.961.280 | 54.173.696 |
| Hiện sau khi mở lại | 10,10 s | 12,69 | 99.373.056 | 59.830.272 |

Tệp dữ liệu trong hồ sơ thử chiếm tổng cộng 78.101 byte theo độ dài tệp. Chưa đo số byte mạng theo tiến trình. Đây là một lần đo với hồ sơ thử chưa đăng nhập.

### Đối chiếu kiểm thử tìm hội thoại Android

Gradle offline chạy 1.030 bài JVM cho từng biến thể fork và internal. Mỗi biến thể có 1.000 trường hợp tìm tên và nội dung tiếng Việt, kết hợp 5 tên, 5 trích đoạn, 5 cách viết tên, 4 khoảng trắng và 2 thứ tự từ. Mỗi trường hợp kiểm tra kết quả khớp và ba trường hợp thiếu từ hoặc thiếu trường dữ liệu. Cả hai báo cáo XML ghi 0 lỗi, 0 thất bại, 0 bỏ qua. Đây là cùng bộ dữ liệu chạy hai lần. APK v16 đã thử trên giả lập ở mốc trước, xem [báo cáo danh bạ](2026-12-04-android-directory.md).
