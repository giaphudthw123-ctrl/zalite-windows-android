# Sửa căn đáy hội thoại ngắn và bong bóng chỉ có giờ

Ngày13/12/2026; bug report sau0.3.4. Người dùng xác nhận tin dồn sát đầu,
để trống phía dưới. Ảnh tiếp theo cho thấy record chỉ có giờ/trạng thái.

## Hành vi và hợp đồng

- Hội thoại thường có nội dung ngắn hơn viewport: toàn bộ timeline (kể cả
  divider/nút lịch sử) căn đáy, thứ tự thời gian giữ nguyên. Empty/search/starred
  giữ bố cục/trạng thái hiện tại. Hội thoại dài dùng ScrollArea/sticky cũ.
- Đo chiều cao thực, không ước lượng theo số tin/độ dài chữ. Chỉ cache một
  measurement của timeline hiện tại trong egui temp data, không tăng theo tin.
  Khi padding đổi do tin/ảnh/viewport: bounded sizing pass của egui để không
  trình bày frame ở vị trí cũ; không timer, I/O hoặc pre-render mọi lịch sử.
- Lọc record text/unknown rỗng, chỉ có metadata, khỏi danh sách hiển thị trước
  tính cluster/divider/latest outgoing. Không xóa record/DB hay sửa ACK/protocol.
  Media/recall/reply/reaction/nội dung raw chưa hỗ trợ phải giữ; có nhãn fallback
  nếu body hiện chưa render được. Không biến giờ thành nội dung; không tự merge
  các tin khác ID theo thời gian.
- Helper `show_chat_timeline(ui, id, height, sticky, align_short, contents)` trả
  ScrollAreaOutput; `message_has_timeline_content(&ChatMessage)->bool` là predicate
  thuần; `message_body_text(&ChatMessage)->&str` cung cấp fallback được đo và vẽ
  cùng nội dung. Giữ ID scroll theo thread và điều hướng quote hiện có.

## Phạm vi và bước nhỏ

1. layout.rs: helper + regression egui thật cho1/3tin, đổi thread, thay chiều cao
   ảnh/composer, chuyển short→long; scrolling up/new arrival không kéo xuống.
2. messages.rs: predicate/fallback + metadata-only vs media/raw/reaction tests.
3. workspace.rs: nối helper, lọc trước group/date/latest; giữ callback cũ.
4. Root version0.3.5; src/gui.rs fixture preview chỉ dữ liệu giả (`--timeline`, `--one-message`) để tái hiện; ghi verification.
   Build/test Windows và gói ZIP zalite.exe prerelease mới khi nguồn đã chốt.

Không sửa worker/socket/chat/parser/store/session/crypto, migration, unread hoặc
protocol; không lấy dữ liệu thật từ ảnh làm fixture. Không refactor module khác.
Sau mỗi bước: targeted test, diff/whitespace; cuối full lib suite, so Clippy với
baseline và kiểm tra native nếu desktop khả dụng. Windows GUI/DPI/CPU/RAM vẫn
phải báo riêng, không suy ra từ Linux hoặc job xanh.

## Các chỉnh sửa UI bổ sung được người dùng yêu cầu cùng bản vá

- Badge unread đỏ nằm trọn trong row đã shrink, căn giữa dòng preview; timestamp
  căn theo dòng title. Không sửa số unread hoặc hành vi chọn hội thoại.
- Badge reaction ra ngoài sát đáy bong bóng, bên phải tin gửi/bên trái tin nhận.
  Giữ count, tooltip và ShowReactions; wrap nhiều reaction/star, reserve chiều cao.
- Giờ gửi giữ trong bubble; delivery status ra ngoài ở dòng riêng sau reaction,
  chỉ cho latest outgoing như hiện tại. Dùng enum hiện có: ServerAccepted=Đã gửi,
  Delivered=Đã nhận, Read=Đã xem, Pending/Failed/DeliveryUnknown hiện đúng nhãn;
  Unknown không được giả thành Đã nhận. Màu metadata phải đọc được trên canvas.
  Không sửa/giả ACK, state, timestamp hoặc trạng thái phía máy chủ.
- Scope mở rộng chỉ messages.rs/layout.rs/workspace.rs (không module network);
  test galley/rect thật cho reaction/status ở ngoài bubble, không va tin kế tiếp.
