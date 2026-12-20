# ZaLite Windows — đổi chat, Kho ảnh và tải bù

Đối chứng là mã của `v0.3.10-windows-preview.2` (`ab8d7bb`), với tài liệu cập nhật ở `6c7b348`. Đợt này áp dụng PC-01 và phần lưới Kho lưu trữ của PC-02 trong bản thảo PC/Web. Vị trí tin, việc giữ hội thoại khi sự kiện nền về muộn, tải trang lịch sử, bình chọn và lỗi ảnh cũ là các điểm hồi quy.

## Phiếu QA và kiểm thử hồi quy

| Mã | Mức | Tái hiện | Tiêu chí | Bằng chứng trước bản vá |
| --- | --- | --- | --- | --- |
| PC02-01 | High | Mở Kho ảnh ở chat 1.000 tin, 52 ảnh. Đo lần vẽ đầu rồi cuộn sâu. `src/gui/workspace.rs`. | Chỉ yêu cầu thumbnail của ô nhìn thấy. Cuộn tải được mục mới. Bố cục, bộ lọc và đường mở ảnh giữ nguyên. | Test đỏ yêu cầu 52/52 thumbnail ngay lần vẽ đầu. |
| PC01-01 | High | Đang ở cuối chat, nhận 600 dòng rồi 600 dòng chồng 200 ID từ hai snapshot. `src/gui.rs` và đường trả trang trong `src/gui/worker.rs`. | Giữ cả 1.000 tin đúng thứ tự, không trùng, không báo chưa đọc cho replay. Vùng vẽ ở cuối giữ 60 dòng. Yêu cầu tải cũ còn hiệu lực và người đang đọc tiếp tục có hàng cũ để định vị. | Test đỏ giữ đủ 1.000 tin nhưng tăng giới hạn vẽ từ 60 lên 1.059 dòng. |

## Đối chiếu Zalo PC bằng REA

REA 7.1.0 kiểm kê ASAR 26.11.12 cài trên Windows và xác nhận `pc-dist/sync-v2-sub-worker.0cd2e653e67efaa4bf4b.js` là một worker riêng theo tên entry trong gói. Bằng chứng `ev_71aa8235dc15ff4792e46c7fd95a730c64900c3bbea8d16d889654fa257b2e69`. Quét có giới hạn các ký hiệu liên quan trong chính entry tìm thấy `postMessage`, `onmessage`, `messageBatch` và `getLastMessageId`. Lần khảo sát 26.12.10 cũng đã xác nhận bundle hiển thị và module tiện ích media. Kích thước lô tải bù, chiến lược retry và phép khử trùng lặp của Zalo PC chưa được xác nhận từ runtime.

ZaLite đã có worker, lô gộp tối đa 64 sự kiện realtime/512 tin và điểm nhường UI sau 8 ms giữa các sự kiện. Bản vá tận dụng các đường sẵn có, phân biệt snapshot nền với kết quả tải thêm do dòng thời gian yêu cầu. Tài khoản, giao thức và lưu tin vào SQLite tiếp tục qua đường hiện hành.

## Fixture desktop và phép đo

Ví dụ `compact-chat-preview` với feature `ui-preview` và cờ `--workload` dùng worker giả. Ba hội thoại gồm chat chữ, kho 52 ảnh và nhóm có poll, link, tệp. Khi đến 5 giây, worker đưa dạng tải bù chồng ID qua hàng đợi GUI thật. Nút gửi nhận xác nhận và một câu trả lời giả lập. Ảnh mẫu đầu lỗi có thể thử lại. Bình chọn thay đổi theo dữ liệu giả. Luồng này không cần tài khoản Zalo.

| Kiểm tra Windows | Kết quả |
| --- | --- |
| Rust library suite | 527 đạt, 0 lỗi, 3 bỏ qua. |
| Kho ảnh, ca tách timeline | 52 → 12 thumbnail được yêu cầu lúc mở. Cuộn xuống yêu cầu ảnh ở cuối lưới. |
| Nhận dồn 1.000 tin | Hai lô chồng 200 ID. Có đủ 1.000 tin duy nhất, đúng đầu/cuối và chưa đọc không tăng. Giới hạn vẽ ở cuối chat là 60 dòng. Test thêm kiểm tra trang tải cũ đúng hội thoại, giữ hàng đọc khi tin được thêm phía trước hoặc phía sau. |
| QA độc lập trên desktop | Kho 52 ảnh, cuộn lưới và mở ảnh. Chat đủ 1.000 tin, mới nhất đến 999. Gửi một tin Unicode, nhận đúng một phản hồi mô phỏng. Bỏ phiếu, đổi lựa chọn rồi hủy. |
| Thử lại ảnh trên desktop | Coder xác nhận ảnh mẫu 51 xuất hiện sau khi bấm thử lại. Caption và vị trí ô giữ nguyên. |
| Tệp và liên kết | QA kiểm tra mở modal PDF và lọc liên kết trên đối chứng. Fixture `--workload` của bản vá thiếu metadata tệp hợp lệ nên mục PDF mẫu xuất hiện dưới Link. |

Đơn vị độc lập đạt ba luồng đã quan sát gồm Kho ảnh, gửi/nhận mô phỏng và bình chọn. Phiên QA kết thúc do giới hạn sử dụng trong khi kiểm tra thử lại ảnh, nên ca này được Coder thực hiện và lưu ảnh trước/sau. Hiệu năng qua tài khoản thật và ngưỡng nghiệm thu 30 lần đổi chat trên bản Release vẫn đang mở.

### Đối chiếu CPU và bộ nhớ khi tải bù

Đo riêng tiến trình fixture Windows Debug theo thứ tự A/B/B/A. Mỗi lần dùng hồ sơ tạm riêng và cùng dữ liệu. Các số CPU là thời gian CPU cộng dồn. Bộ nhớ lấy đỉnh trong giây thứ 4–8 của mỗi lượt, quanh đợt bơm ở giây thứ 5.

| Số đo | Đối chứng | Bản vá |
| --- | ---: | ---: |
| CPU tích lũy (giây CPU) | 0,95–1,55 | 0,19–0,22 |
| Working Set (MiB) | 188,0–200,2 | 171,0 |
| Private Bytes (MiB) | 118,9 | 103,0–104,4 |
| Tin giữ lại trong chat mục tiêu | 1.000 | 1.000 |
| Giới hạn vùng vẽ sau đợt tải | 1.008 | 60 |

Ở fixture đo native, 52 ảnh được đặt ở 52 tin đầu ngay lúc mở ứng dụng. Timeline và Kho ảnh cùng dùng chung bộ đệm nên bộ đếm tổng của cả hai đường đều đạt 52. Mức 52 → 12 đến từ ca tách riêng Kho ảnh, với 948 tin chữ nằm sau 52 ảnh. Khi người dùng đang đọc lịch sử, bản vá ưu tiên giữ hàng đang đọc và có thể vẫn mở rộng vùng vẽ. Kịch bản đó có kiểm thử trạng thái, còn phép đo tải CPU riêng đang mở.
