# ZaLite Windows · Cùng một nội dung trong chat và Kho

**Quyết định ngày 21/12/2026.** Khi bấm cùng video Zalo trong tin nhắn hoặc Kho, người dùng phải thấy cùng trình phát trong ZaLite. Ảnh và tài liệu được hỗ trợ dùng trình xem sẵn có. Chủ máy đã chọn **giữ cách mở link web thông thường hiện tại**. Giữ bố cục, cài đặt, tính năng tải xuống, nút mở ngoài chủ động và phiên đăng nhập. Phiên này chỉ lập kế hoạch. Một người thực hiện mỗi lúc.

**Thứ tự bàn giao** · [1. Video và phát trong ứng dụng](../../superpowers/plans/2026-12-21-native-video.md) → [2. Lộc thống nhất các điểm mở còn lại](../../superpowers/plans/2026-12-21-shared-media-loc.md). Đóng lượt sửa trước, ghi kết quả rồi mới sang lượt tiếp theo.

## Vì sao vẫn mở trình duyệt

[Bản thảo PC/Web ngày 19/12](zalite-pc-web-draft.md#L21) đã yêu cầu mở đúng mục ở PC-02 và giữ cách xử lý tệp, link ở PC-04. Khi đó chưa có ca bắt buộc bấm cùng một video ở cả hai nơi và đếm lệnh mở trình duyệt. V1 bổ sung ca này, V2–V4 tiếp tục từ lúc đã bấm cho đến khi thực sự thấy hình.

ZaLite là ứng dụng Rust/egui. Khi chạy GUI, phần xin mã đăng nhập đi qua [RequestQr](../../../src/gui/worker.rs#L1822) và [mô-đun QR](../../../src/qr.rs#L142). Trong đường mở cũ, chính [hàm mở URL ngoài](../../../src/gui/messages.rs#L303) gọi trình duyệt Windows. Việc bấm video trong Kho từng đi thẳng vào hàm này. Thay đổi cấu hình QR không loại được nhánh đó. Mã tĩnh không cho biết máy chủ phân loại phiên đang dùng thế nào.

Đối chứng là [Win21 Safe](../../verification/2026-12-21-win21-safe.md) x64, mã SHA-256 đã kiểm tra lại là `5FDC343DE83D72A5D3751F836BA94DAD261B9C6917668B4CB72C167B6552CE7D`. Cây làm việc trên nhánh `fix/state-consistency-audit` có thay đổi cục bộ sau bản này. Không lấy kết quả 598 test của Win21 làm kết quả cho phần video đang sửa.

| Mã | Bằng chứng tại TIN | Kết luận và chỗ cần kiểm tiếp |
|---|---|---|
| V1 · Cao | Bản lưu `target/hai-win21/b2-before/src/gui/workspace.rs` dòng 2531 gọi `open_external_url(full_u)`. Chat lại gửi `StartVideo`. Trong cây hiện tại [Kho](../../../src/gui/workspace.rs#L2643) và [chat](../../../src/gui/workspace.rs#L4946) đã cùng gọi [open_video](../../../src/gui/workspace.rs#L189). | Đã có sửa dở. Cần bấm thật ở cả hai vị trí, kiểm tra số lần mở trình duyệt bằng 0. |
| V2 · Cao | `target/hai-win21/v1-red.log` ghi một ca lấy ảnh bìa JPEG thay nguồn video. [Bộ chọn URL](../../../src/chat.rs#L6363) và [ca kiểm tra](../../../src/chat.rs#L11159) đã hiện diện ở cây hiện tại. | Đã tái hiện nhầm nguồn với dữ liệu thử. Chưa xác định đây là nguyên nhân của video cụ thể đứng ở 00:00. Hai ảnh tạm người dùng gửi không còn ở đường dẫn đã cung cấp. |
| V3 · Cao | [Worker](../../../src/gui/worker.rs#L1228) dùng tệp đã có hoặc chờ tải hết rồi mới phát. [Bộ tải](../../../src/media_resources.rs#L232) ghi tệp theo luồng. [Trình phát](../../../src/video_player.rs#L194) báo bắt đầu trước khi nhận khung hình đầu. | Phân biệt chờ tải, cache sai, hết hạn, thiếu FFmpeg, lỗi khởi chạy và không giải mã được. Đếm khung hình thật. |
| V4 · Cao | [Đổi nguồn và dừng](../../../src/gui/worker.rs#L1324) có lệnh hủy chung. [Tua và phát tiếp](../../../src/gui/modals.rs#L87) dùng URL đã lưu. [Đóng trình phát cũ](../../../src/gui/workspace.rs#L200) chủ yếu so tài khoản và hội thoại. | Kiểm tra lệnh cũ đến muộn, thu hồi, khóa, đổi phiên cùng tài khoản và nguồn mới khi số tin không đổi. |
| M1 · Cao | [Kho](../../../src/gui/workspace.rs#L68) tự phân loại từ các tin đang nạp. [Khóa cache Kho](../../../src/gui/workspace.rs#L211) so ID hội thoại và số tin. Có các điểm xóa cache khi lưu hoặc nạp trang. | Kiểm thử thay nội dung cùng số hàng, đổi URL, thêm trang cũ, thu hồi. Chưa kết luận mọi lần thay metadata đều làm Kho cũ. |
| M2 · Cao | Ảnh ở [chat](../../../src/gui/workspace.rs#L4904), [Kho](../../../src/gui/workspace.rs#L2645) và [menu](../../../src/gui/messages.rs#L5093) tự ghép thông tin. Kho dùng tên hội thoại và để trống giờ. [Ảnh hết hạn](../../../src/gui/messages.rs#L3248) có đường mở ngoài. | Dùng người gửi, thời gian, nguồn ảnh và hành vi phục hồi của chính tin đó. Giữ nút mở ngoài có chủ ý. |
| M3 · Cao | [Tệp ở chat](../../../src/gui/workspace.rs#L4933) dùng [attachment_key](../../../src/gui/doc_preview_ui.rs#L35), [Kho](../../../src/gui/workspace.rs#L2704) dùng mã tin trực tiếp và luôn tải. [Menu lưu](../../../src/gui/messages.rs#L5123) lấy URL riêng. | Hai khóa có thể khiến bấm tải hai lần hoặc tìm sai bản đã tải. Kiểm tra riêng PDF, tài liệu, tệp không hỗ trợ và lưu video. |
| M4 · Cao | [Chat nhận riêng ghi âm](../../../src/gui/messages.rs#L3437), trong khi [hàm nhận tệp](../../../src/gui/messages.rs#L3973) nhận cả tiền tố tin thoại. | Ngăn nhầm ghi âm thành tệp hay liên kết, giữ khả năng lưu khi đã có. Kiểm tra GIF, sticker, bình chọn và ảnh có chú thích. |
| M5 · Cao | [Thẻ link](../../../src/gui/messages.rs#L2914), [chữ có liên kết](../../../src/gui/messages.rs#L2454), [Kho](../../../src/gui/workspace.rs#L2765) dùng các nhánh khác nhau. [Tên người dùng trong Kho](../../../src/gui/workspace.rs#L6456) có thể chọn hội thoại theo tên hiển thị. | Dùng cùng phân loại Zalo. Không mở nhầm người trùng tên. Link web thường giữ hành vi hiện tại. |
| M6 · Cao | `target/hai-win21/b2-red.log` và `b2-test.patch` ghi sai lệch vị trí hàng dưới khi ảnh bìa hoặc ảnh xem trước link đến muộn. | Ca thử nằm ở bản vá rời. Cần đưa đúng ca vào kiểm thử, tách khỏi sửa phát video. |

## Đối chiếu Zalux-R

Đọc mã nguồn công khai tại [bản b9cbe38](https://github.com/todo-laterx/zalux-r/commit/b9cbe38c59d3f09945ea0cc086fc06c93b3ebbbd). Các lựa chọn dưới đây chỉ chuyển cách tổ chức công việc sang Rust/egui hiện có.

| Cơ chế kiểm tra được | Áp dụng ở ZaLite |
|---|---|
| [Bong bóng chat](https://github.com/todo-laterx/zalux-r/blob/b9cbe38c59d3f09945ea0cc086fc06c93b3ebbbd/src/ui/bubbles.rs#L3817-L3823) và [Kho](https://github.com/todo-laterx/zalux-r/blob/b9cbe38c59d3f09945ea0cc086fc06c93b3ebbbd/src/ui/info.rs#L6749-L6761) chuyển lựa chọn vào [cùng trình xem](https://github.com/todo-laterx/zalux-r/blob/b9cbe38c59d3f09945ea0cc086fc06c93b3ebbbd/src/app/chat_actions.rs#L8257-L8316). | Giữ một điểm nhận thao tác, xét lại tin hiện tại khi bấm. Chỉ nhận dữ liệu nạp muộn nếu còn đúng phiên và hội thoại. Tránh sao chép cả thư viện ảnh ở mỗi khung. |
| [Tách ảnh bìa và nguồn gốc](https://github.com/todo-laterx/zalux-r/blob/b9cbe38c59d3f09945ea0cc086fc06c93b3ebbbd/src/ui/media.rs#L237-L256), [kiểm tra video nền](https://github.com/todo-laterx/zalux-r/blob/b9cbe38c59d3f09945ea0cc086fc06c93b3ebbbd/src/ui/lightbox.rs#L478-L521). | Không áp điều kiện bắt buộc có đuôi MP4 vì có URL hợp lệ không có đuôi. Giữ giới hạn và cơ chế tải riêng của ZaLite. Không chuyển ra web khi phát lỗi. |
| [Zalux-R có đường QR PC](https://github.com/todo-laterx/zalux-r/blob/b9cbe38c59d3f09945ea0cc086fc06c93b3ebbbd/crates/zalo-app/src/session.rs#L243-L260). | Chỉ dùng làm tham chiếu. Không lấy đó làm bằng chứng rằng đổi phiên sẽ cải thiện RAM, CPU hoặc khả năng phát. Giữ [ranh giới nghiên cứu PC](spec.md) và [kết quả quan sát trước](../../verification/2026-12-19-pc-chat-workload.md). |

## Điều kiện bàn giao

- Mỗi nguồn mở cùng một tin phải cho cùng loại nội dung, cùng tài khoản, người gửi, thời gian, trạng thái tải và kết quả. Phân biệt rõ bấm xem, lưu tệp, hiện trong thư mục và chủ động mở ngoài.
- Video có dữ liệu hợp lệ phải hiện hình và chạy thời gian. Nếu không phát được, có lý do hoặc trạng thái đang tải thực sự. Không để 00:00 vô hạn. Không đánh dấu đạt chỉ vì cửa sổ đã hiện.
- Đối chiếu cả khi nhận trực tiếp, nạp lại SQLite, tải bù và thay đổi số trang. Không dùng kết quả hiệu năng mô phỏng thay cho bản Release trên hồ sơ thật.
- Không đổi giao diện, cấu hình, chủ đề, schema, giới hạn cache, quyền truy cập, cách đăng nhập hay giao thức. Không sao chép mã hoặc tài sản từ ứng dụng khác.
