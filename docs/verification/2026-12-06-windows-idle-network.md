# Windows — đo proxy cục bộ, RAM, CPU và đĩa

So sánh hai EXE release trên cùng máy: ctdoteam1110/ctdozlite tại 7ed3408 và Zalite Windows SHA-256 B0D62EC514FAD40BE419DD03CF8B69981B8B51596D4ECB70B9359D13C703F3B1. Mỗi lần chạy dùng thư mục dữ liệu trống. Kịch bản quan sát cửa sổ chính theo PID, đo 30 giây đang mở, thu nhỏ qua Windows và đo tiếp 30 giây. Hai lượt đảo thứ tự chạy. RAM là working set ở cuối khoảng đo, CPU là trung bình theo một lõi trong khoảng đo, dung lượng dữ liệu là tổng độ dài các tệp trong hồ sơ.

| Chỉ số | Bản gốc | Zalite Windows |
|---|---:|---:|
| Kết nối đến proxy khi khởi động, mỗi lượt | 5 | 2 |
| Byte client gửi tới proxy, mỗi lượt | 722 | 448 |
| Byte proxy trả lời, mỗi lượt | 370 | 148 |
| Byte qua proxy trong hai khoảng 30 giây sau khởi động | 0 | 0 |
| RAM đang mở, MiB | 85,1–86,7 | 105,5–105,7 |
| RAM thu nhỏ, MiB | 75,8–76,7 | 82,5–82,7 |
| CPU đang mở, % một lõi | 0,99–5,00 | 2,24–2,76 |
| CPU thu nhỏ, % một lõi | 0,73–0,94 | 1,25–1,30 |
| EXE, byte | 89.112.636 | 83.324.353 |
| Hồ sơ thử, KiB | 144 | 76 |

Proxy trên 127.0.0.1 trả HTTP 503 cho các yêu cầu và không chuyển tiếp. Bộ đếm đo byte ứng dụng đọc/ghi tại proxy, không gồm mào đầu TCP/IP, DNS, lưu lượng đi vòng qua proxy, hoặc dữ liệu của một phiên chat thành công. Hai lượt xác nhận Zalite mở ít kết nối tới proxy hơn. CPU thu nhỏ và RAM vẫn cao hơn bản gốc ở cả hai lượt. Hai mẫu CPU khi mở chưa cho thấy ưu thế nhất quán.

Số liệu chi tiết: [gốc chạy trước](metrics/windows-idle-proxy-2026-12-06.json), [Zalite chạy trước](metrics/windows-idle-proxy-2026-12-06-reverse.json). Kịch bản: [measure-windows-idle-network.py](../../scripts/measure-windows-idle-network.py). Chưa đối chiếu với Zalo PC chính thức hoặc đo tải ảnh/GIF thực qua một tài khoản đã đăng nhập.
