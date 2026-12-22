# ZaLite Windows — hiện trạng và kế hoạch giảm RAM, CPU

Ngày nghiên cứu 20/12/2026. Phạm vi là bản Windows `0.3.10-ram-test` ở TIN, dựa trên `27cf68e` cộng bản vá ghi lịch sử theo hội thoại bị thay đổi. Mục tiêu là giảm RAM của cả tiến trình khi dùng chat và khi ẩn xuống khay, đồng thời giữ độ mượt khi cuộn, đổi chat và mở lại. Các bước dưới đây là thiết kế để triển khai theo từng đợt.

## Kết luận và bằng chứng

1. ZaLite chạy Rust với egui/eframe trên Windows. Luồng gửi tin đi từ UI qua worker tới dịch vụ Zalo. Bản đang đo có một tiến trình ZaLite, không có tiến trình con tại mốc lấy mẫu. Việc dùng giao thức dịch vụ Zalo và loại cửa sổ native là hai phần riêng của kiến trúc. [Điểm vào Windows](../../../src/main.rs#L198) · [Worker](../../../src/gui/worker.rs#L646).
2. Bản vá trước giảm khoảng 58,5 MiB Private Bytes **trong lúc chuẩn bị một lượt ghi trên dữ liệu giả 32.000 tin**. Nó chưa bỏ các trang lịch sử mà GUI đang giữ sau khi ghi xong. Do đó có thể giảm đỉnh cấp phát của một đoạn mà người dùng vẫn thấy mức RAM nhàn rỗi cao. [Phép đo của bản vá trước](../../verification/2026-12-20-windows-background-ram.md).
3. Khác biệt vòng đời đáng kiểm thử nhất là ZaLite ẩn cửa sổ và giữ đối tượng GUI cùng lịch sử đã nạp. Zalux Mod đóng cửa sổ chính và giải phóng dữ liệu hiển thị có thể nạp lại. Bản Zalux-R gốc cũng đóng cửa sổ và có đường thu gọn media sau 45 giây. Hai repo có cách thu gọn khác nhau và README của Mod công bố khoảng 270 MB với điều kiện đo chưa đủ để so trực tiếp. [ZaLite ẩn cửa sổ](../../../src/gui/background.rs#L10) · [Zalux Mod khi đóng cửa sổ](https://github.com/minhkhang1008/zalux-mod/blob/2d0b2a7e0a1941e258203d974bcd33020aeb0acb/src/main.rs#L1096-L1164) · [Zalux-R gốc](https://github.com/todo-laterx/zalux-r/blob/7e240721f621660e4454e3123cf0292f47db5d4c/src/main.rs#L1033-L1083) · [Mức công bố của Zalux Mod](https://github.com/minhkhang1008/zalux-mod/blob/2d0b2a7e0a1941e258203d974bcd33020aeb0acb/README.md#L29-L43).

### Đo trên máy hiện tại

Máy có 8.043 MiB RAM và 8 bộ xử lý logic. Mẫu gồm 24 lần đọc bộ nhớ và 23 khoảng CPU của `zalite.exe`, trong 101 giây. Tất cả mẫu có cửa sổ đang hiện nhưng **không ở tiền cảnh**. Phiên lấy mẫu chưa ghi được ẩn xuống khay, lúc đổi chat, hoặc đỉnh 6–8% người dùng thấy.

| Chỉ số | Thấp nhất | Trung vị | P95 | Cao nhất |
| --- | ---: | ---: | ---: | ---: |
| Working Set | 363,91 MiB | 376,57 MiB | 377,83 MiB | 377,83 MiB |
| Private Working Set | 263,38 MiB | 275,39 MiB | 276,82 MiB | 276,82 MiB |
| Private Bytes | 273,05 MiB | 285,69 MiB | 287,31 MiB | 287,34 MiB |
| CPU của ZaLite, chia cho 8 bộ xử lý logic | 0,89% | 1,89% | 2,91% | 3,03% |

Working Set trung vị chiếm 4,68% RAM vật lý. Nếu cùng chia cho 8.043 MiB thì 3% ≈ 241 MiB, 6% ≈ 483 MiB, 6,6% ≈ 531 MiB và 8% ≈ 643 MiB. Để đối chiếu ảnh Task Manager cần biết cột RAM đang xem. Working Set gồm trang riêng và trang dùng chung đang nằm trong RAM. Private Working Set chỉ đếm trang riêng đang nằm trong RAM. Private Bytes gồm phần bộ nhớ cam kết riêng có thể đã rời RAM. [Microsoft về Working Set](https://learn.microsoft.com/en-us/windows/win32/memory/working-set) · [Microsoft về phân loại của VMMap](https://learn.microsoft.com/en-us/sysinternals/downloads/vmmap).

Một ảnh chụp metadata bộ nhớ cùng tiến trình cho thấy khoảng 272,7 MiB vùng riêng đang cư trú, 34,7 MiB vùng ánh xạ và 69,1 MiB vùng image. Image gồm EXE và thư viện đã nạp. Các lớp này mô tả **loại vùng**, nên 272,7 MiB vẫn cần profiling để tách heap Rust, runtime, SQLite và driver. Windows báo thêm 100,34 MiB GPU shared và có module Intel OpenGL `ig9icd64.dll`. Ghi bộ đếm GPU riêng, vì bộ đếm đó có thể chồng với thống kê bộ nhớ tiến trình. Không có byte bộ nhớ hay nội dung tin được đọc trong phép phân loại. [Microsoft về VirtualQueryEx](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-virtualqueryex) · [Microsoft về QueryWorkingSetEx](https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-queryworkingsetex).

Số RAM đo được xác nhận chi phí cao khi cửa sổ ở phía sau. Thiếu phép đo trước–sau cùng hồ sơ và cùng thao tác để quy mức tăng 6–8% cho một bản vá cụ thể. Các ngưỡng ở phần kế hoạch là mục tiêu thử nghiệm.

## ZaLite vận hành từ đầu đến cuối

| Giai đoạn | Luồng hiện tại | Chi phí cần đo |
| --- | --- | --- |
| Khởi động | Cơ chế một phiên theo thư mục dữ liệu, khôi phục phiên, đọc cache JSON, nạp thêm tối đa 20 tin gần nhất mỗi hội thoại từ SQLite, sau đó tạo cửa sổ egui và khởi động worker. | Đếm hội thoại, số dòng startup, dung lượng clone, thời gian đến cửa sổ đầu và khung chat đầu. [main.rs](../../../src/main.rs#L98) · [store.rs](../../../src/store.rs#L384). |
| Realtime | WebSocket và các đường HTTP poll đưa cập nhật qua worker và hàng đợi tới GUI. UI hợp nhất tin, cập nhật unread/thông báo, rồi xếp việc ghi về worker. | Đếm số lần thức dậy, poll đồng thời, độ dài hàng đợi, số dòng được gửi giữa các luồng. [worker.rs](../../../src/gui/worker.rs#L646) · [gui.rs](../../../src/gui.rs#L1831). |
| Mất mạng rồi bắt kịp | Worker lấy dữ liệu, hòa giải tin, chuyển các đợt về GUI, ghi SQLite và cache khởi động. Đường tải bù vẫn có thể ghi snapshot lớn. | Đo số dòng đang giữ ở worker, GUI và hàng đợi trong từng giai đoạn. [worker.rs](../../../src/gui/worker.rs#L1870) · [gui.rs](../../../src/gui.rs#L1750). |
| Đổi chat và cuộn | GUI giữ các vector `Thread.messages`. Khung chat vẽ theo bước 60 dòng, tăng khi đọc lịch sử. Cửa sổ vẽ nhỏ hơn tổng lịch sử đang giữ trong RAM. | Đếm hàng ở các chat có và không đang mở, đo heap lịch sử, p95 khung đầu và bước nhảy cuộn. [chat.rs](../../../src/chat.rs#L435) · [gui.rs](../../../src/gui.rs#L880). |
| Ảnh, avatar, HD và Kho | Hàng đợi ảnh có vé hủy và giới hạn 4 buffer decode/chờ UI. Texture ảnh có ngân sách 64 MiB, avatar 32 MiB. Ảnh lưu bản gốc và ảnh xem trước phục vụ mục đích khác nhau. Kho dùng danh sách dựng từ chat đang chọn. | Ghi riêng byte RGBA sống, buffer decode, GPU shared, viewer/video và số lần tải lại. Cộng các giới hạn chỉ cho biết dung lượng có thể dùng, cần bộ đếm để biết dung lượng thực. [media_cache.rs](../../../src/gui/media_cache.rs#L11) · [worker.rs](../../../src/gui/worker.rs#L5691). |
| Ẩn xuống khay, mở lại | Bấm X hủy tải media đang chờ theo phạm vi và hạ cache ảnh chính xuống 16 MiB. Avatar còn ngân sách riêng. `Visible(false)` giữ cửa sổ. Vòng cập nhật dừng vẽ chat nhưng vẫn xử lý sự kiện. | Đo riêng thả dữ liệu chat, thả texture và thu hồi renderer. Kiểm tra sự kiện dưới khay có làm GUI hoặc kiểm tra lưu lịch sử thức dậy quá thường xuyên. [media_cache.rs](../../../src/gui/media_cache.rs#L266) · [gui.rs](../../../src/gui.rs#L3659). |
| Các tác vụ nền | Worker có đồng hồ poll tin 1,2 giây, luồng gọi/điều khiển và đường kiểm tra tin hẹn giờ 2 giây. Tick poll sao chép danh sách hội thoại trước khi lệnh được xử lý. | Kiểm tra CPU trace để biết tick nào thực sự tốn thời gian. Một timer tồn tại chưa đủ để quy toàn bộ 1,89% CPU cho nó. [worker.rs](../../../src/gui/worker.rs#L674). |

## Đối chiếu mã đã tải

| Mã nguồn | Commit | Quan sát |
| --- | --- | --- |
| Zalux Mod 1.3.5 | `2d0b2a7` | Đóng cửa sổ khi vào khay. Giữ phiên, bộ soạn và cuộc gọi. Giải phóng trang tin, cache giao diện, media. Thu gọn các kết nối DB và allocator nền. Khi mở lại, dựng cửa sổ và nạp chat đang chọn theo trạng thái khóa. [Thu gọn và nạp lại](https://github.com/minhkhang1008/zalux-mod/blob/2d0b2a7e0a1941e258203d974bcd33020aeb0acb/src/main.rs#L61-L105) · [Dữ liệu được thả](https://github.com/minhkhang1008/zalux-mod/blob/2d0b2a7e0a1941e258203d974bcd33020aeb0acb/src/app/store.rs#L1196-L1255). |
| Zalux-R gốc | `7e24072` | Dùng GPUI và mimalloc. Khi không còn cửa sổ, đợi 45 giây rồi giảm có chọn lọc cache ảnh. [Đường đóng cửa sổ](https://github.com/todo-laterx/zalux-r/blob/7e240721f621660e4454e3123cf0292f47db5d4c/src/main.rs#L1033-L1083). |
| ZaLite | `27cf68e` + bản RAM thử | Dùng eframe/egui, SQLite và cache ảnh theo byte. Thả một phần cache khi ẩn, vòng đời cửa sổ và các vector tin đã nạp vẫn gắn với tiến trình. [Vòng đời Windows](../../../src/gui.rs#L3659) · [Cache ảnh](../../../src/gui/media_cache.rs#L162). |

Giữ Rust/egui trong phương án đầu. Áp dụng các nguyên tắc chung bằng thiết kế và mã mới của ZaLite. Zalux công bố GPL-3.0-only, còn ZaLite hiện khai báo MIT hoặc Apache-2.0. [Giấy phép Zalux Mod](https://github.com/minhkhang1008/zalux-mod/blob/2d0b2a7e0a1941e258203d974bcd33020aeb0acb/LICENSE) · [Manifest ZaLite](../../../Cargo.toml#L8).

## Thiết kế đích

```mermaid
flowchart LR
    Z[Phiên và dịch vụ Zalo] <--> W[Worker nhận, hòa giải và gửi]
    W <--> D[(SQLite lịch sử theo tài khoản)]
    W --> N[Thông báo, khay, cuộc gọi và tin hẹn giờ]
    W --> S[Tóm tắt hội thoại và mốc cập nhật]
    S --> U[Cửa sổ egui và trang chat đang xem]
    U -->|Yêu cầu trang, ảnh hoặc thao tác gửi| W
```

- **Dữ liệu sống theo tài khoản** gồm phiên, trạng thái nhận tin, chỉ mục hội thoại gọn, mốc đọc, ghim và hàng gửi. Worker sở hữu luồng cập nhật. SQLite giữ lịch sử bền. GUI xin dữ liệu theo tài khoản, ID hội thoại và phiên bản yêu cầu.
- **Dữ liệu theo cửa sổ** gồm trang chat, layout, Kho ảnh đang xem, texture và preview. Khi người dùng mở chat, dựng trang gần nhất từ đĩa rồi nhận delta. Giữ một số trang nóng theo ngân sách byte, giữ điểm neo cuộn theo ID tin. Các trang ngoài ngân sách chỉ được thả sau khi phiên bản tương ứng đã ghi xong hoặc cập nhật chưa ghi vẫn được giữ ở worker.
- **Chế độ chạy khay** tiếp tục nhận tin, thông báo, lịch gửi, cuộc gọi và nhận thay đổi ghim/đọc. Giữ khóa ứng dụng, ID chat đang mở, mốc cuộn và bản nháp để khôi phục. Dừng việc dựng nội dung không có cửa sổ tiêu thụ. Cho tác vụ cũ hết hiệu lực bằng ID tài khoản và thế hệ cửa sổ. Khi cửa sổ mở lại, ưu tiên một trang cục bộ và tải dần phần còn lại.
- **Ảnh** dùng thumbnail chung cho dòng tin và Kho. Khung chỗ ảnh có kích thước ổn định khi tải. Viewer xin HD khi mở. Khi ẩn, dừng tải ảnh ngoài thông báo/cuộc gọi đang cần, thả ảnh HD và đo để chọn lượng avatar/thumbnail nóng hợp lý. Cache đĩa giảm chi phí tải lại khi trở về.
- **Hàng đợi** áp giới hạn theo byte/lượt, ưu tiên dữ liệu gửi và nhận cần tính đúng. Có thể gộp cập nhật mới nhất của presence, typing và tiến độ. Khi backlog tin bền vượt ngân sách, tiếp tục xử lý và ghi theo lô rồi để UI đọc từ đĩa. Chống mất, trùng và đảo thứ tự khi mở lại, đổi tài khoản, ghi lỗi hoặc snapshot về muộn.
- **Phạm vi UI** giữ thao tác gửi, bình chọn, quote, recall đã hỗ trợ, reaction, ghim, unread, ảnh và gọi theo các yêu cầu LOCKED hiện có. Số đo RAM của trình vẽ quyết định có cần thay vòng đời cửa sổ ở đợt sau.

## Thứ tự triển khai và cổng hoàn thành

| Đợt | Công việc | Kiểm chứng trước khi sang đợt tiếp |
| --- | --- | --- |
| P0 · Đo đúng | Chốt EXE gốc, bản RAM thử và bộ dữ liệu giả cố định. Ghi số hàng và byte thuộc lịch sử, buffer ảnh, texture, cache và backlog. Lấy trace CPU/heap chỉ trên profile thử. | Có biểu đồ theo thời gian và ước lượng phần đóng góp của từng nhóm. Ghi nhận cả ca không thu được. |
| P1 · Lịch sử theo trang | Đọc theo một chat từ SQLite qua worker. Giữ gần nhất theo giới hạn byte, tháo trang lạnh ở chat khác. Đồng bộ tìm kiếm, Kho và điều hướng tin cũ qua truy vấn thay vì yêu cầu tất cả dữ liệu trong `Thread.messages`. | 30 lần đổi chat thường ↔ chat nhiều ảnh. Giữ neo cuộn, đặt lại đúng mốc khi nhảy từ kết quả tìm kiếm. Tin vẫn đúng sau mất mạng, gửi, quote, reaction, recall và xóa. |
| P2 · Giải phóng khi đi vào khay | Tách dữ liệu theo cửa sổ khỏi dữ liệu nền. Đợi xác nhận ghi cho lịch sử cần thả. Hủy decode cũ, thả dữ liệu hiển thị và cache DB rảnh theo kết quả đo. Thí điểm giữ cửa sổ ẩn với tài nguyên đã thả. | 30 vòng ẩn/mở, xác minh nháp và chat đang mở, thông báo và tin tới khi ẩn, khóa app, gọi đến, đổi tài khoản. Đo lại tải đĩa và độ trễ khôi phục. |
| P3 · CPU nền và tải bù | Giảm wake-up thừa dựa trên trace. Kiểm chứng độ bao phủ WebSocket trước khi đổi lịch HTTP, giữ fallback. Đổi lịch gửi sang deadline/wake khi queue thay đổi nếu trace xác nhận chi phí. Giới hạn batch và backlog theo đo. | Không mất tin hoặc cuộc gọi khi kết nối đổi trạng thái. Offline → online với 1.000 và 10.000 tin. Kiểm chứng lịch gửi đúng hạn và không gửi lặp. |
| P4 · Cửa sổ và trình cấp phát | Nếu heap GUI đã giảm mà RAM vẫn cao, làm prototype đóng và dựng lại cửa sổ/trình vẽ trong Rust. Đo bản đồ bộ nhớ trước–sau và lỗi OpenGL/DPI. Nếu RAM còn nằm ở heap rảnh, thử allocator riêng trên một nhánh đo. | Chỉ giữ phương án có mức giảm có thể lặp lại và giữ độ trễ mở lại, gọi, tray, DPI, màn hình phụ. Nếu chưa đạt, giữ vòng đời ổn định ở P2. |

Mỗi đợt làm trên một nhánh và bàn giao diff độc lập. Mỗi PR đối chiếu dữ liệu fixture và báo tác động với luồng cũ. Với phần lifecycle, duy trì một đường quay về cách giữ cửa sổ hiện tại trong thời gian thử để có thể so và gỡ riêng thay đổi. Thay storage bên dưới chỉ xét sau khi truy vấn qua các lối hiện có đã được đo.

### Ma trận đo

- **A/B công bằng.** Dùng Release cùng target/toolchain, máy, cấu hình hiển thị, DPI và profile thử. Ghi commit và hash. Chạy ít nhất 3 lượt mỗi bản, luân phiên thứ tự, ghi mốc trước đăng nhập, đang tải bù, 30 giây và 2 phút sau đồng bộ. Đo thêm lúc cửa sổ mở bị che, thu nhỏ và bấm X xuống khay 45 giây, 2 phút, 10 phút. Dùng PID và kiểm đúng cửa sổ đã ẩn. Dùng profile và tài khoản thử cho các ca cần đăng nhập.
- **Phải đo riêng.** Working Set, Private Working Set, Private Bytes, CPU theo cả máy, GPU shared/dedicated, p50/p95 khung hình và thời gian mở lại. Ghi số truy vấn, byte mạng và đĩa theo từng ca khi công cụ có thể tách đúng loại. Ghi riêng 1.000/10.000 tin, 30 lần đổi chat và bài nhiều ảnh HD/thumbnail lỗi mạng.
- **Mục tiêu thử nghiệm ban đầu.** RAM riêng đang cư trú lúc vào khay sau 2 phút khoảng 240 MiB hoặc thấp hơn trên máy 8 GiB, Private Bytes trung vị khoảng 250 MiB hoặc thấp hơn. Đồng thời giảm Working Set toàn tiến trình so cùng bản gốc và theo dõi các trang dùng chung. CPU nền yên mục tiêu trung vị ≤0,5% toàn máy, p95 ≤2% trong 2 phút trên máy 8 luồng. Các mốc dùng để đánh giá bản thử và phải được xác nhận qua A/B.
- **Độ mượt và tính đúng.** P95 đổi chat và mở lại không chậm hơn bản gốc quá 10% trên cùng bài đo và không nhảy vị trí cuộn. Chat đang mở có thể hiện tin cục bộ từ đĩa khi mạng chậm. Không mất hoặc lặp tin, nháp, thông báo, lịch gửi và cập nhật read/pin. Theo dõi xem hệ thống ấm lên sau các vòng đầu rồi ổn định hay tiếp tục tăng RAM ở 30 vòng cuối.
- **Chọn bước tiếp theo bằng dữ liệu.** Nếu bộ nhớ riêng tăng theo số trang, ưu tiên P1. Nếu cache đã thả mà phần kể trên của renderer vẫn giữ phần lớn chênh lệch, thử P4. Nếu CPU tập trung ở tick, gộp poll hoặc chuyển sang deadline sau khi đo lỡ sự kiện. Có thể dùng VMMap/WPR trên hồ sơ thử để tách heap và call stack. [VMMap](https://learn.microsoft.com/en-us/sysinternals/downloads/vmmap) · [WPR Heap Analysis](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/recording-for-heap-analysis).
