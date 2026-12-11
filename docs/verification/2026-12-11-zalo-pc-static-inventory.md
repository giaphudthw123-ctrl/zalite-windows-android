# Kiểm kê tĩnh Zalo PC chính thức — 11/12/2026

Phạm vi: [spec nghiên cứu](../specs/zalo-pc-behavior/spec.md). Chưa chạy Zalo,
chưa đăng nhập và chưa phân tích hành vi Session đến mức có thể triển khai lại.

## Nguồn và định danh

- Trang được chủ dự án cung cấp: https://zalo.me/pc.
- Trang dẫn `/download/zalo-pc?utm=90000`; script công khai
  `/pc/static/common/js/pc-download-detect.js` thêm `client_type`, `os_version`, `arch`.
- Đã chọn Windows10 x64 theo contract public: `client_type=windows&os_version=10.0&arch=x64`.
- Redirect: `https://res-download-pc.zadn.vn/win/ZaloSetup-x64-26.12.10.exe`
  → `https://res-zaloapp-cne.zdn.vn/win/ZaloSetup-x64-26.12.10.exe`.
- HTTP200, 252.452.240 byte. SHA-256:
  `53c14f32d2de6db3ae686ba5430b0787f1057a62ea751ab7fabd9beaec8d876a`.
- PE version metadata: FileVersion/ProductVersion `26.12.10.3817`, product `26.12.10`.

## Phương pháp và kết quả

REA CLI7.1.0 ghim từ npm, integrity
`sha512-hUVnKHWF5V2E6S8qFzNsCb80Zy4agVynuv1+4ZzHV0Wt8vVZx2M3OESjrOKORLi5fPYysCnWhAoz4mh+obBkFg==`;
Node24.22.3. Cài riêng ngoài repo, không đăng ký MCP toàn cục. Dùng skill
`reverse-engineer-anything` của cùng package; không tải/chạy decompiler thương mại.

7-Zip25.01 kiểm kê và giải trích archive mà không thực thi installer. Lớp ngoài
là PE32 NSIS-3 Unicode, chứa `$PLUGINSDIR/app-64.7z`; nhãn x86 ở installer không
đủ để kết luận runtime bên trong là x86.

Sau giải trích có `Zalo-26.12.10/resources/app.asar`, các native `.node`/DLL và
các plugin capture/ocr. REA `inspect-desktop-application` đọc3.805.296 byte trên
253 entry được giữ trong scan, suy luận ứng viên Electron từ ASAR. Đây là suy
luận cấu trúc, không phải quan sát process Electron đang chạy.

- Desktop evidence: `ev_dc2b4b571c5496c9c4af0e7018fc5f7588538c26281bfb0c8dea4ecd4ca347fb`.
- ASAR inspection: `ev_4c779cc4d8240ea02180a92e42f7ba5905c0b053365b71a44b8c56d2ad78b3ae`.
- Hash ASAR: `44213be62a4fd1e326ab52dbddb333d4d35ed897e566d5a51318c28a593061c8`.
- ASAR manifest giữ13.200 occurrence, gồm13.148 file và52 directory; không coi
  số node hoặc số occurrence là số tính năng hay số module business.

`inspect-pe-certificates` đọc cấu trúc signer có subject `VNG GROUP JSC`.
Tool không xác minh Authenticode digest, certificate chain hoặc timestamp;
không dùng việc đọc được subject như kết luận chữ ký hợp lệ.

## Bằng chứng gốc và lệnh

Installer, HTML/headers, file giải trích và Evidence bundle nằm ngoài repo tại
`/workspace/research/zalo-pc/`. Không commit mã JS/ảnh/binary nguyên bản của Zalo.
REA bundles lưu đầy đủ record IDs cho lần khảo sát này; đường dẫn này là trên
Cloud hiện tại, không phải tài nguyên sẽ tự tồn tại trên máy khác.

```text
rea inspect-pe-certificates <installer> --json
7z l -slt <installer>
7z x <installer> -o<new-directory>
7z x <app-64.7z> -o<another-new-directory>
rea inspect-desktop-application <directory> --max-entries 2000 --max-probe-bytes 8388608 --detail summary --evidence_output <new-bundle> --json
rea inspect-artifact <app.asar> --detail summary --evidence_output <new-bundle> --json
```

## Còn mở

SOURCE-01 và TRACE-01 đạt ở mức kiểm kê; ARCH-01 mới một phần. Chưa chạy
analyze-javascript-application trên các source đã chọn; chưa giải nghĩa cơ chế
đóng/mở hoặc khôi phục Session. SESSION-01/SPEC-01 chưa đạt. Đăng nhập quan sát UI
và điều tra business tiếp tục theo [MVP business](../specs/business-mvp/spec.md).
Không thể suy ra RAM/CPU, feature entitlement hay server acceptance từ inventory.
