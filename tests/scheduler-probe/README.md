# Scheduler probe — PERF-03

Biên dịch trực tiếp `src/scheduler.rs`, không sao chép thuật toán. Dùng khi cần
kiểm tra SQLite độc lập với GUI, audio và wasmtime. Không dùng session hay gửi tin.

```sh
cargo test --locked --manifest-path tests/scheduler-probe/Cargo.toml
cargo clippy --locked --manifest-path tests/scheduler-probe/Cargo.toml --all-targets -- -D warnings
python3 scripts/measure-scheduler.py --before-ref de121a7
```

Phép đo cần Cargo/Rust/Git trong PATH, dependency của probe đã tải trước; mọi
build đo dùng `--offline --locked`. `Cargo.lock` riêng giữ dependency cho cả hai
nguồn. Compiler/SQLite giống nhau; bản trước lấy từ Git, bản sau lấy working tree.
Hai package riêng, binary tự báo hash nguồn và runner kiểm tra hash trước ghi
kết quả. Build cả hai xong mới đo hai lượt đảo thứ tự, mỗi lượt dùng DB giả mới.

Tám task: poll/list với DB chưa tồn tại, history chưa có schema scheduler, queue
rỗng và queue có một tin tương lai. Mỗi task warm một lần rồi đo 2.000 lần. Có
min/avg/p50/p95/p99 và số byte DB. Không đo cold startup toàn app hoặc byte ghi
đĩa thực; file size không phải I/O counter. Cần máy yên tải khi chạy.

Kết quả Linux không thay thế CPU/RAM, đồ họa hoặc lifecycle Windows. Phép đo có
thể chạy lại trên Windows với toolchain tương ứng. Probe không build được EXE
ứng dụng và không chứng minh tương thích tài khoản Zalo thật.
