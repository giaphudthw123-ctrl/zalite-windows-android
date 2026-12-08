# Tiếp tục phát triển trên Cloud — 08/12/2026

Mốc tối ưu hiện tại thực hiện theo [living spec](specs/windows-performance/spec.md),
[kế hoạch](specs/windows-performance/plan.md) và [bằng chứng](specs/windows-performance/verification.md).
Các cổng Windows còn mở được ghi ở đó; không suy ra đã đạt từ test Linux.

Mã phát triển đã được chuyển từ workspace Windows. Đọc AGENTS.md, .agents/WORKLOG.md và docs/FEATURE_STATUS_2026-11-29.md trước khi sửa. Bằng chứng nằm trong docs/verification/.

Ưu tiên tiếp theo là giảm RAM và CPU Windows, giữ các luồng chức năng và giao diện đã yêu cầu. Phép đo trước thay đổi scheduler cho thấy RAM và CPU thu nhỏ vẫn cao hơn dự án gốc. Xem docs/verification/2026-12-06-windows-idle-network.md. Chưa chứng minh lợi ích hiệu năng của thay đổi scheduler mới.

Thay đổi scheduler mới tránh tạo DB/bảng và tránh xin khóa ghi khi không có tin đến hạn. Log kiểm thử Windows ghi 400 đạt, 2 bỏ qua. Release build hoàn tất trong 8m10s. Chưa chạy phép đo trước/sau với EXE này. Công cụ đo được bổ sung phân loại trang RAM qua --profile-ram. Số liệu windows-resident-before-scheduler.json là trước thay đổi scheduler.

Hai kênh Android có application ID khác nhau và nguồn cập nhật riêng. APK v17 đã thử cài đè, chuyển bản nháp sang Keystore và mở lại trên giả lập. Xem docs/verification/2026-12-06-android-private-draft.md. Android chưa nghiệm thu đăng nhập/gửi nhận tài khoản thật, điện thoại ARM64 hoặc cập nhật trực tiếp GitHub.

Kho nguồn không chứa APK, EXE, cache Cargo/Gradle, SDK/NDK, thư viện JNI đã build, dữ liệu tài khoản và khóa ký. Đọc android/build-local.ps1 để tái tạo JNI cho ARM64/x86_64 trước đóng gói. Chứng thư debug cũ cần được chủ dự án giữ riêng để cài đè các APK cục bộ đã có.

Không đăng nhập hoặc gửi tin từ tài khoản thật khi chưa có đồng ý riêng. Chỉ đăng mã nguồn. Các cổng phát hành bản cài vẫn chưa hoàn tất. Không khẳng định toàn bộ sản phẩm đã hoàn thiện.
