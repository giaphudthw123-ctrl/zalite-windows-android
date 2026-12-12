# Cài đặt Zalite trên Windows

Repo này ưu tiên Windows, sau đó Android. Hướng dẫn Homebrew/DMG của fork macOS
không dùng cho Windows.

## Tải ứng dụng từ GitHub Releases

Repo hiện là **riêng tư**: đăng nhập GitHub bằng tài khoản có quyền xem repo trước khi bấm link tải. Nếu thấy trang 404, kiểm tra lại tài khoản đang đăng nhập.

**[Bấm để tải Zalite cho Windows (.exe)](https://github.com/giaphudthw123-ctrl/zalite-windows-android/releases/download/v0.3.2-windows-preview.1/Zalite-Windows-x64.exe)**

1. Bấm link trên, chờ trình duyệt tải file xong.
2. Mở file `Zalite-Windows-x64.exe` để chạy. Chưa có bước cài đặt Setup/MSI.
3. Máy cần Windows 10/11 x64 và driver hỗ trợ OpenGL 2.0+.

Nếu muốn gói đủ giấy phép, hướng dẫn và thông tin build, tải
[ZIP](https://github.com/giaphudthw123-ctrl/zalite-windows-android/releases/download/v0.3.2-windows-preview.1/Zalite-Windows-x64.zip),
nhấp phải → **Extract All / Giải nén tất cả**, rồi mở `ctdozlite.exe` trong thư mục đã giải nén.
[Trang bản phát hành](https://github.com/giaphudthw123-ctrl/zalite-windows-android/releases/tag/v0.3.2-windows-preview.1)
có thêm `BUILD_INFO.json`, `SHA256SUMS.txt` và giấy phép.

Bản thử nghiệm chưa ký số. Windows library tests, build và `--version` đạt;
probe cửa sổ trên runner chưa đạt vì thiếu OpenGL. Chưa nghiệm thu hiệu năng
hoặc đăng nhập thật. [Bằng chứng](verification/2026-12-12-windows-media-cache.md).
Không tắt bảo vệ Windows để chạy tệp không xác minh được nguồn.

Các link Actions vẫn dùng để xem log build; tải ứng dụng từ Releases không
cần tìm artifact trong Actions và không phụ thuộc thời hạn lưu artifact 30 ngày.

## Tự build Windows x64

Cần Git, Rust **1.100.1** (toolchain mà workflow đang dùng), Visual Studio 2022
Build Tools với **Desktop development with C++**, Windows SDK và CMake.
Mở terminal dành cho công cụ build của Visual Studio:

```powershell
git clone https://github.com/giaphudthw123-ctrl/zalite-windows-android.git
cd zalite-windows-android
rustup toolchain install 1.100.1 --profile minimal
$env:CMAKE_POLICY_VERSION_MINIMUM = '3.5'
$env:CARGO_BUILD_JOBS = '2'
cargo +1.100.1 test --locked --lib
# Chỉ tiếp tục khi test đạt.
cargo +1.100.1 build --locked --release --bin ctdozlite
.\target\release\ctdozlite.exe --gui
```

Mã dùng cả thư viện Rust và C/C++; việc có Rust riêng chưa đủ để build trên Windows.
Nếu EXE báo thiếu `VCRUNTIME`/`MSVCP`, cài Microsoft Visual C++ Redistributable x64
từ Microsoft, không tải DLL rời từ nguồn khác.

## Build trên Actions

Chủ repo có thể chọn **Run workflow → main** ở trang Windows preview. Workflow
cũng chạy khi thay chính file cấu hình workflow trên main. Nó có quyền
`contents: read`, không dùng token Zalo, không tải session và không publish Release.
Actions chuẩn bị Rust, chạy library tests, build release x64, thử `--version`,
probe đóng/mở bằng hồ sơ giả rồi tải artifact và log lên GitHub.

Bản mới phải tiếp tục được nghiệm thu theo [spec](specs/windows-performance/spec.md).
Build xanh không thay thế đo RAM/CPU đối xứng, thử tài khoản thật hoặc kiểm tra
trải nghiệm trên máy người dùng. Không gắn tag phát hành ổn định từ kết quả build này.

## Dữ liệu, cập nhật và gỡ bỏ

- Windows mặc định dùng `%APPDATA%\ctdozlite-next`; `--data-dir` chọn hồ sơ khác.
- Trước khi thay EXE, chọn **Thoát** từ khay để process cũ dừng hẳn.
- Giải nén bản mới vào thư mục riêng. Giữ bản cũ để quay lại khi gặp lỗi.
- Xóa thư mục EXE để gỡ chương trình; dữ liệu trong AppData vẫn giữ lại.
- Không chia sẻ `session.json`, cookie, kho khóa hoặc DB tin nhắn.
- Artifact Actions chưa tích hợp vào cơ chế cập nhật tự động; không coi nó là
  GitHub Release mà app tự tải/cài.

## Android và macOS

Android: xem [android/README.md](../android/README.md); hai flavor cần build và
ký đúng kênh. Workflow Windows này không tạo APK.

macOS: xem [dự án gốc](https://github.com/minhkhang1008/ctdozlite-next).
Các cam kết notarization, Homebrew, attestation và cập nhật của repo gốc không
được mặc nhiên áp dụng cho bản Windows hoặc Android ở repo này.
