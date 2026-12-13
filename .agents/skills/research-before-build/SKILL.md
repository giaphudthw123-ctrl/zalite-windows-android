---
name: research-before-build
description: Nghiên cứu giải pháp có sẵn trước khi xây ứng dụng, triển khai tính năng phức tạp, chọn dependency, thiết kế tích hợp hoặc quyết định tái sử dụng, mở rộng hay tự xây. Dùng khi yêu cầu so sánh thư viện, repo GitHub hoặc kiến trúc tương tự. Xử lý trực tiếp các sửa lỗi nhỏ có cách làm rõ.
---

# Research Before Build

1. Đọc quy ước repo và lần theo điểm vào thực tế. Tìm tính năng tương tự, thư viện đã cài, script, dataset, fixture, test và tài liệu hiện có bằng tên hành vi hoặc API. Kiểm tra khả năng mở rộng từ code đang chạy.
2. Xác định câu hỏi có thể làm đổi quyết định và vài tiêu chí thiết yếu, như tính tương thích, giới hạn triển khai, giấy phép và công bảo trì. Nếu repo đã đáp ứng, dùng lại và chuyển sang kiểm thử.
3. Khi còn khoảng trống, tìm bằng tên tính năng và công nghệ trên GitHub, tài liệu chính thức và registry phù hợp. Xem các ứng viên sát nhất qua README, giấy phép, release và phần mã thực hiện. Dùng ứng dụng tương tự để hiểu luồng người dùng hoặc tiêu chuẩn đầu ra. Xác minh ở mức tương xứng với rủi ro, ví dụ chạy thử nhỏ khi khả năng tích hợp chưa rõ.
4. Chọn dùng trực tiếp, mở rộng, lấy ý tưởng để triển khai độc lập hoặc tự xây dựa trên tiêu chí trên. Dừng tìm khi có đủ bằng chứng để quyết định. Nếu người dùng yêu cầu triển khai, tiếp tục làm và kiểm thử trong cùng tác vụ. Ghi lại căn cứ chính, phiên bản hoặc commit, nguồn và điểm chưa kiểm chứng ở nơi dự án đã dùng để lưu quyết định, nếu thông tin đó còn hữu ích về sau.

Khi mã nguồn và tài liệu chưa giải đáp một câu hỏi về hành vi, đọc [hướng dẫn REA](references/rea.md) để quyết định có dùng REA hay không. Với bug nhỏ hoặc chỉnh sửa rõ cách làm, tra ngay phần code và test liên quan.
