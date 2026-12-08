# Mốc 1 — Tối ưu Zalite Windows

Ngày: 08/12/2026. Trạng thái: đang triển khai; chưa nghiệm thu Windows.
Nguồn yêu cầu: spec trong chat được chủ dự án yêu cầu thực hiện. Đây là nguồn
yêu cầu chính cho mốc này; kế hoạch, mã và bằng chứng phải dẫn lại ID bên dưới.

## Mục tiêu và phạm vi

Giảm tài nguyên dùng thừa của bản Rust/egui hiện có, giữ tính năng nhắn tin,
tiện ích và chất lượng hiển thị. Tối ưu Windows trước, thiết kế lại giao diện
ở mốc sau. Không thay transport, không bỏ tính năng để đạt số đo.

| ID | Yêu cầu và điều kiện đạt | Kiểm chứng |
| --- | --- | --- |
| PERF-01 | Giảm RAM/CPU nhàn rỗi, mục tiêu không cao hơn bản gốc trong cùng điều kiện. Không kết luận từ một lượt hoặc từ Linux. | Release Windows, hồ sơ trống, proxy không chuyển tiếp, 30s mở + 30s thu nhỏ, đảo thứ tự; so trước/sau và upstream. |
| PERF-02 | Không tăng hoạt động đĩa/mạng nền và không làm chậm rõ rệt khởi động/khôi phục. | Ghi số đo, hash binary, cấu hình, dữ liệu thử và giới hạn của công cụ; bổ sung phép đo nếu công cụ hiện tại chưa bao phủ. |
| PERF-03 | Tối ưu scheduler giữ tính đúng: poll và đọc danh sách không tạo DB/schema khi chưa dùng, queue rỗng không xin khóa ghi; tin đến hạn vẫn claim một lần. | Test scheduler và phép đo trước/sau cục bộ; kiểm tra Windows riêng. |
| LIFE-01 | Mặc định bấm X chạy nền. Có tùy chọn tiếng Việt bật/tắt, được lưu qua khởi động; cấu hình cũ mặc định bật. Tắt thì X thoát hẳn. | Test migration/serialization và quyết định đóng; native Windows probe cả hai chế độ. |
| LIFE-02 | Thoát từ khay luôn thoát. Mở lần hai khôi phục cửa sổ cũ, không có thêm phiên; đóng/mở không xóa phiên hay bản nháp. | Probe native với hồ sơ giả; kiểm thử hồi quy phiên. Không suy ra máy chủ chấp nhận phiên thật. |
| REG-01 | Giữ nhắn tin, bản nháp, lịch gửi, thông báo, khóa app, hiển thị tiếng Việt/icon; không I/O mới trên UI thread. | Test module liên quan; smoke Windows với dữ liệu giả trước nghiệm thu. |
| DELIVERY-01 | Theo yêu cầu bổ sung 09/12: có bản Windows x64 thử nghiệm tải từ Actions, build đúng commit, test library đạt, có SHA-256 và hướng dẫn Windows. Không tự tạo GitHub Release hoặc tuyên bố đã đạt hiệu năng. | Workflow Windows, artifact không hết hạn, metadata commit/hash; kết quả smoke native được ghi riêng. |

## Cổng hoàn tất

Mã/test đạt chỉ hoàn thành phần triển khai. Mốc còn mở cho đến khi PERF-01,
PERF-02 và các probe Windows có bằng chứng. Mỗi yêu cầu phải có trạng thái và
đường dẫn kết quả trong verification.md. Thất bại hoặc chưa đo phải ghi rõ.

Không dùng tài khoản Zalo thật khi chưa có đồng ý riêng. Không phát hành bộ cài,
không nhúng token/khóa ký. Chỉ xem xét công bố mã theo quyền đã cấp.

Ngoại lệ được chủ dự án yêu cầu ngày 09/12: cho tải bản EXE thử nghiệm qua
Actions để sử dụng/kiểm tra trên Windows. Không thay đổi cổng phát hành ổn định.

## Thay đổi spec

Thay đổi phạm vi/hành vi phải cập nhật tài liệu này trước mã, ghi lý do và ảnh
hưởng kiểm chứng. Không hạ ngưỡng để biến kết quả chưa đạt thành đạt.

08/12 — Làm rõ PERF-03 cho đường đọc danh sách: startup gọi hàm này trước poll,
nên chỉ tối ưu poll vẫn để lại thao tác khởi tạo bảng khi tính năng chưa dùng.
