# ZaLite Windows · Cloud và chuyển nhóm khi mở Kho

## Video ngày 20/12

Đoạn ghi dài 7,30 giây ở 30 khung hình/giây. Đã xem riêng các khung chuyển cảnh, không đưa tên, nội dung tin, ảnh hay mã tài khoản vào báo cáo.

| Mốc xấp xỉ | Quan sát | Điều xác minh được |
|---|---|---|
| 0,65 s và các lần quay về Cloud | Nhiều bong bóng cùng báo “Nội dung tin nhắn chưa hiển thị được”. Thanh bên vẫn có dòng xem trước. | [Hàm hiển thị](../../src/gui/messages.rs#L2884) dùng nhãn này khi không có chữ hoặc trường thay thế phù hợp. Video không cho biết dòng xem trước và từng bong bóng có cùng mã tin hay không. |
| 1,23 → 1,30 → 1,33 s | Nhóm đã ở tin cuối. Ảnh cũ hiện trong một khung hình, sau đó tin cuối hiện lại. | Mô phỏng xác nhận vị trí vẽ có thể sai ngay khi đổi nhóm và khi Kho nạp thêm lịch sử. Chưa có dấu thời gian sự kiện của phiên quay để gán khung đó cho đúng một nguyên nhân. |
| Khoảng 4,68 s | Số ảnh thu nhỏ trong Kho thay đổi thoáng qua. | Cần phân biệt danh sách đang nạp với lỗi tải ảnh. Video không xác định được lỗi mạng hoặc tệp hỏng. |

## Các thay đổi có kiểm thử

1. [Khung chat](../../src/gui/workspace.rs) giữ chiều cao đã đo của ô soạn trong lúc đổi nhóm. Ước lượng lại từ đầu từng làm tin cuối lệch 26 điểm egui ở khung đầu tại cả hai chiều cao thử. Khi đang ở cuối, nếu [trang lịch sử](../../src/gui/history_pages.rs) về trễ, giao diện đo lại và vẽ đúng đáy ngay trong lượt hiển thị. Không ép về cuối khi đang đọc tin cũ, tìm kiếm, lọc tin đánh dấu hoặc nhảy tới trích dẫn.
2. [Ghép tin](../../src/chat.rs) và [SQLite](../../src/store.rs) kiểm tra bản trùng trước khi loại. Chỉ bù chữ cho bản ghi trống khi có bản phù hợp trong cùng hội thoại và các định danh không xung đột. Kiểm tra riêng xác nhận gửi tạm, tin thu hồi, tin xóa, tệp và dữ liệu không nhận dạng được. Nội dung không còn ở bất kỳ bản sao nào vẫn có thể hiện nhãn dự phòng.
3. [Xử lý ảnh](../../src/gui/worker.rs) cho phép một lượt phục hồi khi tệp đệm từ xa bị hỏng và đã loại bỏ được. Ảnh vượt giới hạn chỉ dùng ảnh thu nhỏ khác URL thuộc miền tin cậy. Giữ trần kích thước, giới hạn đồng thời và cơ chế hủy. Đây là ca độc lập với hiện tượng lóe ảnh trong video.

## Kết quả trên bản Cloud

| Bài kiểm tra | Kết quả |
|---|---|
| Trước sửa | 4 ca thất bại. Hai ca lệch vị trí tin cuối, một ca mất bám đáy và một ca bỏ qua nội dung khi trùng mã. |
| [Mô phỏng egui](../../src/gui/switch_qa.rs) | 3 ca đạt. Mỗi ca bấm đổi qua lại 6 lần, đo tin cuối và nút Gửi ở 6 khung đầu sau mỗi lần bấm, sai lệch cho phép 1 điểm. Trường hợp mở Kho nhận thêm lịch sử từ 20 lên 83 tin sau 1, 2 và 3 khung. |
| Cloud, ảnh, trang lịch sử, đổi nhóm, G3 | 25/25 đạt khi chạy riêng. |
| Thư viện | 577 đạt, 4 bỏ qua, 0 thất bại. |
| Biên dịch | Cargo check mặc định và ui-preview đạt. Clippy toàn bộ target hoàn tất với 122 cảnh báo thư viện như G3. Chế độ nghiêm ngặt dừng tại cảnh báo có sẵn ở build.rs dòng 132. |
| Release | Windows x64, lệnh `--version` trả về `Zalite v0.3.10`. |

Tệp thử nằm ở `target/ZaLite-0.3.10-cloud-switch/zalite.exe`. SHA-256 là `4462E0F8B2F5C3404BB79F422CEBF0AC8C8DC2B8A62291E298B37A27D1CC7A2D`. Bản G3 vẫn ở thư mục riêng. Bản vá `target/hai-switch/zalite-cloud-switch.patch` lấy mã G3 cục bộ làm gốc.

## Giới hạn và kiểm tra độc lập

Đã dùng dữ liệu giả, không đăng nhập hay gửi tin qua ZaLite. Cần đối chiếu ở cửa sổ và DPI thực, đặc biệt khi hai hội thoại có độ cao ô soạn khác nhau, khi đang cuộn lên và khi đồng bộ tải bù. Các kiểm thử trên chưa xác nhận RAM hoặc CPU trong lúc có nhiều tin đến.

QA đọc riêng [luồng gọi nhóm](../../src/call.rs#L2587). Khi khởi tạo nhóm không thành công và còn danh sách đối tác, ứng dụng có thể gọi từng thành viên đồng thời. Ở nhánh khởi tạo thành công, một số lỗi mời và khởi động media có thể bị bỏ qua trước khi giao diện báo đang gọi. Chưa sửa luồng gọi hay thực hiện cuộc gọi thật. Nên dùng mô phỏng lỗi trước khi nghiệm thu với nhóm thử có sự đồng ý của các bên.
