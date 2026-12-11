# Zalite Business cục bộ — MVP Windows

Ngày: 11/12/2026. Trạng thái: kế hoạch triển khai, chưa nghiệm thu tính năng mới.
Nguồn chuẩn: tài liệu này; [contracts](contracts.md) và [kế hoạch thực thi](execution-plan.md)
phải cập nhật cùng nhau trước khi đổi phạm vi. Nền mã kiểm kê: `22748b8`.

## Người dùng và bài toán

Người dùng Windows cần trả lời khách hàng nhanh, chuẩn bị nội dung sản phẩm và
ghi nhớ việc chăm sóc ngay trong ứng dụng chat, với ít tài nguyên và trạng thái
lưu/gửi dễ hiểu. Nâng độ tin cậy của tính năng đã có trước khi bổ sung tự động hóa.

REA dùng để nghiên cứu hành vi/phân tách thành phần của Zalo; không phải dependency
của app. Bộ cài chính thức 26.12.10 đã được lấy để phân tích tĩnh, chưa chạy hoặc
đăng nhập. [Kiểm kê và giới hạn](../../verification/2026-12-11-zalo-pc-static-inventory.md).

## Quyết định phạm vi MVP

| ID | Bắt buộc | Điều kiện đạt |
| --- | --- | --- |
| BIZ-01 | Tin nhắn nhanh: tạo/sửa/xóa/tìm/nhóm, `/`, biến tên/giờ/ngày, ảnh và xem trước | Lưu được qua restart; báo lưu sau ACK ghi; dữ liệu lỗi không bị ghi đè âm thầm. Chèn đúng hội thoại hiện tại, không tự gửi. |
| BIZ-02 | Catalog riêng: CRUD, SKU, giá VND, mô tả, biến thể, ghi chú tồn kho, ảnh, tìm và chèn vào composer | Không mất form khi lỗi hoặc callback cũ; không sửa sản phẩm nhầm; ảnh có giới hạn và thuộc account hiện tại. |
| BIZ-03 | Công cụ chăm sóc sẵn có: nhãn hội thoại, ghi chú trên tin đã lưu, nhắc hẹn mở lại đúng tin | Bền qua restart, đúng scope: nhãn theo profile, ghi chú/nhắc theo account/thread/message; nhắc hẹn chỉ thông báo cục bộ. |
| BIZ-04 | Loading/empty/error/saved, hủy, timeout và chống callback muộn | Account epoch + request ID + revision phải khớp; đổi màn hình/account không ghi vào state mới. Không giữ spinner vô hạn. |
| BIZ-05 | Giữ trải nghiệm nhẹ và đường gửi hiện có | Không I/O trên UI, không thêm polling nhanh, không tự mở dịch vụ/cổng; giữ draft, session, lock, single-instance và image budgets. |
| BIZ-06 | Bằng chứng theo bước và bản thử nghiệm Windows | Test thật module liên quan, lỗi tái hiện trước sửa, diff review, artifact/hash/probe; GUI và hiệu năng có cổng riêng. |

Phân biệt rõ:

- **Cục bộ**: mẫu tin/catalog/ghi chú/nhắc hẹn trên máy. Không cần biến tài khoản thành Business.
- **Phụ thuộc Zalo**: Catalog chính thức, nhãn/quyền/gói và hạn mức server. Chỉ đánh dấu hỗ trợ khi có API/quyền và bằng chứng thực tế.
- Không lấy mức 200 kết quả truy vấn catalog cục bộ làm quota sản phẩm hoặc quyền Catalog Max hiện hành.

Giữ giới hạn kỹ thuật hiện có trong MVP: 100 mẫu, 5.000 Unicode scalar/body,
group 40 ký tự; ảnh mẫu tối đa 20 MiB/25 triệu pixel; ảnh sản phẩm 10 MiB/16 triệu
pixel và thư viện sản phẩm 200 MiB theo account. Đây là giới hạn app, không phải
quyền lợi gói Zalo. Tăng giới hạn phải có spec và đo bộ nhớ riêng.

## Sau MVP

Trả lời tự động/vắng mặt, gửi nhiều người, hồ sơ kinh doanh công khai, đồng bộ
Catalog Zalo, ghi chú cấp khách hàng mới, nhiều nhóm ghim, thống kê bán hàng,
import/export/backup mã hóa đầy đủ và Android UI tương đương là mốc sau.
Không gộp các phần đó vào việc sửa độ tin cậy hiện tại. API hiện có hoặc tên
endpoint trong binary không đủ để công bố hỗ trợ tính năng server.

## Hiện trạng đã đọc từ mã

