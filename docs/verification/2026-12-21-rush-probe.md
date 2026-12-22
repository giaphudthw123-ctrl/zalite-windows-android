# ZaLite Windows · Đo hàng đợi khi có nhiều tin đến

## Phạm vi

Bản đối chứng là [Cloud](2026-12-21-cloud-switch.md). Phần đo nằm riêng trong `target/hai-switch/rush-probe.patch`. Bản này dùng để kiểm chứng giả thuyết trong [kế hoạch R0–R5](../superpowers/plans/2026-12-21-zalite-rush-hour.md). Chưa có kết luận về nguyên nhân đỉnh RAM. Giữ nguyên chu kỳ nhận tin, hạn gộp 900 ms, giao thức và dung lượng cache.

Mặc định bộ đo tắt. Riêng ở bản có bộ đo, đặt biến môi trường `ZALITE_RUSH_PROBE=1` cho tiến trình cần đo trước khi khởi động. Worker bắt đầu ghi khi được tạo. Biến này không tác động tới tiến trình đã chạy hoặc bản đối chứng Cloud. Không cần đặt biến toàn hệ thống.

Trong thư mục làm việc của ứng dụng, tìm `zalite-rush-<PID>-<mốc thời gian>.csv`. Tệp có tối đa 3.600 mẫu, cách nhau khoảng một giây. Tên cột cố định, mỗi dòng chỉ có số và dấu phẩy. Không có mã người dùng, mã hội thoại, URL, tên hay nội dung tin. Nếu không mở hoặc ghi được tệp, luồng đo dừng. Ứng dụng tiếp tục xử lý tin.

## Đọc số liệu

| Cột | Ý nghĩa |
|---|---|
| `unix_ms`, `WindowState` | Thời gian thực theo mili giây và trạng thái gần nhất UI đã ghi. 0 chưa biết, 1 cửa sổ hiện, 2 thu nhỏ, 3 ẩn xuống khay. |
| `PendingWrites`, `PendingDbRows`, `PendingCacheRows` | Lệnh và số hàng còn chờ nhận. Khi worker nhận lệnh, các số này giảm dù SQLite có thể vẫn đang ghi. Số hàng phản ánh dữ liệu trong bản sao, không phải byte hoặc số hàng thực sự thay đổi trên đĩa. |
| `PeakWrites`, `PeakCacheRows`, `MaxQueueUs` | Giá trị lớn nhất từ lúc bắt đầu đo. Tuổi lệnh đo khi worker nhận lệnh. |
| `FullBuilds`, `DeltaBuilds`, `BuildUs`, `DbRowsBuilt`, `CacheRowsBuilt` | Chi phí chuẩn bị lệnh ở UI trước khi worker gộp. Lệnh đầy đủ dựng cache bên worker, xem thêm `WorkerCacheBuilds` và `WorkerCacheRows`. |
| `Dequeued`, `Dropped`, `WrongOwner`, `DbOk`, `DbErr` | Phân biệt đã nhận, bỏ trước khi nhận, sai phiên tài khoản, lưu được và lỗi lưu. `DbUs` bao gồm thời gian đợi tác vụ nền, mở SQLite, ghi và chuẩn bị cache nếu cần. |
| `Staged`, `Replaced`, `CacheDiscarded`, `Flushes` | Đưa bản sao vào lô, thay bản đang đợi, hủy khi xóa dữ liệu và bắt đầu xử lý lô. Sau khi hoàn tất, số lô đưa vào bằng tổng số bị thay, bị hủy và đã xử lý. |
| `CacheDeferredOk`, `CacheDeferredErr`, `CacheSkipOwner`, `CacheSkipRevision` | Kết quả ghi trễ. Một lượt bỏ do phiên bản cũ hoặc đổi tài khoản không được tính thành ghi thành công. |
| `CachePoll*`, `CacheSync*`, `CacheV2*`, `CacheOther*` | Kết quả các đường ghi trực tiếp. Một lần ghi logic có thể tạo hai tệp. Số tệp và byte ghi thành công tách riêng theo tệp tài khoản và tệp chung. |
| `PollRuns`, `PollRequests`, `PollBusy`, `PushBatches`, `PollBatches` | Tách vòng nhận tin, số lần gọi lấy tin, nhịp bị bỏ do đang bận và lô từ push hoặc polling. `InputRows` có thể chứa tin trùng. |
| `ActiveRows`, `OtherRows`, `LocalPageRows` | Hai số đầu là số hàng giữ ở lần kiểm tra gần nhất sau ghép hoặc thay đổi trang. Số cuối cộng dồn hàng đọc từ trang cục bộ trước khi loại trùng. |
| `ImageLoads`, `PhotoRetries`, `Decoding`, `DecodedBytes` | Số lượt nạp, số lượt phục hồi, số tác vụ đang giải mã và byte pixel còn trong bộ đệm chờ UI. Chưa bao gồm toàn bộ texture hoặc bộ nhớ GPU. |

