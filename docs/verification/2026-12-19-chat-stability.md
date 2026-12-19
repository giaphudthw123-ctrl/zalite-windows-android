# Kiểm chứng bản vá ZaLite 0.3.10

Bản gốc là tag `v0.3.10-windows-preview.1` (`642edf9`). Bản vá nằm trên nhánh cục bộ `fix/chat-stability-0310`.

- **Tái hiện BUG-01:** bản gốc thất bại khi `chat.photo` có trường `title`, khiến parser trả thẻ bình chọn.
- **Bản vá:** Windows x64 GNU, Rust 1.100.1. `cargo test --locked --offline --lib` đạt 524 ca, lỗi 0, bỏ qua 3. Bộ kiểm thử kiểm tra dữ liệu dạng tin cũ, ID phương án bấm được, lá phiếu xác nhận khi lỗi, ảnh tải muộn/ảnh hết hạn và vị trí cuối chat khi chuyển lại. Build Windows debug và khởi chạy nhóm chat tổng hợp đều thành công.
- **Tính toàn vẹn:** `git diff --check` đạt. Diff mã nguồn được kiểm bằng `git apply --reverse --check` trên cây đã áp dụng.

## Đổi chat trong kiểm thử egui

Mỗi lượt chạy 50 lần đổi chat với cùng fixture 12 hội thoại. So ba lượt theo thứ tự xen kẽ. Đây là thời gian render từ test debug, không bao gồm mạng và không đo tải GPU của thao tác đổi chat trên cửa sổ thật.

| Bản | Thời gian frame trung bình mỗi lượt | Trung vị của ba số trung bình | Avatar giữ lại |
| --- | --- | --- | --- |
| Gốc | 23,89 / 16,96 / 17,86 ms | 17,86 ms | 12/12 |
| Vá | 24,42 / 18,71 / 16,64 ms | 18,71 ms | 12/12 |

Ba lượt dao động và phép đo này chưa cho thấy render nhanh hơn. Nó dùng tin chữ, nên chưa đo lợi ích của việc bỏ tải ảnh ngoài vùng nhìn.

## Để yên sau khi mở nhóm chat tổng hợp

Hai EXE debug dùng cùng Rust và cấu hình x64 GNU. Mỗi lượt mở nhóm tổng hợp với thư mục dữ liệu mới, đợi 10 giây sau khi có cửa sổ rồi lấy mẫu từ 12,9 đến 14,9 giây. Cả bốn lượt đều mở được cửa sổ và phản hồi. Các giá trị CPU được chuẩn hóa theo một lõi. Bộ đếm GPU lấy giá trị cao nhất của các engine thuộc đúng PID trong lượt đo.

| Thứ tự | Bản | CPU trên một lõi | Working set cuối lượt | Private bytes cuối lượt | Đỉnh GPU Engine |
| --- | --- | --- | --- | --- | --- |
| 1 | Gốc | 0,42% | 169,8 MiB | 87,3 MiB | 0% |
| 2 | Vá | 0,85% | 157,7 MiB | 87,3 MiB | 0% |
| 3 | Vá | 0,61% | 157,8 MiB | 87,2 MiB | 0% |
| 4 | Gốc | 0,59% | 158,1 MiB | 87,2 MiB | 0% |

Mức dùng CPU của bản vá cao hơn nhẹ trong hai mẫu để yên. Private bytes gần như ngang nhau. Bốn lượt này chưa tái hiện mức tải CPU được báo cáo khi dùng Zalo thực tế.

## Cổng nghiệm thu còn mở

- Thử các bước trong [lộ trình ZaLite](../ZA_LITE_ROADMAP.md) với một nhóm Zalo thử, gồm bình chọn đơn/đa, bình chọn đóng, mạng chậm và tải lịch sử có nhiều ảnh trên cửa sổ thật.
- Đo cùng bộ dữ liệu trên hai EXE release x64 để đối chiếu CPU, GPU và RAM khi sử dụng, khi tải ảnh và khi thu nhỏ. Chưa có cơ sở suy ra mức phần trăm CPU hoặc RAM của phiên Zalo thật từ các kết quả mẫu.