| Thành phần | Đã có | Khoảng trống cần kiểm chứng |
| --- | --- | --- |
| `src/quick_messages.rs` | Model/validate, matching, biến một lượt, ảnh managed và tests | Dữ liệu nằm trong AppSettings theo profile; cần audit lỗi parse/sanitize và ACK lưu. Chưa được gọi là dữ liệu riêng từng account. |
| `src/business_catalog.rs` | Product, schema v3/v4, SKU unique, CRUD, bounded search, ảnh theo account | GUI dùng cờ mutation, chưa gắn đầy đủ request/revision với form đang sửa. |
| `src/productivity.rs` | Draft, saved_items/note, reminder, Action/Update, transaction/tests | Phải giữ Unix seconds của reminder và Unix milliseconds của Product/message khác nhau. |
| `src/gui/productivity.rs` | Gửi lệnh qua worker; account guard; image request ID | Catalog response `modified` có thể reset form hiện tại; cần test interleaving trước kết luận bug runtime. |
| `src/gui/worker.rs` | Worker ownership, spawn_blocking, kiểm tra account, SaveAppSettings | Lỗi business hiện chủ yếu là String; request correlation/cancel/timeout chưa thống nhất. |
| `src/gui/workspace.rs` | Chèn mẫu vào composer; biến theo tên thread, giờ/ngày | Phải chốt recipient snapshot và quyết định khi đổi thread trong lúc preview/import ảnh. |

Các dòng trên là phát hiện từ mã và giả thuyết cần tái hiện, không phải danh sách
bug đã chứng minh. Sổ bug bắt buộc có: ID, build/hash, thao tác, mong đợi, thực tế,
fixture đã ẩn dữ liệu và test tái hiện. Chưa có mô tả bug business cụ thể từ người dùng.

## Đối chiếu UI có đăng nhập

Chủ dự án tự đăng nhập. Trước buổi đối chiếu phải xác định máy Windows/phiên điều
khiển mà agent thật sự có thể quan sát; Cloud Linux và runner CI không tự trở
thành máy Windows của người dùng. Nếu dùng Zalo Web, ghi là bằng chứng Web,
không thay cho Zalo PC.

Phiên đối chiếu chỉ ghi bố cục, thao tác và trạng thái cần cho feature; không
ghi cookie/token hay nội dung chat của người khác. Không tự bật trả lời tự động,
gửi tin, thay quyền/gói hoặc sửa thiết lập tài khoản Zalo chính thức. Login do
người dùng thực hiện chưa bao gồm quyền agent gửi tin. Test gửi thật, nếu cần,
có người dùng thực hiện hoặc chỉ định riêng người nhận/nội dung/phạm vi.

Chụp/ghi chứng cứ chỉ trên hồ sơ mẫu hoặc phần được ẩn dữ liệu; raw capture không
đưa vào Git. REA tĩnh không đủ chứng minh server chấp nhận Session hoặc tin đã giao.

## Definition of Done

Một feature chỉ đạt khi cả bốn lớp đạt: domain/storage; async/owner; UI thực tế;
và hồi quy/tài nguyên. Code compile hoặc mock pass riêng không phải hoàn tất.
Mỗi BIZ-ID có kết quả thực tế và link bằng chứng trong báo cáo nghiệm thu.

MVP chỉ kết thúc khi không còn lỗi mất dữ liệu, nhầm account/recipient, gửi trùng,
spinner không thoát hoặc crash có thể tái hiện; happy path và lỗi trọng yếu đã
thử trên Windows có OpenGL phù hợp. Mốc RAM/CPU cũ vẫn còn mở và được theo dõi
bằng [spec tối ưu](../windows-performance/spec.md), không được ngầm đánh dấu đạt.

## Guardrails

- Rust 1.100.1; Rust/egui/Tokio/rusqlite và Cargo.lock hiện có. Không Electron,
  webview, backend cloud, SDK business không rõ nguồn hoặc thư viện UI mới.
- REA 7.1.0/Node chỉ là công cụ nghiên cứu ngoài repo. Không đóng gói Node/REA,
  binary Zalo hoặc tài nguyên giải trích vào EXE/APK.
- Không thay protocol/auth/crypto, updater, Android hoặc schema history trong MVP.
  Nếu bug bắt buộc mở rộng scope: cập nhật spec/contract/ADR trước, rồi lập bước riêng.
- Logic mới nên <=60 dòng/hàm; trường hợp SQL/render dài có giải thích. Không
  format toàn file cũ; comment tiếng Anh, giao diện tiếng Việt, lỗi đã loại dữ liệu nhạy cảm.
- Không gọi SQLite, đọc file, decode ảnh hoặc mã hóa trên UI. Dùng worker/spawn_blocking;
  không giữ connection/lock qua await; một writer xử lý mutation theo thứ tự.
- Chỉ cung cấp bản thử nghiệm Actions kèm hash và trạng thái test thật. Không tạo
  Release ổn định hoặc nâng quyền máy chủ từ mốc này.
