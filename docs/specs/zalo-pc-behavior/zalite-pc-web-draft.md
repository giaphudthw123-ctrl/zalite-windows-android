# Bản thảo ZaLite Windows — tham chiếu Zalo PC và Zalo Web

**Trạng thái** · Bản thảo 0.1, ngày 19/12/2026. Mốc đối chiếu của ZaLite là `v0.3.10-windows-preview.2` (`ab8d7bb`). Mục tiêu là hạ tải CPU khi đổi hội thoại, giữ khung chat ổn định và hoàn thiện các luồng ảnh, tin nhắn, liên kết, tệp và bình chọn. Giao diện, định dạng dữ liệu, đồng bộ và cài đặt của Preview 2 là chuẩn hồi quy, trừ hành vi lỗi hoặc giới hạn cục bộ được xác nhận trong đặc tả này.

## Bằng chứng đang có

| Nguồn | Quan sát | Ý nghĩa cho ZaLite |
| --- | --- | --- |
| Zalo PC cài trên Windows | Registry ghi `26.11.12`. Thư mục cài còn có `26.12.10` với Electron, `resources/app.asar`, bundle `pc-dist`, worker JavaScript, tiến trình tiện ích media và module native có tên `zimage` và `mp4thumb`. SHA-256 của ASAR `26.12.10` là `44213be62a4fd1e326ab52dbddb333d4d35ed897e566d5a51318c28a593061c8`, trùng lần kiểm kê từ bộ cài. | PC có các thành phần xử lý bên ngoài phần hiển thị. Kiểm kê tĩnh chưa chứng minh lúc nào các thành phần chạy, số tin mỗi lần tải, chính sách cache hoặc lợi ích CPU khi đổi chat. |
| ZaLite Preview 2 | Khung tin bắt đầu với 60 tin gần nhất. Ảnh trong tin nhắn đã có kiểm tra vùng nhìn thấy. Khi mở Kho lưu trữ, danh mục media/file/link duyệt lịch sử của hội thoại mỗi lượt vẽ và thumbnail trong lưới có thể được yêu cầu ngoài vùng cuộn. | Kiểm thử riêng số thumbnail được yêu cầu lúc mở và đổi hội thoại. Đo riêng chi phí dựng danh mục và chi phí ảnh trước khi bổ sung cache. |
| Ảnh lỗi do người dùng gửi | Bong bóng báo tải ảnh lỗi trong khi chữ đi kèm vẫn hiển thị. | Bổ sung fixture ảnh và chữ chung một tin. Tái hiện với thumbnail còn dùng được, ảnh gốc lỗi, cả hai URL lỗi và mất mạng tạm thời. Ảnh chụp chưa xác định được nguyên nhân tải lỗi. |
| Đo Windows 19/12 | Đợt tải sau đăng nhập của Preview 2 đạt 60,9% CPU, 807,6 MiB Working Set và 742,3 MiB Private Bytes. Hai mẫu sau khoảng 30 giây và 2 phút dùng mốc kết thúc ước tính. | Đây là số liệu cho đợt tải sau đăng nhập. Đổi chat cần benchmark riêng. Người dùng quan sát đỉnh CPU khi đổi tab/chat và ứng dụng ổn định sau đó. |

ZaLite hiện có giao diện Rust/egui, SQLite và worker Tokio. Luồng gửi chữ dùng lớp `text_transport` riêng. Phương án bản thảo là dùng hành vi quan sát được trên Zalo PC làm tham chiếu, dùng Zalo Web để đối chiếu những luồng sẵn có và triển khai trong các điểm mở rộng của ZaLite. Tập trung vào phần công việc chạy khi đổi hội thoại trước khi cân nhắc backend mới. Mọi đề xuất tích hợp PC có tác động tới giao thức cần đặc tả riêng, giao diện tích hợp được hỗ trợ và bằng chứng về lợi ích thực tế. Mã và tài nguyên của Zalo chỉ là tài liệu đối chiếu.

## Yêu cầu và tiêu chí nghiệm thu

