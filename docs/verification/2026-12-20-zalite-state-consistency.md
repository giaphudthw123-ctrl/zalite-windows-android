# Rà soát tính nhất quán dữ liệu ZaLite

Mốc rà soát là Preview 2 và hai đợt vá cục bộ sau đó. Phạm vi gồm luồng Windows từ giao diện qua worker tới dịch vụ và SQLite, cùng luồng tải hội thoại và nhận xác nhận gửi trên Android. Kết luận dựa trên lần theo mã và bằng chứng QA có sẵn. Ca chưa chạy được ghi rõ trong bảng. Đây là báo cáo, không bổ sung thay đổi ứng dụng cho các phát hiện mới.

## Vì sao dữ liệu lại được tách

Ứng dụng cần giao diện phản hồi ngay, ảnh độ phân giải khác nhau, lịch sử đọc được khi mất mạng và tác vụ nền có thể về trễ. Tách giao diện, mạng và lưu đĩa cho phép cuộn hoặc đổi chat trong khi phần còn lại đang làm việc. Cache và bản sao hiển thị có thể giúp đọc nhanh nếu mỗi bản sao mang đúng khóa và được làm mới khi nguồn thay đổi.

Điểm nên thống nhất là **định danh, chủ sở hữu và quy tắc cập nhật** của cùng một thực thể. Ví dụ khi ảnh tải lại thành công, dòng tin và Kho ảnh cần nhìn vào cùng trạng thái ảnh xem trước. Trình xem HD có thể giữ texture khác vì chất lượng và chi phí bộ nhớ khác. Đợi máy chủ hoặc SQLite sau mỗi thao tác giao diện sẽ tăng thời gian chờ. Giảm số lần tải, giải mã, sao chép và quét lại mới là phần cần đo để biết hiệu năng có tốt hơn.

## Phát hiện

