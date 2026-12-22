# ZaLite Windows · Đặc tả và kế hoạch triển khai cho 6.2 Soul

> **Cập nhật 21/12/2026.** Chủ máy xác nhận RAM sau hai phút yên vẫn khoảng 3%. Khi triển khai bước tiếp theo, dùng [bài đo giờ cao điểm và kiểm tra gọi nhóm](2026-12-21-zalite-rush-hour.md) để tách nhận tin dồn, nhắn luân phiên ba nhóm và hồi phục. Giữ các số đo dưới đây làm tư liệu của từng bản cũ.

> Bản giao việc 1.0 · 20/12/2026 · Windows x64 · Rust · ZaLite 0.3.10 trong TIN
> Dùng Superpowers `subagent-driven-development` hoặc `executing-plans` để chạy từng cụm. Một người viết bản vá, một QA độc lập duyệt bằng chứng. Đọc phần I trước khi nhận việc trong phần II. ACK gửi là xác nhận từ dịch vụ. ACK SQLite là xác nhận đã ghi cục bộ. Hai sự kiện này có thể đến vào hai thời điểm khác nhau.

**Mục tiêu của chủ dự án** là đưa RAM từ mức quan sát khoảng 6% về khoảng 3% trên máy 8 GiB, giảm CPU và giật khi đổi chat, giữ đồng bộ và gọi tin cậy, nâng chất lượng giao diện theo thẻ thông báo mẫu. Trọng tâm là trải nghiệm trên tài khoản Windows đang dùng.

**Phạm vi phiên này** là nghiên cứu, đặc tả và giao việc. Các hộp trống là việc của đội triển khai. Số đo M1, M2 và M3 bên dưới lấy từ máy thật. Chỉ các ngưỡng 3%, mốc khay 120 giây và 30 lượt đổi chat đến từ yêu cầu trực tiếp. Các ngân sách kỹ thuật còn lại là đề xuất có thể điều chỉnh bằng biên bản đo trước khi bắt đầu thử nghiệm.

**Kiến trúc chọn để thử** giữ ứng dụng Rust native, egui/eframe với Glow, Worker Tokio, SQLite và bộ kết nối hiện tại. Lịch sử đã ghi thành công nằm ở Store. UI giữ danh sách tóm tắt, trang đang đọc và trạng thái tương tác. Worker chuyển phần thay đổi theo đúng tài khoản, hội thoại và thế hệ. Chi phí cuộc gọi, giải mã ảnh, mạng và vẽ được đo riêng.

**Đọc nhanh theo nhiệm vụ**

| Người nhận | Bắt đầu | Bàn giao |
|---|---|---|
| Người phụ trách hiệu năng | I.1–I.6, A0, A1 | Tái hiện 6%, chỉ ra phần giữ RAM và nguồn ghi lặp. |
| Coder xử lý core | S1–S2, A2–A7, B1–B3 | Diff nhỏ theo số liệu, thử lỗi trước và sau, ghi rõ dung lượng tiết kiệm. |
| Người phụ trách gọi và đồng bộ | A2, A5, C1–C2 | Đối chiếu hai thiết bị, quyết định có cần kết nối mới. |
| Thiết kế và QA | D1–D3, III | Xem mẫu, nghiệm thu khả năng đọc, hình học, tải GPU và trạng thái quyền riêng tư. |

## Việc phải giao trước

**Tình huống chính là nhắn liên tục giữa ba nhóm A → B → C.** Khi người dùng gửi ở A rồi chuyển sang B, ACK của A có thể tới lúc B đang được vẽ và đọc trang. Đánh giá cả khoảng thao tác đang diễn ra. Số lúc nghỉ và trong khay là các mốc phục hồi. Không dùng chúng thay cho mục tiêu khi đang nhắn.

| Ưu tiên | Phát hiện nổi bật | Mức chắc chắn | Bước tiếp theo |
|---|---|---|---|
| 1 | Nhánh gửi lỗi bỏ qua ID nhóm gốc, có nguy cơ đặt lại nội dung sai ô nhập | Thấy nhánh trong mã, cần thử trả lỗi muộn | S1a, thử lỗi A lúc đang ở B |
| 2 | Sau khi gửi chữ thành công vẫn xếp lịch sao chép tất cả Thread đang giữ | Xác nhận từ mã, chưa biết bao nhiêu MiB trong G3 | S1b, đếm bản sao và ghi theo ID |
| 3 | Ghi cache và DB lặp khoảng 1,2 giây, một reaction có thể làm mất đường ghi nhỏ | M2 xác nhận nhịp sửa tệp, cần gắn nguyên nhân | A1, A3 |
| 4 | Khi đọc thêm một nhóm có thể nạp mọi chat. Mở Kho có thể khôi phục toàn bộ đoạn đã nhả | Xác nhận đường mã, chi phí tùy dữ liệu | S2, A4 |
| 5 | Thông báo dùng đường ngoài macOS trả lỗi, cuộc gọi dựng lại texture | Xác nhận từ mã, cần QA Windows đầu cuối | D2 và C1 |

**Bản vá tối thiểu để bắt đầu** gồm phép đo A0/A1, kiểm đúng tin trả muộn S1a và diff riêng cho gửi chữ S1b. Không gom toàn bộ tài liệu thành một lần thay đổi. Mục III.4 là phần có thể dán thẳng cho coder.

## I. Đặc tả sản phẩm và hồ sơ điều tra

### I.1. Chọn đúng bản để so

Thư mục `D:\application\TIN`, nhánh `fix/state-consistency-audit`, HEAD `27cf68eb16bafa3a46b2d000e409450e1b39db34`. Cây làm việc có bản vá cục bộ. Chỉ checkout HEAD sẽ thiếu phân trang, thu gọn trong khay và worker mới. `PROJECT_STATE.md` còn nhắc Preview 2, dùng nó để hiểu phần khóa và lịch sử lỗi. Chuẩn chức năng cho đợt này là cây TIN có worker-delta.

| Mốc | Bản trong TIN | SHA-256 của EXE |
|---|---|---|
| A hiện tại | `target/ZaLite-0.3.10-worker-delta/zalite.exe` | `47ED8AEC860AA66E938B8F565CBAA0B3A3E7E887D091B6F6A91A3A6A8705AAEF` |
| A0 đối chiếu bản trước worker nếu cần | `target/ZaLite-0.3.10-paging-tray/zalite.exe` | `E443E5234D1F21B06861031262EB2CF0158AE1AD30440D18FF9C75FF0F43D1DE` |
| B | Release do coder dựng từ A cộng đúng một cụm thay đổi | Ghi đầy đủ SHA-256, mã commit, toolchain, cờ tính năng và thời gian cho từng lượt. |

Dấu vân tay tại thời điểm lập kế hoạch, 12 ký tự đầu SHA-256 theo byte trên đĩa. Nếu khác, đối chiếu diff và ảnh hưởng của CRLF trước khi tái dùng số dòng.

| File | SHA rút gọn | File | SHA rút gọn |
|---|---|---|---|
| `src/gui.rs` | F827AB4C43AB | `src/gui/worker.rs` | 3E4E05ED86D3 |
| `src/chat.rs` | 010DA38424ED | `src/store.rs` | 7E04FDB321FB |
| `src/gui/history_pages.rs` | EE70FCF787BB | `src/gui/workspace.rs` | F739756A3FE1 |
| `src/gui/media_cache.rs` | A350F43FE01A | | |

### I.2. Điều đã đo trên máy thật

**M1.** Đo riêng PID 4132 của bản A đang chạy, so khớp đường dẫn và hash. Bắt đầu 14 giờ 19 phút 22 giây giờ máy. 52 mẫu trong 120,34 giây, 51 khoảng CPU. Máy báo 8.043,13 MiB RAM vật lý và 8 bộ xử lý logic. Mọi mẫu đều có handle cửa sổ chính. Chưa xác nhận tiêu điểm, cửa sổ bị che, trạng thái thu nhỏ, số tin mới, chat nhiều ảnh hay thời điểm đồng bộ. Khoảng này là quan sát tự nhiên. Không gán cho tải bù, thao tác đổi chat hoặc 120 giây trong khay.

| Chỉ số PID | Thấp nhất | Trung vị | P95 | Cao nhất |
|---|---:|---:|---:|---:|
| Working Set, MiB | 127,54 | 128,10 | 129,13 | 129,81 |
| Private Working Set, MiB | 93,48 | 94,04 | 95,01 | 95,93 |
| Private Bytes, MiB | 278,54 | 279,09 | 280,01 | 281,02 |
| CPU trên toàn máy, % | 1,03 | 2,58 | 4,32 | 4,97 |
| I/O ghi do Windows báo, KiB/s | 0 | 0 | 8.126,94 | 8.281,87 |

CPU trung bình theo chênh lệch thời gian xử lý là **2,88%**. Trung vị dùng mẫu giữa phía trên, P95 dùng hạng làm tròn lên. Mẫu cách nhau khoảng 2,4 giây, có thể bỏ sót đỉnh ngắn. Bộ đếm I/O có thể gồm nhiều loại thiết bị. Tuyệt đối tránh nhân P95 với thời gian để ước lượng số byte ghi đĩa.

**M2.** Trong lượt riêng từ 14 giờ 21 phút 49 giây đến 14 giờ 22 phút 21 giây, vẫn PID 4132, kiểm tra 152 lần metadata của hai file. Kích thước quan sát tại mọi mẫu là 1.166.742 byte với `threads_cache.json` và 18.305.024 byte với `zalo_history.db`. Mỗi file có **26 lần thay đổi mốc ghi** trong 31,94 giây. Khoảng cách trung vị giữa hai mốc ghi của cache là 1,216 giây, DB là 1,204 giây. Chỉ đọc thời điểm và kích thước. Cùng kích thước vẫn có thể chứa giá trị mới. Chỉ đếm được những thay đổi bắt được giữa các mẫu. Cần gắn bộ đếm từng nơi ghi để xác nhận tác nhân.

**Vì sao đợt trước có thể chưa đủ.** Khoảng gộp cache là 900 ms. Nếu mỗi lần có việc cách nhau 1.200 ms thì lần trước đã được ghi xong trước khi việc sau tới. Cơ chế này giảm số lần ghi dồn trong một đợt, vẫn cho phép một lần ghi ở từng chu kỳ. M2 tương thích với giả thuyết này. Kiểm thử đầu tiên cần phát lại cùng một sự kiện với khoảng cách 1.200 ms. Chỉ tăng thời gian chờ sẽ che dấu hiệu và làm cache chậm cập nhật.

**Đối chiếu lịch sử.** Lượt khay 122,41 giây của bản paging-tray đã ghi Working Set 342,61 MiB, Private Working Set 249,44 MiB (3,10%), Private Bytes 268,33 MiB, CPU trung bình phút cuối 0,70%. Báo cáo cũ ghi đỉnh Working Set lúc mở 1.334,23 MiB. Lượt đó dùng bản khác và điều kiện khởi động khác. Kết quả 543 test đạt, 4 bỏ qua thuộc bản worker-delta trước khi lập kế hoạch. Chưa có cặp A/B hoàn chỉnh cho lần triển khai kế tiếp. [Báo cáo phân trang](../../verification/2026-12-20-windows-paging-tray.md) · [Báo cáo worker](../../verification/2026-12-20-windows-worker-delta.md)

Hai file bằng chứng M1, M2 trong thư mục đo cục bộ trên máy nghiên cứu, tên `spec-observation-20261220141922.csv` và `spec-filetimes-20261220142149.csv`. Khi phân tích, dùng dấu thập phân theo locale của bản ghi. Không đưa dữ liệu hồ sơ, lịch sử, tên người dùng hoặc tệp phiên lên Git.

**M3.** Sau khi nhận mô tả chính xác về ba nhóm, tiếp tục quan sát cùng PID từ 14 giờ 33 phút 02 giây đến 14 giờ 36 phút 02 giây. Có 631 mẫu WS/PB, 161 mẫu PWS, 630 khoảng CPU trong 179,89 giây, handle cửa sổ có mặt ở tất cả mẫu. Không có marker thao tác G3 trong lượt này. Tệp `three-group-observation-20261220143302.csv` ở cùng thư mục nghiên cứu. Tên tệp mô tả mục đích quan sát.

| Chỉ số M3 | Trung vị | P95 | Cao nhất |
|---|---:|---:|---:|
| WS, MiB | 209,64 | 209,82 | 210,95 |
| PWS, MiB | 165,87 | 166,05 | 167,05 |
| PB, MiB | 306,56 | 306,72 | 308,73 |
| CPU từng khoảng ngắn, % | 0,59 | 6,96 | 11,48 |

CPU trung bình theo thời gian là **1,80%**. Đỉnh 11,48% là trung bình trong một khoảng lấy mẫu 0,255 giây. Với mỗi điểm cuối, chọn mẫu đầu gần nhất cách ít nhất 1 giây rồi tính theo CPU-time. P95 của các cửa sổ đó là 2,88%, cực đại 4,58% trên 1,365 giây. Mẫu cao ngắn chưa chứng minh CPU 12% kéo dài. M1 và M3 cùng EXE, khác thời điểm và tần suất lấy mẫu. Chênh lệch giữa hai khoảng chưa chứng minh rò rỉ. Chưa bắt được mức RAM 6–10% trong hai khoảng này.

