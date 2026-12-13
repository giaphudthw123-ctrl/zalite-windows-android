# Zalite — Windows và Android

Zalite là ứng dụng Zalo viết bằng Rust, ưu tiên **Windows**, sau đó Android dùng
chung lõi ở nơi phù hợp. Phát triển từ [ctdozlite-next](https://github.com/minhkhang1008/ctdozlite-next)
và [ctdozlite](https://github.com/ctdoteam1110/ctdozlite).
Tham khảo thêm [Zalux](https://github.com/todo-laterx/zalux-r) về quản lý tài
nguyên, vòng đời ảnh và kiến trúc API Zalo; phần tối ưu được triển khai riêng
trong Rust/egui, chưa tích hợp mã GPL của Zalux.
Đây là dự án cộng đồng, không phải ứng dụng chính thức của Zalo/VNG.

## Tải và chạy trên Windows

**Windows 10/11 x64 — bản thử nghiệm:**

Repo hiện là **riêng tư**: đăng nhập GitHub bằng tài khoản có quyền xem repo trước khi bấm link tải. Nếu thấy trang 404, kiểm tra lại tài khoản đang đăng nhập.

**[Tải Zalite-Windows-x64.zip — gói đầy đủ](https://github.com/giaphudthw123-ctrl/zalite-windows-android/releases/download/v0.3.4-windows-preview.1/Zalite-Windows-x64.zip)**

Thoát bản cũ bằng **Ctrl+Q**. Tải ZIP → nhấp phải **Extract All / Giải nén tất cả** → mở **zalite.exe**.
Đây là ứng dụng chạy trực tiếp, chưa phải bộ cài Setup/MSI.

Build 0.3.4 có giao diện Minimalist Cyberpunk trên Catppuccin Mocha, icon theo
chức năng, chữ tiếng Việt tách font icon và khung nhập gọn. Trong **Cài đặt →
Giao diện → Ánh sáng neon**, chọn RGB/HEX, chỉnh độ sáng hoặc bật/tắt rồi **Áp dụng**.
Neon tĩnh, không hiệu ứng chuyển màu liên tục. Giữ phần gộp cập nhật realtime
của 0.3.3. Review độc lập qua ba vòng: **8,0 → 8,8 → 9,1/10**.
[Bằng chứng kiểm thử và giới hạn](docs/verification/2026-12-13-minimal-cyberpunk-ui.md).
Windows: **429 test qua, 3 bỏ qua**; build và `--version` đạt. Probe cửa sổ
trên runner chưa đạt do thiếu OpenGL; chưa nghiệm thu Windows DPI/CPU/RAM.
Máy chạy GUI cần driver hỗ trợ **OpenGL 2.0+**.

1. Bấm **Tải Zalite-Windows-x64.zip** ở trên, chờ tải xong.
2. Nhấp phải file ZIP → **Extract All / Giải nén tất cả**, rồi mở `zalite.exe` trong thư mục vừa giải nén.
3. Release có `SHA256SUMS.txt` và `BUILD_INFO.json` để đối chiếu tệp và commit nguồn.
   Có thể kiểm tra EXE sau khi giải nén bằng PowerShell:

```powershell
Get-FileHash .\zalite.exe -Algorithm SHA256
```

Bản thử nghiệm chưa ký số, không tự cài đặt hoặc tự chạy trên máy bạn. Nó là bản
thử nghiệm; build thành công không chứng minh đã đạt mục tiêu RAM/CPU hoặc gửi
nhận với tài khoản Zalo thật. Trạng thái nghiệm thu nằm trong
[báo cáo của mốc tối ưu](docs/specs/windows-performance/verification.md).
Nếu một lượt build thất bại, xem **Windows-build-logs**; lượt đó có thể chưa có EXE.

Các lệnh Homebrew, file `.dmg` và `install-macos.sh` thuộc
[nhánh macOS của dự án gốc](https://github.com/minhkhang1008/ctdozlite-next),
không dùng để cài Zalite trên Windows.

## Những gì đang được phát triển

| Nhóm | Trạng thái và giới hạn |
| --- | --- |
| Phiên Windows | Có DPAPI theo Windows user, single-instance và bảo vệ phản hồi login cũ; server chấp nhận phiên thật sau khởi động lại còn cần nghiệm thu. |
| Đóng cửa sổ | Mặc định X chạy nền. Có tùy chọn “Tiếp tục chạy nền khi đóng cửa sổ” trong Cài đặt chung; tắt để X thoát. Probe native được ghi riêng theo từng build. |
| Tối ưu tài nguyên | Đã sửa event loop và giảm công việc SQLite không cần thiết. Chưa đạt kết luận nhẹ hơn bản gốc toàn diện. |
| Nhắn tin và giao diện | Catppuccin Mocha và khung soạn gọn; gộp cập nhật realtime trước merge lịch sử. Icon theo chức năng và neon tĩnh tùy chỉnh; review độc lập 9,1/10. Còn cần kiểm thử tài khoản thật và Windows DPI. |
| Công cụ cục bộ | Mẫu tin, GIF cá nhân, nhãn/ghi chú/nhắc việc, danh mục sản phẩm có mã và bằng chứng từng phần; không cấp quyền zBusiness. |
| Bảo mật | REST/MCP tắt; phiên có allowlist domain Zalo. Chat/media/backup chưa được mã hóa đầy đủ. Không áp quyền Unix 0600 như một bảo đảm cho Windows. |
| Android | Hai kênh `fork` và `internal`; v17 đã thử bản nháp Keystore trên giả lập. Chưa có APK phát hành ở repo, chưa nghiệm thu điện thoại ARM64 hoặc tài khoản thật. |

Xem [ma trận tính năng](docs/FEATURE_STATUS_2026-11-29.md) để biết phần nào chạy
cục bộ, phần nào cần quyền Zalo và phần nào chưa hoàn tất. Không giả mạo Premium,
Business hoặc tăng hạn mức máy chủ. [CHANGELOG](CHANGELOG.md) có cả lịch sử kế thừa.

## Dữ liệu và sử dụng

Windows mặc định lưu dữ liệu ở `%APPDATA%\ctdozlite-next`.
Dùng hồ sơ riêng khi thử nghiệm:

```powershell
.\zalite.exe --gui --data-dir "D:\Zalite-Test"
```

Không chia sẻ `session.json`, cookie hoặc cơ sở dữ liệu tin nhắn.
Để thoát khi đang chạy nền, dùng **Thoát** trong menu khay hệ thống.

## Tài liệu

- [Cài đặt và tự build Windows](docs/CAI_DAT.md)
- [Living spec mốc tối ưu](docs/specs/windows-performance/spec.md)
- [Kế hoạch](docs/specs/windows-performance/plan.md) và [bằng chứng](docs/specs/windows-performance/verification.md)
- [Android](android/README.md)
- [Tính năng và giới hạn](docs/TINH_NANG.md)
- [Hướng dẫn sử dụng](docs/HUONG_DAN_SU_DUNG.md) và [xử lý sự cố](docs/KHAC_PHUC_SU_CO.md)
- [AGENTS.md](AGENTS.md), [kiến trúc](docs/KIEN_TRUC_HE_THONG.md), [quy chuẩn](docs/standards/)

## Ghi công và giấy phép

Xây dựng trên mã nguồn của nhóm ctdoteam1110, fork Minh Khang và các cộng tác viên.
Giấy phép [MIT](LICENSE-MIT) hoặc [Apache-2.0](LICENSE-APACHE), tùy bạn chọn.
Định dạng giao thức được tìm hiểu từ client Zalo công khai để viết lại bằng Rust;
repo không phân phối lại mã nguồn của Zalo. Không có tuyên bố rằng bản này được
Zalo bảo chứng hoặc cấp thêm quyền tài khoản.