| Mã | Yêu cầu | Điều kiện đạt |
| --- | --- | --- |
| PC-01 | **Đổi hội thoại.** Ưu tiên dữ liệu gần nhất đã có cục bộ. Giữ mốc cuộn khi nội dung được bổ sung và ràng buộc kết quả nền với hội thoại đã yêu cầu nó. | Chuyển A → B → A nhanh; dữ liệu và ảnh về trễ không hiện nhầm hội thoại. Tiêu đề, composer và tin gần nhất đúng nhóm. Ảnh hoàn tất tải không làm nhảy mốc cuộn. Tải lịch sử và nhảy tới tin được trích dẫn vẫn hoạt động. |
| PC-02 | **Ảnh và video.** Giữ kích thước ô đã dành chỗ. Lưới Kho lưu trữ đặt ô theo bố cục hiện có và chỉ yêu cầu thumbnail khi ô vào vùng nhìn thấy. Đối chiếu chiến lược thumbnail và ảnh gốc với PC trước khi sửa luồng ảnh trong tin. | Fixture 1.000 tin và 52 mục media. Lượt mở chỉ tạo yêu cầu thumbnail cho các ô có thể nhìn thấy. Cuộn xuống tải được mục mới. Caption tiếng Việt và emoji hiện trong mọi trạng thái tải. Xử lý thumbnail còn tốt, ảnh gốc lỗi, mất mạng và bấm thử lại liên tục. Mở ảnh HD hoặc video giữ đúng mục đã chọn. |
| PC-03 | **Tin nhắn.** Giữ đúng hội thoại, ID tin, thứ tự và trạng thái gửi. So lại các đường gửi chữ, ảnh kèm chữ, đề cập thành viên, liên kết và tệp trước khi thay đổi. | Tiếng Việt, emoji, chuỗi dài, trống, chỉ dấu cách và mạng chậm. Một thao tác gửi hợp lệ tạo một tin. Hai thao tác riêng biệt với cùng nội dung vẫn tạo hai tin. Xác nhận về muộn và kết quả đến lặp không nhân đôi tin. Bản nháp và tin đến vẫn hoạt động khi chuyển chat. |
| PC-04 | **Liên kết và tệp.** Giữ phân loại hiện hành và kiểm tra công việc tạo preview hoặc tra metadata có làm chậm đổi chat hay gửi tin. Tách chi phí này khỏi dựng khung chat nếu đo xác nhận. | Link lỗi vẫn đọc và bấm được theo hành vi hiện tại. Metadata về muộn chỉ cập nhật đúng tin. Tên tệp, lỗi tải/hủy tải và phân loại ảnh, video, tệp thường hoạt động với dữ liệu mới và lịch sử. Các tab Kho lưu trữ giữ số mục, thứ tự và bộ lọc. |
| PC-05 | **Bình chọn.** Dựa vào kiểu tin, ID cuộc bình chọn và dữ liệu hợp lệ. Giữ trạng thái đã xác nhận nếu lỗi hoặc kết quả về sai nhóm, dùng cơ chế quản lý bình chọn sẵn có. | Ảnh kèm chữ không biến thành bình chọn. Bỏ phiếu, đổi hoặc bỏ lựa chọn theo quyền hiện có. Tin thông báo cập nhật, bình chọn đóng hoặc dữ liệu thiếu được hiển thị đúng trạng thái. Chuyển nhóm lúc kết quả đang về không làm đổi bình chọn của nhóm mới. |
| PC-06 | **Gửi liên tiếp.** Kiểm kê các trần do ZaLite tự đặt lên tổng số lượt gửi hợp lệ. Bỏ trần đếm tổng đã xác nhận nếu tồn tại. Giữ xác thực, quyền, giới hạn máy chủ, kiểm tra dữ liệu, chống gửi trùng và giới hạn tác vụ đồng thời. | Fixture cục bộ gửi tuần tự vượt trần cũ nếu tìm thấy, với xác nhận hợp lệ cho từng lượt. Không mất tin hoặc tạo tin trùng. Khi máy chủ báo giới hạn, ZaLite hiển thị đúng lỗi, đợi theo chỉ dẫn khi có và giữ khả năng gửi tiếp sau đó. Không diễn giải “vô hạn” thành tốc độ vô hạn hoặc quyền gửi ngoài giới hạn của Zalo. |
| PC-07 | **Hội thoại ẩn.** Giữ hợp đồng ở đặc tả hội thoại ẩn. Nếu thay cách tải, áp dụng cùng quy tắc lọc trước khi hiển thị hoặc tạo preview. | Hội thoại đang khóa không xuất hiện qua đổi tab, tìm kiếm thường, thumbnail, preview hoặc kết quả nền về trễ. Thử khóa lại, đổi tài khoản và cửa sổ hẹp bằng dữ liệu giả. |

Trong bản thảo, “vô hạn lần nhắn” nghĩa là ZaLite không tự khóa sau một tổng số lượt gửi hợp lệ. Chưa thấy quota cộng dồn trong các đường gửi chữ và dispatch đã rà. Cần kiểm kê các đường đính kèm, gửi lại và khôi phục sau reconnect trước khi kết luận lượt nào đang vướng giới hạn cục bộ. Nếu không phát hiện quota như vậy, giữ mã hiện có và bổ sung ca kiểm thử gửi liên tiếp.

## Kế hoạch theo cụm

