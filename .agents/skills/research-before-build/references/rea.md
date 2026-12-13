# Khi nào dùng REA

[REA](https://github.com/morluto/rea) hỗ trợ kiểm tra hành vi của chương trình, ứng dụng web và artifact thông qua các công cụ phân tích hiện có. Dùng khi có một câu hỏi cụ thể mà mã nguồn, tài liệu và việc quan sát giao diện công khai chưa trả lời được.

- Giới hạn việc phân tích ở mã công khai phù hợp, artifact do người dùng sở hữu hoặc mục tiêu người dùng có quyền phân tích. Chọn công cụ ít xâm nhập nhất đủ trả lời câu hỏi. Ưu tiên đọc tĩnh hoặc chạy kiểm thử lành tính trên fixture cục bộ. Dừng nếu bước tiếp theo cần quyền chưa rõ, vượt kiểm soát truy cập hoặc khai thác lỗ hổng.
- Kiểm tra REA skill, MCP hoặc CLI đã được cấu hình. Nếu có, đọc hướng dẫn của bản đó và chọn công cụ cho đúng loại artifact. Nếu chưa có, tiếp tục bằng tài liệu, mã nguồn công khai và công cụ sẵn có. Khi việc cài đặt có thể thay đổi kết luận và đã được cho phép, dùng [hướng dẫn cài đặt chính thức](https://rea.tools/get-started/) để xem thay đổi cấu hình dự kiến trước khi áp dụng.
- Ghi rõ phiên bản được kiểm tra, bằng chứng quan sát được và phần suy luận. Triển khai từ hành vi đã xác minh theo giấy phép thích hợp. Giữ mã, dữ liệu, giao diện và tài sản bên thứ ba trong phạm vi được phép sử dụng.
