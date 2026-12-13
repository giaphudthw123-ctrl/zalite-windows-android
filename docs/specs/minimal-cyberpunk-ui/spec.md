# Zalite — Minimalist Cyberpunk trên Catppuccin Mocha

Trạng thái: đã triển khai runtime0.3.4 tại6d264a1, trên nền0.3.3.
Ngày13/12/2026. Library/native Cloud và review UI đã có bằng chứng; Windows
DPI/tài khoản thật/performance acceptance vẫn mở, chỉ giao preview.

## 1. Mục tiêu và phạm vi

Người dùng Windows muốn chat gọn, dễ đọc, icon đúng nghĩa, bo góc mềm và neon
nhẹ. Máy tham chiếu8GB RAM/Intel12400; không đánh đổi tối ưu realtime vừa làm
để chạy hiệu ứng liên tục. Ảnh người dùng là tham chiếu thẩm mỹ, không phải
layout sao chép nguyên xi: không đưa mã HEX hoặc chữ mẫu trong ảnh vào chat.

Chốt từ người dùng: neon **màu tĩnh**, chọn màu/RGB, độ sáng và bật/tắt.
Không chuyển màu tự động, không hiệu ứng chạy, không bổ sung backend/network.
Giữ toàn bộ action, dữ liệu và state nghiệp vụ hiện tại; chỉ thêm cấu hình
ngoại hình được yêu cầu. Không đổi nền tảng sang web/Electron.

MVP: icon/font đúng; sidebar/header/composer không chồng chữ; bubble gọn,
đọc được tiếng Việt; tùy chỉnh neon bền qua khởi động; nghiệm thu nhiều độ rộng
và Windows DPI. Light mode hiện có vẫn sử dụng được; phong cách chính là Mocha.
Không thêm wallpaper cyberpunk, blur toàn cửa sổ, gradient động, tính năng chat
mới, thay protocol, tự gửi tin hoặc đọc tài khoản thật.

## 2. Design tokens

| Vai trò | Màu/quy tắc |
|---|---|
| Nav rail/chrome | Crust #11111b |
| Sidebar/header | Mantle #181825 |
| Canvas chat | Base #1e1e2e |
| Incoming bubble/composer | Surface0 #313244 |
| Viền | Surface1 #45475a; Overlay0 #6c7086 cho focus/nhấn mạnh |
| Chữ chính/phụ | Text #cdd6f4 / Subtext0 #a6adc8 |
| Accent chính/phụ | Mauve #cba6f7 / Sapphire #74c7ec |
| Outgoing bubble | Mauve #cba6f7, chữ Crust #11111b; không cần gradient ở MVP |

Bo góc: card/composer16pt, bubble16pt, góc đầu nhóm4pt, pill bán kính bằng nửa
chiều cao. Spacing theo4pt; khoảng icon–label6pt; control thường32pt, nút gửi32pt,
nav hitbox40pt. Bubble padding16x10pt, thu còn12x8pt nếu viewport hẹp.
Body13–14pt, line height tối thiểu1.35x; metadata11–12pt, không giảm font tự động
để nhét chữ. Dùng Be Vietnam Pro đã bundle, giữ emoji/CJK fallback hiện có.

Glow chỉ ở nav đang chọn, control focus, nút gửi khi khả dụng; bubble outgoing
chỉ nhận viền/bóng yếu. Không glow mọi incoming, timestamp hay toàn trang.
Mặc định mauve, enabled=true, brightness=35/100; bán kính tham chiếu tối đa12pt,
tổng alpha halo tối đa0.22 ở100%, mặc định khoảng0.077. Điều chỉnh brightness chỉ tác động
halo/viền neon, không làm mờ chữ/nền, không thay độ sáng màn hình.
Màu neon tùy chọn không tự đổi màu outgoing/text: giữ tương phản Mocha.
Dùng shadow/mesh tĩnh của egui, không CSS, không shader/blur pass mới.

## 3. Icon và typography

- Audit **toàn bộ** constant Lucide đang dùng theo cmap của tệp bundle, không
  đoán codepoint theo phiên bản Lucide trên mạng. CAMERA e062, SHIELD_CHECK e15c,
  NEWSPAPER e124 hiện cần đối chiếu vì phát hiện sơ bộ có thể sai nghĩa.
- Đăng ký font family riêng `zalite-icons` chỉ chứa lucide.ttf. Icon đơn dùng
  family này; không nhét private-use glyph vào đoạn chữ proportional/mixed.
  Chuyển icon+label thành hai phần được đo riêng, giữ nhãn tiếng Việt.
- Danh bạ=address-book/contact; nhóm=users; camera=camera; ảnh=image;
  file=paperclip; tìm=search; gọi=phone; họp=video; cài đặt=settings;
  riêng tư=shield-check; tin nhắn=message-square. Tooltip nói đúng action.