### I.3. Quy tắc nghiệm thu 3%

Mẫu số cố định cho máy đo là 8.043,13 MiB. **3% = 241,29 MiB**, **6% = 482,59 MiB**. Để đi từ đúng 6% về đúng 3% trên cùng cột, cần bớt khoảng **241,29 MiB**. Đây là phép quy đổi mục tiêu. Chưa xác định phần nào giữ từng ấy RAM.

- Đọc cột Memory trên Task Manager cùng thời điểm với WS, PWS và PB của đúng PID. Nếu Task Manager gom nhóm, mở nhóm để phân biệt tiến trình và công cụ con. Lưu tiêu đề cột, đơn vị, phiên bản Windows và sai số làm tròn. Chọn cột khớp cho toàn bộ A/B. Khi chưa đối chiếu được, báo hai kết quả 3% riêng cho WS và PWS. Dòng kết luận tổng RAM đòi hỏi WS cũng đạt.
- WS là trang đang cư trú của tiến trình, có trang dùng chung. PWS là phần riêng đang cư trú. PB là bộ nhớ riêng đã cam kết. PB có thể lớn hơn WS. Theo dõi PB, bộ nhớ GPU dùng chung và VRAM riêng cạnh các cột RAM. Các vùng có thể chồng lấp. [Microsoft Working Set](https://learn.microsoft.com/en-us/windows/win32/memory/working-set) · [Private Bytes](https://learn.microsoft.com/en-us/windows-hardware/drivers/debugger/using-performance-monitor-to-find-a-user-mode-memory-leak) · [VMMap](https://learn.microsoft.com/en-us/sysinternals/downloads/vmmap)
- **Cửa sổ mở** đo riêng app ở tiền cảnh, sau cửa sổ khác và thu nhỏ. Khi đồng bộ xong, đo giây 30 và 120. Lặp thêm sau khi đổi chat 30 lần. Mục tiêu trung vị và P95 giây 60–120 của cột đã chốt ≤241,29 MiB. Trình bày WS bên cạnh PWS, kể cả khi một cột vượt mốc.
- **Khay** bắt đầu từ sự kiện ẩn thật của cửa sổ gốc sau X. Đo giây 45, 120, 600 và toàn phút 60–120. Khi hiện lại thì đặt lại đồng hồ. Đạt nếu tại 120 giây và P95 phút cuối đều ≤241,29 MiB, kiểm tra lại ở 600 giây. PB mục tiêu thử ≤250 MiB trong khay và không tăng đơn điệu qua 30 vòng. Nếu chỉ khay đạt thì ghi đúng “đạt trong khay”.
- **Đang làm việc** báo cả đỉnh, P95, số giây vượt 3% và thời gian trở về ngân sách sau tải bù, đổi chat có ảnh và gọi. Thử giảm đỉnh ít nhất 25% so với cùng kịch bản vượt ngân sách ở A. Nếu chỉ đạt khi nghỉ, ghi rõ phạm vi. Đo lúc có cuộc gọi riêng với các tác vụ con.
- **CPU và độ mượt** đề xuất CPU toàn máy trung bình ≤1% lúc mở yên và ≤0,5% khi vào khay yên, P95 khi ở khay ≤2%. So CPU-giây trên 1.000 tin, 30 lượt đổi và 60 giây gọi. P95 từ bấm tới khung đầu đúng hội thoại ≤100 ms với trang cục bộ, P95 frame trong cuộn ≤20 ms trên màn 60 Hz, không có khựng >100 ms do xử lý tải bù trên luồng vẽ. Độ trễ mở lại đề xuất ≤300 ms với cửa sổ giữ sẵn. Nếu A đã nhanh hơn, giới hạn hồi quy 10% so với A.
- **GPU và rò rỉ** đếm khung do app yêu cầu khi tĩnh, texture tạo/cập nhật/hủy, dung lượng bộ đệm ảnh trong RAM, GPU shared/dedicated theo PID và từng engine có dữ liệu. Mục tiêu 0 hoạt ảnh trang trí khi ẩn. Sau 30 vòng, so PB và lượng tài nguyên sống ở cùng điểm nghỉ vòng 5 và 30, điều tra mọi xu hướng tăng hoặc tăng >10 MiB. Chưa có counter GPU thì ghi “thiếu số đo GPU”.
- **Tính đúng có quyền chặn phát hành**. Chỉ một tin thiếu/trùng/sai người nhận, dữ liệu chéo tài khoản, nháp mất, sai bình chọn, lộ tin khi khóa hoặc cuộc gọi còn giữ mic sau khi kết thúc là đủ để trả bản vá về QA. Cách đạt mức RAM thấp bằng cách ép Windows đẩy trang ra đĩa, cắt lịch sử, hạ chất lượng ảnh gốc, ngắt đồng bộ hoặc giấu tác vụ ở tiến trình con đều không đạt yêu cầu.

### I.4. Core đang làm gì

```text
Cửa sổ egui / eframe / Glow          Lệnh gửi, đọc, gọi, tải trang
        │ WorkerCmd                            │
        └────────────────────► Worker Tokio ◄──┘
                                  │  ↔ dịch vụ Zalo qua HTTP và WebSocket
                                  │  ↔ Store SQLite, cache khởi động, tác vụ media
                                  │  ↔ CallBridge, âm thanh và video
                                  ▼
       GUI nhận GuiEvent → hợp nhất Thread và Message → unread, thông báo, bố cục
              │
              └─ xếp PersistThreads → commit SQLite → ACK → nhả trang đã lưu
                                              └─ gộp cache khởi động → ghi tệp
```

ZaLite chạy native trên Windows. Rust tự liên lạc với dịch vụ qua Worker, không có một tab trình duyệt trung gian cần loại bỏ. Một số luồng nhập lịch sử và làm mới cũng tự ghi trước khi trả về GUI. Việc cùng dùng SQLite không bảo đảm mỗi tin chỉ được hợp nhất, sao chép và ghi một lần. [GUI](../../../src/gui.rs#L2068) · [Worker](../../../src/gui/worker.rs#L692) · [Store](../../../src/store.rs#L845) · [Đồng bộ](../../../src/history_sync.rs#L676)

| Đối tượng | Chủ sở hữu đích | Khi phải giữ | Khi được bỏ |
|---|---|---|---|
| Tin đã commit và con trỏ | Store hiện hành theo tài khoản | Toàn lịch sử cần tra cứu | UI nhả bản sao sau khi xác nhận SQLite đúng lần ghi. Xóa thực theo hành vi có sẵn. |
| Tin tạm, gửi chờ, nháp, neo đọc | Trạng thái hội thoại theo tài khoản và ID | Đến khi xác nhận, lỗi hoặc hủy rõ ràng | Nhả trang vẫn giữ đủ thông tin phục hồi. |
| Dữ liệu sidebar | Bản tóm tắt theo ID, phiên bản metadata | Tên, avatar key, mốc đọc, pin, mute, preview, thứ tự | Làm mới đúng mục khi có thay đổi. |
| Trang chat và kết quả tìm | UI theo tài khoản, chat, mã yêu cầu | Trang đang xem, điểm nhảy và vùng đệm đo được | Đổi chat hủy yêu cầu đọc cũ, nhả hàng đã lưu. |
| Ảnh và video | Hàng đợi có vé, cache theo tài khoản và biến thể | Thumbnail nhìn thấy, ảnh HD đang mở, cuộc gọi đang sống | Hết nhu cầu giải phóng cả handle, buffer và vé đã xong. |
| Cache khởi động | Một lối điều phối ghi theo chủ và revision | Bản tóm tắt mới nhất đã đủ điều kiện ghi | Có thể dựng lại từ Store cùng metadata hợp lệ. Không làm mất cờ chỉ có trong cache. |

### I.5. Giới hạn chung và điểm cần QA soi kỹ

Đọc `AGENTS.md`, `.agents/WORKLOG.md`, `PROJECT_STATE.md`, `GLOSSARY.md`, ADR 0001, 0006, 0007, 0020, 0021, 0022 và các chuẩn testing, concurrency, SQLite liên quan. Ghi rõ chỗ cần mở khóa trước từng diff. Yêu cầu mới mở phạm vi **thiết kế** UI và đánh giá gọi/đồng bộ. Các bước vá có ảnh hưởng LOCKED phải có phiếu riêng, ranh giới sửa đã được chủ dự án duyệt và đường quay lại. Giữ font hỗ trợ tiếng Việt, phím tắt, tùy chỉnh, theme hiện có, giao thức, đăng nhập, PIN, bảo mật Session, giới hạn giải nén, quyền tệp, updater và tính tương thích dữ liệu.

| Tình huống dễ bỏ sót | Kỳ vọng | Việc kiểm tra |
|---|---|---|
| Hai người gửi cùng chữ, ảnh cùng caption, cùng thời điểm | Đủ hai ID và đúng phản hồi | A2 |
| Đổi tài khoản khi lô cũ, ảnh hoặc thông báo về muộn | Không có ghi hoặc hiển thị lẫn tài khoản | A2, B1, D2 |
| Thả cảm xúc trước khi có tin, replay sau ACK gửi | Đếm một lần, còn đi theo đường ghi nhỏ | A3 |
| Chat đã nhả lịch sử, cửa sổ hẹp vẫn lưu cờ mở Kho | Đọc đúng trang, trích dẫn và tìm kiếm vẫn tới đúng tin | A4 |
| Bấm X khi đang ghi lỗi, cuộc gọi đến, rồi khôi phục qua icon | Giữ nháp, khóa đúng, nhận cuộc gọi và xử lý ACK muộn | B3, C1 |

### I.6. Tình huống bắt buộc G3 · Nhắn liên tục ở ba nhóm

**Đây là ca ưu tiên số một.** A, B, C trong thao tác là ba hội thoại. “Bản A” và “bản B” trong kết quả luôn chỉ hai tệp thực thi. Người dùng gõ và gửi ở A, chuyển ngay B, gửi ở B, sang C, gửi ở C và quay về A. Các nhóm còn nhận tin khi người dùng ở nhóm khác. Có thể đổi trước khi xác nhận gửi cũ tới. Ảnh Task Manager cùng trao đổi cho thấy 5,0% RAM, CPU 2,9%, đĩa 3,3 MB/s và mạng 2,7 Mbps tại một thời điểm trên dòng ứng dụng có thể mở rộng. Mức người dùng báo trong cả quá trình là 6–7%, có lúc 10%, CPU tới 12%. Trên máy này 5%, 7%, 10% lần lượt tương đương khoảng 402,16, 563,02 và 804,31 MiB với cùng mẫu số. 12% toàn máy 8 luồng tương đương khoảng 0,96 lõi trong khoảng đo, chưa chỉ ra luồng nào bận.

**Định nghĩa một vòng.** Bắt đầu khi A đang được chọn. Gửi một tin tại A rồi chọn B, gửi tại B rồi chọn C, gửi tại C rồi chọn A. 10 vòng là 30 lần gửi và 30 lần đổi, mỗi nhóm nhận 10 tin do người thử gửi. Ghi khoảng cách thực tế giữa gửi và đổi, số lần thao tác tiếp trước ACK và các đợt có tin từ người khác. Khi người dùng làm việc bình thường, ghi số lượng thực tế và đánh dấu thiếu bước. Chỉ tiến hành lượt gửi có chủ đích trong nhóm kiểm thử được đồng ý. QA không tự gửi tin vào nhóm thật của người dùng.

| Ca | Thao tác kiểm soát | Câu hỏi cần trả lời |
|---|---|---|
| G0 | Để mở A 60 giây cùng kích thước và mức hoạt động đến | Chi phí nền và tin đến tự nhiên là bao nhiêu? |
| G1 | A → B → C → A × 10, chỉ chuyển nhóm | Bao nhiêu lần đọc lại trang, số yêu cầu seen, metadata, ảnh và dựng Kho? |
| G2 | Tại A, cùng số lần gửi, không đổi nhóm | ACK, lưu nháp, echo của bản thân và lưu cache tốn bao nhiêu? |
| **G3** | Gửi luân phiên đủ 10 vòng, không chờ ACK, Kho theo trạng thái đang dùng | Hai công việc chồng nhau làm tăng queue, CPU, RAM và trễ khung đầu thế nào? |
| G4 | Lặp G3 với Kho đóng, rồi mở. Lặp với chat thiên văn bản và chat có ảnh sẵn | Phần đỉnh nào đến từ nạp lại lịch sử, thumbnail hoặc thành viên? |
| G5 | Dừng gửi, giữ A mở 120 giây, rồi xuống khay 120 giây và mở lại | Bộ nhớ tăng do backlog tạm, cache nóng, giữ tham chiếu lâu hay renderer? |

Dùng cùng ba nhóm, nội dung có độ dài tương tự và cùng nhịp trên hai bản, nhóm được gọi là A/B/C trong báo cáo. Ưu tiên ghi trên luồng sử dụng thật và nhóm thử có quyền gửi. G1, G2, G4 là phép đối chiếu có điều kiện, tuyệt đối không lấy số mô phỏng thay G3. Để kiểm chuyển nhanh trong unit test, chủ động xếp các ACK theo thứ tự C → A → B, echo tới trước và sau ACK, lỗi trả muộn và cùng nội dung ở ba nhóm. Chỉ dùng các ca này cho kiểm đúng logic.

**Ngưỡng riêng G3.** Trong khoảng từ lần gửi đầu đến khung đúng sau lần đổi thứ 30, cột RAM khớp Task Manager phải có P95 ≤3% ở **từng lượt**. Đồng thời báo P95 và max WS, PWS, PB, số giây vượt 3%, 5%, 6%, 7%, 10% và mẫu theo từng vòng. Khi đỉnh còn vượt 3% phải ghi “còn đỉnh vượt 3%”. Chỉ công bố “luôn dưới 3% trong lượt đo” khi cả max đã đạt với độ phân giải đã nêu. Mục tiêu CPU trung bình 1 giây có P95 ≤6%, giảm ≥25% CPU-giây so với lượt bản A tái hiện tải cao, ghi rõ các đỉnh ≥12%. Đo cả CPU thô mỗi 200–250 ms và trung bình một giây theo chênh lệch CPU-time. Đối chiếu Task Manager bằng khoảng đo tương đương. Đỉnh ngắn và trung bình dài không thể thay nhau.

**Đánh giá tăng bộ nhớ.** Đặt marker tại `SendAccepted`, `GroupSelected`, `FirstCorrectPaint`, `SendAck`, `OwnEcho`, `PersistQueued`, `DbAck`, `TrimDone`, `MediaReady`. Giữ mã cục bộ ngẫu nhiên theo thao tác để ghép dấu thời gian, không ghi ID thật. Ghi delta đầu–cuối theo vòng 1/3/5/10 và sau dừng 5/30/120 giây. Nếu queue và PB cùng về mốc ban đầu, ưu tiên giảm peak. Nếu số hàng sống tăng theo vòng, truy đường giữ trang. Nếu hàng đã nhả mà PB còn cao, tới A7. Nếu chỉ tăng lúc Kho mở, tới A4b/B1. Nếu G1 và G2 đều nhẹ nhưng G3 nặng, kiểm xác nhận ghi và vô hiệu cache chéo trước khi đổi API.

## II. Kế hoạch triển khai theo từng bản vá

Thứ tự mặc định **A0 → A1 → S1a → S1b → A2 → A3 → S1c → S2 → A4 → A5 → A6 → A7 → B1 → B2 → B3**. Nếu trace cho thấy đỉnh nằm ở ảnh, đưa B1 lên ngay sau A2. C1 và D1 có thể chuẩn bị độc lập sau A0 trên nhánh riêng. Chỉ ghép D2, D3 khi xác nhận mức nền và so lại bằng cùng bài đo. C2 là quyết định tích hợp có điều kiện. Mỗi bản vá phải chạy được độc lập khi dừng ở bước đó.

**Quy trình chung mỗi ô công việc**. QA lập phiếu có mã, mức độ, phiên bản, bước tái hiện, vị trí, kết quả và điều kiện đạt. Coder ghi tối đa năm dòng tác động, chạy test đỏ, sửa đúng cụm, chạy lại, xuất diff và chỉ rõ lệnh. QA tự đối chiếu, có quyền trả bản vá khi thiếu bằng chứng. Một bản lưu Git an toàn trước mỗi cụm. Cập nhật nhật ký sau khi có kết luận. Mã bên dưới dùng trong tài liệu giao việc, chưa phải số issue đã đăng.

### A0 · Chốt mốc thật và cách ghi số liệu · High

**File** `PROJECT_STATE.md`, `src/main.rs`, `src/gui.rs`, `src/gui/worker.rs`, `src/gui/background.rs`, `src/gui/tray.rs`. Đặt phép đo ngoài app trong `tools/` nếu repo chưa có bản tương đương. Bộ quan sát cũ `measure-zalite-worker.ps1` trong thư mục nghiên cứu chỉ là điểm khởi đầu. Tạo báo cáo theo đợt ở `docs/verification/`.

- [ ] Lưu trạng thái TIN gồm cả file chưa được Git theo dõi như `src/gui/history_pages.rs`. Kiểm tra danh sách file trước khi tạo commit cục bộ. Giữ bản A và hash riêng. Dựng B vào một thư mục Release mới trong TIN. Chỉ dùng một tiến trình cùng hồ sơ tại một thời điểm, tôn trọng việc chủ máy tự thoát bản cũ.
- [ ] Xác nhận app mở ở cùng tài khoản cục bộ bằng trạng thái phiên hợp lệ, chỉ ghi mã phiên đo ngẫu nhiên. Lấy RAM vật lý và số bộ xử lý logic mỗi lượt. Ghi PID, thời điểm tạo tiến trình và hash EXE để loại mẫu sau khi PID bị tái sử dụng.
- [ ] Chốt bộ ghi bên ngoài ở khoảng 1 giây. Dùng CPU tích lũy của process, WS, PWS, PB. Ghi thêm số byte đọc/ghi tích lũy, số handle/luồng và GPU nếu hệ điều hành cung cấp. Tách FFmpeg theo cây tiến trình. Đo đỉnh khởi động bằng sampling nhanh riêng hoặc counter đỉnh và ghi độ phân giải. Kiểm tra chi phí chính bộ đo bằng lượt đối chứng.
- [ ] Gắn marker nội bộ kiểu enum cho `FirstFrame`, `SessionReady`, `CatchupStart/End`, `PageRequested/Ready`, `FirstCorrectPaint`, `TrayHidden/Restored`, `CallStarted/Ended`. Phân biệt realtime bắt kịp, làm mới hàng đợi, lấy trang cũ và đồng bộ điện thoại. Dùng mốc đơn điệu và ghi độ lệch với đồng hồ ngoài.
- [ ] Ghi hoàn tất đồng bộ khi công việc thuộc lượt đó thực sự xong, không còn trang cần lấy, các thay đổi bền đã được ACK và GUI đã áp dụng bản cuối. Hủy, mất mạng, hết hạn và lỗi là trạng thái riêng. Ghi `new_unique`, `changed`, `duplicate`, `has_media`, `drawer_visible` ở dạng số hoặc cờ. Thiếu dữ liệu dùng `NA`.
- [ ] Đánh dấu trạng thái theo cửa sổ gốc, sự kiện tray và trạng thái thu nhỏ, phân biệt đang hoạt động và mất focus. Không suy ra đang ở khay chỉ vì `MainWindowHandle=0`. Cửa sổ phụ báo tin hoặc gọi không đặt lại đồng hồ khay của cửa sổ chính.
- [ ] Đo frame tại luồng vẽ, ghi độ trễ từ input tới khung có đúng ID chat, đúng nội dung cục bộ và đúng neo. Tách thời gian chờ SQLite, network, decode, upload GPU và trình bày. Khung trống hoặc chỉ đổi tiêu đề chưa tính hoàn tất.
- [ ] Đo bằng bộ đếm số nguyên, gộp vào bộ đệm vòng có trần rồi xuất theo đợt. Không log ở mỗi frame. So bản đo bật/tắt, điều tra nếu thêm >3% CPU-giây hoặc >5 MiB. Kiểm tra lại bản Release giao người dùng với bộ đo ngoài.

**Đầu ra và phép thử.** Mỗi lượt có bảng `build,run,pid,start,phase,window_state,epoch_seq,elapsed_ms,new_unique,changed,duplicate,media_visible,drawer_visible,ws_mib,pws_mib,pb_mib,cpu_s,cpu_pct,gpu_shared_mib,gpu_dedicated_mib,queue_bytes,frame_ms,first_paint_ms`. Chỉ ghi số đếm. Test đề xuất `phase_clock_resets_when_restored` cho chuỗi ẩn 80 giây → hiện 1 giây → ẩn 120 giây, mốc khay duy nhất là lần sau. Nếu A thiếu marker thì so A/B bằng cùng bộ ghi ngoài và hai bản có cùng instrumentation để phân tích nguyên nhân.

### A1 · Xác định nguồn ghi mỗi 1,2 giây · High · Làm đầu tiên sau mốc đo

**Vị trí** `src/gui/worker.rs:3,725,1450,2209,2343`, `src/gui.rs:1197,1759,2068,2376`, `src/chat.rs:1290–1350,5611`, `src/store.rs:139,232,855`, `src/history_sync.rs:686,1297`.

- [ ] Thêm bộ đếm thử có cùng mã đợt từ Worker tới GUI và về Store. Nguồn gồm poll, WebSocket, refresh, history, phone, send ACK, reaction, read, pin, metadata, shutdown. Ghi số lần/nguyên nhân `All`, số ID thay đổi, số Thread chỉ thay metadata, số phần tử trong snapshot, thời gian tạo và byte cache tuần tự hóa.
- [ ] Đếm độc lập `persist_requested`, `db_commits`, `message_insert/update`, `thread_insert/update`, `cache_projection`, `cache_encode`, `cache_replace` theo đích, `cache_skipped`, `cache_failed`. Một lần ghi logic có thể thay cả file theo tài khoản và file dùng lúc mở. Đừng đếm hai đích là hai sự kiện đến. Phân biệt thay đổi thật với câu lệnh UPDATE có cùng giá trị.
- [ ] Trên DB thử, sau lần ghi đầu đã ACK và cache đã xả, cho 50 lần poll cách 1.200 ms chứa cùng ID, metadata và timestamp. Lặp với 50 poll rỗng, 50 gói trùng giữa socket và poll, rồi 50 cập nhật thực. Dùng đồng hồ kiểm soát được cho test logic. Quan sát riêng app thật để kết luận hiệu năng.
- [ ] So mức thay đổi khi cố định riêng từng biến trong test. Nếu GUI vẫn xếp ghi nhưng số ID mới bằng 0, kiểm metadata và nhánh All. Nếu cache tăng khi không có `PersistThreads`, truy đường ghi trực tiếp trong `chat.rs` và `history_sync.rs`. Nếu chỉ DB tăng, kiểm read, scheduled, metadata và đối chiếu lệnh SQLite thực chạy. Nếu file thay đổi ngoài mọi bộ đếm, kiểm tác nhân khác trước khi sửa.
- [ ] Xuất biểu đồ thời gian 60 giây hoặc bảng mỗi giây chỉ gồm đếm sự kiện, delta, commit, byte cache, CPU và PB. Chốt thủ phạm bằng ít nhất một test tái hiện và số đếm của đường đang chạy. Việc hai chu kỳ gần nhau là đầu mối.

**Điều kiện đạt cho bản sửa A3.** `identical_poll_after_ack_does_not_persist` có 0 mutation SQL, 0 lần tạo cache và 0 thay tệp cho dữ liệu hoàn toàn trùng sau khi đã xả. `metadata_only_refresh_survives_restart` vẫn khôi phục đúng khi chỉ có tên/avatar/unread thay đổi. Đợt có tin thực giữ đủ mọi tin sau khởi động lại.

### S1 · Cụm đầu tiên cho G3 · Gửi, xác nhận và chuyển nhóm

**Điểm sửa đầu tiên sau khi có trace.** Luồng thật đi từ `src/gui/workspace.rs:6099–6134` qua `WorkerCmd::SendMessage` tại `src/gui/worker.rs:2699,2800–2826` tới `GuiEvent::MessageSent` ở `src/gui.rs:2452–2485`. Sau khi ghép đúng thread, nhánh này gọi `persist_threads_async()` → `ThreadPersistScope::All` → `threads.to_vec()`. Vì vậy kể cả khi bật ghi tăng dần cho tin đến, **ACK tin chữ vẫn yêu cầu chụp toàn danh sách đang giữ trong RAM**. Số lần copy thực tùy cách gộp sự kiện trong một lượt GUI. Đây là đường mã đã xác minh, mức đóng góp vào đỉnh 6–10% cần đo.

| Mã / mức | Vị trí và bước tái hiện | Tiêu chí |
|---|---|---|
| S1-01 · High | Gửi tại A, chuyển B rồi C trước ACK. Đếm `All` ở `gui.rs:1755,1199,2484`. Sticker, attachment, quote có đường tương tự ở 2521, 2530, 2665. | 0 lần All do ACK thường khi baseline đã được xác nhận và ID ổn định. Ghi đúng hàng cuối, metadata, trạng thái đọc liên quan và tóm tắt của đúng nhóm. |
| S1-02 · High | `chat.rs:983–1005,1050` dựng chỉ mục identity để kiểm server clock rồi lại dựng khi merge. Đo theo 20, 60, 1.000 tin. | Chỉ một lần lập chỉ mục nếu trace chứng minh chi phí. Giữ đồng hồ server, trạng thái delivery và thứ tự khi echo đến trước. |
| S1-03 · High | `gui.rs:1877,3777`, `gui/history_pages.rs:75–84,106–142`. Làm chậm commit A, gửi ở B/C trong khi chờ. Điều kiện nhả đang phụ thuộc ACK mới nhất chung. | Có số liệu hàng giữ do ACK, byte bản chụp đang chờ và thời gian từ commit tới nhả. Không nhả tin chưa lưu, số hàng lạnh trở về ngân sách sau khi hết việc. |
| S1-04 · Critical nếu tái hiện | `gui.rs:3118–3126` bỏ `thread_id` của SendFailed và có thể chép vào ô nhập trống hiện tại. Lỗi A trả khi đang ở B hoặc C. | Chỉ khôi phục cho đúng tài khoản, phiên và nhóm A. Không ghi đè nháp mới, không tự gửi lại, giữ dấu, emoji và ngữ cảnh trả lời. |

- [ ] **S1a, kiểm đúng trước.** QA dùng DB thử và tín hiệu trả về bị trì hoãn. Thử `failed_send_in_a_never_populates_b_or_c` với B trống, B có nháp, đổi về A đã có nháp mới, hai lỗi A liên tiếp và switch tài khoản rồi về cùng tài khoản. Dùng `src/gui/productivity.rs:58–112,138–167` cho nháp theo hội thoại. Chỉ tự khôi phục khi đúng nhóm và nháp còn phù hợp. Nếu đã có nháp mới, giữ lỗi của lượt gửi cũ theo định danh để người dùng xử lý riêng. Kiểm cả lúc kênh lệnh đã đóng trước khi xóa ô soạn.
- [ ] **S1b, ACK theo delta.** Tái dùng bộ hợp nhất trong `src/chat.rs` để trả về ID cuối đã hòa giải và mọi hàng đổi kèm theo. Giữ giao diện cũ của các caller khác. Chuyển trước nhánh tin chữ, tiếp đó mở phiếu riêng cho sticker/quote/file/ảnh. Xử lý tin chưa có ID server, đổi ID sau echo, thay đổi metadata dù chưa có dòng mới, ACK cũ đến khi đã có tin mới hơn. Duy trì fallback có đếm khi không xác định được hàng.
- [ ] Test `three_groups_ack_out_of_order_persists_only_changed_rows` qua hàng đợi sự kiện thật, baseline đã ACK. Xếp gửi A/B/C × 10, echo lặp, cùng text và timestamp, ACK khác thứ tự. Sau khởi động lại phải đủ 30 ID server duy nhất, 10 mỗi nhóm, không sót hàng tạm đã ghép, preview đúng tin mới nhất, nhóm đang xem không bị đổi, tin của mình không tự tăng unread. Chạy thêm hai test có sẵn `sent_message_reconciles_when_server_push_arrives_first` và `delayed_local_ack_preserves_server_chronology`.
- [ ] **S1c, hạn chế tồn đọng.** Gắn bộ đếm `all_snapshots_by_reason`, `staged_rows`, `staged_bytes_live`, `oldest_pending_ms`, `trim_blocked_by_write`, `loaded_rows_per_group`. Đếm ACK mạng và ACK SQLite riêng. Thử A3c trước. Chỉ tách thế hệ ghi theo nhóm nếu G3 cho thấy nhóm đã lưu vẫn bị chặn bởi ghi không liên quan. Mỗi nhóm phải có mốc commit bao phủ mọi thay đổi cần giữ, và đường toàn bộ vẫn là hàng rào khi khôi phục.
- [ ] QA nghiệm thu A/B đúng G3. Trước khi kết luận mức giảm RAM, kiểm số byte đỉnh giảm cùng lúc số bản sao giảm. Nếu chỉ giảm I/O, giữ kết luận đúng phạm vi và tiếp tục S2.

### S2 · Chi phí riêng mỗi lần đổi nhóm và gõ · High

- [ ] **Seen/read.** Trong `src/gui/workspace.rs:1800–1853`, ghi mốc đọc cục bộ đã kiểm thay đổi. `SendSeen` có nhánh riêng theo cài đặt và cursor, Worker tại `src/gui/worker.rs:4691` mở tác vụ mỗi lệnh. Đếm cùng cursor lặp ở G1 và cursor mới ở G3. Chỉ ghép cùng chủ, nhóm và mốc tương đương đang xử lý nếu điều đó bảo toàn hành vi dịch vụ. Không nuốt retry sau lỗi hoặc mốc mới, giữ `block_seen` và đánh dấu chưa đọc thủ công.
- [ ] **Nạp lại.** `src/gui/workspace.rs:2788–2802` gọi nạp trang và kiểm thành viên. `src/gui/history_pages.rs:106,144` có thể thu chat rời đi xuống 20 và lại nạp 60 khi quay về. Đếm cache hit, hàng hydrate, thời gian chờ sau mỗi lần đổi. Nếu có vòng 20 → 60 → 20, thử giữ **tối đa hai trang vừa rời** theo ngân sách byte và thời gian ngắn, ví dụ 10 giây. Loại trang cũ trước khi chạm trần và khi vào khay. Chỉ chọn nếu đồng thời đạt RAM G3 và giảm độ trễ. Khi giữ trang không phù hợp, chỉ lấy phần thiếu theo cursor và bỏ bản trùng trước chuyển đổi.
- [ ] **Thành viên và Kho.** `shared_archive_for` ở `src/gui/workspace.rs:100` giữ một mục theo ID và số lượng. `queue_thread_persist` xóa cache Kho và tra thành viên khi ghi. Kết quả thành viên ở `src/gui.rs:3080` còn clone danh sách và gọi ghi đầy đủ. Đo số lần dựng lại khi A→B→C, kiểm tên và avatar cập nhật. Chỉ làm mất hiệu lực đúng nhóm và loại dữ liệu thay đổi. Không lấy số lượng tin làm dấu hiệu duy nhất khi nội dung đổi mà số lượng giữ nguyên.
- [ ] **Nháp.** `src/gui/productivity.rs:58–94,138–167` có clone nháp và so bằng JSON trong vòng UI. Mỗi `Action::Draft` đi qua `worker.rs:4581`, mở Store và ghi rồi trả Ack tại `src/productivity.rs:487`. So lần gõ / lần ghi / lần mở DB. Thử so trường có ý nghĩa hoặc phiên bản thay đổi trước serialization. Gộp cập nhật thừa chỉ khi giữ độ bền nháp, flush lúc đổi nhóm, gửi, đóng hoặc đổi tài khoản. Kiểm tình huống nháp vừa bị xóa sau gửi và bản ghi cũ về muộn.
- [ ] Nghiệm thu `three_group_switch_preserves_drafts_read_and_members`. Thử gõ tiếng Việt, @mention, quote, Esc, nháp rỗng, cùng nội dung, mạng chậm, ghim đổi thứ tự sidebar. So riêng G1/G2/G3, không xem tốc độ chuyển nhóm trống là tốc độ nhắn thực.

### A2 · Đảm bảo đúng tin và đúng tài khoản trước khi nhả RAM · Critical nếu tái hiện

**A2a · Định danh.** `src/store.rs:139–160,531–580`, `src/chat.rs:1026`. Rủi ro khi giảm số dòng trong RAM là lỗi khôi phục sẽ xuất hiện thường hơn.

- [ ] Test `hydrate_preserves_distinct_server_ids_with_same_text` ghi hai tin “OK” của hai người cùng nhóm cách 1 giây, thêm hai ảnh có cùng caption và hai tin cùng timestamp. Đọc lại qua nạp đầu, trang cũ, ẩn/hiện và tìm kiếm. Mỗi ID có metadata, reaction, ghim riêng.
- [ ] Hiện tại nhánh hydrate còn ghép theo text, chiều gửi và thời gian cách dưới 5.000 đơn vị dù ID khác nhau. Xác nhận đơn vị từng nguồn giây/mili giây. Với hai ID máy chủ hợp lệ khác nhau, giữ hai hàng. Ưu tiên ID server, rồi tham chiếu client chính xác trong cùng chủ và hội thoại. Dữ liệu cũ thiếu ID chỉ ghép khi có bằng chứng duy nhất, kiểm người gửi và loại tin. Mơ hồ thì giữ cả hai để hòa giải.
- [ ] Kiểm ACK đổi ID, timestamp, tên người gửi, recall, ảnh, poll và trạng thái đọc. SQL UPDATE hiện chỉ bao phủ một phần cột khi raw JSON có dữ liệu. Test `authoritative_timestamp_reorders_reloaded_page` so thứ tự lexicographic `(ts,msg_id)` qua biên 60. Chỉ cập nhật trường có thẩm quyền, giữ đặc tính đơn điệu của mốc đọc và hợp đồng số tin mới.
- [ ] Xác nhận bằng đường gửi thường, gửi lại sau mất mạng và phát lại ACK hai lần. Mỗi thao tác hợp lệ duy nhất cho một bản ghi đã xác nhận. Đối chiếu dữ liệu cũ, không đổi khóa/schema trong bước này.

**A2b · Vòng đời phiên.** `src/gui/worker.rs:1483,1527,2398–2447,2481–2655`, `src/history_sync.rs:120`, `src/store.rs:43`, `src/gui.rs:3261`. Nguy cơ cần chứng minh vì đường tải trang có thể mở lại DB của tài khoản đang hoạt động sau khi chờ mạng.

- [ ] Viết `late_history_page_cannot_commit_after_account_switch` bằng hai hồ sơ thử. Chặn trang mạng của A, chuyển A→B, cho trang về trễ, rồi thử A→B→A. Kiểm DB, startup cache, sidebar, completion và thông báo. Thử tương tự khi đăng xuất hoặc xóa dữ liệu cục bộ.
- [ ] Gắn chủ, thế hệ phiên và số yêu cầu vào job. Gỡ quyền ghi của thế hệ cũ, hủy và đợi các writer cũ kết thúc trước khi thay DB đang dùng. Kiểm lại khi bắt đầu transaction trong vùng bảo vệ cùng việc đổi chủ. Một kiểm tra trước `await` không đủ. Không giữ khóa mạng trong lúc đợi I/O.
- [ ] ACK và kết quả trả về phải khớp chủ và thế hệ. Khi giao phiên thất bại, phục hồi đường cũ theo ADR 0007. Trượt nếu có một phần tử lên sai hồ sơ. Chỉ dùng dữ liệu thử cho lỗi chuyển chủ, mất điện, đĩa đầy và hủy giữa transaction.

### A3 · Ghi ít hơn và ngăn hàng đợi tích lũy · High

Chia A3a, A3b, A3c thành ba diff. Dùng bằng chứng A1 để quyết định phạm vi mỗi diff.

**A3a · Bỏ công việc rỗng.** `src/gui.rs:1197–1219,1759–1798,2178,2376`, `src/store.rs:232–259,855`.

- [ ] Phân loại kết quả merge thành bốn nhóm. Không đổi, chỉ metadata/cache, có ID tin đổi, cần toàn bộ vì chưa có mốc gốc hoặc di chuyển danh tính. So các trường có ảnh hưởng sau khi hợp nhất, kể cả preview, mute, pin, mốc read, ảnh, reaction, thời gian, trạng thái và recall.
- [ ] `changed_rows.entry(...).or_default()` có thể để lại tập ID rỗng. Loại mục rỗng sau khi xét metadata. Đợt hoàn toàn rỗng dừng trước khi hủy cache Kho/thành viên, tạo lại danh mục, tăng số lần ghi hoặc gọi `startup_thread_snapshot`. Trường chỉ có trong cache phải có dirty flag riêng.
- [ ] Thêm điều kiện cho UPSERT của Thread theo **giá trị cuối thực sự được chọn**, gồm bảo toàn tên thật, `MAX(last_ts)` và quy tắc mốc đọc. Dùng trigger trên DB thử đếm UPDATE như test có sẵn `repeated_persistence_does_not_update_an_identical_message`. Test cả ID số rất dài và giá trị cũ rỗng.
- [ ] Tách từng nơi gọi `persist_threads_async` khi gửi tin, gửi ảnh, ghi âm, thay thành viên và mute/pin. Chỉ chuyển các nhánh còn lại sau S1 sang ID/metadata khi có test. Giữ đường ghi đầy đủ cho lần đầu, khôi phục chưa chắc chắn và hòa giải danh tính. Ghi riêng lý do fallback.

**A3b · Reaction.** `src/gui.rs:2112,2367,2674`, `src/reactions.rs:682–770`.

- [ ] Test `matched_reaction_does_not_force_full_snapshot` cho một reaction rồi replay cùng event, sau đó 100 tin ở chat khác đã xác định. `is_empty()` xét toàn bộ sự kiện còn giữ, trong khi `pending_len()` chỉ đếm sự kiện chưa ghép. Một reaction đã ghép có thể làm mất điều kiện ghi tăng dần.
- [ ] Dùng chính khóa đối chiếu tin và event hiện có. Để bước áp reaction trả tập ID thực sự đổi. Lúc nhập trang, áp lại event liên quan đến các hàng vừa nạp. Duy trì khả năng chống phát lại, tin đến sau reaction, bỏ reaction, thay ID khi ACK và snapshot đến trễ. Không xóa sổ sự kiện hoặc chỉ đổi tên điều kiện sang `pending_len()==0`.
- [ ] Đạt khi 100 tin sau có 0 bản sao toàn lịch sử vì reaction kia, tổng theo loại và người gửi chính xác sau nhả trang và mở lại. Đo tăng trưởng số khóa qua phiên dài, chỉ cho phép bỏ bản ghi khi chứng minh có nguồn phục hồi đủ mới.

**A3c · Gộp trước lúc clone.** `src/gui.rs:1779`, `src/gui/worker.rs:5–36,693,1450`, `src/chat.rs:1295–1350`, `src/gui/history_pages.rs:75–107`.

- [ ] Đường Changed hiện vẫn tạo startup snapshot của mọi chat trên UI. Thử một lần ghi đang chạy và một tập ID chờ đã gộp theo chủ/epoch. Mọi sửa đổi mới tăng thế hệ bẩn ngay khi xếp, kể cả khi chưa gửi xuống Worker. Sau ACK n, chỉ nhả dữ liệu đã an toàn nếu không còn n+1. Khi đầy, làm chậm nguồn nhập theo lô hoặc commit phần bền trước, không bỏ tin.
- [ ] Tái dùng phần tóm tắt của Thread chưa đổi. Chọn thời điểm tạo bản cache ở đầu ra sau gộp, giữ hạn tối đa tính từ lần bẩn đầu như cơ chế 900 ms. Đo thời gian clone và byte thực. Nếu giữ bản cache dài hạn tốn RAM hơn, thử dựng khi đến hạn từ Store cùng metadata của UI. Cả hai giữ định dạng cũ và đủ dữ liệu cho khởi động ngoại tuyến.
- [ ] Một lối điều phối phải biết cả đường `save_threads_cache` trực tiếp. Bảo vệ bằng chủ và revision, ghi nguyên tử từng đích, không để bản cũ ghi lên bản mới. Thử lỗi sau ghi đích đầu, cache hỏng, mất kết nối worker, quit, logout, switch và wipe. Lỗi cache sau commit không làm mất ACK SQLite. Lỗi SQLite không được coi là an toàn để nhả.
- [ ] Thử `pending_write_blocks_trim_until_latest_ack`, `cache_deadline_keeps_newest_projection` và `old_epoch_cannot_flush_new_owner_cache` với 100 cập nhật trong 800 ms, 50 bản lặp cách 1.200 ms và ACK đảo thứ tự. Trường hợp chỉ một writer, cùng chủ, 100 thay đổi dồn có tối đa một lần xuất cache logic trong cửa sổ sau lần ghi gốc. Trùng hoàn toàn sau xả có 0 lần ghi.

### A4 · Đọc đúng hội thoại và đúng trang · High

**A4a.** `src/gui/worker.rs:2481–2655`, `src/store.rs:291,308,398,440,531,883`. `LoadGroupHistory` dựng danh sách một chat, gọi loader tổng với giới hạn `max(have+300,500)`, sau đó mới giữ chat yêu cầu. Hàm hydrate tổng bổ sung cả danh sách đã lưu.

- [ ] Viết `group_history_reads_only_requested_thread` trên 200 chat × 500 tin, có Cloud, 1–1, nhóm, tên trùng, ID rỗng cũ. Gọi qua lệnh thực sau khi trang cục bộ đã hết. Với `have=60`, mô hình cũ có thể xét tới 100.000 hàng đã lưu nếu đủ dữ liệu. Đây là cận theo ví dụ, cần đếm số hàng thực.
- [ ] Đọc metadata và con trỏ của đúng ID, dùng lại `timeline_page` ở blocking pool, lấy trang theo khóa thời gian và ID. Tách con trỏ lịch sử server khỏi số dòng UI giữ. Giữ logic riêng của Cloud, nhóm và 1–1. Ghi kết quả mạng theo trang, trả phần UI cần và số liệu tiến độ.
- [ ] Kiểm `cnt <= have` đang suy ra hết lịch sử theo kích thước vector. Sau khi giới hạn trang, phải dựa trên kết quả phân trang thật và con trỏ có tiến. Kiểm trang toàn ID trùng nhưng cursor tiến, cùng timestamp, lỗi tạm, nguồn đã hết và vòng lặp cursor.
- [ ] Đạt khi 0 dòng Message của chat khác bị hydrate cho lệnh này. Mỗi trang UI ≤60 tin, phần dự đọc được ghi riêng và có trần. Đo tốc độ mở trang với 1 so với 200 chat.

**A4b.** `src/gui/history_pages.rs:144–193,235–251`, `src/gui/workspace.rs:1992,2788`, `src/gui/worker.rs:2449–2479`, `src/store.rs:318–348`. Kho, tìm, lọc đã đánh dấu và quote có thể chạy `PreviouslyLoaded → timeline_since` với giới hạn `isize::MAX`.

- [ ] Tái hiện với A nhiều ảnh đã đọc 1.000+ tin và B chỉ chữ. Cho A nhả hàng rồi chuyển A↔B 30 lần, thử Kho đóng, mở thật và cờ mở nhưng cửa sổ hẹp. Đếm số lần truy vấn, số hàng, byte trả và số yêu cầu bị thay thế.
- [ ] Kho lấy dữ liệu gọn theo loại, tổng số và trang ô đang thấy. Tìm kiếm giữ quy tắc tiếng Việt và giới hạn kết quả, chỉ materialize trang khi chọn. Đánh dấu truy vấn theo cờ. Tham khảo truy vấn theo ID có giới hạn ở `src/productivity.rs:388`, dùng bộ phục hồi metadata của Store. Quote tìm đúng ID hoặc tham chiếu client đã hòa giải, đọc một trang quanh nó và bảo toàn neo.
- [ ] Đổi chat hủy hoặc thay yêu cầu đọc cũ trước khi truy vấn tốn kém. Kết quả về muộn cần đúng chủ, request, chat và thế hệ. Ưu tiên UI mới, không hủy commit cần thiết của chat cũ. Nếu tra cứu toàn lịch sử thực sự cần thiết, chia trang có điểm dừng và kiểm hủy giữa các phần.
- [ ] Test `drawer_closed_or_narrow_does_not_restore_whole_history`, `quote_near_old_boundary_preserves_anchor` và `late_page_cannot_replace_active_chat`. Đạt khi số ảnh, link, file, bộ lọc, ghim và kết quả tìm đúng như A, không khôi phục cả vector lịch sử chỉ để hiển thị một vùng.

### A5 · Khởi động và tải bù không nạp lại toàn kho · High

**Vị trí** `src/gui/worker.rs:1963–2010,4274–4313,4485–4543`, `src/chat.rs:5536–5614`, `src/history_sync.rs:120–158,526–531,676–690,1295–1298`, `src/gui.rs:1284,3472–3498`.

- [ ] Lập bảng cho 4 đường riêng. Khôi phục phiên sau mở app, đăng nhập mới, nhận dồn sau mất mạng, nhập đồng bộ điện thoại. Mỗi đường có đoạn bắt đầu/kết thúc và số hàng ở Worker, hàng đợi, UI và Store. Đếm riêng request theo loại, phạm vi, cursor và thế hệ trong bộ nhớ, chỉ xuất tổng.
- [ ] Sau đăng nhập một số nhánh đọc tối đa 20 tin mỗi chat rồi làm mới danh sách đã clone. Cuối `sync_phone_messages_opts` có hydrate tới 500 tin mỗi chat, phía nhập điện thoại có thể hydrate trước đó lần nữa. Kiểm thử `refresh_does_not_expand_cold_timelines` với 100 chat và 500 tin/chat. Sau commit, chat lạnh giữ tối đa 20 dòng như mốc hiện tại, chat đang ở cuối trả một trang 60. Khi đọc ở giữa giữ neo và cửa sổ xung quanh. Không kéo cả 50.000 dòng lên UI để tạo preview.
- [ ] Chỉ ghép các yêu cầu thực sự có cùng chủ, thế hệ, mục đích, phạm vi, cursor và độ mới. Lấy trang lịch sử cũ, thông báo realtime, làm mới metadata và đồng bộ từ điện thoại có ngữ nghĩa khác nhau. Nếu thay request mà mất sự kiện thì đảo riêng thay đổi đó.
- [ ] Sửa `sync_thread` theo trang. Hiện mỗi trang clone và lưu cả tích lũy. Nếu đủ 20 trang 50 tin không trùng, số hàng đưa qua bước ghi có thể là 50 × (1 + … + 20) = 10.500 cho 1.000 tin. Chỉ chuyển ID mới/đổi của trang cùng metadata, tính cursor từ dữ liệu đã commit, xử lý phần trùng không tiến. Giữ giãn cách và trần cũ.
- [ ] Lô Sync V2 đang có đường nạp 50 tin/chat và ghi cache trực tiếp. Cho đi qua cơ chế gộp có revision. Đếm riêng thời gian download, số byte nén, giải nén, parse, persist, hydrate và kênh GUI. Trần 256 MiB download và 512 MiB sau giải nén là giới hạn an toàn tối đa hiện có. Nếu trace chứng minh nhiều buffer cùng sống, rút ngắn lifetime và xử lý tuần tự trong giới hạn API hiện tại. Không nới trần.
- [ ] Trả preview và delta có thứ tự. Nếu Worker đã commit, tránh lặp lại đúng lô ở GUI, vẫn ghi thay đổi mới ngay trong lúc GUI merge. Chỉ tiến con trỏ qua dữ liệu đã commit. Bảo toàn read, ghim, thu hồi, quote, reaction và thống kê số tin mới dựa trên ID thực. Khi app mở lại sau dừng giữa trang, cho phép replay an toàn.
- [ ] Test `sync_page_commit_is_linear_and_resumable` với 20 × 50, lỗi commit trang 7, lặp lại trang 6, hủy lúc mạng chậm. Thử thêm 600 + 600 chồng 200 ID và 10.000 sự kiện ở DB thử. Không bơm dữ liệu giả vào tài khoản thật. Đạt khi số tin cuối khớp, không lặp thông báo, vùng vẽ ở cuối còn 60 dòng, số hàng staging tương ứng các delta và đỉnh giảm trên cùng tải thật.

### A6 · CPU khi rảnh và khi nhận dồn · Medium, tăng ưu tiên nếu trace xác nhận

**Vị trí** `src/gui/worker.rs:725–750,968–1017,2209–2240`, `src/gui.rs:899–914,1738,2068`, `src/scheduler.rs:419`, `src/gui/incoming.rs`, ADR 0021.

- [ ] Đếm riêng wake thực, gói WebSocket, poll bắt đầu/bị bỏ vì đang chạy, request đã trả, số event trống, CPU-giây ở merge, số repaint được yêu cầu và số frame thực tế. Có nhiều lệnh repaint chưa chứng minh nhiều frame vì eframe có thể gộp.
- [ ] `KNOWN_THREADS` đang được clone mỗi 1,2 giây trước chốt `IS_POLLING`. Thử di chuyển phần tốn kém sau admission. Giải phóng trạng thái bận cả khi tác vụ lỗi, hủy hoặc không có phiên. Không giảm tần suất nhận tin làm phương án mặc định.
- [ ] Gói WebSocket dựng danh mục với `iter().any()` lồng trong vòng lặp khi đang giữ mutex. Thử snapshot bất biến theo phiên bản và tập ID tra nhanh, cập nhật khi thêm/xóa/đổi loại/đổi tên. Giữ trường hợp Cloud, tên trùng và ID mới. Đo số bước so sánh khi tăng 100 → 1.000 chat. Mục tiêu gần tuyến tính, không khóa qua I/O.
- [ ] Kiểm tra lịch gửi mỗi 2 giây. Nếu truy vấn rỗng chiếm đáng kể, dùng deadline gần nhất cộng tín hiệu thêm/sửa/hủy và kiểm tra khôi phục khi sleep/resume, đổi giờ máy hoặc mất kết nối. Giữ cơ chế claim một lần. Chuyển SQLite nặng khỏi luồng async chính.
- [ ] Đối chiếu với giới hạn gộp sự kiện sẵn có và điểm nhường sau 8 ms. Nếu một event lớn đủ làm nghẽn, chia riêng phần merge thành lô nhỏ đo theo thời gian, giữ ranh giới ACK, thứ tự và tác dụng phụ. Chỉ gộp trạng thái có thể thay thế như tiến độ, typing. Cho ưu tiên audio, điều khiển gọi và xác nhận gửi.
- [ ] Test `roster_snapshot_keeps_cloud_and_same_name_contacts`, `poll_cancel_releases_admission`, `schedule_resume_claims_once`. Thử mất socket trong lúc poll có dữ liệu, mạng chậm, resume máy, lịch gửi đến hạn. So tần suất nhận thiếu/trùng và CPU, bảo toàn bản vá event loop ngủ ở `vendor/eframe`.

### A7 · Vòng đời Store và bộ nhớ còn giữ · Có điều kiện

- [ ] Đo `MessageStore::open` tại `src/store.rs:53–136` theo nguồn. Mỗi lần mở còn kiểm phiên bản/schema. Đo số connection đồng thời, thời gian mở và đóng, statement, khóa bận, số trang cache, thời gian chờ Worker xử lý lệnh kế. Trước khi tối ưu truy vấn, xem kế hoạch truy vấn trên DB thử có phân bố giống thật.
- [ ] Nếu mở lại là phần đáng kể, thử một writer thuộc Worker và một hàng đợi đọc có trần theo tài khoản. Mỗi kết nối có chủ cụ thể, chỉ sử dụng trên luồng cho phép. Không giữ transaction khi chờ mạng. Đóng connection trước khi đổi DB. Nếu giá phải trả là tăng RAM nền hoặc chặn đọc, hoàn nguyên riêng diff.
- [ ] Nếu PB tăng khi số phần tử sống ổn định, đo dung lượng cấp phát của vector/map, bộ đệm đọc, phông chữ, atlas, cache giải mã và queue đã trống. Thu gọn tại ranh giới phiên hay sau burst lớn có ngưỡng, tránh co giãn mỗi frame. Chỉ thử allocator khác nếu profile heap xác nhận phân mảnh sau khi đã giải phóng dữ liệu.
- [ ] Đối chiếu bảng VMMap ở cùng pha để tìm Private Data, Heap, Image và Mapped File. Nếu cần call stack, chỉ dùng WPR trên hồ sơ QA tách biệt với dữ liệu thử. Trace heap có chi phí cao, không lấy số RAM đó làm kết quả người dùng. [Microsoft WPR](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/recording-for-heap-analysis)
- [ ] Test `account_switch_releases_store_before_swap` và `busy_store_never_acknowledges_unsaved_rows`. Đo lại chi phí đọc trang, CPU rảnh, PB, PWS, số handle và độ trễ khi phục hồi. Chỉ giữ thay đổi có lợi trên số liệu.

### B1 · Ảnh 4K, tự phục hồi và đỉnh RAM · High

**Vị trí** `src/gui/worker.rs:3440,5559–5585,5642–5803,5813–5849`, `src/gui/media_cache.rs:11–14,64–154,247–317`, `src/gui/messages.rs:3187,4010–4047`.

- [ ] Phân biệt cache trúng hợp lệ, tệp cache hỏng, mạng chậm, 429, URL hết hạn, ảnh lỗi từ nguồn, lỗi giải mã, hủy vì đổi chat và khác chủ. Ghi thời gian đợi suất, tải, decode, resize, đợi GUI, upload riêng. Xem hạn 30 giây có bị tiêu hết từ lúc xếp hàng khi 20 ảnh tranh 4 suất.
- [ ] Ca đỏ `corrupt_cached_jpeg_refetches_once`. Cho một JPEG từ nguồn được phép có đúng một URL, file cache cục bộ hỏng nhưng nguồn còn tốt. Hiện lỗi Decoder dọn tệp rồi trả lỗi, `recover_chat_photo` có nhánh thumbnail, biến thể ảnh và timeout nhưng có thể bỏ lỡ trường hợp này. Phục hồi một lần từ nguồn khi xác định lỗi xuất phát ở cache. Tệp gốc do người dùng chọn phải luôn được bảo toàn.
- [ ] Dùng một tác vụ chung cho cùng chủ, nguồn media hợp lệ, kích thước và mục đích. Tin nhắn với Kho chia sẻ preview, HD có khóa riêng. Mỗi vé còn hiệu lực chỉ có tối đa một lần phục hồi tự động sau thất bại ban đầu, chọn phương án phù hợp theo nguyên nhân. Ưu tiên nội dung đang thấy. Hủy, sai tài khoản, 429, file quá lớn hoặc URL ngoài phạm vi kết thúc theo chính sách hiện tại. Không để repaint, mở Kho hoặc timeout khởi động lại chu kỳ. Giữ thao tác thủ công sau khi hết phương án.
- [ ] Với 3.840 × 2.160, một buffer RGBA8 đầy đủ cần 31,64 MiB. Bốn buffer như vậy có thể cần 126,56 MiB trước khi tính bản nén, vùng resize, ColorImage hoặc texture. Đây là phép tính dung lượng, không phải số RAM đã quan sát. Bộ giới hạn 4 job và ngân sách texture 64 MiB, avatar 32 MiB hiện có không giới hạn mọi bản sao tạm trước resize.
- [ ] Đo trước khi cấp phát. Thử thêm ngân sách byte chung cho decode/resize bên dưới trần cũ, ví dụ 48–64 MiB đang xử lý cho preview, xếp tuần tự ảnh lớn được phép khi cần. Tính nhân kích thước có kiểm tràn, tính cả bản chuyển đổi tạm. Dùng giải mã thu nhỏ nếu codec và test xác nhận chất lượng. Giữ nguyên bản gốc cho gửi, lưu và HD. Khi timeout, permit thuộc tác vụ blocking cho tới lúc nó thực sự xong.
- [ ] Kiểm thử 20 ảnh gồm JPEG dọc, ngang 4K nhiều chi tiết, thumbnail có/thiếu, mạng chập chờn, cache hỏng, GIF và ảnh đã hủy. Kiểm số tải trên từng khóa, chất lượng HD, callback muộn, Retry thủ công, mở/đóng viewer 30 lần. Đạt khi nguồn tốt tự hiện, lỗi vĩnh viễn không lặp vô hạn, avatar không đói tài nguyên và queue về rỗng sau hủy.

### B2 · Khung chat đứng yên khi ảnh, poster và link về · High

**Vị trí** `src/gui/messages.rs:1254–1296,2714,3187,3542–3569,3763–3792`, `src/gui/workspace.rs`. Tận dụng logic giữ chỗ ảnh đã có. Poster video lấy kích thước từ texture đến muộn. Link có thêm chiều cao khi thumbnail xuất hiện.

- [ ] Tạo ca `video_and_link_keep_next_row_position` như `delayed_photo_texture_keeps_the_next_row_at_the_same_y`. Thử poster 1.080 × 1.920, ảnh ngang, link không có thumbnail, link có thumbnail về trễ và 20 thẻ xen kẽ thành công/lỗi. Đo tọa độ Y của tin neo trước/sau từng lần.
- [ ] Cố định kích thước ô từ metadata và bề rộng khả dụng. Khi thiếu metadata, dùng tỷ lệ dự phòng ổn định cho cả tải, lỗi, retry và thành công. Fit nội dung theo tỷ lệ, giữ caption. Cấp chỗ trước, chỉ yêu cầu ảnh liên quan viewport thực. Không tự mở link ngoài để tạo preview.
- [ ] Khi đang đọc, giữ cặp `(message_id, offset)` và phục hồi sau khi thêm trang phía trên. Gần đáy thì chỉ bám đáy nếu trước đó người dùng đang bám đáy. Không đẩy người đang đọc về cuối khi có tin mới. Hủy thao tác tự cuộn nếu người dùng chủ động cuộn.
- [ ] Đổi 30 lần, resize cửa sổ giữa lúc tải, mở Kho, đổi DPI, tìm rồi nhảy quote. Đạt khi lệch neo ≤1 điểm logic sau khi ổn định mỗi khung do ảnh về, không hiện chat cũ, không xếp lại yêu cầu chỉ vì giao diện vẽ lại. Kiểm riêng thay đổi kích thước do người dùng.

### B3 · Vòng đời ở khay và GPU · High nếu vẫn vượt 3%

**Hiện trạng** X đi qua `src/gui.rs:3702–3730`, `src/gui/background.rs:9`, `src/gui/tray.rs`. Bản hiện tại đã gọi hủy tác vụ, hạ texture xuống 0 và avatar còn 4 MiB trong nhánh khay, thu nhỏ 45 giây dùng đường dọn khác. GUI gốc vẫn tồn tại khi chỉ ẩn viewport. `src/gui/history_pages.rs:106` giữ chat đang có vị trí đọc, tìm hoặc quote.

- [ ] Vẽ bảng tài nguyên trước X, sau X, khi nhận một tin lúc ẩn, giây 45/120/600, sau mở lại. Đếm dữ liệu còn được tham chiếu tại viewer, avatar, font atlas, video, GIF, cache kết quả, lịch sử lạnh, hàng đợi và dung lượng GPU. Tách trường hợp đang có cuộc gọi.
- [ ] Chặn công việc dựng UI, ảnh và repaint trang trí không có cửa sổ tiêu thụ. Vẫn xử lý tin đến, commit, lịch gửi, cuộc gọi, unread và thông báo hợp lệ. Xác minh trình vẽ đã thực sự nhận lệnh giải phóng texture. Cho phép một frame dọn tài nguyên nếu trace xác nhận cần.
- [ ] Thử cất neo đọc, draft, quote, filter và ID hội thoại gọn để nhả trang lạnh sau ACK. Đường ghi lỗi, tin tạm và cuộc gọi phải được bảo vệ. Khi khôi phục, tải trang cục bộ trước và hiển thị đúng chủ trước khi nhận tương tác.
- [ ] Chỉ tạo nhánh thử tách vòng đời renderer khi heap nội dung đã giảm nhưng dấu vết GPU/driver/cửa sổ vẫn giải thích phần dư. Giữ một Worker, một Session, một biểu tượng khay. Thử đóng tài nguyên vẽ tái tạo được, tạo lại bằng đúng vòng sự kiện khi mở. Kiểm tra DPI, màn hình phụ, mất thiết bị, gọi đến, khóa app và mở EXE lần hai.
- [ ] Chạy `tray_releases_only_the_latest_committed_history_and_keeps_the_draft`. Thêm `hidden_message_does_not_repopulate_media_cache`. Đo 30 vòng và một lần 10 phút, kiểm handle/texture, RAM, CPU, thời gian hiện lại và độ trễ nhận tin. Nếu không đạt, giữ cơ chế ổn định và báo phần dư theo loại. Không dùng lệnh trim working set cưỡng bức để đạt mốc.

### C1 · Gọi thoại, video và GPU · High khi có cuộc gọi

**Luồng có sẵn.** `src/gui/worker.rs:3886–3932` gọi `CallBridge` trong `src/call.rs:2200,4636–4682`. `src/media.rs` xử lý âm thanh và video theo đường CPAL, Opus, FFmpeg. `src/gui.rs:2856` tạo texture cho frame cuộc gọi. Nhánh trình phát thường ở `src/gui.rs:2915` đã có ví dụ kiểm thế hệ và dùng lại texture. Có mã xử lý chưa đủ để xác nhận cuộc gọi hai chiều trên máy người dùng.

- [ ] Tạo bảng thời gian cho bấm gọi/nhận → đổ chuông → chấp nhận → frame âm thanh đầu ở cả hai đầu → frame video đầu → kết thúc → giải phóng thiết bị. Tách mã trạng thái dịch vụ, kết nối đường media, lỗi thiết bị và chi phí render. Ghi số đếm, không thu nội dung cuộc gọi.
- [ ] Đếm độ sâu hàng frame và tuổi frame khi UI chậm. Nếu tồn, thử một ô mới nhất cho từng `(account_epoch, call_generation, stream)`. Ghi đè **chỉ frame video chưa vẽ** cùng luồng. Giữ thứ tự audio, tín hiệu, điều khiển và kết thúc. Một wake đang chờ trên mỗi luồng. Tái sử dụng texture cùng kích thước, tạo lại khi đổi kích thước, thu hồi khi hết cuộc gọi. Kiểm chính sách camera khi thu nhỏ và ẩn.
- [ ] Test `late_frame_after_hangup_is_ignored`, `slow_ui_keeps_one_video_frame_per_stream`, `new_call_does_not_inherit_old_media`. Bao phủ mời nhóm, từ chối, máy khác nhấc, mic/camera tắt, đổi thiết bị, mất mạng, cuộc gọi đến khi ở khay. Xử lý cả lỗi thiếu công cụ video. Không ép chuyển sang video khi người dùng chọn thoại.
- [ ] Đo riêng CPU/PB của ZaLite và FFmpeg, GPU decode/3D/copy, frame đến–vẽ, dropout và thiết bị còn mở sau kết thúc. Với mẫu được phép, so xử lý hiện tại với tăng tốc phần cứng nếu máy hỗ trợ. Chỉ giữ tăng tốc khi tổng chi phí, độ trễ, chất lượng và khả năng phục hồi driver đều đạt. Có đường lui chạy CPU.
- [ ] Nghiệm thu bằng hai thiết bị và hai đầu thử được đồng ý. Gọi hai chiều 60 giây mỗi lượt, ít nhất 3 lượt thoại và 3 lượt video, thử khi vừa tải bù và lúc cửa sổ ẩn. Không xem trạng thái Connected là bằng chứng nghe/nhìn được. Sau kết thúc 5 giây, kiểm không còn job cũ hay thiết bị bị giữ do cuộc gọi. Ca chưa có người thử được ghi riêng.

### C2 · Có nên chuyển sang API Zalo PC?

**Quyết định hiện tại** là giữ lớp kết nối đang hoạt động, dùng Zalo PC làm chuẩn hành vi có thể quan sát và mở thử nghiệm riêng khi có giao diện được phép cho đúng tài khoản. Tài liệu Zalo mô tả gọi, video, chia sẻ màn hình và đồng bộ ở sản phẩm PC. Danh mục lập trình viên công khai được kiểm tra nêu OA, ZBS, Social, SDK và plugin. Chưa xác minh được API công khai tương đương cho lịch sử cá nhân và gọi cá nhân của Zalo PC. [Zalo PC và đồng bộ](https://help.zalo.me/huong-dan/chuyen-muc/zalo-cong-viec/zalo-app-va-zalo-pc/) · [Gọi trên PC](https://help.zalo.me/huong-dan/chuyen-muc/nhan-tin-va-goi/goi-dien/goi-zalo-va-chia-se-man-hinh/) · [Zalo Developers](https://developers.zalo.me/)

Một backend có hỗ trợ delta, cursor hoặc báo hiệu tốt hơn có thể giảm số lượt gọi và byte phải xử lý. GPU giải mã, texture, bộ nhớ của trang chat và chi phí vẽ nằm trên máy. Không dùng giả định đổi API sẽ tự giảm một nửa RAM. Nghiên cứu tĩnh trước đây của dự án gợi ý có worker riêng. Kích cỡ lô, cách retry và thuật toán thật của Zalo PC vẫn chưa được chứng minh. [Đối chiếu trước đây](../../verification/2026-12-19-pc-chat-workload.md) · [Đặc tả hành vi PC](../../specs/zalo-pc-behavior/spec.md)

| Khả năng | Đo ở ZaLite và tham chiếu PC | Bước quyết định |
|---|---|---|
| Tin realtime và tải bù | Từ nối mạng lại đến tin đầu, khoảng trống lịch sử, trùng ID, đồng bộ đọc/ghim ở hai đầu | Nếu dữ liệu đã về đủ mà chậm sau khi nhận, ưu tiên A3–A6. |
| Lịch sử cũ và tìm tin | Số tin truy cập được trong phạm vi tài khoản cho phép, thời gian mở trang cục bộ, hủy và tiếp tục | Chỉ thay nguồn khi thiếu khả năng upstream được chứng minh và có tài liệu tích hợp phù hợp. |
| Gọi thoại/video | Báo hiệu tới hai đầu, media hai chiều, thiết bị và thời gian giải phóng | Nếu lỗi thiết bị hoặc dựng frame, xử lý C1. Nếu thiếu chức năng dịch vụ, lập bảng quyền và tài liệu. |
| CPU/GPU/RAM | Cùng máy, kích thước cửa sổ, tải gần tương đương, thống kê toàn cây tiến trình riêng | Dùng làm tham khảo trải nghiệm. Kết luận nguyên nhân bằng A/B bên trong ZaLite chỉ đổi một biến. |

- [ ] Kiểm nguồn tài liệu/SDK, loại tài khoản, phạm vi quyền, môi trường thử và cơ chế hủy. Tài liệu OA hay widget chat doanh nghiệp không chứng minh hỗ trợ tài khoản cá nhân.
- [ ] So hành vi trên hai máy thử, dùng tác vụ quan sát bình thường. Không sao chép mã ứng dụng bên thứ ba, phiên đăng nhập, dữ liệu tài khoản hoặc tài sản giao diện. Không cần đọc bộ nhớ tiến trình Zalo PC hay sửa giao thức để thực hiện A/B hiệu năng.
- [ ] Khi có API phù hợp, chỉ bọc đúng một khả năng ở ranh giới Worker đã có. Đầu vào gồm loại thao tác, ngữ cảnh tài khoản có hiệu lực, cursor và giới hạn. Đầu ra gồm ID, thay đổi, cursor kế, tình trạng còn trang và lỗi có kiểu. Trước tiên thử đọc trên tài khoản thử. Tránh phát hai lần tin nhắn, cuộc gọi hoặc phiếu bầu.
- [ ] So sánh từng nguồn qua cùng bài test khôi phục, thiếu quyền, hồi đáp muộn, mất mạng, trạng thái chưa rõ sau gửi. Nếu quyền thiếu, dữ liệu khác, có lỗi định danh hoặc chi phí lớn hơn thì dừng tích hợp đó. Ghi lại bằng chứng quyết định. Tách mọi thay đổi giao thức thành đề xuất riêng theo quy tắc dự án.

### D1 · Hệ hình ảnh theo mẫu người dùng · Ưu tiên bản xem trước

**Hướng thiết kế.** Nền tím than, chất liệu màu rượu vang tối chuyển nhẹ sang mận đen, đồng hồng ở cạnh sáng. Độ sáng chủ yếu đến từ chữ và avatar. Mảng màu ấm dùng để chỉ chọn, đang hoạt động, tin nổi và hành động chính. Tinh chỉnh khoảng cách, độ tương phản và đường viền trước khi thêm hiệu ứng.

**Cách đọc mẫu.** Ảnh tham chiếu 744 × 230 px. Thẻ khoảng 712 × 168 px. Lấy gần mép trái `#48323E`, mép phải `#1C171E`, thanh nhấn `#C49385`, viền `#624D56`, chữ nội dung gần `#BFC1CD`. Đây là các điểm lấy màu từ ảnh. Bảng dưới là giá trị thiết kế đề xuất để giữ chữ dễ đọc. Giả định mẫu ở 2× để dựng thẻ 356 × 84 điểm logic, kiểm lại bằng mắt trên màn hình thật.

| Vai trò | Tối | Sáng | Cách dùng |
|---|---|---|---|
| Canvas và sidebar | `#100F14` / `#17141B` | `#FAF7F6` / `#F3ECEB` | Hai mức tĩnh, nền chat yên để đọc lâu. |
| Mặt nổi và input | `#211C25` / `#1B1820` | `#FFF9F6` / `#FFFFFF` | Composer, Kho, hộp tìm kiếm và modal. |
| Banner | `#47343A → #1D1921` | `#F8E9E3 → #FFF9F6` | Gradient ngang một lần, bo mép thật. |
| Tin đến và đi | `#211D26` / `#392930` | `#FFFFFF` / `#F4E3DE` | Tách chiều tin bằng nền và vị trí. |
| Chữ chính / nội dung / phụ | `#F4F1F5` / `#D3D1DD` / `#B8B3C3` | `#241C23` / `#443840` / `#675960` | Tên và số liệu mạnh nhất, giờ dịu hơn. |
| Điểm nhấn / viền thẻ | `#E1AC9C` / `#71565C` | `#984735` / `#C5A6A0` | Dùng chữ đậm màu trên nút đồng sáng, kiểm foreground theo nền. |

**File và quy tắc dùng lại.** `src/gui/theme.rs:51,94,103,139,179,281` có `ThemePalette`, kiểm tương phản, neon và custom override. `src/gui/appearance.rs:217,275` có viền và glow. Dựng bộ màu thử bên cạnh cách hiện tại trong preview. Bảo toàn neon bật/tắt, màu riêng, theme.json, bộ gõ và phím tắt. Dùng font hỗ trợ sẵn có. Kiểm chữ thông thường ≥4,5:1 trên điểm sáng nhất của gradient sau khi trộn alpha, focus và thành phần có ý nghĩa ≥3:1. Phân biệt bằng hình và chữ bên cạnh màu. [W3C về tương phản chữ](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html)

- [ ] Dựng bản xem trước với nội dung giả, tên ngắn, tên nhóm dài, dấu Việt và emoji. Thử tối, sáng và màu tùy chỉnh. Không dùng ảnh đại diện hoặc tin thật để minh họa.
- [ ] Thử scale 100%, 125%, 150%, 200%. Đo trước/sau frame tĩnh, CPU và texture. Dùng gradient nhỏ dạng lưới, bo theo clipping, viền 1 điểm, bóng tĩnh nhẹ. Không blur toàn cửa sổ hay thêm vòng animation nền. Nếu GPU tăng rõ, thử ít lớp hơn với cùng hình học.
- [ ] Trình bản xem trước cho chủ dự án trước khi đổi theme mặc định. Mốc khóa Mocha và cài đặt hiện có còn hiệu lực ngoài phần đã duyệt. Chỉ tích hợp phần được chọn sau khi kiểm tra tác động.

### D2 · Thông báo đúng người, đúng nơi và giống ảnh mẫu · High

**Phát hiện từ mã.** `src/gui.rs:2176–2279` xếp `PostNativeNotification`. Worker ở `src/gui/worker.rs:1421–1448` có thể tải avatar. `src/native_notifications.rs:362` trả `HelperUnavailable` ngoài macOS. Điều này xác định giới hạn của đường gọi trên Windows. Cần thử xem còn đường khác ở máy thật hay không. `render_toast_overlay` trong `src/gui/modals.rs:667` là phản hồi thao tác 2,5 giây. `src/gui.rs:2304` có nhánh hội thoại mới chỉ tăng unread tại đó. Kiểm cả thông báo cập nhật ứng dụng qua cùng lệnh.

**Hình học thẻ, đơn vị là điểm logic.** Kích thước danh định 356 × 84, co theo chiều rộng khả dụng trừ 12 điểm mỗi bên, tự tăng cao nếu font người dùng lớn. R16, viền 1, thanh đứng 3 × 34 ở x=11 căn giữa, avatar 44 có viền 1 tại x=24, y=20. Khối chữ bắt đầu x=80, lề phải 14. Tên đậm 14, giờ 11,5 canh phải, nội dung 13 với dòng cao 16, tối đa 2 dòng. Hàng đầu dành chỗ cho giờ rồi mới rút gọn tên. Chip “Thử” chỉ xuất hiện trong chế độ thử. Thanh đáy 2 điểm diễn tả thời gian còn lại khi có tự ẩn. Tên và nội dung cắt theo cụm ký tự, giữ emoji và dấu tiếng Việt.

| Trạng thái | Kết quả mong muốn |
|---|---|
| Mở đúng chat ở tiền cảnh | Tin vào đúng luồng, không bật thêm banner của chính chat đang đọc. |
| App có focus, đang xem chat khác | Một thẻ egui ở góc trên phải trong vùng an toàn, tránh che nút cửa sổ, không giành focus lúc gõ. |
| Bị che, thu nhỏ hoặc ở khay | Dùng kênh Windows đã kiểm chứng với bản portable. Hình thức theo OS, tôn trọng chế độ yên lặng và chính sách quyền. Không mở lại toàn bộ GUI chỉ để báo. |
| Tắt thông báo, mute, ẩn chat hoặc khóa PIN | Áp đúng chính sách hiện có trước khi xin avatar và ngay trước hiển thị. Thu hồi thẻ đang hiện khi khóa. Không để lộ tên, ảnh, nội dung hoặc đích bấm sai. |
| Tin cũ, replay, tin do mình gửi, tài khoản cũ | Không phát banner hay âm báo trùng. |
| Avatar lỗi hoặc mạng chậm | Hiện ngay chữ cái đại diện khi được phép, không đợi ảnh. Avatar hợp lệ về muộn chỉ cập nhật đúng thẻ còn sống. |

- [ ] Đặt một quyết định hiển thị chung trước khi lấy avatar. Dùng đường `incoming::is_new_arrival`, cờ focus, cài đặt, trạng thái khóa và thế hệ. Xác định chat mới có nhận tin đầu hợp lệ hay không. Giữ unread độc lập với thành công của thông báo.
- [ ] Thử trên Windows x64 portable với phiên không nâng quyền, xét hỗ trợ đăng ký và kích hoạt của backend trước khi thêm phụ thuộc. Nếu Windows cho phép, nhấp thông báo mở đúng chat theo ID sau khi kiểm tra khóa. Nếu backend không khả dụng, giữ trạng thái unread và ghi lỗi có kiểu. Không tự thay quyền Windows. [Microsoft về App Notifications](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/toast-notifications-overview)
- [ ] Đề xuất một thẻ mỗi hội thoại trong một đợt 1,5 giây, tối đa 2 thẻ cùng lúc, phần còn lại phản ánh trên unread. Thẻ tự ẩn sau 4 giây, dừng đếm khi hover hoặc focus bàn phím, Esc đóng thẻ đang focus. Chỉ vẽ tiến độ khi thẻ hiện, thử 10 lần cập nhật/giây và dừng hẳn khi hết hạn. Dùng deadline của app, không tạo luồng riêng.
- [ ] Test `notification_decision_respects_lock_and_visibility`, `late_avatar_never_crosses_account`, `first_realtime_message_notifies_once`, `burst_has_bounded_visible_banners`. Thử 10 tin dồn từ 3 chat, khóa giữa lúc đợi avatar, chuyển tài khoản, bật/tắt preview theo cài đặt sẵn có, lịch sử tải lại và quyền OS bị tắt. Cần bằng chứng một thông báo hiển thị thật trên Windows, bỏ qua nếu chính sách khóa cấm và ghi đúng kết quả.

### D3 · Triển khai phong cách cho các màn hình còn lại · Sau D1

| Khu vực | Quyết định hình ảnh | Ca QA |
|---|---|---|
| Thanh công cụ và sidebar | Giữ vị trí nút, vùng resize và chiều rộng hiện tại. Hàng chọn nền mận, chỉ thị đồng mảnh. Tên 14, preview 12–13, giờ 11–12. Để cột giờ/unread ổn định. | Nhóm dài, pinned, mute, 999+, tên có dấu, cửa sổ hẹp. |
| Tiêu đề và lịch sử | Tách nền bằng độ sáng nhẹ. Góc bubble 12–16, đệm ngang 12, dọc 8. Dùng nhịp 4/8/12/16. Gộp tin liên tiếp bằng khoảng cách, giảm viền phát sáng lặp. | Tên nhóm dài, chọn chữ, code, emoji, reply, reaction, thu hồi, cuộn ngược. |
| Ảnh, file, link, poll | Ảnh và poster cùng bán kính 10–12, giữ ô chờ. Poll có nhãn, dấu chọn, số phiếu và trạng thái đóng rõ. Dùng chữ cùng biểu tượng cho lỗi. | Ảnh + caption giữ một khối. Poll đơn/đa chọn và thông báo cập nhật không lẫn ảnh. |
| Composer | Một mặt nền, focus bằng viền 1 điểm, nút gửi màu đồng khi sẵn sàng. Giữ vùng thả, trình tự HD, file, emoji, GIF, Telex và shortcut. | IME đang ghép, Space, Enter/Shift+Enter, paste ảnh, nháp nhiều dòng, gõ trống, bấm đúp, mất mạng. |
| Kho và modal | Phân cấp tiêu đề, tab và khu vực nội dung. Khung tìm cùng chiều cao. Không đổi lọc, vị trí cuộn hoặc thao tác tải. | Mở/đóng Kho, phím Tab/Esc, 52 ảnh, link và file có tên dài. |
| Cuộc gọi | Đặt trạng thái mic, cam và kết thúc rõ bằng icon và nhãn. Không vẽ glow liên tục trên video. | Mic tắt, thiếu camera, video dọc/ngang, nhận cuộc gọi trong khay. |

- [ ] Giới hạn diff theo khu vực. Chạy cùng dữ liệu và kích thước cửa sổ trước/sau. QA chụp ảnh giao diện bằng dữ liệu thử, đánh dấu vùng bị cắt, sai căn, thiếu tương phản, chiều cao thay đổi hoặc click sai. Không lưu ảnh hội thoại thật vào repo.
- [ ] Sau mỗi khu vực, đo lại A0, bài 30 lượt đổi chat, 20 ảnh chậm và idle/tray. Mục tiêu riêng phần tạo hình tăng ≤5 MiB PWS, ≤5% thời gian frame P95 và vẫn qua các ngưỡng I.3. Nếu trượt thì bỏ lớp hiệu ứng gây tăng trước khi thay đổi trải nghiệm.

## III. QA độc lập, giao bản và quyết định phát hành

### III.1. Thứ tự chạy trên máy người dùng

1. **Chuẩn bị A/B.** Chốt Windows, DPI, cửa sổ, trạng thái Kho, cấu hình, điện nguồn, phiên bản driver và công cụ đo. Đảm bảo build đã dừng. Dùng cùng hồ sơ thật tuần tự, cùng nhịp thao tác và trạng thái cache được mô tả. Tải mới và khôi phục phiên là hai đường khác nhau. Người dùng giữ quyền đăng nhập và quyết định lúc đóng hẳn app. Tránh buộc đăng xuất để lấy mốc.
2. **Ưu tiên G3.** Ghi 60 giây mở yên, nhắn luân phiên ba nhóm, ghi hai phút sau dừng, bấm X và chờ hai phút. Tạo dòng riêng cho từng vòng. Ghi lần đầu lạnh và các vòng đã ấm. Nếu chưa có cơ hội nhắn tự nhiên đủ lượt, ghi đúng số lần và để trạng thái chờ.
3. **Tách nguyên nhân.** Đối chiếu G1, G2 rồi G4 nếu có thể. Ghi lúc bắt đầu tải bù thật sau thời gian offline tự nhiên, số tin mới duy nhất hoặc ước tính, giây 30 và 120 sau hoàn tất. Bấm nút Đồng bộ có thể khởi chạy nghiệp vụ khác. Chỉ gán đúng loại đã quan sát.
4. **Lặp lại.** Đề xuất ba cặp có thứ tự A–B, B–A, A–B trải qua các phiên sử dụng tương đương. Lấy P95 theo từng lượt, công bố cả từng lượt lẫn trung vị giữa các lượt. Không so trực tiếp đợt A có hàng nghìn tin chưa đọc với B mở lại sau khi A đã tải chúng. Ghi `không tương đương` khi chênh tải, thiếu marker hoặc đổi profile.
5. **Kiểm hồi quy.** Thử mở lại từ khay, tìm tin cũ, ảnh HD, poll, gọi và đồng bộ trên thiết bị được phép. Các nhánh phá lỗi như DB đầy, crash, throttle và 10.000 sự kiện chỉ chạy trên DB thử cô lập. Báo kết quả kiểm đúng và báo số hiệu năng thực theo nguồn của từng kết quả.

### III.2. Bộ test tối thiểu

Các lệnh chạy từ gốc TIN hoặc worktree có đúng mốc A. Đọc `docs/standards/testing-and-fixtures.md` và `docs/standards/concurrency-and-locking.md` trước khi thêm ca mới. Mỗi mã test mới trong phần II là tên **đề xuất** trong module liên quan, cần tạo trước khi vá. Lệnh lọc phải chạy ít nhất một ca. Nếu báo 0 tests, kiểm lại tên và feature.

```powershell
git status --short --branch
git diff --check
cargo test --locked --lib sent_message_reconciles_when_server_push_arrives_first
cargo test --locked --lib delayed_local_ack_preserves_server_chronology
cargo test --locked --lib saving_one_live_chat_preserves_the_other_chat_and_the_startup_cache
cargo test --locked --lib repeated_persistence_does_not_update_an_identical_message
cargo test --locked --lib startup_cache_uses_latest_payload_without_extending_the_first_deadline
cargo test --locked --lib tray_releases_only_the_latest_committed_history_and_keeps_the_draft
cargo test --locked --lib history_pages_preserve_tied_times_and_typed_message_metadata
cargo test --locked --lib catch_up_merges_overlapping_snapshots_without_widening_the_open_chat
cargo test --locked --lib imported_batches_are_atomic_and_idempotent_and_use_real_thread_ids
cargo test --locked --lib quit_ack_follows_durable_draft_write_and_reopen_preserves_metadata
cargo test --locked --lib delayed_photo_texture_keeps_the_next_row_at_the_same_y
cargo test --locked --lib mixed_photo_burst_uses_one_alternative_per_failed_original
cargo test --locked --lib photo_and_link_titles_do_not_become_poll_questions
cargo test --locked --lib toggles_only_real_option_ids_and_preserves_other_multi_choice_votes
cargo test --locked --lib callee_dismisses_ringing_when_answered_on_another_device
cargo test --locked --lib
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked --bin ctdozlite
```

Kỳ vọng các ca liên quan đạt và không có lỗi mới so với mốc A. Ghi rõ ca bỏ qua, kết quả clippy nền và mọi bước bị chặn. Không chạy hàng loạt test bị bỏ qua có thể liên lạc dịch vụ. Xác minh EXE bằng `--version` và `Get-FileHash` trên file cuối trong TIN. Có thể cùng hiển thị 0.3.10 nên cần hash và folder riêng. Mọi thay đổi sau khi build đều cần build và kiểm lại bản cuối.

**QA thủ công.** Hai vai thử tách biệt, người nhắn bình thường và người đổi nhóm vội. Ghi mức độ Critical / High / Medium / Low, tên nhóm thử A/B/C, bước tái hiện, file/hàm, kỳ vọng, quan sát, số lần lặp và trạng thái. Không gửi tin cho người thật khi chưa được phép.

| Mã | Bài thử | Đạt khi |
|---|---|---|
| QA-01 | G3, có echo đến trước ACK, gửi nhanh hai nhóm cùng chữ | Đủ từng tin theo ID, đúng nhóm và preview. Không lẫn nháp hay duplicate sau mở lại. |
| QA-02 | Lỗi mạng trả khi người dùng đã ở nhóm khác, khởi động lại lúc đang chờ | Nháp phục hồi đúng nơi, không tự gửi trùng, lỗi còn xử lý được. |
| QA-03 | Mở poll đơn/đa, bấm nhanh, thay đổi từ thiết bị khác, poll đóng | Kết quả khớp trạng thái có thẩm quyền. Lỗi cho phép thao tác lại, ảnh có caption và link không biến thành poll. |
| QA-04 | Mở Kho, lọc link/file, ảnh lỗi tạm, video dọc và 4K, scroll lên, quote | Thẻ có kích thước ổn định, ảnh nguồn tốt tự hiện, HD và nút thủ công sau lỗi thật còn dùng được. |
| QA-05 | 30 vòng ẩn/hiện, PIN, mute, nhóm ẩn, offline → online, cuộc gọi đến | Trạng thái riêng tư đúng, đủ tin và một thông báo hợp lệ mỗi sự kiện, không mất nháp hay giữ thiết bị thừa. |
| QA-06 | Tên rất dài, DPI cao, màn hẹp, theme tùy chỉnh, Telex/emoji, Enter liên tục | Chữ dễ đọc, không bị cắt nút, không gửi chữ trống hay gửi giữa lúc đang ghép dấu. |

### III.3. Mẫu kết quả giao chủ dự án

Dòng trống là chưa được đo. Điền MiB, phần trăm toàn máy, ms và số lần. Cung cấp mẫu cụ thể, không chỉ phần trăm giảm. Mỗi bảng kèm hash, PID và tổng thời gian. Với WS/PWS ghi rõ cột RAM nào đã được đối chiếu bằng Task Manager.

| Tải | Lượt A/B | Số gửi / đổi / tin mới | WS P95 / max | PWS P95 / max | PB P95 / max | CPU TB / P95 1 s / max ngắn | P95 khung đầu | Kết quả |
|---|---|---|---|---|---|---|---|---|
| **G3 gửi giữa ba nhóm** | | | | | | | | |
| G1 chỉ đổi | | | | | | | | |
| G2 chỉ gửi | | | | | | | | |
| G4 Kho mở và có ảnh | | | | | | | | |
| Tải bù sau offline | | | | | | | | |
| Nghỉ sau gửi 30 / 120 giây | | | | | | | | |
| Khay 45 / 120 / 600 giây | | | | | | | | |
| Thoại và video | | | | | | | | |

Bổ sung số mẫu, số giây vượt ngưỡng, PB lúc kết thúc, GPU từng engine, bộ nhớ GPU, CPU-giây trên tác vụ, số lần All và lý do, tổng hàng đọc/ghi, số lần dựng cache/thay file, byte đỉnh trong queue, thumbnail tải lại, số tin thiếu/trùng và tình trạng neo. Với khay ghi thêm mẫu tại đúng 120 giây cùng sai số thời gian. Tính `CPU% = 100 × ΔCPU-time / (Δthời gian thực × số luồng logic)`. Tính `RAM% = 100 × MiB của cột đang xét / MiB RAM vật lý`. Nếu cần tổng CPU nhiều tiến trình, cộng CPU-time của đúng vòng đời từng PID trong cùng khoảng. WS dùng chung không cộng thẳng để kết luận RAM vật lý duy nhất.

### III.4. Quy tắc bàn giao ngắn cho 6.2 Soul

> Mở đúng bản Windows có worker-delta trong TIN, đọc PROJECT_STATE và WORKLOG. Làm A0 cùng trace A1 nhắm G3, sau đó S1a và S1b theo hai diff riêng. Bắt đầu bằng ca lỗi A trả về trong lúc ô nhập đang ở B, tiếp theo là ACK gửi tin chữ đi qua All. Giữ nguyên trải nghiệm bản đang dùng trong nhánh hiệu năng. Sau mỗi diff, đưa số lần snapshot toàn bộ, byte đỉnh, CPU-giây, RAM và kết quả A/B nếu đã có. Nếu trace chưa chứng minh nút thắt, ghi đúng phần thiếu và điều tra bước liên quan tiếp theo. Không công bố đạt 3% dựa trên idle hoặc khay. Bản xem trước UI theo D1 được đánh giá riêng. Chỉ chuyển sang tích hợp PC khi đáp ứng C2.

- [ ] **Cách quay lui.** Một commit hoặc patch riêng cho từng cụm sau khi lưu cây gốc. Đảo riêng thay đổi mới trên nhánh thử khi QA trượt. Giữ EXE A và dữ liệu hiện hữu, tuyệt đối không phục hồi bằng cách chép đè DB cũ lên tin vừa nhận. Kiểm lại mở phiên, tin cuối, nháp và đọc/ghim.
- [ ] **Chốt bản.** Coder giao diff, Release trong TIN, hash, kết quả trước/sau và chi phí còn lại. QA ký trạng thái từng yêu cầu bằng bằng chứng. Chỉ đổi trạng thái LOCKED khi đã qua cổng tương ứng. Cập nhật WORKLOG và PROJECT_STATE với phiên bản thực nghiệm.
- [ ] **Điểm dừng.** Khi chưa hạ được RAM trong G3, báo chính xác cột và số MiB còn vượt, pha gây đỉnh, đường giữ bộ nhớ đã xác minh và thí nghiệm kế tiếp. Chỉ chọn công việc mang lại cải thiện đo được và không làm hỏng luồng hiện có.
