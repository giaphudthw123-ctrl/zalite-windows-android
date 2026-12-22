# ZaLite Windows — phân trang lịch sử và RAM dưới khay

Bản nguồn dựa trên `27cf68e` cùng bản `ZaLite-0.3.10-ram-test` đã có tại TIN. Thiết kế triển khai ở [kế hoạch giảm RAM và CPU](../specs/windows-performance/background-memory-design.md).

## Thay đổi

- Khi mở hội thoại, worker đọc tối đa 60 tin gần nhất từ SQLite. Khi lên đầu trang, worker lấy trang cũ theo cặp thời gian và ID tin để các tin trùng thời gian không bị bỏ qua. Sau khi hết dữ liệu cục bộ, app gọi lại đường đồng bộ lịch sử sẵn có của hội thoại.
- Giữ cửa sổ hiện tại, bản nháp và phần chat người dùng đang đọc. Nhả các chat lạnh về 20 tin gần nhất sau khi SQLite xác nhận lượt ghi. Khi bấm X và không có vị trí đọc đang cần giữ, áp dụng mức này cho cả chat vừa hiện. Tìm kiếm, trích dẫn và Kho có thể nạp lại phần đã nhả từ đĩa.
- Khi xuống khay, hủy các tác vụ ảnh và hạ cache texture không phục vụ cuộc gọi. Cache avatar giữ tối đa 4 MiB lúc đó. Công việc realtime, thông báo, lịch gửi và cuộc gọi dùng worker hiện có.
- Metadata phục hồi tin được ghi kèm vào cột JSON hiện có để khi tải lại vẫn có kiểu tin, ID gửi, tham chiếu, trạng thái gửi và reaction. Bộ đọc cũng xử lý bản ghi cũ ở định dạng trước đó. Bản dựng giữ cách bố trí, widget và thao tác đang có.

## Đo trên phiên người dùng

Máy có 8.043 MiB RAM và 8 bộ xử lý logic. Đo theo PID của ZaLite. Script ghi mỗi khoảng 3–4 giây và chỉ tính thời gian trong khay từ khi cửa sổ gốc thực sự ẩn. CPU chia cho số bộ xử lý logic. RAM riêng đang cư trú khoảng 241 MiB tương đương 3% RAM vật lý.

| Kết quả sau hai phút | Bản trước | Bản phân trang |
| --- | ---: | ---: |
| EXE | ZaLite-0.3.10-ram-test | ZaLite-0.3.10-paging-tray |
| PID | 664 | 2064 |
| Mốc đo | 121,35 giây | 122,41 giây |
| Working Set | 172,16 MiB | 342,61 MiB |
| Private Working Set | 148,77 MiB (1,85%) | 249,44 MiB (3,10%) |
| Private Bytes | 354,96 MiB | 268,33 MiB |
| CPU trung bình các mẫu từ giây 60 | 1,01% | 0,70% |

Hai lượt có 36 mẫu trong khay mỗi bản. Private Bytes ở mốc cuối giảm 86,63 MiB, CPU trung bình phút cuối giảm 0,31 điểm phần trăm và Private Working Set tăng 100,67 MiB. Bản mới nằm gần mốc 3% RAM riêng đang cư trú, cao hơn ngưỡng 3% đúng 0,10 điểm phần trăm. Working Set toàn tiến trình của bản mới là khoảng 4,26% dung lượng RAM vật lý.

Bản trước là tiến trình đã chạy trước khi bắt đầu đo. Bản mới mở lại cùng hồ sơ Windows, ghi nhận đỉnh Working Set 1.334,23 MiB lúc mở, rồi trở về khoảng 300 MiB trước khi ẩn. Hai lượt dùng tài khoản và hồ sơ đang có trên thiết bị, mỗi bản đo một lần. Chênh lệch residency giữa hai lượt có thể chịu ảnh hưởng từ thời gian chạy và cách Windows giữ trang. Phép đo này chưa đủ để kết luận bản mới giảm tổng RAM thường trú, hoặc định lượng hồi quy khởi động.

Mốc chụp Task Manager 5,7% do người dùng cung cấp thuộc thời điểm khác. File CSV được lưu trong workspace nghiên cứu với tên `before-paging-live.csv` và `after-paging-live.csv`. Các file ghi bộ đếm theo tiến trình, thời gian và trạng thái cửa sổ.

## Phạm vi kiểm chứng

Kiểm thử Windows đạt 541, lỗi 0, bỏ qua 4. Các ca bổ sung bao phủ thứ tự trang khi cùng thời gian, phục hồi metadata từ SQLite, từ chối nhả dữ liệu khi chưa có xác nhận ghi thành công và giữ bản nháp khi nhả lịch sử. Ca đo RAM/CPU dùng riêng EXE đang chạy trên hồ sơ người dùng.

Release x64 đã build thành công và báo `Zalite v0.3.10`. File thử là `target/ZaLite-0.3.10-paging-tray/zalite.exe`. SHA-256 của EXE là `e443e5234d1f21b06861031262eb2cf0158ae1ad30440d18ff9c75ff0f43d1de`.