1. **M0 · Đo chuẩn và đối chiếu hành vi.** QA dùng bộ cài hiện có và REA để ghi phiên bản, hash và bằng chứng về thành phần hiển thị/worker/media. Đo runtime Windows bằng thao tác thủ công do chủ tài khoản thực hiện nếu cần. Chỉ ghi số liệu tiến trình, thời điểm, số tin/ảnh ước tính và trạng thái Kho lưu trữ. So cùng thao tác với ZaLite và Zalo Web nếu cần đối chiếu chức năng. Không lấy tốc độ PC làm bằng chứng cho một cơ chế chỉ thấy qua tên tệp.
2. **M1 · Đổi chat và Kho lưu trữ** (`PC-01`, phần lưới của `PC-02`). Khu vực dự kiến `src/gui/workspace.rs`, kiểm thử đi qua khung chat với fixture. Dùng lại cách kiểm tra hiển thị của timeline. Đo số lượt yêu cầu thumbnail trước/sau, rồi đo lại chi phí dựng danh mục. Các đường mở ảnh/video, bộ lọc, nhảy tới tin và tải tin cũ là điểm hồi quy chính.
3. **M2 · Ảnh và caption** (phần tin nhắn của `PC-02`). Dự kiến `src/gui/messages.rs`, `src/gui/media_cache.rs` nếu cần chỉnh kết quả tải. Đối chiếu ảnh nhỏ và ảnh gốc, kích thước ô, dữ liệu cũ, retry và việc đóng/mở viewer. Giữ giới hạn cache hiện có cho đến khi có phép đo chứng minh cần điều chỉnh.
4. **M3 · Gửi và hiển thị nội dung.** Xử lý thành các cụm nhỏ lần lượt `PC-03`/`PC-06` và `PC-04`. Bắt đầu tại `src/gui/workspace.rs`, `src/gui/worker.rs` và điểm gọi gửi hiện có trong `src/chat.rs`. Tái sử dụng `src/text_transport.rs`. Chốt quy tắc giữ draft, ID và trạng thái trước khi động vào luồng gửi.
5. **M4 · Bình chọn và hồi quy hội thoại ẩn.** Dùng `src/gui/group_polls.rs` và `src/poll.rs` cho `PC-05`. Chạy `PC-07` như kiểm thử hồi quy của các cụm trước, chỉ mở thay đổi lọc hiển thị khi có phiếu lỗi tái hiện được.

Mỗi cụm có phiếu QA độc lập với mã, mức độ, bước tái hiện, vị trí nghi ngờ và tiêu chí đạt. Coder vá cục bộ theo diff sau khi ghi tác động. QA chạy lại fixture và dùng hai kiểu thao tác, gồm nhắn tin qua lại bình thường và đổi chat/bấm gửi liên tục, dữ liệu lỗi, cửa sổ hẹp hoặc mạng chậm.

## Phép đo Windows và điều kiện chốt

- Dùng cùng máy, độ phân giải, chế độ cửa sổ, hồ sơ dữ liệu giả, EXE Release và trạng thái Kho lưu trữ tương ứng. So Preview 2 với bản vá, đảo thứ tự A/B và B/A. Tách lượt cache lạnh, cache ấm và kịch bản nền/đồng bộ đang chạy.
- Mỗi lượt chuyển 30 lần theo cùng thứ tự giữa chat chữ và chat nhiều ảnh, có lượt mở và đóng Kho lưu trữ. Đo p50/p95 thời gian từ click tới khung đúng chat, CPU của tiến trình trong 2 giây đầu, Working Set và Private Bytes theo MiB, số yêu cầu media và số kết quả bị bỏ vì đã đổi hội thoại. Thử riêng ở mức 1.000 tin, 52 media và màn hình hẹp.
- Mục tiêu dự kiến cho M1 là giảm ít nhất 20% CPU-time tích lũy ở kịch bản đổi chat nhiều ảnh có mở Kho lưu trữ so với Preview 2. p95 đổi chat thường và bộ nhớ ở trạng thái ổn định không tăng vượt dao động A/A đo được. Ghi thêm mốc 30 giây và 2 phút để so độ ổn định. Mốc 4–5% CPU khi nhàn rỗi là mục tiêu người dùng nêu, cần nghiệm thu cùng điều kiện với các bản cũ.
- PC-01 đến PC-07 chỉ đóng khi kịch bản chức năng đạt. Báo riêng các số đo mới so với lần đăng nhập ngày 19/12. Ca gửi liên tiếp, lỗi giới hạn từ máy chủ, bình chọn và mở khóa hội thoại đều có fixture cục bộ.

## Tài liệu đối chiếu

- REA 7.1.0 chạy `inspect-desktop-application` trên thư mục cài `26.12.10` của máy Windows, kiểm tra 251 mục và đọc 3.805.296 byte trên 74 tệp. Bằng chứng `ev_8afb1350a41f6b8efae54c25bf552fbf14318971b42e89675f81851d9ed17ff0`. [Kiểm kê bộ cài trước đó](../../verification/2026-12-11-zalo-pc-static-inventory.md) và [đặc tả nghiên cứu Zalo PC](spec.md).
- [Đặc tả hiệu năng Windows](../windows-performance/spec.md) và [hội thoại ẩn](../hidden-chat-and-unread.md).
- Context7 trả tài liệu gần nhất là egui 0.30.0. Hai API `Ui::is_rect_visible` và `ScrollArea::show_viewport` đã được xác nhận trong mã nguồn egui **0.29.1** mà `Cargo.lock` đang dùng. M1 có thể dùng API kiểm tra vùng nhìn thấy vốn đã có trong ZaLite. [Tài liệu egui 0.30.0 về chi phí layout](https://github.com/emilk/egui/tree/0.30.0#cpu-usage).
