# Cài đặt Zalite trên Windows

Repo này ưu tiên Windows, sau đó Android. Hướng dẫn Homebrew/DMG của fork macOS
không dùng cho Windows.

## Tải EXE thử nghiệm từ GitHub Actions

[Tải bản Windows x64 ngày 12/12/2026](https://github.com/giaphudthw123-ctrl/zalite-windows-android/actions/runs/48946112166/artifacts/16605419802).
Giao diện cần driver hỗ trợ OpenGL 2.0+. Runner CI thiếu OpenGL nên phép thử
cửa sổ chưa đạt, dù library tests/build/`--version` đã đạt.
[Xem bằng chứng](verification/2026-12-12-windows-media-cache.md).

1. Đăng nhập GitHub, mở [Windows preview](https://github.com/giaphudthw123-ctrl/zalite-windows-android/actions/workflows/windows-preview.yml).
2. Chọn một lượt build đã hoàn thành. Ở phần **Artifacts**, chọn **Zalite-Windows-x64**.
3. Giải nén ZIP, giữ các file trong cùng thư mục rồi mở `ctdozlite.exe`.
4. Xem `BUILD_INFO.json` để biết commit và kết quả kiểm thử. Đối chiếu EXE với
   `SHA256SUMS.txt` bằng `Get-FileHash .\ctdozlite.exe -Algorithm SHA256`.

Artifact được giữ 30 ngày, sau đó phải build lại. Không có artifact ứng dụng
nếu bước test library, build hoặc kiểm tra khởi động EXE thất bại. Kết quả probe
cửa sổ có thể là failure trên runner; điều đó được ghi trong metadata, không
được đổi thành “đạt”. Bản thử nghiệm chưa ký số, chưa nghiệm thu toàn bộ tính năng.
Không tắt bảo vệ của Windows chỉ để chạy một file không xác minh được nguồn.

Đây là gói EXE chạy trực tiếp, không phải bộ cài MSI/Setup. Workflow không tạo
GitHub Release và không cài gì trên máy của bạn.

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
