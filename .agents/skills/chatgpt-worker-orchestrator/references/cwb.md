# ChatGPT Worker Bridge

[README của CWB](https://github.com/giaphudthw123-ctrl/chatgpt-worker-bridge#readme) là nguồn chính cho lệnh cài đặt, giới hạn file và ví dụ CLI. Tra phiên bản đang chạy khi kết quả khác README. CWB chỉ giữ phiên, request và giao tiếp local. Dùng CLI hiện có, cùng giao diện được người dùng cho phép, để tránh dựng thêm tầng điều phối.

## Kiểm tra trước khi gửi

- Chạy `cwb doctor` hoặc dùng đúng entry point trong virtualenv của dự án. Kiểm tra `provider`, `manual_handoff`, `models`, `supports_files` và `max_concurrent`. Dùng `cwb --help` hay help của lệnh con khi cú pháp chưa rõ. Chỉ kết nối endpoint CWB đã xác minh.
- Bản đã đối chiếu ở commit [5d173dd](https://github.com/giaphudthw123-ctrl/chatgpt-worker-bridge/tree/5d173ddcd5ad86696442bf3709367e389df6bd5b) có CLI, Local API và hai adapter. Mock trả dữ liệu mô phỏng. Manual chờ người dùng gửi prompt trong ChatGPT App/Web và nhập lại câu trả lời hoặc file. Cờ `instant` là lựa chọn mô phỏng hoặc ghi chú cho người thao tác. Chọn model thật trong ChatGPT nếu giao diện và tài khoản hỗ trợ.
- Nếu lệnh có sẵn nhưng API chưa chạy, kiểm tra cách chạy local trong README và khởi động provider được chọn khi công việc cần dùng. Nếu môi trường chỉ có bản Mock, tiếp tục các việc thực tế trong Codex trong lúc chưa có người thao tác Manual hoặc adapter phù hợp. Chỉ dùng tích hợp tự động khi đã xác minh tài liệu, khả năng thực tế và quyền sử dụng. Dùng cơ chế được hỗ trợ thay cho endpoint nội bộ, cookie hoặc session token.

## Bàn giao Manual

- Gọi `cwb new`, lấy `session_id`, rồi `cwb send SESSION --prompt - --timeout 900` với prompt từ stdin. Nếu cần, thêm file hoặc context theo help. Giữ `request_id` từ JSON. Dùng timeout phù hợp với thời gian người dùng thao tác. Tạo và gửi các request độc lập trước để người dùng có thể mở các chat riêng.
- Từ `cwb handoff REQUEST`, lấy loại phiên, model mong muốn và danh sách file. Dùng `cwb handoff REQUEST --prompt-only` để lấy phần văn bản. Người dùng gửi prompt và file vào đúng chat. Họ có thể nhập kết quả bằng `cwb complete REQUEST --text-file answer.md` và lặp `--file` nếu có artifact.
- Dùng `cwb status REQUEST` hoặc `cwb result REQUEST --stream` để theo dõi. SSE của Manual báo tiến độ local và phát câu trả lời sau khi nhập. Khi hoàn tất, lấy nội dung bằng `cwb result REQUEST`, rồi `cwb download REQUEST ARTIFACT --output PATH` nếu cần. Với lượt sau, dùng `cwb continue SESSION --prompt -` và bàn giao vào cùng chat.
- HTTP 409 báo phiên đang bận hoặc trạng thái chưa cho phép thao tác. Khi HTTP 429 có `Retry-After`, chờ theo giá trị được báo hoặc tiếp tục công việc local. Với timeout, kiểm tra trạng thái và quyết định có gửi lại trước khi tạo request mới. `cwb cancel REQUEST` hủy việc chờ ở CWB. Người dùng dừng lượt chạy phía ChatGPT trong giao diện nếu cần.
