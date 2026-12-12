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

## Kết quả Windows đã kiểm chứng ngày 13/12/2026

- [Actions 48946112166](https://github.com/giaphudthw123-ctrl/zalite-windows-android/actions/runs/48946112166)
  build source `d16a330bb674e35c4256f0002456a282ecd91e09`.
- Windows library: **412 passed / 2 ignored**, release build và `--version` đạt.
- **Native lifecycle chưa đạt**: cả Default/On/Off ghi lỗi `egui_glow requires
  opengl 2.0+`. Job/step summary xanh do continue-on-error, không phải GUI đạt.
  BUILD_INFO.json ghi đúng `lifecycle_probe=failure`, `performance_acceptance=pending`.
- [Tải ZIP Windows x64](https://github.com/giaphudthw123-ctrl/zalite-windows-android/actions/runs/48946112166/artifacts/16605419802):
  19,866,768 bytes, artifact chưa hết hạn lúc kiểm tra; hết hạn 11/01/2027.
- Đã tải lại artifact ứng dụng và log qua GitHub connector, xác minh ZIP digest,
  hash EXE khớp cả BUILD_INFO và SHA256SUMS, commit khớp và PE machine=AMD64.
- EXE: 45,554,688 bytes; SHA-256:
  `a98e4ce939993d8dad3dc0ed3e7b77195ba2c22e386528d8ce7f02db1f25f5fd`.
- ZIP SHA-256:
  `a44c1d1c6b920e3493e0a0f781c9cfd164e0a26d96b1aeba9bd558baa59d688c`.

Bản thử chưa ký số; không có đo RAM/CPU Windows cùng workload hoặc đăng nhập thật.
Ngân sách 64 MiB áp dụng cho cache texture dùng chung của avatar/ảnh/sticker;
preview tệp đang soạn, QR, logo, emoji atlas cố định và khung hình gọi nằm ngoài
ngân sách này. Không suy ra tổng RAM ứng dụng từ dung lượng cache.

## GitHub Release — 13/12/2026

Theo yêu cầu bổ sung của chủ dự án, đã công bố prerelease
[v0.3.2-windows-preview.1](https://github.com/giaphudthw123-ctrl/zalite-windows-android/releases/tag/v0.3.2-windows-preview.1)
tại commit build d16a330, không đổi byte EXE/ZIP và không đánh dấu stable/latest.
Có EXE chạy trực tiếp, ZIP đầy đủ, giấy phép, BUILD_INFO và SHA256SUMS.

Upload trực tiếp từ Cloud trả401; workflow thủ công
[49014095220](https://github.com/giaphudthw123-ctrl/zalite-windows-android/actions/runs/49014095220)
đã tải artifact cũ, kiểm tra digest/commit/EXE và upload thành công bằng token
GitHub-native. API xác nhận release draft=false, prerelease=true, tag trỏ đúng
d16a330; cả6 asset uploaded, EXE45554688bytes và ZIP19866768bytes có digest khớp
bản đã kiểm tra. Không chạy lại build hoặc thay trạng thái native/performance.

Repo được API xác nhận PRIVATE. Link asset không đăng nhập trả404 theo quyền
truy cập; cần đăng nhập GitHub bằng tài khoản được phép. Không đổi visibility.
EXE tải trong chat được lưu tại /workspace/Zalite-Windows-x64.exe, cùng hash đã
kiểm tra. README và Release notes ghi Zalux là dự án tham khảo; chưa lấy mã GPL.

## Đổi tên file — 13/12/2026

Theo yêu cầu chủ dự án, Release đã cập nhật ZIP chứa **zalite.exe** (không còn
entry ctdozlite.exe), README và checksum cùng tên. Standalone asset cũng là
zalite.exe; tên asset Zalite-Windows-x64.exe cũ đã bỏ sau upload thành công.
Workflow49015072643 đạt, không rebuild binary. API asset digests khớp gói kiểm
tra cục bộ; EXE giữ SHA256a98e4ce939993d8dad3dc0ed3e7b77195ba2c22e386528d8ce7f02db1f25f5fd.
ZIP revision2 SHA256:261146b615b58aa43ef2ecb6a57a1bcb6fd9e43daf05d5fb6f88201bdb62f052.
Local download /workspace/Zalite-Windows-x64.zip đã mở kiểm tra danh sách file,
byte EXE và checksum. Gói cũ trong Actions vẫn được giữ làm bằng chứng nguồn;
gói Releases mới và hướng dẫn tải ZIP được cập nhật cho người dùng.