- Căn tâm theo bounding box glyph thực tế; không sửa bằng offset tùy tiện trên
  từng màn hình. Kích thước hình16–20pt, cùng stroke của font bundle.
- Nút icon có tên/tooltip và focus indicator, không chỉ dùng màu để báo chọn.
  HD và GIF là label chữ, không giả thành glyph. Text và icon không cắt dấu.

## 4. Hợp đồng layout

Đơn vị là egui logical point. Thực thi tương đương flex min-w-0/shrink-0 bằng
đo text, cấp Rect riêng và clip painter. Không giả định CSS có sẵn trong Rust.

**Sidebar:** rail56pt; sidebar mặc định280pt, giữ khả năng resize. Trong row:
avatar40pt + gap8 + text còn lại + gap8 + trailing(time/badge) đo riêng.
Text được phép co về0; không áp min-width vượt parent. Tên và snippet một dòng,
ellipsis theo galley/chiều rộng thật, không theo số ký tự. Time/badge có Rect
riêng, không bị text vẽ đè. Tooltip cung cấp tên/snippet đầy đủ khi rút gọn.
Không đổi sort/filter/unread/click behavior. Badge lớn hiển thị99+, không đổi
số đếm gốc. Loading/rỗng/lỗi vẫn có nhãn và thao tác hiện có.

**Header:** avatar + title block co được; action strip cố định bên phải, gap8.
Pill “Họp Zavi” đo label+icon+padding, không wrap, hitbox không giao icon kế bên.
Window X/minimize/maximize vẫn ở chrome, không gộp với action chat. Khi thiếu
chỗ: title ellipsis trước; thu pill thành icon Video kèm tooltip; action phụ
chuyển menu “Thêm” (cùng callback cũ), không mất chức năng. Dành đủ ngân sách
cho tìm kiếm/gọi/thông tin, không làm header tràn khi mở info drawer.

**Composer:** floating card margin8–12pt, radius16pt, Surface0, viền mảnh;
giữ1–5dòng và cuộn nội bộ, không tăng chiều cao theo vòng phản hồi. Reply,
attachment/picker có vùng riêng; draft không đè Send. Toolbar wrap theo nhóm
hoặc overflow menu khi hẹp, không bật thanh cuộn ngang toàn app. Send32pt,
icon16pt+gap6+label đo thật+padding; thiếu chỗ dùng icon với tooltip “Gửi”.
Bấm/Enter/Shift+Enter/IME tiếng Việt, gửi tệp/reply/schedule/mention/GIF giữ nguyên.
Focus glow không lấn hitbox/clip; disabled vẫn đọc được và không có glow active.

**Bubble:** tối đa min(70% chiều rộng nội dung chat,520pt), tính cả padding/viền;
viewport cực hẹp không ép min140pt gây overflow. Nội dung message **không bị
ellipsis**: wrap theo Unicode, URL/token dài phải bẻ dòng; ảnh/file/quote/audio
card không vượt bubble. Reserve timestamp/delivery/reaction riêng, có thể xuống
hàng, không vẽ chồng text cuối. Link và mention trên nền mauve phải đủ tương
phản, không dùng xanh nhạt mặc định thiếu tương phản.
Giữ `same_message_cluster` hiện có (sender/direction/time divider/10phút), chỉ
đổi khoảng cách và góc theo prev/next cluster. Không gộp/xóa/sửa message model.
Giữ giờ, sender nhóm, trạng thái gửi, quote, reaction, context menu, tìm kiếm,
selection/copy và khả năng mở media. System/time divider tách khỏi bubble.

## 5. Tùy chỉnh neon

Trong Cài đặt → Giao diện, card “Ánh sáng neon”:
- Toggle “Bật ánh sáng neon”; preview thay đổi ngay.
- Preset “Mauve · đề xuất”, “Sapphire”, “Tùy chọn”.
- Color picker; HEX #RRGGBB; RGB mỗi kênh0–255; slider “Độ sáng”0–100%.
- Nút “Khôi phục mặc định”, “Áp dụng” và “Hủy thay đổi”. Không dùng ô lệnh/API/path
  cấu hình trong UI. Preview ngay, “Áp dụng” lưu toàn bộ lựa chọn hợp lệ một lần.

