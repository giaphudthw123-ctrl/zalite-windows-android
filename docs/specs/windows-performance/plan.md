# Kế hoạch và thiết kế — mốc 1

Base: `de121a7` (main công khai). Checkout cloud sạch; không có workspace Windows
cũ hoặc EXE baseline. Handoff xác nhận tối ưu scheduler đã được commit, không
còn là thay đổi chưa commit như bản tóm tắt cũ.

1. [x] Đọc AGENTS, worklog, handoff, ma trận tính năng và tiêu chuẩn liên quan.
2. [x] Lưu spec cùng ID nghiệm thu trước khi sửa mã.
3. [x] PERF-03: kiểm chứng scheduler, thêm regression listing, đo với `de121a7`.
4. [x] LIFE-01: bổ sung setting mặc định bật, UI cài đặt chung và xử lý X.
5. [ ] PERF-01/02: xác định nguồn tài nguyên thừa; chỉ chọn thay đổi có bằng chứng,
   ghi phép đo cho mỗi tối ưu. Tránh thay timer toàn cục khi chưa audit các deadline
   QR, khóa app, thông báo, GIF và sự kiện worker.
6. [x] Test Linux và review diff theo yêu cầu; native Windows vẫn thuộc bước 7.
7. [ ] Windows release + phép đo đối xứng + probe native; cập nhật verification.

Phát hiện khi đọc mã: `list_pending_scheduled` gọi bootstrap schema ngay lúc
khởi tạo UI và mỗi lần refresh. Bổ sung regression trước sửa; dùng đường mở DB
hiện hữu không bootstrap cho cả đọc danh sách và poll. Đo thêm task listing.

PERF-02: bổ sung thời gian đến cửa sổ root đầu tiên và GetProcessIoCounters vào
script Windows. Đây là I/O của process (có thể gồm file/device/network), không
gọi là số byte đĩa vật lý. Thử API trên Windows vẫn là cổng còn mở.

## Thiết kế LIFE-01

Thêm `run_in_background_on_close` vào AppSettings, default true và dùng
serde(default) hiện có để giữ tương thích JSON cũ. Cài đặt đi qua worker ghi file
như các setting hiện có. X chỉ CancelClose/hide khi setting bật và chưa có yêu cầu
thoát; khi tắt đi qua luồng thoát hiện có để kết thúc worker cùng process. Không
logout/xóa session. Khay và Ctrl+Q có quyền ưu tiên thoát, không bị setting chặn.

Chi tiết 08/12: field được deserialize trên mọi nền tảng để test migration trên
Linux và giữ lựa chọn trong JSON; UI và hành vi mới chỉ áp dụng Windows.

Review thiết kế phát hiện thoát process ngay có thể ngắt việc ghi setting đã xếp
hàng. Vì vậy yêu cầu thoát đi qua `PrepareAppQuit`: worker ghi snapshot cuối
theo thứ tự, UI chỉ thoát sau xác nhận thành công; lỗi ghi giữ app mở và báo lỗi.
Không ghi file trên UI thread. Cơ chế này áp dụng cho các đường thoát hiện có.

## Ràng buộc môi trường

09/12 — DELIVERY-01: thêm workflow Windows x64 (test library, release build,
smoke đóng/mở bằng hồ sơ giả, đóng gói artifact với hash và commit). Smoke native
thất bại vẫn được ghi rõ trong metadata của bản thử nghiệm; test library/build
thất bại thì không có artifact ứng dụng. Token chỉ có contents:read, không tạo
Release. README và CAI_DAT chuyển sang Windows, không dùng hướng dẫn Homebrew
hoặc khẳng định workflow macOS của upstream áp dụng cho repo này.

Cloud hiện tại Linux, chưa có Rust và không có Windows runtime. Có thể kiểm chứng
logic dùng chung và microbenchmark SQLite tại đây, nhưng không dùng chúng thay
thế số đo tài nguyên hay lifecycle Windows. Không tạo EXE giả để bàn giao.

## Cache ảnh — thứ tự triển khai 12/12

P0 spec trước mã; P1 ResourceLru resize/clear và test; P2 TextureCache cùng
PendingImages/token hủy; P3 worker bounded load + terminal ticket; P4–P6 nối
mọi caller và đóng viewer; P7 reset account/tray/minimize; P8 regression,
compile và diff review; P9 báo cáo nguồn/bằng chứng, Windows artifact nếu
GitHub khả dụng. Mỗi nhóm sửa 1–3 file trước khi kiểm tra.
Không sửa auth/crypto/transport/store/updater/Android/Cargo dependencies.
Không dùng mã GPL từ dự án tham khảo. Không thêm global registry cho ticket.

Terminal event MediaImageFinished mang Result<DecodedMedia, MediaError>;
DecodedMedia giữ owned semaphore permit đến khi UI nhận/bỏ ảnh, giới hạn cả
hàng đợi ảnh đã decode (4 buffer), không chỉ số request đang chạy. Vé hủy không
cần registry toàn cục. Có tối đa 128 pending và 4096 failed keys; cache texture
có thêm trần 4096 entries. Preview đầu vào <=16 MiB, decode <=8192 mỗi chiều,
allocation limit 64 MiB; HD preview <=2048 px, inline <=720 px, không upscale.
Tệp gốc tải/lưu không đi qua phép resize preview.
P9 bổ sung docs/verification/2026-12-12-windows-media-cache.md để ghi kết quả.