| Mã | Luồng | Bằng chứng và tác động | Cách kiểm tra tiếp |
| --- | --- | --- | --- |
| SYNC-01 | Ảnh trong chat và Kho ảnh · Cao | **QA đã tái hiện.** Preview 2 lưu ảnh thử lại dưới hậu tố `_r1` còn Kho ảnh đọc khóa gốc. Ảnh hiện trong dòng tin nhưng ô tương ứng vẫn báo thiếu. Bản vá ảnh hiện dùng khóa xem trước chung và giữ từng lần thử bằng vé yêu cầu. [Đường ảnh trong chat](../../src/gui/messages.rs) · [Đường Kho ảnh](../../src/gui/workspace.rs). | Cho URL gốc lỗi và thumbnail hợp lệ. Kiểm cả hai vị trí cùng hiện ảnh. Phân biệt ảnh xem trước với ảnh gốc trong trình xem HD. |
| SYNC-02 | Tên và avatar thành viên · Trung bình | **Rủi ro có dấu vết trực tiếp trong mã.** Cache tra tên và avatar được tái dùng nếu ID nhóm, tổng số hội thoại và số thành viên giống nhau. `GroupMembersLoaded` cập nhật danh sách nhưng không thấy bước vô hiệu hóa cache theo nội dung. Đổi tên hoặc avatar với cùng số thành viên có thể cho tên mới trong danh sách và tên hoặc avatar cũ trong dòng tin. [Cache và xử lý kết quả thành viên](../../src/gui.rs). | Giữ nhóm mở khi một thành viên đổi tên hoặc avatar. So danh sách thành viên với ảnh và tên cạnh tin nhắn trước khi đổi sang nhóm khác. |
| SYNC-03 | Đã đọc và chưa đọc · Cao | **Rủi ro có dấu vết trực tiếp trong mã.** Menu đổi số chưa đọc và tiêu đề cửa sổ ngay, còn worker bỏ kết quả thao tác máy chủ. Mốc đã xem lại được cập nhật qua đường khác trong `Thread.unread` và SQLite. Nếu mạng lỗi hoặc hai thay đổi trả về đảo thứ tự, máy này có thể hiển thị khác máy khác. [Thao tác trên danh sách](../../src/gui/workspace.rs) · [Worker](../../src/gui/worker.rs) · [Trạng thái chưa đọc](../../src/unread.rs). | Thử đánh dấu với lỗi mạng và bấm đổi trạng thái liên tiếp. So badge, dấu chưa đọc, mốc đã xem và trạng thái sau mở lại. |
| SYNC-04 | Ghim hội thoại · Trung bình | **Rủi ro có dấu vết trực tiếp trong mã.** Snapshot ghim từ máy chủ chỉ thêm ID vào cài đặt cục bộ. Danh sách còn đọc cả cài đặt đó khi xác định ghim. Bỏ ghim từ máy khác có thể để lại dấu ghim cũ. Cần xác định cài đặt hiện đại diện cho ghim cục bộ hay là bản sao máy chủ. [Nhận snapshot](../../src/gui.rs) · [Danh sách và lệnh ghim](../../src/gui/workspace.rs). | Ghim tại máy A, bỏ ghim tại máy B rồi làm mới A. Kiểm cả dấu ghim, thứ tự và trạng thái sau khởi động lại. |
| SYNC-05 | Lịch sử trong RAM, SQLite và cache khởi động · Cao về hiệu năng | **Có chi phí thừa theo đường mã.** Một số lần lưu sao chép toàn bộ `self.threads` trên UI rồi đưa snapshot cho worker ghi SQLite và cache JSON. Khi đổi chat, mốc đã xem còn mở SQLite từ luồng riêng. Bộ lưu hiện đã xếp thứ tự snapshot trên worker. Chi phí sao chép, mở kết nối và ghi lặp cần đo trước khi kết luận mức lag hay lệch dữ liệu. [Chụp snapshot](../../src/gui.rs) · [Ghi lịch sử](../../src/gui/worker.rs) · [Cache JSON](../../src/chat.rs) · [SQLite](../../src/store.rs). | Dùng dữ liệu giả có nhiều chat. Đếm snapshot, thời gian sao chép, số lượt mở và ghi SQLite khi đổi chat 30 lần. Tiêm lỗi giữa hai lần ghi và kiểm lần khởi động sau. |
| SYNC-06 | Kho ảnh, tệp và link · Trung bình về hiệu năng | **Có chi phí thừa theo đường mã.** Kho đang mở tạo lại danh sách ảnh, tệp và link từ lịch sử mỗi lần vẽ. Bản vá trước giảm tải thumbnail ngoài vùng cuộn. Việc tính lại danh sách vẫn là một chi phí riêng. Preview link về còn quét các tin trong bộ nhớ để tìm URL phù hợp và có thể kích hoạt một lần lưu toàn bộ. [Tạo danh sách Kho](../../src/gui/workspace.rs) · [Nhận preview link](../../src/gui.rs). | Giữ Kho mở trong chat 1.000 tin và đếm lần duyệt khi chỉ di chuột hoặc ảnh hoàn tất tải. Đo riêng lúc thêm, thu hồi hoặc sửa dữ liệu media. |
| SYNC-07 | Tin vừa gửi và làm mới trên Android · Cao | **Rủi ro có dấu vết trực tiếp trong mã.** Sau xác nhận, Java thêm một dòng tạm vào đối tượng hội thoại, dùng mã lượt gửi. Khi nhận snapshot gần đây, Java thay cả mảng hội thoại. Nếu snapshot được chụp trước khi tin gửi xuất hiện trong phía máy chủ, dòng có thể tạm biến mất. Luồng Android đã kiểm tra tài khoản và thế hệ tải, còn thứ tự xác nhận gửi và snapshot trong cùng tài khoản cần kiểm chứng. [Giao diện Android](../../android/app/src/main/java/org/ctdozlite/mobile/MobileShell.java) · [Tải hội thoại JNI](../../android/native/src/lib.rs). | Đưa xác nhận gửi về trước snapshot cũ, rồi cho snapshot mới về. Kiểm tin vẫn xuất hiện đúng một lần và bản nháp không bị khôi phục nhầm. |

Windows đã có ví dụ hòa giải tốt ở đường xác nhận gửi. `merge_sent_message` ghép theo ID máy chủ hoặc mã lượt gửi và đã có test cho thứ tự xác nhận đảo chiều. Có thể dùng các ca đó làm mẫu kiểm chứng SYNC-07. [Hòa giải tin gửi](../../src/chat.rs) · [Test giao diện Windows](../../src/gui.rs).

