# Compact chat và realtime — 13/12/2026

## Phạm vi đã kiểm chứng

Theo [spec](../specs/compact-chat/spec.md): gộp các sự kiện chat liên tiếp trước
khi merge lịch sử, giữ barrier FIFO và các message update gốc; bỏ clone toàn
bộ lịch sử khi giữ hội thoại đang chọn. Mỗi lượt xử lý nhường frame sau khoảng
8ms giữa các sự kiện; đây là ngân sách mềm, không phải trần cho một merge lớn.
Không thay WebSocket/ACK, giao thức, DB hay auth.

Catppuccin Mocha, zoom0.9, rail56/sidebar280, ô nhập1–5dòng và nút gửi30pt.
Theme palette được cache thay vì đọc theme.json mỗi lần vẽ. Bỏ timer repaint
toàn app500ms; event bridge đánh thức UI, app-lock có deadline riêng.
Mô tả quyền riêng tư dùng ngôn ngữ người dùng, giữ nguyên hành vi các tùy chọn.

## Bằng chứng

- Linux: `cargo test --locked --lib`:412passed,0failed,3ignored. Hai ca ignored
  có sẵn; ca còn lại là benchmark chạy riêng. Test thu hồi dùng marker thực tế
  `[Tin nhắn đã thu hồi]`, kiểm tra kết quả khớp merge tuần tự.
- `cargo clippy --locked --lib -- -D warnings` vẫn thất bại với115 diagnostic
  có sẵn. So chữ ký file+message với baseline:0thêm,0bớt; không gọi lint sạch.
- Benchmark debug Linux,1lần đo,10.000tin lịch sử+1.000tin mới: baseline
  51.875.789µs, candidate541.871µs,16batch;11.000ID cuối cùng khớp thứ tự.
  Đây là workload merge/selection cô lập; baseline đồng thời với Clippy một
  phần, không phải phép đo %CPU toàn app hay Windows. Không suy ra percentile.
  Lặp lại không chạy Clippy đồng thời:45.915.987µs vs586.971µs,16batch, ID/order
  vẫn khớp. Hai mẫu không đủ để báo cáo percentile hay tải thực tế toàn ứng dụng.
- Native egui offline chạy trên Cloud Linux với dữ liệu giả, không worker mạng:
  sau burst có1.004tin (4tin ban đầu+1.000tin đến), composer116pt ổn định.
  Checkpoint2s:4tin/116pt;7s:1.004tin/116pt;15s và30s không tăng chiều cao.
  Ảnh kiểm tra được lưu ngoài repo tại `/workspace/zalite-compact-realtime.png`.
- Đã xem cửa sổ thực tế: lịch sử chiếm phần lớn chiều cao, ô nhập và nút gửi
  hiển thị trong cửa sổ. Reviewer độc lập chỉ ra tương phản chữ nút gửi trên
  nền mauve; đã đổi chữ sang crust tối. Chưa chấm điểm hình thức/icon.

## Giới hạn và nghiệm thu còn mở

Máy người dùng8GB RAM/Intel12400. Chưa có phép đo lại trên máy đó; tăng RAM
2,9→3,2% và CPU tăng rồi giảm chưa chứng minh leak. Không tuyên bố đã sửa leak
hoặc đảm bảo CPU dưới một tỷ lệ. Không đăng nhập/gửi tin thật trong kiểm thử.
Windows build và lifecycle phải được ghi riêng sau Actions; green job không
đồng nghĩa native GUI probe thành công (runner cũ thiếu OpenGL2.0+).

Mốc tiếp theo: sửa icon/font theo đúng chức năng và đánh giá giao diện độc lập
nhiều vòng theo khả năng đọc, phân cấp, kích thước, trạng thái và nhận diện.

## Bản Windows đã phát hành thử nghiệm

- Runtime commit:`6fd8067c9e8c8b0c10bcbc290eca6b14a75724f1`.
- [Actions49021763750](https://github.com/giaphudthw123-ctrl/zalite-windows-android/actions/runs/49021763750):
  Windows417passed/0failed/3ignored, release build và `--version` qua;
  output:`Zalite v0.3.3`. Default/On/Off GUI probe đều thất bại vì runner thiếu
  OpenGL2.0+. BUILD_INFO giữ `lifecycle_probe=failure`, performance pending.
- Artifact16637910974:ZIP19.899.015bytes, SHA-256
  `50ce66351cfc5849b8fcf5ae914176a43904c645567a6c6b7b1906e53dab2c6f`.
  EXE45.640.192bytes, SHA-256
  `feb6a3ca39ea606f5bb82978168943c965927d39410c34b6a61b889c646bcaf3`.
- Logs16636609881:archive digest được đối chiếu trước đọc kết quả, bao gồm
  thông báo OpenGL của cả3probe. Không suy kết quả native GUI từ job xanh.
- Upload49052174666 xác minh provenance và đưa ZIP nguyên byte vào draft;
  đối chiếu toàn bộ7asset API digest/size với gói local rồi mới publish
  [v0.3.3-windows-preview.1](https://github.com/giaphudthw123-ctrl/zalite-windows-android/releases/tag/v0.3.3-windows-preview.1).
  Prerelease, không latest/stable; repo vẫn private. ZIP chứa `zalite.exe`.
- Bản tải trong chat:`/workspace/Zalite-Windows-x64-0.3.3.zip`, cùng digest
  với Release. Tài khoản thật và CPU/RAM trên máy người dùng vẫn chưa nghiệm thu.
