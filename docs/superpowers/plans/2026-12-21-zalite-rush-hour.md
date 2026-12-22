# ZaLite Windows · RAM khi nhiều nhóm nhận tin cùng lúc

Ngày 21/12/2026 · Lộc phụ trách đặc tả và kiểm bằng chứng, Hải phụ trách từng bản vá, QA xác nhận độc lập. Bổ sung cho [kế hoạch Windows](2026-12-20-zalite-windows-soul.md) và [bảng kiểm G3](../../verification/2026-12-20-g3-qa.md). Đọc [PROJECT_STATE](../../../PROJECT_STATE.md) trước khi sửa.

## Chốt lại tình huống

Chủ máy xác nhận sau khi yên hai phút RAM vẫn xấp xỉ 3%. Khi nhiều tin tới, RAM lên khoảng 6%. Còn một ca phối hợp gửi luân phiên giữa ba nhóm, từng có đỉnh cao hơn. Ảnh 7,9% chưa xác định thời điểm, trạng thái cửa sổ hoặc cách Task Manager nhóm tiến trình. Không dùng ảnh đó làm kết quả khi nghỉ.

Mục tiêu là giữ gần 3% khi bận, nhận đủ tin đúng lúc và đổi nhóm mượt. Trên máy có 8.043,13 MiB khả dụng cho Windows, 3% tương đương 241,29 MiB và 6% tương đương 482,59 MiB. Cần tìm phần chênh thực tế trên cùng cột đo. Giữ mốc hồi phục 120 giây. Tạm theo dõi 9% và 12% như các mốc CPU cần báo, không coi đó là mức CPU phải dùng.

Lộc đã ưu tiên đường xác nhận gửi quá sớm. Hải đã kiểm chứng số bản sao khi gửi tin có ID ổn định, nhưng chưa kiểm chứng chi phí toàn tiến trình khi tin đến dồn. G3 vẫn có giá trị bảo vệ đúng nhóm, nháp, danh tính tin và lưu từng hàng. Chưa có bằng chứng G3 làm tăng RAM khi nghỉ.

## Dữ liệu thật đã có

Release x64 `target/ZaLite-0.3.10-g3-hai/zalite.exe`, SHA-256 `333A466E20DC4EFCE4287A17727254EC42F2F4A4726A939A82C5B80866219F9E`. Tệp quan sát cục bộ `g3-hai-live-20261220193159.csv`, PID 22008 ngày 20/12/2026, 19:31:59–19:35:00 giờ máy. Có 160 mẫu trong 181,07 giây, 159 khoảng CPU. Chưa có mốc hoạt động, mức tin vào, số ảnh hay trạng thái hiển thị. Đây là số tham khảo, chưa phải lượt nghiệm thu.

| Chỉ số | Trung vị | P95 | Cao nhất trong mẫu |
|---|---:|---:|---:|
| Working Set (MiB) | 138,05 | 270,06 | 271,13 |
| Private Working Set (MiB) | 103,13 | 200,57 | 200,58 |
| Private Bytes (MiB) | 282,46 | 283,47 | 285,29 |
| CPU chuẩn hóa theo 8 luồng (%) | 1,51 | 4,50 | 10,60 |

CPU bình quân theo thời gian là 1,76%. Phân vị dùng hạng làm tròn lên. Đỉnh Working Set tính từ lúc tiến trình khởi động đã là 573,85 MiB ngay ở mẫu đầu. Không xác định được thao tác gây đỉnh đó. Không cộng các cột bộ nhớ với nhau hay với GPU.

| Giây tính từ đầu | Số mẫu | Lần thấy mốc sửa cache đổi | Private Working Set đầu → cuối (MiB) | Private Bytes đầu → cuối (MiB) |
|---|---:|---:|---:|---:|
| 0 đến dưới 60 | 57 | 47 | 199,75 → 200,08 | 280,12 → 282,83 |
| 60 đến dưới 120 | 51 | 46 | 200,08 → 96,59 | 282,83 → 258,70 |
| 120 đến hết | 52 | 47 | 96,59 → 81,67 | 258,71 → 260,58 |

Tổng 140 lần thấy mốc cache đổi, trung vị khoảng cách giữa các mốc đã thay đổi là 1,216 giây. Khoảng đầu và cuối đều có 47 lần, RAM cư trú khác xa nhau. Không đủ căn cứ để kết luận ghi lặp cùng nội dung, rò RAM hay nguyên nhân nằm ở bộ hẹn giờ. Tệp DB chính giữ nguyên mốc sửa, chưa có dữ liệu WAL hoặc số hàng SQLite thực ghi. Không quy byte I/O của tiến trình thành byte cache.

