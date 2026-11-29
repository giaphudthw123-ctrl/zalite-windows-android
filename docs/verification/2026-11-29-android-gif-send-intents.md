# Android 0.14 — GIF intent, xác nhận và kiểm thử cục bộ

Ngày: 2026-11-29. Đây là bản thử nghiệm; chưa phát hành APK và chưa dùng tài khoản Zalo thật.

## Kết quả

| Hạng mục | Trạng thái và bằng chứng |
| --- | --- |
| GIF từ thư viện → xác nhận → bong bóng → xem ảnh động | Chạy thật trong hội thoại dữ liệu mẫu nội bộ; không gửi Zalo |
| GIF → JNI → ledger → upload/dispatch Rust | Đã nối mã, build hai ABI; hợp đồng localhost kiểm tra gói gửi, chưa xác minh với Zalo thật |
| Hủy xác nhận | Giữ nội dung và lựa chọn GIF; không tạo bong bóng |
| Xuống nền và trở lại | Đã quan sát Launcher ở foreground trước khi mở lại; dialog ảnh động đóng, bong bóng mẫu còn nguyên |
| Gửi GIF khi chưa đăng nhập | Probe JNI cả hai biến thể từ chối, không đổi trạng thái tài khoản |
| Tệp quá 8 MiB | JNI từ chối trước khi sao chép sang Rust |
| Nhận và phát GIF ở phía người nhận Zalo | Chưa kiểm chứng |
| Windows | Không đổi sản phẩm trong mốc này; không nhận số đo/test cũ là kết quả chạy mới |

## Kiểm thử

- Auth/shared protocol: 87 test đạt; gồm 7 hàm hợp đồng ảnh với tổng 39 POST giả lập localhost. Ca mới nối ledger với transport, thay đổi nguồn sau prepare rồi đối chiếu multipart vẫn chứa đúng GIF ban đầu, kiểm tra accepted/unknown, trả bộ nhớ và chặn gửi lại kết quả chưa rõ.
- Native host: 3 test đạt. Hai thư viện Android ARM64/x86_64 biên dịch release thành công.
- JVM: 30 test mỗi biến thể, không lỗi. Thêm kiểm tra ticket/hash để phản hồi cũ không xóa lựa chọn mới cùng GIF.
- Debug instrumentation cả fork/internal: `PASS: photo JNI requires login, rejects >8MiB, keeps logged-out owner; no confirm invoked.` Probe chỉ chạy khi logged out và không gọi confirm.
- Mã được tự soát lại theo lỗi luồng dữ liệu/lifecycle; chưa có review độc lập. Phát hiện và sửa nhánh hủy tin chữ mẫu để bật lại toàn bộ nút công cụ, cùng lỗi dùng ô nhập cũ thay cho bản nháp hiện tại khi callback trở về.

## Thử giao diện

Giả lập riêng `ctdozlite_test`, Android 16/API 36, x86_64, màn hình 320×640; chỉ dùng emulator-5554. GIF tổng hợp 48×48, hai frame, 3.551 byte, không phải dữ liệu người dùng.

![Xác nhận dữ liệu mẫu trên APK cuối](assets/android-v14-final-confirm.png)
![Một bong bóng sau xác nhận trên APK cuối](assets/android-v14-final-bubble.png)
![Xem GIF trong bong bóng trên APK cuối](assets/android-v14-final-preview.png)
![Trở lại sau khi Launcher đã ở foreground trên APK cuối](assets/android-v14-final-return.png)

Trước chỉnh sửa nhỏ cuối, Cancel giữ `GIF_thu_14` và GIF; xác nhận sau đó thêm đúng một bong bóng thứ ba, xóa bản nháp đã dùng (bốn ảnh `android-v14-gif-*`/`android-v14-background-return.png` lưu checkpoint này). Sau khi sửa nhánh Hủy tin chữ mẫu, đã clean build lại, cài lại và chạy probe cả hai APK cuối. Kiểm tra lại internal: Hủy giữ `cancel_check_v14`, nút gửi/GIF/mẫu tin bật lại và mở được picker; chọn GIF, xác nhận thêm đúng một bong bóng thứ ba và xóa bản nháp. Chạm bong bóng mở ảnh động; quan sát Launcher sau Home, trở lại thấy preview đóng và bong bóng còn nguyên. Bốn ảnh `android-v14-final-*` ở trên là của APK cuối.

Khi khởi động nguội giả lập từng hiện `System UI isn't responding`; bấm Wait một lần rồi tiếp tục được. Đây là lỗi System UI quan sát được, không phải bằng chứng APK không thể ANR. Một lần gọi Activity theo package biến thể bị sai tên; đã dùng component thực tế `org.ctdozlite.mobile.MainActivity`. Một lần dump UI ngay sau cài trả null; cây cũ không được dùng làm bằng chứng, đã dump sang đường dẫn mới thành công rồi kiểm tra lại.

## Tài nguyên và bản build

Số đo và SHA-256 của APK cuối nằm trong [metrics JSON](2026-11-29-android-gif-send-intents.metrics.json). Lấy mẫu app nội bộ không tài khoản, hai GIF cục bộ và bốn mẫu tin. APK cuối sau trở lại chat mẫu: PSS 48.352 KiB, RSS 180.600 KiB, tổng swap 0 KiB. CPU nền: 922 → 922 tick ở 100 Hz trong 20,271 giây, tức 0 tick đo được; mẫu ngắn không chứng minh luôn bằng 0. Thư mục files/cache/no_backup: 32/8/24 KiB theo `du -sk` (cấp phát filesystem, không phải số byte nội dung). Mẫu checkpoint trước chỉnh sửa cuối có PSS 45.401 KiB, RSS 165.624 KiB, SwapPSS 12.228 KiB; trạng thái swap khác nhau nên không dùng làm so sánh tối ưu. Không chứng minh nhẹ hơn Zalo hay so sánh trước/sau cùng tải. Không có số liệu mạng hoặc CPU Windows mới trong mốc này. Lần build đầu bị chặn kết nối Gradle daemon trong môi trường hạn chế; chạy lại với quyền cho công cụ build thành công, không phải lỗi biên dịch sản phẩm. Cảnh báo unused_mut có sẵn, API/Gradle deprecated và chưa strip thư viện native còn tồn tại.

## Cổng còn mở

Chưa thử đăng nhập hoàn tất, gửi/nhận GIF thật, thông báo người nhận, hoạt ảnh phía người nhận, khôi phục outbox sau chết tiến trình, toàn bộ lỗi/lifecycle có Session thật, điện thoại ARM64 và review độc lập. GIF/metadata chưa mã hóa; chọn thư mục/WebP/sticker pack, ngân sách tổng frame decoder và sao lưu có mã hóa chưa xong. Không tuyên bố mở Premium, mã hóa đầu cuối hay hoàn tất ứng dụng. APK debug chỉ nằm trên máy thử; chưa ký phát hành hoặc đăng lên Releases.
