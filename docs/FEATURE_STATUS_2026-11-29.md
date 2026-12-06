# Trạng thái tính năng — 29/11/2026

Đây là bảng nghiệm thu theo bằng chứng, không phải danh sách hứa đã hoàn thành. Mã có sẵn hoặc test localhost xanh không chứng minh tương thích Zalo thật. Không có thao tác với tài khoản thật trong các mốc thử hiện tại.

**Chạy thật**: luồng runtime cụ thể đã thử; **chỉ cục bộ**: hữu ích trên máy, không cấp quyền Zalo; **cần quyền Zalo**: máy chủ kiểm soát; **chưa xong**: thiếu triển khai hoặc thiếu kiểm chứng bắt buộc.

| Yêu cầu | Windows | Android | Giới hạn/cổng còn mở |
| --- | --- | --- | --- |
| Giao diện gần Zalo | Chưa xong: đã có rail/danh sách/chat/composer/sidebar, bản mới build được | Chỉ cục bộ: shell/tab/chat mẫu, composer nhiều dòng và công cụ đã thử | Chưa đạt đối chiếu1:1, font/tỷ lệ/chạm/thiết bị cần kiểm tra thêm |
| Giữ phiên khi đóng app | DPAPI, một tiến trình và khôi phục cửa sổ đã qua thử nghiệm. [Kiểm tra phiên cũ và QR đến muộn](verification/2026-12-06-windows-session-ownership.md) | Keystore/session restore/JNI có mã và dữ liệu thử | Chưa xác nhận máy chủ chấp nhận phiên tài khoản thật sau khi thoát hẳn và mở lại |
| Đọc/gửi tin Zalo | Chưa xong về nghiệm thu mạng thật; fork có transport | Chưa xong: QR, recent/text/photo transport đã nối; demo chỉ cục bộ | Cần kiểm chứng đăng nhập hoàn tất, ack/echo và người nhận với sự đồng ý riêng |
| Mẫu tin nhanh | Chỉ cục bộ: nhóm/tìm/biến/ảnh/chèn draft đã có mã | Chỉ cục bộ: tạo/sửa/tìm/xem trước/chèn, kho Keystore đã thử | Vẫn100mẫu/120ký tự ở Android; thư viện lớn, nhóm Android, import/export/backup và xác nhận gửi thật còn thiếu |
| Trả lời tự động | Chưa xong: quy tắc cũ nằm trong REST/MCP bị tắt | Chưa xong | Không bật tự gửi; cần API ổn định, cooldown/rate limit/audit/emergency stop |
| Danh mục sản phẩm | Chỉ cục bộ: SQLiteCRUD/tìm/ảnh/chèn thẻ, test lưu hơn200sản phẩm đạt | Chưa xong | Chưa nghiệm thu UI/gửi trong tài khoản; không sửa Catalog chính thức |
| Hồ sơ/thẻ kinh doanh | Chưa xong | Chưa xong | Start page, nhãn Business và shortlink chính thức cần quyền/API Zalo; chưa xây thẻ riêng hoàn chỉnh |
| Nhãn/ghi chú/ghim/CRM | Chỉ cục bộ một phần: productivity/store có mã/test | Chưa xong | Chưa nghiệm thu đầy đủ kéo sắp xếp/nhóm ghim/khách hàng/thống kê; không tăng quota máy chủ |
| Nhắc việc/lịch chăm sóc | Chỉ cục bộ một phần: reminder/store có test | Chưa xong | App phải xử lý đúng lifecycle; chưa đủ bằng chứng thông báo đến hạn mọi tình huống |
| Nhiều cửa sổ/thông báo | Chưa xong về toàn bộ yêu cầu | Chưa xong | Riêng single-instance đã test; không đồng nghĩa multi-chat đã hoàn thiện; cần privacy/stranger/background kiểm chứng |
| Gửi nhiều người | Chưa xong | Chưa xong | Không có luồng batch đã nghiệm thu, không cam kết giãn3–8giây sẽ tránh khóa tài khoản |
| GIF cá nhân | Chỉ cục bộ: nhập/khử trùng/chọn/xóa; transport fork có mã | Chạy thật cục bộ: nhập Share Sheet/DocumentsUI, preview/tìm/thẻ/yêu thích/paging/chèn draft; confirm/demo đã thử | Gửi GIF cho người nhận Zalo thật chưa kiểm chứng; v15 chặn GIF vượt frame/budget ở import Android/Windows, preview Android và photo snapshot |
| Sticker pack/WebP/thư mục/nguồn ngoài | Chưa xong | Chưa xong | Không lấy cookie dịch vụ khác; chưa tích hợp nguồn/API có điều khoản và attribution đầy đủ |
| Chủ đề/nền/bố cục riêng | Chỉ cục bộ một phần | Chưa xong ngoài shell hiện tại | Không đổi zStyle/nhạc chờ/hình nền cuộc gọi mà người khác thấy |
| Hạn chế chụp cửa sổ | Chỉ cục bộ: Win32 affinity có mã/test/readback trước đây | Chỉ cục bộ: FLAG_SECURE Activity/dialog + tùy chọn đã thử ở mốc trước | Không ngăn máy ảnh/thiết bị khác/recipient; OBS/casting/OEM và Windows tương tác sau vá cần thử thêm |
| Khóa ứng dụng PIN/tự khóa (cập nhật 02/12) | Chỉ cục bộ. Đặt/đổi/tắt PIN, Ctrl+L, tự khóa và lưu bằng DPAPI. Đã thử với dữ liệu giả trên Windows | Chưa tích hợp PIN vào giao diện | Cần thử thủ công khay hệ thống, cửa sổ cuộc gọi và máy thật. [Thiết kế và phạm vi](adr/0022-windows-app-pin.md) |
| Mã hóa dữ liệu trên máy | Chỉ cục bộ một phần: Session DPAPI; DB/chat/media chưa được bảo vệ đầy đủ | Chỉ cục bộ một phần: Session/template Keystore; GIF/metadata chưa mã hóa | Không có tuyên bố mã hóa đầu cuối; cùng Windows user vẫn có thể giải DPAPI |
| Sao lưu/khôi phục có mật khẩu | Chưa xong | Chưa xong | Session vault theo thiết bị/user không phải backup di động; không phải zCloud |
| Cookie/token/nguồn cập nhật | Chỉ cục bộ: allowlist và updater có mã/test, không tự chạy bộ cài | Chỉ cục bộ: Session chung, hai repo riêng, APK identity/signer/version checks có mã/test | Chưa qua toàn bộ audit/release signing; chưa có APK release cho hai kênh |
| RAM/CPU/đĩa/mạng | Chạy thật ở startup dữ liệu thử; phát hiện và vá event-loop spin | Chạy thật ở sample/preview giả lập | Có số đo/giới hạn trong báo cáo; chưa có benchmark đối xứng với Zalo, byte mạng hoặc workload tài khoản thật |

