# ZaLite v1.0.0 · Kiểm tra video Windows

Đối chứng Win21 Safe giữ riêng. Mốc trước thay đổi nằm trong target/hai-win21. Không chạy GUI thật, không dùng phiên hoặc tải nội dung người dùng.

| Mã | Đã kiểm tra | Phần còn mở |
| --- | --- | --- |
| V1 | Ca đỏ chọn nhầm JPEG. Trước sửa, Kho mở URL ngoài và có thể rơi vào nhánh ảnh. Sau sửa, mô phỏng nhấp egui ở chat và Kho qua cùng bộ phát, có hoặc thiếu bìa. v1b đạt 5/5. | Kiểm lại bằng chuột thật, Cloud và Kho trên cùng hồ sơ. |
| V2 | v2 đạt 7/7. Giữ URL có tham số, không đuôi qua SQLite, loại bìa, sai loại và đích ngoài danh sách. | Chưa có bằng chứng máy chủ đã từ chối, hết hạn hoặc chuyển hướng ở lần lỗi 00:00. |
| V3 | v3 đạt 7/7. FFmpeg trả khung RGBA cho cả hai MP4 tổng hợp 320×180, một có âm thanh, một im lặng. Tệp hỏng cho 0 khung. Giải mã PCM riêng được 105.840 byte. Khi cache hỏng chỉ thử tải mới một lần trong mỗi yêu cầu. Trạng thái đồng hồ đợi khung đầu. | Phép thử dùng dữ liệu cục bộ. Chưa xác minh loa, thời gian tải thật, đồng bộ tiếng và hình. Phép dò khung tăng một lần khởi động FFmpeg. |
| V4 | Gắn thế hệ vào lệnh, hủy tác vụ cũ, kiểm lại nguồn khi tua hoặc tiếp tục, đóng khi mất quyền xem. | Cần thử tua, âm lượng, đổi nhóm, khóa và thoát khi đang tải trên máy thật. |

Giữ nguyên giới hạn và chặn chuyển hướng. Phân biệt lỗi mạng, HTTP, I/O, thời gian chờ và giải mã. Không ghi URL, cookie, tài khoản hay dữ liệu tin vào báo cáo. Không kết luận nguồn gốc lỗi của clip thật từ tệp giả lập.


V4 gộp 11/11 đạt, gồm lệnh dừng và sự kiện cũ, thay phiên, thu hồi, thao tác mở lặp. Check và Clippy thường đạt, không chênh dòng cảnh báo so với v1b sau khi bỏ vị trí. Các log nằm trong target/hai-win21. Thử khung hình dùng biến ZALITE_TEST_CLIPS trỏ vào thư mục clips tại đó.

Bản thử riêng target/ZaLite-1.0.0-native-video/zalite.exe đã kiểm tra AMD64, --version ZaLite v1.0.0, ProductVersion 1.0.0, FileVersion 1.0.0.0. SHA-256 `D399E33966B6B7AD578BA36188F47A5C544B7F2C2486E0E02762E6E780C7B8F6`.
