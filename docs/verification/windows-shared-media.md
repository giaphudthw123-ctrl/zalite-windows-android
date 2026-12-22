# ZaLite Windows v1.0.0 · Kiểm tra media dùng chung

Ngày 22/12/2026. Đối chứng là [Win21 Safe](2026-12-21-win21-safe.md) và [bản thử video](windows-native-video.md). Tất cả thao tác nhấp được mô phỏng bằng egui. Các tài khoản, mã tin và tệp dùng trong phép thử là dữ liệu giả.

## Bằng chứng theo cụm

- **M1** · 12/12. Trước sửa, video có loại rõ ràng nhưng thiếu nhãn bị loại khỏi Kho. Hàng đã thu hồi, đổi URL cùng số lượng, hai nhóm trùng ID tin và lần chuyển phiên được kiểm tra lại. Mô phỏng 1.000 tin giữ 52 ảnh, đúng thứ tự và nhãn Unicode. 30 lần đọc lại cùng danh sách dùng lại kết quả. Không quét toàn bộ lịch sử trong mỗi khung để kiểm đếm. Ca song song dùng kho PIN thử riêng vì hai bộ thử dùng chung thư mục sẽ tranh quyền ghi. Không đổi khóa của bản chạy thật.
- **M2** · 18/18 sau hai lượt. Ca trước sửa ghi nhận một lần gọi trình duyệt từ ảnh 1×1, tên nhóm thay tên người gửi và thiếu giờ. Bản sửa mở trong trình xem chung, giữ ảnh dự phòng nếu bản HD lỗi. Đổi nhóm khi đang chờ từng để lại cửa sổ cũ. Sau sửa, đóng cửa sổ và hủy yêu cầu, không chấp nhận kết quả về trễ. Bài thử nhấp dùng phông biểu tượng của ứng dụng. Các log m23-red và m2b-red ghi đúng lỗi trước sửa.
- **M3** · 19/19. Trước sửa, PDF trong Kho không mở trình xem. Nhấp PDF sau sửa dùng khóa cùng tài khoản, nhóm, tin như chat. Thử ZIP từ hai nơi với tác vụ đầu còn chờ ghi nhận một lệnh tải. Khóa thay đổi nếu đổi tài khoản hoặc nhóm. Vẫn giữ thao tác mở thư mục và giới hạn trình xem văn bản.
- **M4** · 10/10. Tin thoại có nhãn tệp từng vào mục File. Sau sửa, nhấp phát tạo đúng một StartVoicePlayback, không tạo lệnh video hoặc gọi trình duyệt. Các thẻ riêng có ca kiểm tra phân loại.
- **M5** · 7/7. Trước sửa, username trùng tên hiển thị mở người đầu tiên. Sau sửa vẫn đứng đúng hội thoại và mở tra cứu theo username. Mô phỏng liên kết nhóm, UID, số điện thoại, OA, QR, web có đuôi .mp4 và địa chỉ sai. Trình duyệt trong kiểm thử được thay bằng bộ đếm.
- **M6** · 21/21. Ảnh bìa video và ảnh link dùng kích thước theo dữ liệu tin hoặc tỷ lệ dự phòng. Cả 20 tổ hợp ở bề rộng 173 và 300 điểm đều giữ vị trí hàng kế tiếp trong 0,1 điểm khi đổi giữa chưa tải, ảnh dọc, ngang và 1×1. Kiểm lại chuyển nhóm, Cloud và lịch sử về trễ.

## Phạm vi số đo

Đợt quan sát trước đó trên Win21 Safe, PID 13068, dài 120,111 giây. WS P95/đỉnh 100,13/101,23 MiB, private WS 67,125/68,17 MiB, Private Bytes 261,17/263 MiB. Trong 94 cửa sổ CPU hợp lệ, P95 2,71%, đỉnh 3,01%, không vượt 9% hoặc 12%. Không có dấu mốc tác vụ và trạng thái cửa sổ để kết luận tải bận, phát video hoặc mức RAM bản mới.

