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

## 12/12 — Cache ảnh có giới hạn (triển khai độc lập, không chép mã Zalux)

- CACHE-01: texture ảnh tải theo nhu cầu dùng chung ngân sách RGBA 64 MiB,
  tối đa 16 MiB/ảnh; kiểm tra kích thước trước khi tạo texture. Logo/QR/bộ emoji
  cố định và khung hình cuộc gọi không thuộc ngân sách này, phải báo cáo riêng.
- CACHE-02: mỗi yêu cầu mang ID duy nhất và token hủy; kết quả chỉ hoàn tất đúng
  yêu cầu hiện hành cùng key. Đóng viewer hủy ảnh HD; đổi tài khoản/đăng xuất
  hủy toàn bộ. Không nhận lại kết quả đã hủy vào cache.
- CACHE-03: ẩn xuống tray thu gọn ngay còn 16 MiB, hủy yêu cầu đang tải;
  thu nhỏ thông thường thu gọn sau 45 giây. Không ngắt nhận tin/thông báo.
  Điều chỉnh kế hoạch 45 giây cho tray: cửa sổ hidden trên Windows có thể không
  repaint, nên thu gọn ngay trước khi ẩn bảo đảm giải phóng trên UI thread.
- CACHE-04: tải và giải mã có giới hạn, tối đa 4 job đồng thời/128 đang chờ;
  lỗi kết thúc loading, không retry mỗi frame; có thao tác thử lại rõ ràng.
- CACHE-05: tải sticker theo nhu cầu thay cho prefetch ảnh ngoài ticket; giữ
  danh sách/tìm kiếm/gửi sticker. Không đổi protocol, schema hay dependency.

Phạm vi bổ sung: src/gui/media_cache.rs (mới), media_resources.rs, gui.rs,
GUI worker/messages/modals/workspace/stickers/reactions_dialog/theme.
Legacy StickerImageReady/Failed chỉ dành cho video cuộc gọi; ảnh tải theo yêu
cầu dùng terminal event riêng có ticket. MediaTicket dùng ID duy nhất và
Arc<AtomicBool> hủy thay cho nhiều epoch: scope đóng/hủy sẽ vô hiệu hóa các
vé thuộc scope, ID mới ngăn kết quả cũ xóa loading mới.

Nghiệm thu Windows PERF/LIFE vẫn còn mở nếu chưa có máy Windows chạy GUI.
Không dùng kết quả test Linux để tuyên bố giảm RAM ứng dụng trên Windows.

CACHE-04 bổ sung: mỗi frame nạp tối đa bốn texture ảnh; xin repaint tiếp để xử lý
phần còn lại. Điều này giới hạn ảnh đã chuyển sang egui texture delta trong một
frame, ngoài bốn buffer đang decode/chờ UI. Không thay cadence worker mạng.

13/12 — Phạm vi bàn giao DELIVERY-01 bổ sung cập nhật link artifact mới trong
README.md và docs/CAI_DAT.md. Chỉ sửa hướng dẫn/bằng chứng, không đổi workflow
hoặc gói build; EXE phải dẫn về đúng commit d16a330.

13/12 — Chủ dự án yêu cầu đưa ứng dụng lên GitHub Releases để tải trực tiếp,
và bổ sung mô tả tham khảo Zalux. Cho phép phát hành **prerelease** Windows từ
EXE d16a330 đã kiểm chứng, kèm ZIP/giấy phép/SHA256SUMS/BUILD_INFO; không đánh
dấu stable/latest và không thay byte binary hoặc trạng thái GUI/performance.
Phạm vi tài liệu bổ sung README, CAI_DAT, báo cáo cache và WORKLOG; cập nhật
GitHub About ghi rõ Zalux là dự án tham khảo, không khẳng định đã lấy mã GPL.

13/12 — Upload asset trực tiếp từ Cloud trả401, trong khi repo API xác nhận
quyền push/admin. Bổ sung workflow_dispatch release-windows-preview.yml để
upload artifact đã build trên chính GitHub bằng GITHUB_TOKEN, không build lại.
Workflow chỉ dùng Actions read + Contents write, kiểm tra digest/commit/EXE và
release còn draft trước khi upload. Đưa workflow và mô tả lên main bằng fast-
forward nếu main chưa đổi, không force-push. Chủ dự án đã yêu cầu publish
Release và cập nhật mô tả; native/performance gates vẫn giữ pending.

13/12 — Theo yêu cầu chủ dự án, tên file ứng dụng người dùng tải/chạy phải là
zalite.exe, gồm gói ZIP đầy đủ và asset EXE trực tiếp. Repackage đúng binary
đã kiểm tra (không rebuild), cập nhật README/checksum/BUILD_INFO trong ZIP và
Release. Bổ sung scripts/repackage-windows-preview.py và sửa hai workflow
packaging/release; giữ target Cargo/đường build nội bộ ctdozlite để tránh đổi
crate/API. Hướng dẫn người dùng ưu tiên tải ZIP, giải nén, mở zalite.exe.