## Bài đo trên bản Release và hồ sơ thật

1. Ghi đường dẫn, mã băm bản chạy, PID, giờ khởi động, RAM máy, số luồng logic, DPI, kích thước cửa sổ và trạng thái Kho. Đối chiếu cùng giây với cột Memory của một tiến trình trong Task Manager. Nếu chưa xác định cột khớp, báo cả WS và PWS theo MiB và %, giữ PB riêng. Nếu PID đổi, cắt lượt. Không tự đăng nhập, gửi, gọi hoặc thoát ứng dụng.
2. Gắn riêng mốc worker xong tải bù, UI áp dụng xong và SQLite xác nhận các lệnh thuộc đợt đó. Theo dõi lệnh còn tồn, kể cả khi tin trực tiếp vẫn tới. Không chờ mọi kênh im hẳn mới kết thúc đợt. Ghi rõ cửa sổ hiện, thu nhỏ hoặc X xuống khay.
3. Ghi WS, PB và CPU theo thời gian CPU của PID mỗi 200–250 ms nếu chi phí cho phép. Ghi PWS theo nhịp đo thực tế, mục tiêu mỗi giây. CPU theo giây = 100 × chênh CPU giây / (chênh giây thực × số luồng logic). Báo khoảng thiếu mẫu, CPU-giây trên 1.000 tin mới, số tin đến mỗi giây, tin trùng, nhóm có cập nhật và ảnh mỗi phút. Không ghi nội dung, tên, ID, URL, thông tin đăng nhập hoặc ảnh màn hình chat.
4. So sánh bản trước và sau chỉ khác một thay đổi, giữ cùng trạng thái cửa sổ, dữ liệu nóng/lạnh, Kho và tỷ lệ ảnh tương tự. Nếu có sửa Cloud xen giữa, tạo đối chứng từ đúng mã ngay trước bản vá RAM. Đề xuất ít nhất ba cặp lượt, đảo thứ tự. So theo tốc độ tin vào và lượng ảnh tương đương, đánh dấu các lượt tải không khớp. Kiểm chi phí bật và tắt bộ đo. Dữ liệu mô phỏng chỉ dùng bảo vệ logic.

| Ca | Thao tác và mốc | Điều cần phân biệt |
|---|---|---|
| R0 | Giữ yên 120 giây trước đợt tin, báo khay và cửa sổ hiện riêng | RAM nền và phần việc tự chạy |
| R1 | Khi nhóm bận, giữ nguyên một chat đang mở. Ghi trọn đợt tin đến, không gửi hoặc đổi chat | Chi phí nhận tin trực tiếp khi người dùng đứng yên |
| R2 | Cùng mức tải, chỉ chuyển A → B → C → A mười vòng, ghi số thực tế | Đọc lại trang, ảnh và Kho so với R1 |
| R3 | Khi chủ máy gửi luân phiên A, B, C và đổi ngay sau mỗi tin, theo dõi 30 lượt gửi và 30 lượt đổi | Phần tăng do chờ xác nhận, nháp, phản hồi về muộn khi người dùng đã ở nhóm khác |
| R4 | Phân tầng R1/R3 theo ít ảnh và đợt 10–20 ảnh. Ghi riêng lúc tải bù sau nối mạng | Chi phí ảnh, tải lịch sử và lô tin trực tiếp |
| R5 | Lấy mẫu ngay cuối đợt, sau 30 và 120 giây ở cùng trạng thái cửa sổ. Đo khay riêng nếu chủ máy ẩn app | Phân biệt đỉnh thoáng qua, tồn việc và bộ nhớ giữ qua nhiều đợt |

Chấm trong khoảng bận của R1 và R3 riêng. Mục tiêu đề xuất P95 RAM ≤3% trên cột đã đối chiếu ở từng lượt. Báo cả đỉnh, số giây vượt 3% và 6%, P95 CPU một giây, thời gian ở hoặc trên 9% và 12% và chuỗi dài nhất. Giữ mục tiêu tốt hơn của G3 là P95 CPU ≤6% nếu khả thi. Chỉ ghi “luôn ≤3%” khi cả đỉnh đo được đạt. Nếu lưu lượng thưa hoặc thiếu dấu thời gian thì ghi chưa nghiệm thu.