Nghiệm thu thật còn cần cùng hồ sơ, cùng clip và cùng PID của bản được chọn. Bấm chat và Kho theo hai thứ tự, kiểm sau khởi động lại và khi mất mạng với tệp đã tải. Ghi số lần tải, khung đầu, đồng hồ, loa, tua và dừng. Đo riêng khi nhận dồn đứng yên, 30 lượt A → B → C và sau 120 giây. Tách hiện, thu nhỏ, khay và đánh dấu hết tải bù tại worker, giao diện, SQLite. Không lưu nội dung, URL hay thông tin phiên.

## Kiểm tra chéo và bàn giao

Bốn ca bổ sung ban đầu đều thất bại. GIF có nguồn ảnh mất đường xem cũ, ghi âm thiếu thao tác lưu, URL web có đuôi ảnh có thể bị chọn để tải trước, và tệp ngoài danh sách tin cậy vẫn tạo lệnh tải. Sau sửa, cả 40 ca mục tiêu đạt. Lưu ghi âm tách khỏi phát. Tải tệp kiểm tra nguồn ở giao diện và worker, dùng kết nối không thông tin phiên cho máy chủ media đã được cho phép riêng. Không thêm miền mới.

| Kiểm tra | Kết quả |
| --- | --- |
| Thư viện với hai clip tổng hợp và tệp lỗi | 624 đạt, 0 lỗi. Bỏ qua 4 ca được đánh dấu sẵn gồm REST/MCP, gọi thật và hai phép đo hiệu năng riêng |
| Tích hợp | 52 đạt, 0 lỗi. Thư mục dữ liệu 5, tài nguyên media 10, nhận dạng tin 14, bảo mật 4, cập nhật 19 |
| Hồi quy ngoại tuyến | Gửi 30 lượt A → B → C, ACK muộn, nháp, lịch sử, Cloud, ghim, tin ẩn, reaction, bình chọn, gọi nhóm lỗi không chuyển sang gọi riêng và PIN đều đạt |
| Cargo | Check thường và ui-preview đạt. Clippy tất cả target giữ 122 cảnh báo thư viện và 136 cảnh báo khi tính test, trong đó 122 lặp lại. Danh sách chuẩn hóa trùng mốc v1b. Chế độ -D warnings dừng tại build.rs dòng 132 vì manual_is_multiple_of có từ trước |
| Bản đóng gói | AMD64, --version trả ZaLite v1.0.0, ProductVersion 1.0.0, FileVersion 1.0.0.0. Tiêu đề và cài đặt đọc CARGO_PKG_VERSION trong mã. Chưa nhìn trực tiếp trên desktop |
| Hoàn tác | target/hai-win21/ZaLite-1.0.0.patch gồm 13 tệp. Đã áp ngược trên bản sao và so khớp mốc trước media cho src, mốc trước đổi phiên bản cho hai tệp Cargo và test CLI. Kiểm tra áp xuôi đạt. Không đụng đến bản chạy hoặc lịch sử Git |

Bản cuối ở `D:\application\TIN\target\ZaLite-1.0.0\zalite.exe`. SHA-256 `828F1148B194A51A6A5A51BBB490F971F3406FB8F4B20AA4A8E70A1CA7A1C970`.

Log nằm trong target/hai-win21, gồm compat-test, final-lib, final-int, final-ui và final-strict. Đối chiếu [biên bản video](windows-native-video.md), [cảnh quay Cloud](2026-12-21-cloud-switch.md) và [bản đối chứng](2026-12-21-win21-safe.md). Chưa thử trên dữ liệu thật, DPI thật, đợt 10–20 ảnh qua mạng yếu, thao tác mở thư mục thực tế, mức sử dụng GPU và loa thật. Chưa đo RAM khi bận của EXE này. Không tự đăng nhập, nhắn, gọi, thay phiên hay phát hành.