## Thứ tự đề xuất nếu tiếp tục sửa

1. Chạy lại SYNC-01 với ảnh gốc lỗi, lưu ảnh màn hình trong chat và Kho ảnh. Đây là ca đã tái hiện trên Windows.
2. Tái hiện SYNC-03 và SYNC-07 với phản hồi mạng đảo thứ tự. Hai ca có thể làm trạng thái đọc hoặc tin vừa gửi hiển thị sai.
3. Kiểm SYNC-02 và SYNC-04 bằng cập nhật vẫn giữ số lượng, đồng thời dùng thay đổi từ thiết bị thứ hai.
4. Đo SYNC-05 và SYNC-06 bằng số bản sao, số lượt ghi và thời gian khung hình. Phép đo tải bù bản Debug đã có. Kết quả đổi chat so sánh hai bản Release vẫn cần chạy để kết luận. [Bằng chứng tải bù](2026-12-19-pc-chat-workload.md).

## Bản vá sau rà soát

| Mã | Cách xử lý | Tiêu chí còn cần xác nhận trên bản cài |
| --- | --- | --- |
| SYNC-01 | Dùng lại bản vá khóa ảnh xem trước chung đã có trên nhánh. | Ảnh tự phục hồi đồng thời trong dòng tin và Kho khi URL ban đầu lỗi. |
| SYNC-02 | Dùng lại danh sách thành viên đã lưu và chặn gửi yêu cầu trùng. Làm mới bảng tra khi dữ liệu thành viên về, kể cả khi số lượng giữ nguyên. Giữ cache nếu làm mới lỗi. | Tên và avatar ở dòng tin, danh sách thành viên và gợi ý nhắc tên khớp nhau sau một lần làm mới. |
| SYNC-03 | Hiện dấu chưa đọc từ cache. Lệnh menu chỉ lưu khi máy chủ xác nhận, giữ tin mới đến trong lúc đợi và bỏ kết quả cũ hơn. | Kiểm trên hai thiết bị và lúc mất mạng. Kiểm badge, mở lại hội thoại và khởi động lại. |
| SYNC-04 | Đối chiếu toàn bộ danh sách ghim ở các điểm làm mới hội thoại. Danh sách hợp lệ có thể bỏ ghim cũ. | Bỏ ghim từ thiết bị thứ hai rồi làm mới ZaLite. Kiểm thứ tự và dấu ghim. |
| SYNC-05 | Gộp yêu cầu tạo snapshot trong cùng lượt xử lý sự kiện. Đưa ghi mốc đã đọc theo thứ tự qua worker và giữ mốc số cao hơn khi có ghi trễ. | Đổi qua lại 30 lần giữa hai chat có cùng dữ liệu trước–sau. Đếm số snapshot và ghi SQLite. |
| SYNC-06 | Tái dùng danh sách Kho giữa các khung hình cho tới khi dữ liệu đổi. Preview của ô soạn dùng cache URL riêng, tránh quét và ghi lịch sử chỉ để cập nhật ô soạn. | Dùng chat 1.000 tin có ảnh, tệp và link. Kiểm Kho khi có tin mới hoặc thu hồi và đo thời gian khung hình. |
| SYNC-07 | Hòa giải tin Android đã được xác nhận với bản làm mới theo tài khoản, loại hội thoại và ID gửi. | Dùng APK gửi tin, nhận kết quả tải cũ rồi tải mới. Tin phải còn đúng một dòng sau khi máy chủ trả về. |

Phần Rust dùng chung của Android trước đó lỗi biên dịch vì trình ghi log gọi `chrono` ngoài bộ phụ thuộc của crate. Bản vá dùng lại cách định dạng giờ UTC có sẵn. Bộ kiểm thử Windows đạt 538 ca, 0 lỗi và 3 bỏ qua. Tám ca Rust và hai ca JUnit cho Android đạt trên Windows. Còn kiểm chứng APK trên thiết bị Android.

Số đo CPU và RAM của bản vá này chưa có. So sánh trên cùng máy và cùng dữ liệu, giữ cùng kích thước cửa sổ và trạng thái Kho ảnh. Ghi riêng CPU tiến trình, Working Set và Private Bytes của ZaLite, cùng thời gian mỗi lần đổi chat.
