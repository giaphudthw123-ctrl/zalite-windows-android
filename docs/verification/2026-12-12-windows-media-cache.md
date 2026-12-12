# 12/12/2026 — Cache ảnh và quyền sở hữu yêu cầu

## Thay đổi

Triển khai độc lập trong Rust/egui, không lấy mã GPL của Zalux. Nối ResourceLru
vào texture thực dùng, giới hạn 64 MiB RGBA/4096 entries, tối đa 16 MiB/ảnh.
Logo/QR/emoji atlas cố định và video cuộc gọi nằm ngoài ngân sách này; đây không
phải trần tổng RAM/VRAM. Preview HD giới hạn 2048 px, inline 720 px, không upscale;
file gốc tải/lưu giữ nguyên. Decoder giới hạn chiều 8192 và allocation 64 MiB,
body/file đầu vào tối đa 16 MiB.

Vé duy nhất + token hủy đi xuyên UI/worker; phản hồi cũ không xóa yêu cầu mới cùng
key. Đóng viewer hủy HD; account switch/logout/expiry reset toàn bộ ảnh tải theo
yêu cầu. Bốn owned semaphore permits giữ đến khi UI tiêu thụ/bỏ buffer, tránh
hàng đợi decoded image tăng không giới hạn. Mỗi frame nạp tối đa bốn texture,
xin repaint tiếp để giới hạn dữ liệu upload egui; các event sau đó xử lý ở frame kế. Tối đa 128 pending; lỗi không retry
mỗi frame, có nút tiếng Việt thử lại; timeout pending 35 giây.

Tray thu gọn ngay 16 MiB trước khi ẩn (không phụ thuộc repaint hidden), minimized
thu gọn sau 45 giây. UI vẫn nhận event nhưng không render chat khi ẩn/minimized.
Đường app-lock đóng viewport con vẫn chạy trước khi bỏ render. Nhận tin, thông
báo và quyết định thoát không thay đổi. Sticker metadata/search/send giữ nguyên;
thumbnail tải theo nhu cầu thay vì prefetch ngoài ticket.

## Kiểm chứng cục bộ

- Linux x86_64, kernel 6.18.64; Cargo/Rust toolchain 1.100.1, dependencies locked.
- `cargo test --locked --lib --test media_resources_regressions`: **407 passed,
  2 ignored** trong library; **10 passed** integration media.
- Test mới bao phủ: stale response sau cancel/re-request cùng key; hủy HD giữ
  avatar; lỗi cần retry; pending bound/reset/drop/expiry; texture LRU thực giải
  phóng handle; overflow kích thước; queued buffer giữ permit; PNG hỏng/chiều
  quá lớn; ảnh nhỏ không upscale; giới hạn preview HD; resize/clear LRU.
- Red check độc lập: cùng test shrink/clear, trích ResourceLru từ HEAD a46542b,
  rustc báo thiếu set_budget/clear. Lượt Cargo red đầu bị thiếu ALSA, nên không
  dùng lượt đó làm bằng chứng chức năng. Toolchain sysroot sẵn có đã được cấu
  hình lại ngoài repo để chạy test, không thêm dependency.
- `cargo clippy --locked --lib -- -D warnings`: **không đạt**, cả base a46542b và
  candidate có đúng **115 diagnostic signatures**, so theo file + message,
  bỏ số dòng; added=0, removed=0. Không tuyên bố lint toàn repo sạch.
- `git diff --check`: đạt. Không sửa dependency, transport/auth/crypto/schema,
  updater, Android hoặc tài nguyên của dự án tham khảo.

## Phép kiểm tra dung lượng cache

Test dùng metadata RGBA 120 ảnh x 4 MiB, ba vòng điều hướng, không cấp phát toàn
bộ ảnh giả và không đo RSS. Đường HashMap cũ không có eviction sẽ giữ 480 MiB
chỉ sau vòng đầu; ResourceLru thực của candidate không vượt 64 MiB và thu gọn
còn 16 MiB mỗi vòng. Một lượt accounting 360 insert mất 537 microsecond; đây
không phải benchmark CPU ứng dụng, không so sánh tốc độ giữa hai binary.

## Cổng còn mở và smoke Windows

Chưa có số đo RAM/CPU Windows cùng workload và chưa xác nhận GUI native.
Không suy ra giảm RSS/VRAM từ phép tính cache. Windows Actions cần build đúng
commit, kiểm tra SHA-256, lưu riêng kết quả lifecycle probe (runner trước thiếu
OpenGL). Không đánh dấu probe đạt chỉ vì job có continue-on-error.

Trên máy Windows có OpenGL: kiểm tra X mặc định/On/Off, thoát khay, mở lại cùng
cửa sổ; xem nhiều ảnh/sticker, đóng/mở viewer nhanh, minimize 45 giây và restore;
đổi account lúc ảnh đang tải; offline/retry; cuộc gọi không mất khung hình do
LRU. Đo private/working-set RAM, CPU, I/O/network và restore ở cùng dữ liệu giả,
ít nhất ba lượt đảo thứ tự trước/sau. Mục tiêu PERF-01/02 của spec giữ nguyên.
Không đăng nhập/gửi tin thật trong kiểm chứng này; không phát hành stable Release.