Quyền hạn danh bạ/nhóm/cộng đồng, Business, Catalog chính thức, Start page/shortlink, gửi đồng loạt phía máy chủ, tự xóa/chặn chia sẻ mọi client, zCloud và zStyle thuộc Zalo. Client cục bộ không tự cấp các quyền đó. Catalog Max **200sản phẩm** là số ghi nhận ở bảng chính thức trong mốc14/11; danh mục riêng SQLite không áp hạn mức sản phẩm của gói Zalo.

[Bảng Basic/Lite/Pro/Max mốc14/11](ZBUSINESS_MATRIX_2026-11-14.md) là snapshot có ngày, không phải chứng nhận quyền lợi đã kiểm lại đầy đủ ngày29/11. Ngày29/11 [trang chính thức](https://business.zbox.vn/) trả HTMLshell200 nhưng công cụ đọc không có bảng; [tài nguyên JS công khai](https://business.zbox.vn/js/index.nmLPh3SJ.js) có chuỗi giới thiệu các gói. Chưa dùng các chuỗi dịch tĩnh để điền những ô dấu hỏi hoặc khẳng định quyền tài khoản. Cần đối chiếu bảng đang render khi tiếp tục kiểm tra trình duyệt; không cần đăng nhập để nghiên cứu trang công khai.

Bằng chứng mới: [GIF/CPUWindows](verification/2026-11-29-gif-animation-budget.md), [AndroidGIFintents](verification/2026-11-29-android-gif-send-intents.md), [AndroidREADME](../android/README.md). Các mốc này chưa phát hành bộ cài/APK và chưa hoàn thành mục tiêu toàn ứng dụng.
