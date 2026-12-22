# Bộ nhớ ZaLite trên Windows

Máy thử có 8.043 MiB RAM vật lý. Mức 6,6% tương đương khoảng 531 MiB và 3% khoảng 241 MiB nếu công cụ tính trên cùng dung lượng RAM. Working Set đo số trang đang nằm trong RAM. Private Bytes đo bộ nhớ cam kết riêng của tiến trình, gồm cả phần có thể đã rời RAM.

## Đối chiếu Zalux

README của Zalux công bố khoảng 270 MB RAM. Số này do dự án công bố và thiếu điều kiện đo tương ứng với phiên ZaLite. Khi chuyển nền, Zalux cho kho dữ liệu giao diện ngủ, giải phóng ảnh và cache nội dung hiển thị, giảm cache SQLite rồi yêu cầu bộ cấp phát trả lại trang rảnh. Zalux dùng Rust và GPUI. ZaLite dùng Rust và egui, với các yêu cầu mạng thực hiện từ worker của ứng dụng. [README của Zalux](https://github.com/minhkhang1008/zalux-mod/blob/a262ef3b5445af629bc9f8b429b7e8d66a1bcc81/README.md#L29-L43) · [Luồng nền của Zalux](https://github.com/minhkhang1008/zalux-mod/blob/a262ef3b5445af629bc9f8b429b7e8d66a1bcc81/src/main.rs#L61-L85).

## Thay đổi ở ZaLite

- Sau khi tài khoản đã ghi một snapshot đầy đủ, tin mới trong hội thoại có sẵn chỉ cần sao chép những hội thoại bị cập nhật để ghi SQLite. Cache khởi động vẫn giữ sidebar và số dòng gần nhất theo giới hạn cũ.
- Tải bù, hội thoại mới, thay đổi định danh, reaction cần hòa giải hoặc lần ghi kế tiếp sau lỗi SQLite dùng snapshot đầy đủ. Worker tiếp tục dùng đường ghi SQLite hiện có.
- Khi thực hiện đường dọn media lúc chạy nền có sẵn, giải phóng thêm danh sách Kho và bảng tra thành viên đã dựng để hiển thị. Hai danh sách được dựng lại khi cần.

## Kiểm thử

Mẫu cục bộ trên bản `27cf68e` trong 10 giây khi tiến trình có cửa sổ là 402,9 MiB Working Set, 307,7 MiB Private Bytes và 1,74% CPU toàn máy. Mẫu này chưa phải số đo khi ẩn xuống khay.

Ca bộ nhớ tổng hợp tạo 64 hội thoại, mỗi hội thoại 500 dòng và cập nhật một hội thoại. Mỗi chế độ được chạy hai lần bằng các tiến trình mới, đổi thứ tự ở lượt thứ hai. Các cột RAM dưới đây là phần tăng so với ngay trước khi tạo snapshot.

| Cách ghi | Số dòng trong bản sao | Tăng Working Set | Tăng Private Bytes |
| --- | ---: | ---: | ---: |
| Sao chép đầy đủ | 32.000 | 61,2 MiB | 61,86–61,87 MiB |
| Sao chép theo thay đổi | 1.780 | 3,0–3,7 MiB | 3,31–3,32 MiB |

Số đo giảm khoảng 58,5 MiB Private Bytes ở bước chuẩn bị snapshot. Đường mới gồm 500 dòng của hội thoại cập nhật và 1.280 dòng cho cache khởi động. Đường cũ được đo trước khi worker tạo cache khởi động. Hai mức trên chưa đại diện cho RAM toàn tiến trình sau khi app nằm trong khay lâu.

Kiểm thử thư viện Windows đạt 539 ca, 0 lỗi và 4 bỏ qua theo thiết lập mặc định. Ca đo bộ nhớ nằm trong nhóm bỏ qua mặc định và đã được chạy riêng theo cả hai chế độ. Bản Release Windows x64 từ `27cf68e` cộng bản vá đã build thành công và báo `Zalite v0.3.10` khi chạy `--version`.