Các bộ đếm cộng dồn cần lấy chênh lệch hai dòng liên tiếp. Dùng giá trị trực tiếp cho trạng thái, lượng đang chờ và cực đại. Việc đọc từng ô độc lập có thể lệch một mẫu khi lệnh chuyển trạng thái đúng lúc lấy mẫu. Chỉ đối chiếu tổng sau khi đợt xử lý kết thúc.

## Kiểm thử độc lập

Tệp Release x64 là `target/ZaLite-0.3.10-rush-probe/zalite.exe`, SHA-256 `7C82FF7CCCE675D1CAAB27040A4A34F29CF69A39EFD35151EF75C4E576C79F0C`. Cả hai bản cùng báo `Zalite v0.3.10`. Đã xác minh chỉ bản đo có khóa môi trường bật bộ đếm.

Qua hai vòng sửa phần đo, `cargo check` và Clippy toàn bộ target đều hoàn tất. Danh sách cảnh báo sau khi bỏ số dòng và cột khớp G3. Clippy với `-D warnings` vẫn dừng ở `build.rs:132`. Vòng cuối có 580 ca thư viện đạt, 4 bỏ qua, 14 ca tích hợp định danh tin đạt và 6 ca trọng tâm chạy lại đạt. Biên dịch tính năng ui-preview thành công.

Ca `rush_replay_burst_and_dropped_writes_balance` dùng sự kiện GUI, kênh lệnh, SQLite trong bộ nhớ và hàm ghi thử chạy nền. Sau lần lưu đầu, 50 lần phát lại cách nhau 1,2 giây trên đồng hồ thử không sinh lệnh ghi mới. Đợt thay đổi tên và hai tin mới tạo 3 lệnh chờ, 2 hàng lịch sử và 6 hàng cache. Hai lần thay lô giữ hạn 900 ms. Dữ liệu cuối cùng có đúng tên mới và 3 tin. Đã kiểm tra thêm lỗi ghi, hủy lô, đóng kênh, đổi tài khoản và phiên bản cache cũ. Phần ghi thử nhận dữ liệu trong bộ nhớ và không chạm vào tệp tài khoản.

Chạy riêng mô-đun thật `src/rush.rs` với các hàng giả. Khi tắt không tạo CSV. Khi bật ghi nhận 2 lệnh, 6 hàng SQLite, 24 hàng cache và 512 byte ảnh chờ. Sau một lần nhận và một lần bỏ, cả bốn số về 0. Trạng thái thử lần lượt là 2 và 3. Trình thử ở `target/hai-switch/check_probe.rs`.

Đây là dữ liệu kiểm thử, không phải số đo của phiên sử dụng. Vẫn cần ghép cùng PID và thời gian với CPU, WS, PWS và Private Bytes của Windows, xác định cột RAM trong Task Manager và đánh dấu lúc hoàn tất tải bù. Chưa tách chính xác số tin mới khỏi mọi bản phát lại, chưa có thời điểm hoàn tất của từng đợt đồng bộ xuyên suốt worker, UI và SQLite. Không suy ra RAM từ tần suất cập nhật tệp.