So P95 từ lúc nhận đến lúc UI áp dụng, từ bấm đổi đến khung đúng nhóm đầu tiên (mục tiêu ≤100 ms với trang cục bộ), tuổi lệnh ghi và số lệnh chưa xử lý cuối đợt. Trả bản vá về QA nếu mất, sai, trùng tin, sai nháp, báo đã lưu trước khi ghi thành công, chậm nhận tin hay tụt độ mượt so với đối chứng. Không ép Windows đẩy RAM ra đĩa, kéo dài nhịp nhận tin, bỏ cập nhật, hạ chất lượng ảnh hoặc tắt đồng bộ để đạt số.

## Giao Hải từng bước

**Bước 1 · Chỉ đo.** Tách khỏi bản vá Cloud và nhảy khung. Giữ bản đối chứng và diff hoàn tác. Dùng bộ đếm tổng hợp tắt mặc định, số ô cố định, ghi theo đợt ngoài UI. Không nhân bản dữ liệu, tuần tự hóa lần hai, giữ danh sách sự kiện vô hạn hoặc đọc lại tệp để đo. Chỉ đếm byte thực sự có sẵn. Với dữ liệu chưa biết kích thước, báo số hàng và thời gian.

| Điểm kiểm tra | Ghi gì | Khi nào hạ ưu tiên |
|---|---|---|
| [Nhận tin](../../../src/gui/worker.rs) và [gộp sự kiện](../../../src/gui/incoming.rs) | Phân biệt tin đẩy, `PollMessages`, `ThreadsHydrated`, tải trang, đồng bộ và xác nhận gửi. Đếm số sự kiện đến, hàng mới, trùng, chỉ đổi metadata, độ sâu hàng đợi và thời gian ghép. Bộ hẹn giờ 1.200 ms gọi `get_chat_from_polling` qua `PollMessages`. Đếm lượt thực chạy và lượt bỏ qua. | Lượng tin, thời gian ghép và hàng chờ đều thấp trong đợt tăng. Không suy số request từ số nhịp hẹn giờ. |
| [GUI chuẩn bị ghi](../../../src/gui.rs) và [bản sao khởi động](../../../src/chat.rs) | `ThreadPersistScope::Changed` vẫn tạo `startup_thread_snapshot` tối đa 20 tin mỗi hội thoại ngay trước khi gửi lệnh. Đếm `All` theo lý do, `Changed`, số hàng SQLite và số hàng cache riêng, thời gian sao chép, số lệnh và tổng hàng đang chờ. Đếm lần dựng lại danh mục nhóm, Kho, tra cứu thành viên. | Nếu không có nhiều bản cùng sống và việc tạo bản sao tốn ít thời gian thì chuyển sang lịch sử hoặc ảnh. Giảm số lần ghi tệp chưa chắc giảm số bản sao chờ. |
| [Worker lưu](../../../src/gui/worker.rs), [ghi cache](../../../src/chat.rs), [đồng bộ](../../../src/history_sync.rs) | Tách nhận lệnh, SQLite xong, `StartupCacheBatch::stage`, thay bản đang chờ, flush sau hạn 900 ms, bỏ do phiên hoặc revision, ghi thành công và lỗi. Đếm lần ghi theo nguồn, số tệp và byte từng tệp. `poll_new_messages` khi khởi động, đăng nhập hoặc làm mới và hai chỗ trong `history_sync` có thể ghi trực tiếp. | Nếu mọi lượt ghi thật đều qua đợt gộp thì loại giả thuyết ghi ngoài đợt ở lượt đó. Một lần ghi logic có thể tạo cả tệp theo tài khoản và tệp chung. `Ok(())` ở đường ghi trễ chưa chứng minh đã ghi. |
| [Trang lịch sử](../../../src/gui/history_pages.rs) | Ghi số hàng giữ ở chat hiện tại và chat khác, số hàng nạp thực tế ở các nhánh giới hạn 500, tuổi lệnh ghi, số lần chưa nhả do chờ xác nhận cuối, đang đọc, tìm kiếm hoặc trích dẫn. | Nếu hàng đợi về 0 và hàng lạnh đã nhả mà PB vẫn tăng qua nhiều đợt, xem vùng nhớ khác. |
| [Ảnh](../../../src/gui/media_cache.rs) | Ghi số tải, thử lại, giải mã đang chạy, byte ảnh chờ và texture tạo/hủy. So cùng nhịp tin giữa nhóm chữ và nhóm ảnh. | Nếu đỉnh tái hiện ở nhóm chữ khi bộ đếm ảnh đứng yên, ưu tiên đường tin. |

