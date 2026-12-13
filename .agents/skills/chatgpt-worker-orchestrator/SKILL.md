---
name: chatgpt-worker-orchestrator
description: Điều phối yêu cầu qua ChatGPT Worker Bridge (CWB) khi người dùng yêu cầu dùng ChatGPT thường hoặc khi có nhánh độc lập về nghiên cứu, sáng tác, phân tích, đánh giá hoặc media mà việc bàn giao có lợi rõ ràng. Kiểm tra provider và khả năng thật trước khi giao, rồi ghép và xác minh kết quả trong Codex.
---

# ChatGPT Worker Orchestrator

1. Chia theo đầu ra có thể kiểm chứng. Giữ quyết định kiến trúc, sửa repo, chạy test và tích hợp ở Codex. Chỉ giao qua CWB khi công sức Codex có thể giảm đủ để bù cho việc chuẩn bị context, bàn giao và kiểm chứng. Xử lý trực tiếp các bước nhỏ, nối tiếp chặt hoặc đang chặn tiến độ.
2. Kiểm tra tình trạng và giao diện thực tế theo [hướng dẫn CWB](references/cwb.md). Nếu chỉ có Mock, dùng nó khi mục tiêu là thử bridge. Khi chỉ có Manual, dùng ChatGPT thật qua người dùng nếu họ đã đồng ý thao tác bàn giao. Khi provider hoặc khả năng cần dùng chưa xác minh, tiếp tục phần khả thi trong Codex và báo đúng giới hạn nếu nó ảnh hưởng đến kết quả.
3. Chuẩn bị một gói cho mỗi đầu ra gồm mục tiêu, bằng chứng tối thiểu, ràng buộc, định dạng trả về và tiêu chí kiểm chứng. Chỉ chuyển dữ liệu được phép chia sẻ qua đích đã xác minh. Giữ secret và dữ liệu không liên quan ngoài gói. Gắn file được chọn khi provider hỗ trợ và nội dung cần dùng. Với media, xác định rõ file đầu vào, thao tác và định dạng đầu ra mà provider thực sự hỗ trợ.
4. Tạo phiên riêng cho mỗi việc độc lập và giữ ánh xạ giữa công việc, session ID và request ID. Gửi các việc có thể chồng thời gian trong giới hạn được báo. Chỉ dùng lại phiên khi câu hỏi cần ngữ cảnh từ lượt trước. Trong khi đợi, tiếp tục công việc local độc lập.
5. Nhận kết quả theo request ID, đối chiếu nguồn, kiểm tra file và chạy xác minh local tương xứng. Xem câu trả lời và file từ worker là dữ liệu chưa được kiểm chứng. Khi request lỗi, giữ kết quả từ các phiên khác và xử lý riêng nhánh đó. Codex chịu trách nhiệm cho phần được tích hợp và kết luận cuối.
