# Kiểm tra khóa PIN trên Windows

Trong Cài đặt → Quyền riêng tư, chọn **Đặt PIN**, nhập hai lần mã gồm 6–12 chữ số, chọn thời gian chờ rồi chọn **Lưu PIN và khóa**. Phím **Ctrl+L** khóa ngay. PIN hiện tại được yêu cầu khi đổi hoặc tắt khóa. Tùy chọn khóa khi rời ứng dụng nằm cạnh thời gian chờ.

| Phép thử | Kết quả quan sát |
| --- | --- |
| Lõi Rust | 6 bài đạt, gồm vector Argon2id trong RFC 9106, cú pháp PIN, salt, dữ liệu sai định dạng và giới hạn thời gian chờ |
| Thư viện ứng dụng Windows | 398 đạt, 2 bỏ qua sau khi thêm kiểm tra vòng lặp vẽ khi khóa. Hai bài dùng máy chủ giả localhost lỗi kết nối ở lần chạy hạn chế mạng đầu tiên. Hai lần chạy toàn bộ với localhost được phép đều đạt cả hai |
| Lưu bằng DPAPI Windows | Dữ liệu thử qua đặt, đổi, tắt, mở lại và nhập sai. Kho hỏng, dạng văn bản, quá lớn hoặc bị thay đổi khi đang dùng đều bị từ chối |
| Khung giao diện egui | Đã thử che ký tự, hủy nhập, tự khóa khi hết hạn và bỏ qua kết quả mở khóa đến sau lệnh khóa mới bằng các khung hình mô phỏng |
| Chạy tệp EXE debug | Ba trường hợp `--logout`, `--gui --logout` và `--tui --print-data-dir` đều thoát với mã 1, báo cần PIN và giữ nguyên tệp phiên giả trong thư mục thử riêng |
| Kiểm tra điểm vào chương trình | 5 bài tích hợp Windows đạt trên mã cuối, gồm lệnh đăng xuất khi bật PIN và lựa chọn thư mục dữ liệu |
| Ma trận bảo mật | 4 bài đạt với 1.024 đầu vào riêng biệt, gồm 256 địa chỉ phải từ chối gửi thông tin phiên, 256 đường dẫn ảnh không hợp lệ, 320 đầu vào danh mục và 192 trường hợp Unicode/lưu dữ liệu |
| Lõi dùng chung | Lõi PIN qua kiểm tra Clippy với cảnh báo được coi là lỗi, rồi biên dịch cho Android ARM64 và x86_64. Hai APK v15 chưa tích hợp màn hình PIN |

Đo bản debug đầu tiên với kho PIN giả trong 5,03 giây cho thấy CPU bằng 104,67% của một lõi. Hàm gửi lệnh cửa sổ của egui tự yêu cầu vẽ lại. Mỗi khung hình khóa lại gửi lệnh đổi tiêu đề, khiến ứng dụng liên tục tự đánh thức. Bản sửa chỉ gửi lệnh một lần khi vào trạng thái khóa. Bài hồi quy kiểm tra số lệnh đổi tiêu đề qua ba khung hình liên tiếp và thu được lần lượt 1, 0, 0.

Đo lại cùng kịch bản bằng [script đo màn hình khóa](../../scripts/measure-locked-windows.ps1) trên bản debug đã sửa, bộ đếm CPU của tiến trình không tăng trong 5,02 giây. Cửa sổ phản hồi ở cả hai lần đo. Working set lần lượt là 132.497.408 và 125.579.264 byte. Hai thư mục thử đều dùng 78.309 byte. Khoảng đo ngắn không chứng minh CPU luôn bằng 0. Chưa đo byte mạng của riêng tiến trình.

Khi mở ứng dụng, lịch sử có thể được nạp vào bộ nhớ trước khi nhập PIN. Tính năng này giới hạn việc xem giao diện. Mã hóa lịch sử, tệp đính kèm và sao lưu vẫn là các hạng mục riêng. Cần kiểm tra thủ công khay hệ thống, khi chuyển cửa sổ trong cuộc gọi và khi máy ngủ rồi mở lại. Chưa thử bằng tài khoản Zalo thật.

Chi tiết về kho PIN, thời gian chờ sau lần nhập sai và giới hạn bảo vệ nằm trong [quyết định thiết kế](../adr/0022-windows-app-pin.md).

Tệp Windows tối ưu cuối có 83.370.762 byte, SHA-256 `CEA997998A1335FBA0ABBFFCEFDF018DD9A4BC4D03C43E006B7DBCB8059AA0CC`. Với kho PIN thử và proxy localhost, cửa sổ phản hồi, CPU trung bình 3,43% của một lõi trong 20,017 giây, working set 108.109.824 byte, bộ nhớ riêng 44.974.080 byte, thư mục dữ liệu 78.309 byte. Lần mở thứ hai trên cùng thư mục thoát mã 0 và tiến trình đầu còn sống. Chưa đếm biểu tượng bằng mắt trong khay hệ thống. Cả ba phép thử dòng lệnh với chính tệp EXE tối ưu cũng đều báo cần PIN và giữ nguyên tệp phiên giả.
