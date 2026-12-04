# Danh bạ từ hội thoại gần đây trên Android v16

Mở **Danh bạ**, chọn **Cá nhân** hoặc **Nhóm**, nhập tên vào ô tìm kiếm rồi chạm kết quả để mở cuộc trò chuyện. Mũi tên trên đầu cửa sổ chat đưa người dùng về đúng danh sách và giữ từ khóa. Danh sách sắp xếp theo tên tiếng Việt, dùng lại các hàng khi cuộn và tìm được tên có dấu bằng từ khóa không dấu.

Nguồn dữ liệu là những hội thoại ứng dụng đã tải vào bộ nhớ. Danh bạ đầy đủ của tài khoản Zalo, đồng bộ số điện thoại, Official Account, kết bạn và chặn bạn chưa được tích hợp. Bản mẫu ghi rõ nguồn ngay phía trên danh sách. Có thể đối chiếu các thao tác danh bạ chính thức trong [hướng dẫn của Zalo](https://help.zalo.me/huong-dan/chuyen-muc/ban-be-va-danh-ba/quan-ly-danh-ba-tren-zalo/).

| APK debug | Nguồn kiểm tra cập nhật | SHA-256 của APK v16 |
| --- | --- | --- |
| fork | minhkhang1008/ctdozlite-next | `5D956E09D16E9F4B0320E7EC0D1F8B1D135ADEACE5D53A4AB89DE56861328866` |
| internal | giaphudthw123-ctrl/zalite-windows-android | `A9F40592A8C4E2F99DC338642F6301D1098333FD2B8966B4E5D811796B8A5DF8` |

Manifest mỗi APK có versionCode 16. Gradle build sạch thành công, mỗi biến thể đạt 30 bài kiểm thử JVM. Cả hai chữ ký APK đã qua kiểm tra. Bản build thử đầu dùng nhầm chứng thư debug nên Android từ chối cài đè v15. Hai tệp trong bảng được build lại với cấu hình khóa debug cũ. Kịch bản kiểm thử giao diện chỉ thao tác trên hồ sơ phụ có tên riêng của giả lập dự án và dùng hội thoại mẫu.

Trên giả lập Android API 36 x86_64, trình quản lý gói xác nhận cả hai ứng dụng chuyển từ versionCode 15 sang 16 qua cài đè bằng ADB. Kiểm tra cập nhật trực tiếp từ GitHub vẫn cần bản phát hành phù hợp. Mỗi ứng dụng chạy trong hồ sơ tạm trống. Các thao tác đạt gồm mở danh sách trống, nạp mẫu, xem hai liên hệ cá nhân, chọn Nhóm, tìm bằng `nhom`, mở đúng cuộc trò chuyện và quay lại giữ nguyên tab cùng từ khóa. Chuyển sang Cá nhân với từ khóa đó hiển thị thông báo không có kết quả.

| Màn hình | Bản nội bộ | Bản fork |
| --- | --- | --- |
| Cá nhân | [Ảnh](assets/android-v16-internal-contacts.png) | [Ảnh](assets/android-v16-fork-contacts.png) |
| Trở về sau khi tìm nhóm | [Ảnh](assets/android-v16-internal-group-search.png) | [Ảnh](assets/android-v16-fork-group-search.png) |

Khi bản fork hoạt động, bản internal ở nền dùng PSS 42.519 KiB, RSS 176.172 KiB, swap 0. Bộ đếm CPU tăng 3 tick ở 100 Hz trong 15,174 giây, tương đương 0,20% của một lõi. Các thư mục files/cache/no_backup mỗi thư mục chiếm 8 KiB trên đĩa. Chưa có số byte mạng theo ứng dụng hoặc phép đo đối xứng với Zalo chính thức. Chưa thử điện thoại ARM64 thật, đăng nhập hoặc gửi tin thật. Hai APK dùng khóa debug và chưa phát hành.
