# Bằng chứng — mốc 1

Trạng thái: triển khai một phần, **chưa nghiệm thu mốc Windows**. Base
`de121a76458f7d685e590857a07ac2e71a459789`; thay đổi được chuẩn bị trên nhánh
`perf/windows-idle-lifecycle` để đăng mã nguồn lên `main` theo yêu cầu chủ dự án.
Đã có EXE thử nghiệm build trên Actions Windows; xem [báo cáo và link tải](../../verification/2026-12-09-windows-preview.md).
Đăng mã/build EXE không đồng nghĩa nghiệm thu toàn bộ Windows.

| Yêu cầu | Trạng thái | Bằng chứng |
| --- | --- | --- |
| PERF-01 | Chưa đạt | Phép đo Windows 06/12 cho thấy RAM/CPU cao hơn upstream; chưa có số mới. |
| PERF-02 | Công cụ đã bổ sung; Windows chưa chạy | Script đo có thời gian root window và delta GetProcessIoCounters; đây là process I/O, không phải byte đĩa vật lý. |
| PERF-03 | Test Linux/Windows và microbenchmark Linux đạt | 4 test scheduler, có một ca đỏ trước sửa; hai lượt đảo thứ tự trong JSON bên dưới. Chưa có số Windows toàn app. |
| LIFE-01 | Test persistence đạt; probe GUI bị chặn | JSON cũ mặc định bật; lưu true/false đạt trong library Windows. Probe Default/On/Off đã thử nhưng runner thiếu OpenGL 2.0+, chưa nghiệm thu GUI. |
| LIFE-02 | Bằng chứng cũ một phần | Probe 06/12 khôi phục cửa sổ/giữ marker giả; cần chạy lại với thay đổi mới. |
| REG-01 | Library Linux/Windows đạt; GUI còn mở | Linux 398/2 bỏ qua, Windows 403/2 bỏ qua. Probe GUI runner thiếu OpenGL; không dùng tài khoản thật. |
| DELIVERY-01 | Đạt bản thử nghiệm tải được | Artifact Windows x64 có commit/hash, đã tải và đối chiếu hash ZIP/EXE. README/CAI_DAT có link tải; không tạo GitHub Release. |

## Kiểm thử

Môi trường: Linux 6.18.64 x86_64, glibc 2.41, Intel Xeon Platinum 8573C,
3 CPU được cấp, Rust 1.100.1. Toolchain và thư viện ALSA/CMake được chuẩn bị
trong `/workspace/toolchain`, không đưa vào mã nguồn.

| Lệnh | Kết quả |
| --- | --- |
| `cargo test --locked --manifest-path tests/scheduler-probe/Cargo.toml listing_does_not` trước sửa | Đỏ đúng lỗi: `reading an unused queue must not create a database`. |
| `cargo test --locked --manifest-path tests/scheduler-probe/Cargo.toml` sau sửa | 4 đạt, 0 lỗi. Đây là các test trong module thật, không cộng thêm vào tổng library. |
| `cargo test --locked --lib` | 398 đạt, 2 bỏ qua, 10,35s. Gồm legacy setting, round-trip, worker xác nhận sau ghi và trả lỗi khi không ghi được. |
| Clippy probe `--all-targets -- -D warnings` | Đạt. |
| Clippy toàn library `-- -D warnings` | Chưa xanh: cả base sạch và candidate đều có 115 chẩn đoán; so thông báo + file + dòng nguồn chính không có chẩn đoán thêm/bớt. Không sửa lint ngoài phạm vi. |
| Python `py_compile` hai script đo và `git diff --check` | Đạt. PowerShell/API Win32 chưa chạy native. |

Lần build đầu thiếu thư viện ALSA; sau chuẩn bị dependency cục bộ, library test
chạy được. Không đổi Cargo.lock chính hoặc hạ kiểm tra TLS để build.

## Phép đo PERF-03

`python3 scripts/measure-scheduler.py --before-ref de121a7` build release hai
package trước khi đo; SQLite 0.30.1/rusqlite 0.32.1 như lock chính. Mỗi task
2.000 lần sau warm-up, hai lượt đảo thứ tự, dataset mới. Binary báo hash nguồn,
runner đối chiếu hash để tránh đo nhầm artifact.

[JSON hai lượt](../../verification/metrics/scheduler-cloud-2026-12-08-controlled.json).
Đơn vị bảng là thời gian trung bình cho một lần gọi, mili giây; khoảng bao phủ
hai lượt, không phải khoảng tin cậy thống kê.