**Bước 2 · Kiểm chứng bộ đếm.** Dùng dữ liệu thử cục bộ đi qua ranh giới GUI, worker và ghi cache thử. G3 hiện bắt lệnh ghi tại GUI nên không đủ để đếm flush thật. Đưa 50 đợt giống nhau cách 1,2 giây trên đồng hồ thử sau khi mốc lưu đầu hoàn tất. Thêm một đợt chỉ đổi metadata, một lô nhiều tin, trường hợp ghi chậm, lỗi ghi, đổi tài khoản, lệnh bị bỏ và đóng kênh. Kiểm không phát sinh lệnh lưu mới từ GUI với dữ liệu tương đương, ghi đúng thay đổi thật, không ghi đè phiên mới, đếm đủ thành công/bỏ/lỗi, hết tồn khi xử lý xong. Kiểm cả cửa sổ 900 ms bằng nhiều cập nhật trong cùng đợt.

**Bước 3 · Chọn đúng một nguyên nhân sau phép đo.** Hải trả Lộc biểu đồ hoặc bảng theo giây trước, trong và sau đỉnh, cùng một giả thuyết và điều kiện bác bỏ. Nếu nhiều bản sao chờ chiếm RAM, thử gộp phần cache có thể tái tạo trước lúc sao chép, giữ đủ mọi thay đổi SQLite và hạn ghi. Nếu trang lạnh bị chặn, kiểm chứng từng trang đã lưu an toàn trước khi xét nhả. Nếu ảnh trùng chiếm phần lớn, kiểm tra dùng chung yêu cầu theo phiên và kích thước. Chỉ triển khai nhánh có bằng chứng. Đối chiếu tác động và phạm vi LOCKED trước mỗi diff. Nếu mức cải thiện nhỏ hơn dao động giữa các lượt thì chưa kết luận.

## Kiểm tra lỗi cũ trước khi giao bản

| Ưu tiên | Tình huống QA | Điều kiện qua |
|---|---|---|
| Critical | Gửi ở A, chuyển B và C, xác nhận đến đảo thứ tự hoặc A lỗi sau khi B đã có nháp | Không sai nhóm, mất nháp, mất tin, trùng tin, lộ dữ liệu khi đổi tài khoản. Mở lại vẫn đúng. |
| High | Tin Cloud, mở Kho và đổi nhóm khi lịch sử hoặc ảnh về muộn | Hiện đúng nội dung hợp lệ, không hồi sinh tin thu hồi, không lóe ảnh nhóm cũ hoặc kéo người đang đọc về cuối. |
| High | Ảnh có chú thích, 10–20 ảnh mạng chậm, bình chọn thật | Không nhận nhầm ảnh thành bình chọn. Không bắt bấm tải lại từng ảnh, không lặp vô hạn. Phiếu hợp lệ cập nhật kết quả và giữ sau khi mở lại. |
| High | Tên, avatar, ghim, đã đọc, reaction, tin đến sau mất mạng | Có thay đổi thật thì cập nhật đúng, phát lại không tăng số chưa đọc, không thiếu tin sau tải bù. |
| High · Gọi nhóm | Kiểm riêng thoại và video khi ít tin và khi tin dồn. Theo [nút gọi](../../../src/gui/workspace.rs) → `StartCall` → [CallBridge](../../../src/call.rs) → đổ chuông → nhận cuộc gọi → âm thanh/hình hai chiều → kết thúc. Tách lỗi mở cuộc họp Zavi nếu thao tác này khác nút gọi. | Tìm bước đầu tiên bị hỏng, ghi loại thao tác và trạng thái lỗi, không ghi nội dung. Thử mời thêm người, từ chối, tắt mic/camera, rớt mạng, gọi lại. Sau 5 giây từ lúc gác phải dừng thiết bị và luồng cũ. Chỉ gọi với các bên thử đã đồng ý. |

Gọi nhóm là việc độc lập còn mở. Chưa có đủ dữ liệu để kết luận lỗi nằm ở nút gọi, thiết bị, kết nối hay truyền âm thanh/hình. Dùng ít nhất ba đầu thử cho ca nhiều thành viên. Đo CPU và RAM khi gọi riêng với lúc chỉ nhắn tin. Các ca trên chưa được đánh dấu đạt qua bộ kiểm thử giả lập.
