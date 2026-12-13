# Minimalist Cyberpunk/Mocha — bằng chứng13/12/2026

Theo [spec](../specs/minimal-cyberpunk-ui/spec.md), [contracts](../specs/minimal-cyberpunk-ui/contracts.md)
và [execution plan](../specs/minimal-cyberpunk-ui/execution-plan.md).

## Phạm vi runtime

- Dedicated `zalite-icons` family, glyph ink-centered painter và inline icon/text
  tách font theo section. Audit56constant theo cmap của font đóng gói; sửa camera,
  shield-check, newspaper và contact. Không đặt font icon trước font chữ vì đã
  tái hiện việc font icon làm mất chữ thường; regression test giữ tiếng Việt ở
  proportional font. Không sửa font binary hoặc thêm dependency.
- Sidebar đo/elide riêng title/snippet, reserve time/badge; header đo Zavi/action
  strip trước title, thu pill hoặc đưa strip vào menu dùng cùng callbacks.
  Ctrl+F hoạt động cả khi strip ở menu. Gear mở trực tiếp Settings; menu tài
  khoản ở avatar. Dưới760logical point sidebar chỉ-avatar để dành chỗ chat.
- Composer floating16pt, một viền,1–5dòng; send32pt, icon riêng font. Bubble
  outgoing mauve/ink tối, incoming Surface0, max70%/520pt; padding thích ứng.
  Giữ cluster, action, message DTO và toàn bộ transport/DB/auth/realtime budget.
- Fix chiều rộng ảnh/call/file/voice và URL500ký tự. Bỏ fixed lower clamp gây
  panic khi max_width<160; wrap placeholder và full bare URL. Các nhãn trạng
  thái Read/Pending/Failed có màu riêng đạt tương phản trên mauve; call card dùng
  metadata sáng theo nền thực, file/link/ảnh thiếu preview không dùng ink sai nền.
- Neon tĩnh: RGB/HEX/preset, brightness/on-off, preview-only draft, Apply một
  lần, Cancel/reset; malformed neon chỉ fallback riêng field, không reset các
  settings khác. Worker SaveAppSettings cũ lưu; enqueue fail giữ draft và phục
  hồi cấu hình commit, lỗi hiện tại card. Không tuyên bố enqueue là durable ACK.
- Halo≤3stroke, clip culling trước allocation, không timer/texture/blur pass mới;
  outgoing dùng nửa brightness để tránh viền dày. Focus outline More độc lập
  neon và theo light/dark visuals, WidgetInfo có tên/disabled state.

## Kiểm thử cục bộ

Linux library trước bump version:423passed/0failed/3ignored. Ba ignored gồm
hai ca cũ và benchmark merge realtime chủ động của0.3.3; không bị xóa để làm xanh.
Bản cuối3643cbb: **424passed/0failed/3ignored** (7,50s runtime test).
Normal/list body và premeasurement dùng chung14pt; regression galley thật
xác nhận tin ngắn tiếng Việt giữ một dòng. Heading giữ phân cấp riêng.

Các regression có ý nghĩa: cấu hình cũ/neon malformed/brightness999 và âm;
HEX sai/preview commit một lần; halo chỉ thêm shape cho target visible+enabled;
không gán font icon cho chữ Việt; row/trailing/header geometry; contrast status
>=4.5:1; loaded/missing photo, call/file/voice và token/URL dài ở240pt không
panic/không mở rộng row. Native fake preview không có worker mạng.

Clippy bản cuối3643cbb: baseline115 và candidate113 chữ ký file+message, không thêm diagnostic;
hai cảnh báo clamp cũ biến mất. `-D warnings` **vẫn không qua** do nợ lint cũ,
không ghi lint sạch. Whitespace diff được kiểm tra, chỉ format3module mới.

## Review độc lập và native UI

Reviewer `ui_independent_review`, read-only, không sửa implementation:

| Vòng | Điểm | Kết quả |
|---|---|---|
| V1 |8,0/10 | Bố cục chính rõ hơn; phát hiện contrast status/card và narrow-media clamp; đã sửa và test |
| V2 |8,8/10 | Không P0/P1 mới trong5trạng thái; sidebar600px rộng và halo dày làP2 |
| V3 |9,1/10 | Avatar sidebar, composer1viền/halo nhẹ, ảnh/file/call gọn; không showstopper mới |