HEX sai giữ màu hợp lệ cuối, hiển thị lỗi ngay cạnh ô; không lưu nháp sai.
RGB/slider clamp, không panic;0% tương đương không halo nhưng vẫn giữ toggle.
Tắt neon không mất màu/độ sáng đã chọn, không tắt focus outline cơ bản.
Focus outline độc lập có tương phản tối thiểu3:1, không phụ thuộc alpha halo.
Chọn màu chưa cần mạng hoặc loading. Lưu qua worker SaveAppSettings hiện có,
không I/O UI; chỉ save khi bấm “Áp dụng” với draft hợp lệ đã thay đổi,
không serialize/lưu mỗi frame, mỗi lần toggle hoặc mỗi bước kéo slider.
Hủy/đóng cài đặt bỏ draft chưa áp dụng, trả preview về cấu hình đã commit.
Khôi phục mặc định sửa draft, cần “Áp dụng” để lưu; label trạng thái ghi rõ
“Đang xem trước · Chưa áp dụng” khi có thay đổi. Dùng lỗi lưu hiện có,
không tuyên bố “đã lưu” chỉ vì enqueue thành công; giữ preview trong phiên.
Reload file hỏng/missing: default an toàn; không reset các setting khác.

Precedence: custom theme.json hiện có vẫn giữ contract; trong Mocha, neon
settings chỉ tác động halo, không ghi đè toàn palette hoặc sửa file theme.
Chuyển light: lưu neon config, không áp halo tối thiếu tương phản; trạng thái
focus vẫn rõ. Trở lại dark phục hồi màu tĩnh đã chọn.

## 6. Guardrails và nghiệm thu

Rust2021, egui/eframe0.29.1 theo Cargo.lock, renderer glow; giữ font/dependency
hiện có. Không thêm React/Tailwind/Tabler package hoặc thư viện UI. Logic layout
pure helper; render dùng output, không để tính trạng thái domain trong painter.
Hàm helper mới hướng tới≤60dòng, tách khi có nhiều trách nhiệm; không refactor
rộng các hàm legacy. Không I/O/DB/network/crypto trên UI; không log nội dung chat.

Neon tĩnh không tạo request_repaint_after/animation loop hoặc texture-cache
không giới hạn. Chỉ draw phần visible; halo tối đa3lớp bounded trên mỗi target,
không bật shadow blur toàn cửa sổ. Giữ nguyên coalescer8ms, media cache và upload
budget của0.3.3. Không tuyên bố đạt %CPU chỉ từ bộ test hoặc ảnh render.

DoD: contracts+atomic tests; không diagnostic Clippy mới so baseline; layout
ảnh thật ở800x600/1024x768/1280x800/1920x1080 logical point; Windows scaling100/125/150/200% ghi riêng kích thước pixel vật lý
và logical thực tế, không giả cùng viewport pixel là cùng không gian layout.
Test thêm hội thoại dài200ký tự, tiếng Việt tổ hợp, emoji, badge999, filename dài,
URL500ký tự, multiline/IME, reply+3attachments, drawer, empty/error/offline và
burst1000tin. Không overlap, không text ngoài clip, mọi action truy cập được.
Nội dung đầy đủ qua wrap/tooltip; không xem ellipsis có chủ đích là lỗi cắt chữ.

So0.3.3 trên cùng fixture/viewport: idle không thêm wakeup định kỳ; burst giữ
count/order; thời gian frame p50/p95 và RAM ghi cùng môi trường. Mục tiêu hồi
quy frame p95≤10% so baseline (nếu nhiễu đo lại và báo số mẫu), không phải cam
kết CPU Windows; thử neonoff/default/max. GUI probe thiếu OpenGL phải ghi fail.
Review độc lập theo rubric, sửa và review lại; không ép reviewer cho10/10.
Chỉ phát hành preview khi kiểm chứng, luôn ZIP chứa zalite.exe; không phát hành
ngay ở bước viết spec này.

Implementation clarification: gear mở thẳng Cài đặt; menu tài khoản vẫn ở
avatar. Menu cũ mở từ gear bị outside-click đóng ngay vì guard chỉ loại trừ
avatar phía trên. Đây là sửa đường vào UI neon, không đổi action tài khoản.

Sau review V2: breakpoint sidebar chỉ-avatar là760logical point (trước620),
giữ width sidebar lớn khi mở rộng lại; không đổi hội thoại đang chọn. Viền
composer chỉ một lớp, halo bubble bằng nửa brightness control để giữ nhẹ mắt.

Delivery A13 (authorized preview): bổ sung Cargo.toml/Cargo.lock chỉ bump root
package0.3.3→0.3.4; README/docs/CAI_DAT, verification và WORKLOG ghi bản tải mới.
Không đổi workflow/packaging. Dùng Windows preview workflow và draft uploader
đã xác minh, tag v0.3.4-windows-preview.1; giữ prerelease/non-latest và repo private.
Thiếu máy Windows/DPI/perf không được ghi là passed; giao bản thử có giới hạn rõ.

Regression bổ sung sau burst native: normal Markdown body và pre-measure dùng
chung CHAT_BODY_FONT_SIZE=14pt. Không đo14pt rồi vẽ15pt gây xuống dòng sớm.
Test phải quan sát galley của câu ngắn và xác nhận1row khi còn đủ chiều ngang.
