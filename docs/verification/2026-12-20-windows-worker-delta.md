# ZaLite Windows — ghi tăng dần và gộp cache

Bản trước là `ZaLite-0.3.10-paging-tray` trong TIN. Hạng mục triển khai thuộc luồng lưu dữ liệu trong [thiết kế Windows](../specs/windows-performance/background-memory-design.md).

## Bản vá

- Sau khi worker đã xác nhận snapshot đầu, các đợt cập nhật ghép đúng hội thoại chuyển riêng các ID tin mới hoặc có thay đổi. Bộ ghép lấy ID cuối sau xác nhận gửi, giữ recall, reaction và trạng thái đọc. Trường hợp chuyển định danh hoặc cần hòa giải nhiều hội thoại vẫn đi qua snapshot đầy đủ.
- SQLite bỏ qua lệnh UPDATE khi nội dung và metadata lưu trữ giống hàng hiện có. Câu lệnh đã chuẩn bị được tái dùng trong transaction. Cache vẫn dùng định dạng trước và schema SQLite hiện hành.
- Worker xác nhận lịch sử sau commit SQLite. Cache khởi động là dữ liệu có thể dựng lại. Worker giữ snapshot cache mới nhất trong cửa sổ 900 ms, ghi khi hết giờ hoặc trước khi thoát và đổi tài khoản, bỏ khi xóa dữ liệu cục bộ. Lượt ghi cache khác có thể thay thế snapshot đã cũ.

## Đo trên hồ sơ thật

Chạy lần lượt hai EXE 64-bit trong TIN, mỗi lần từ một tiến trình mới với hồ sơ ZaLite đang dùng. Các giai đoạn dùng cùng thứ tự. Đo từ khi mở app, đánh dấu riêng lúc thấy tải bù, đổi qua lại giữa cùng hai hội thoại, rồi bấm X để theo dõi tối thiểu 120 giây trong khay. CPU chuẩn hóa theo 8 bộ xử lý logic. Working Set, Private Working Set và Private Bytes được báo riêng. Không ghi tên hội thoại hoặc nội dung tin.

Nguồn đo là các file CSV theo PID trong thư mục nghiên cứu. Chỉ báo kết quả tải bù hoặc đổi chat nếu thao tác đó đã diễn ra và được xác nhận trong lượt tương ứng.

## Kiểm thử và bản dựng

- 543 bài kiểm thử Windows đạt, 0 lỗi, 4 bỏ qua. Hai ca hồi quy xác minh SQLite không UPDATE hàng giống hệt và cache giữ snapshot mới nhất trong cùng cửa sổ thời gian.
- Lượt chờ phép đo trước vá đã hết thời gian khi bản `paging-tray` vẫn chạy. Bảng đo trước–sau cần được điền khi đã thu đủ hai lượt trên hồ sơ thật.

- Bản Release x64 trong TIN là `target/ZaLite-0.3.10-worker-delta/zalite.exe`, báo phiên bản `Zalite v0.3.10`. SHA-256 `47ED8AEC860AA66E938B8F565CBAA0B3A3E7E887D091B6F6A91A3A6A8705AAEF`.
