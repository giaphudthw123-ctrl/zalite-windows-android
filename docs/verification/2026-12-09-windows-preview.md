# Bản thử nghiệm Windows x64 — 09/12/2026

- Nguồn: `ca88585f9363363e4694c2e2e480f35bd557a90e`.
- [Lượt Actions](https://github.com/giaphudthw123-ctrl/zalite-windows-android/actions/runs/48113945547).
- [Tải ZIP](https://github.com/giaphudthw123-ctrl/zalite-windows-android/actions/runs/48113945547/artifacts/16193502089), artifact ID `16193502089`, 19.904.007 byte, hết hạn ngày 08/01/2027 theo giờ Việt Nam.
- [Log build/probe](https://github.com/giaphudthw123-ctrl/zalite-windows-android/actions/runs/48113945547/artifacts/16192739890).

## Kết quả thực tế

Windows Server 2022 runner, Rust 1.100.1, x86_64 MSVC:

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --locked --lib` | 403 đạt, 2 bỏ qua; 9,28s sau build test 4m18s. |
| `cargo build --locked --release --bin ctdozlite` | Đạt, 12m17s. |
| EXE `--version` | Đạt, process thoát mã 0. Không phải kiểm chứng mở GUI. |
| Close/restore Default, On, Off | Không đạt trên runner: GUI thoát với lỗi `egui_glow requires opengl 2.0+` trước khi có cửa sổ. Chưa kiểm chứng được hành vi đóng/mở của bản này. |
| Artifact | Upload thành công; `BUILD_INFO.json` ghi `lifecycle_probe: failure`, `performance_acceptance: pending`. |

Workflow cho phép bước probe tiếp tục khi lỗi để vẫn bàn giao bản thử nghiệm.
Vì vậy job xanh hoặc step conclusion success không chứng minh probe đạt;
phải đọc outcome trong metadata và log. Không đổi lỗi này thành kết quả đạt.

## Kiểm tra gói tải

ZIP tải qua kết nối GitHub đã được đối chiếu digest của artifact. Bên trong chỉ
có `ctdozlite.exe`, `BUILD_INFO.json`, `SHA256SUMS.txt`, `README.txt` và hai giấy
phép. Không có session, DB, token hoặc khóa ký. Kiểm tra header PE xác nhận EXE
Windows x64; hash EXE trùng metadata và file SHA256SUMS.

| Tệp | Byte | SHA-256 |
| --- | ---: | --- |
| ZIP | 19.904.007 | `34408ff1d3d8e271b1e4aedbf10717bca05bd49eded88fd150e264da76b517fa` |
| ctdozlite.exe | 45.605.888 | `bfa3ee47d2117d7398cad4ec16970661aca021869342b4e12cae97b72c3500e9` |

Đây là bản chưa ký số, chưa phát hành ổn định. Không so kích thước EXE này với
binary cũ để kết luận tối ưu vì toolchain/môi trường khác. Chưa đo RAM/CPU/đĩa/
mạng trước/sau, chưa thử tài khoản thật. Cần máy Windows có OpenGL phù hợp để
hoàn tất LIFE-01/02 và REG-01 theo [living spec](../specs/windows-performance/spec.md).
