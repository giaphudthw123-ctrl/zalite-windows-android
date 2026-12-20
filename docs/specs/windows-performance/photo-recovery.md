# Phục hồi ảnh trong khung chat Windows

Phạm vi PC02-02/PC02-03. Giữ ảnh gốc cho trình xem HD, chú thích và chỗ đã dành cho ảnh. Dùng URL thay thế đã có trong cùng tin nếu URL ưu tiên không đọc hoặc giải mã được. Ảnh rỗng 1×1 cũng phải đi qua bước phục hồi này. Một tác vụ cho một ảnh, dùng cùng vé và cùng khóa cache. Chỉ thử tự động có giới hạn, giữ lỗi cuối và thao tác thử lại hiện có. Với phản hồi giới hạn tốc độ, dừng lần tải hiện tại.

Ca nghiệm thu gồm ảnh thật 4K, URL gốc lỗi với thumbnail hợp lệ, URL gốc trả nội dung không phải ảnh, ảnh rỗng, cả hai URL lỗi, tải mạng lỗi tạm thời và 20 ảnh gặp lỗi đồng thời. Cuộn và đổi chat trong khi tải, kiểm số lượt yêu cầu, chú thích, vị trí cuộn và việc dừng thử tự động. Giữ giới hạn giải mã, số tác vụ đồng thời, lớp xác thực và hợp đồng tải ảnh HD.

Benchmark đổi chat dùng cùng mã fixture và hai bản dựng Windows Release, một bản từ nguồn Preview 2 và một bản ở nhánh vá. Mỗi lượt đổi đúng 30 lần qua handler chọn hội thoại thật. Đo CPU của tiến trình, Working Set và Private Bytes. Kiểm ID hội thoại sau từng lượt. Thời gian cập nhật `eframe` là thời gian xử lý phía ứng dụng, chưa bao gồm thời gian từ chuột Windows đến lúc khung hình ra màn hình.

Ảnh NASA 3840 × 2160 thay màu nền phẳng trong demo. Fixture dùng bản thu nhỏ từ ảnh 4K để đo luồng texture và bố cục với dữ liệu nhất quán. Việc mở HD vẫn theo giới hạn 2048 cạnh dài của trình xem hiện tại. [Nguồn ảnh NASA](https://www.nasa.gov/wp-content/uploads/2025/10/img-test-4k-launch.jpg).