V3 rubric: đọc/phân cấp1,85/2; overlap1,95/2; icon1,35/1,5;
spacing1,40/1,5; màu/neon1,35/1,5; responsive/focus/error1,20/1,5.
Không ép10/10. CònP2: nhiều icon toolbar cần tooltip; call card dùng xanh trạng
thái khá nổi; sidebar avatar cần tooltip để phân biệt hội thoại.

Ảnh ngoài repo, hoàn toàn dữ liệu giả:
- `/workspace/zalite-cyber-v1.png`: wide4tin, trước fixes.
- `/workspace/zalite-cyber-v2.png`: wide/Read/timestamp.
- `/workspace/zalite-cyber-v2-narrow.png`: native600x632trước collapse mới.
- `/workspace/zalite-cyber-narrow-menu.png`: Ctrl+F và menu4action.
- `/workspace/zalite-neon-settings-v2.png`, `zalite-neon-invalid-hex.png`: controls
  và lỗi tại chỗ/Applydisabled, chưa có live-preview pill ở các capture này.
- `/workspace/zalite-cyber-v2-media.png`: tên dài/badge999, ảnh thiếu preview/file/call.
- `/workspace/zalite-cyber-v3-narrow-media.png`: native600x632 sau collapse,
  avatar sidebar, text/media trong cột, placeholder icon tối trên mauve.

Kích thước là native pixel được Sky quan sát; zoom egui0.9. Cloud window manager
ban đầu áp cùng geometry1188x848 dù fixture xin kích thước khác; đã resize
cửa sổ native bằng WM và xác nhận600x632, không coi CLIflag là bằng chứng resize.

## Kiểm tra native của source cuối3643cbb

- `/workspace/zalite-mocha-0.3.4.png`: giao diện mặc định, toàn bộ dữ liệu giả.
- `/workspace/zalite-034-burst-final.png` và log cùng tên `.log`: inject1000,
  count1004 tại7/15/30s, composer130pt; tin ngắn không wrap sớm. Không đo CPU/RAM.
- `/workspace/zalite-icon-atlas-034.png`: kiểm tra trực quan56glyph.
- `/workspace/zalite-neon-preview-034.png`: preview pill.
- `/workspace/zalite-neon-save-error-034.png`: đổi Sapphire, Apply khi không có
  worker hiện lỗi và giữ draft. `/workspace/zalite-neon-cancel-034.png`: Hủy
  phục hồi Mauve, xóa lỗi, Apply disabled.
- Reviewer đọc lại diff font cuối: không thấy blocker mới; không chấm lại điểm.

## Windows build và gói đã xác minh

- Run [49105735477](https://github.com/giaphudthw123-ctrl/zalite-windows-android/actions/runs/49105735477),
  source `3643cbb5cf6581802fc07079bede674434d250e3`: **429passed/0failed/3ignored**,
  release build và `--version` đạt, trả `Zalite v0.3.4`.
- Default/On/Off GUI probe đều chưa đạt: runner thiếu OpenGL2.0+.
  `BUILD_INFO.lifecycle_probe=failure`; không dùng job xanh làm bằng chứng GUI.
- Artifact app16673409293; logs16673633373. Cả hai archive digest khớp API trước
  khi đọc. ZIP có đúng6entry, `zalite.exe`, không có `ctdozlite.exe`;
  source/target/EXE checksum/AMD64 PE khớp. Gói chưa ký số.
- ZIP19942319bytes SHA256 `486dcb756b9d9705174d4be8e11d70574ce531dba5d3ed065f9a84424369dacc`.
- EXE45753856bytes SHA256 `008e9b231f94539969ef0e7856309a1b88b541d3154e1b1b563849223becbc30`.
- Local ZIP nguyên byte: `/workspace/Zalite-Windows-x64-0.3.4.zip`.
  Đã phát hành [v0.3.4-windows-preview.1](https://github.com/giaphudthw123-ctrl/zalite-windows-android/releases/tag/v0.3.4-windows-preview.1),
  prerelease, make_latest=false. Uploader49108547432 thành công;7asset API digest/size
  khớp byte cục bộ trước khi publish, tag trỏ đúng source3643cbb.

## Giới hạn

Không đăng nhập, gửi tin thật hoặc thay session. Native Cloud Linux không phải
Windows/DPI100/125/150/200%. Chưa có matched whole-app frame p95/RAM/CPU trên máy
8GB/i5-12400; không khẳng định đã đạt hồi quy<=10% hay sửa leak. Burst IDs/order
vẫn được regression test nhưng không phải nghiệm thu tài khoản thật. Các gate
này vẫn mở; chỉ giao prerelease với BUILD_INFO đúng kết quả thực tế.
