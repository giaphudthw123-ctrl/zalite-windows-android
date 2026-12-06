# Bản nháp cá nhân trên Android v17

Trong Cá nhân → Bản nháp của tôi, bản v16 ghi nội dung trực tiếp vào SharedPreferences. Bản v17 tự chuyển bản nháp cũ khi khởi động. Ứng dụng ghi qua AtomicFile với AES-256-GCM và khóa riêng trong Android Keystore, đọc lại để so sánh rồi mới xóa mục cũ. Khi mở trình soạn, người dùng thấy trạng thái lưu. Việc đọc, ghi và mã hóa chạy ngoài luồng giao diện. Thư mục no_backup giữ tệp ngoài bản sao lưu hệ thống.

Trên giả lập Android API 36 x86_64, hồ sơ phụ ZaliteDraftTest, kịch bản android/test-private-draft.py thực hiện trên cả fork và internal:

1. Nhập chuỗi mẫu ở v16 và xác nhận nó có trong tệp cấu hình cũ.
2. Tắt tiến trình, cài đè v17, mở bản nháp và đối chiếu nội dung.
3. Kiểm tra mục cũ biến mất khỏi XML. Tệp mới có tiêu đề của kho mã hóa và không chứa chuỗi mẫu ở dạng rõ.
4. Sửa bản nháp, đợi ứng dụng báo đã lưu. Kiểm tra tệp mã hóa thay đổi. Tắt hẳn tiến trình rồi mở lại và đối chiếu toàn bộ nội dung.

Cả hai lượt đạt. Bộ JVM đạt 1.030 bài cho mỗi kênh. Lần đóng gói đầu với chứng thư debug khác bị Android từ chối cài đè. Hai APK dưới đây đã cài đè v16 thành công sau khi dùng đúng chứng thư debug ban đầu.

| APK thử nghiệm | Byte | SHA-256 |
|---|---:|---|
| fork | 15.083.301 | A7F92C56A0C8ED6C46DC1DFE3504DFD7A35E36EF218B6E7C57B4F80C9F5E9B5C |
| internal | 15.083.309 | A1ECAD5DE3B5C124082A21EAFE54EA8BF8222E7878F291D18E2EC84859DDF2CC |

Phạm vi là bản nháp cá nhân trên một thiết bị. Việc xóa mục cấu hình cũ không thu hồi bản sao người dùng đã tạo trước đó. Chưa thử thiết bị ARM64 thật, mất khóa Keystore, hết dung lượng hoặc gửi nhận qua tài khoản thật. APK debug chỉ bàn giao cục bộ.