| Đường đọc | Base, ms | Sau sửa, ms | Kích thước DB base → sau sửa |
| --- | --- | --- | --- |
| List khi DB chưa tồn tại | 0,0840–0,0909 | 0,00056–0,00067 | 16 KiB → không tạo tệp |
| List khi chỉ có history | 0,0883–0,0923 | 0,0448–0,0483 | 20 KiB → giữ nguyên 8 KiB |
| List queue rỗng đã có schema | 0,0887–0,0898 | 0,0804–0,0871 | Giữ nguyên 20 KiB |
| List queue có một tin tương lai | 0,0888–0,0965 | 0,0849–0,0853 | Giữ nguyên 20 KiB |

Poll không đổi so với base và vẫn có nhiễu (ví dụ task future queue ở lượt đầu
chậm hơn). Không dùng chênh lệch poll để nhận công cải thiện. [Lượt thăm dò
ban đầu](../../verification/metrics/scheduler-cloud-2026-12-08.json) chạy khi còn
build khác, được giữ lại để thấy nhiễu và không dùng nghiệm thu. File size không
phải I/O bytes. Các số này **không chứng minh giảm RAM/CPU Windows**, không giải
thích chênh lệch 19–21 MiB trước đây.

## Review theo spec

- PERF-03: đường list dùng connection read-only, kiểm tra DB/table hiện hữu;
  đường claim giữ nguyên transaction/re-select, không đổi transport hoặc schema.
- LIFE-01: default true tương thích JSON cũ; toggle gửi ghi qua worker. Explicit
  quit ưu tiên hơn hide. Snapshot cuối xếp sau các lần ghi trước; ghi lỗi không
  thoát và có thông báo. IPC mới có completion cả thành công/thất bại.
- LIFE-02/REG-01: sau khi lưu setting, phiên đăng nhập dùng lại `request_local_quit`
  để lưu draft trước thoát. Không gọi logout/xóa session. Chưa chứng minh lifecycle
  native, session thật, gọi thoại hoặc tray bằng đọc mã.
- Không sửa vòng repaint 500ms vì còn phụ thuộc deadline/lock/QR; chưa có bằng
  chứng đủ để thay. Các I/O scheduler vốn có trên UI vẫn là nợ kỹ thuật, đường
  đọc mới giảm tác dụng phụ nhưng chưa chuyển toàn bộ scheduler CRUD qua worker.

Đây là lượt tự review diff, không phải review độc lập. Không có triển khai hoặc
phát hành bộ cài trong mốc này.

## Cổng Windows còn mở

1. Đã có release build CI và hash; còn phải so với baseline cùng máy/config.
2. Chạy `scripts/test-windows-close-restore.ps1 -Executable <exe>` lần lượt với
   `-BackgroundMode Default`, `On`, `Off`. Off phải thoát, giữ marker và lặp lại
   đúng sau restart; Default/On phải giữ tiến trình và khôi phục cửa sổ gốc.
3. Chạy `scripts/measure-windows-idle-network.py <baseline> <candidate> --profile-ram`
   và lần nữa với `--candidate-first`; lặp với upstream. Dùng cùng thời lượng.
4. Thử toggle từ UI, tray Thoát, nhiều lần đóng/mở, khóa app, draft và tính năng
   chat bằng dữ liệu giả. Native I/O counters mới cũng cần xác nhận.
5. Chỉ đánh dấu PERF-01/02 và LIFE native đạt khi có bằng chứng. Cloud là Linux;
   Actions Windows đã build/test nhưng thiếu OpenGL để chạy GUI. Không có EXE
   baseline cũ trên runner để đối chiếu.

## Cache ảnh 12/12/2026

Nguồn triển khai và kiểm thử: [báo cáo cache](../../verification/2026-12-12-windows-media-cache.md).
CACHE-01/02/04: có kiểm thử cache/ticket/buffer/decoder và integration media.
CACHE-03: đã nối tray/minimize, vẫn cần smoke Windows. CACHE-05: đã chuyển
sticker thumbnail sang cùng đường tải theo nhu cầu; cần smoke sticker trên GUI.
PERF-01/02, LIFE và REG nghiệm thu Windows vẫn mở, không suy ra từ test Linux.

13/12: bản Windows từ d16a330 đã tải và xác minh hash: library412passed/2ignored,
release/--version đạt. Native Default/On/Off chưa đạt vì OpenGL2.0+ không có trên
runner; metadata giữ failure. Link/hash/log được ghi trong báo cáo cache. Mọi
cổng PERF và smoke GUI còn mở. DELIVERY-01 có artifact mới đã kiểm chứng.
