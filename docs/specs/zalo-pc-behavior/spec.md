# Đặc tả nghiên cứu hành vi Zalo PC — 11/12/2026

Nguồn yêu cầu: chủ dự án giới thiệu REA và cung cấp https://zalo.me/pc để nghiên
cứu cách ứng dụng hoạt động, phục vụ triển khai Rust riêng trong Zalite.

| ID | Đầu ra cần có | Điều kiện đạt |
| --- | --- | --- |
| SOURCE-01 | Bản cài Windows x64 lấy từ trang chính thức | Lưu chuỗi nguồn tải, URL cuối, dung lượng, SHA-256 và ngày; không chạy bộ cài. |
| ARCH-01 | Kiểm kê cấu trúc ứng dụng bằng REA | Xác định thành phần thực tế (PE/JS/ASAR/native), phiên bản khi có bằng chứng; ghi rõ phạm vi/giới hạn. |
| SESSION-01 | Mô hình đóng/mở và khôi phục Session | Tách sự kiện quan sát được, suy luận và điều chưa biết. Không suy ra phiên được server chấp nhận từ dấu vết tĩnh. |
| TRACE-01 | Bằng chứng có thể đối chiếu | Ghi phiên bản REA, lệnh, hash đầu vào, vị trí bằng chứng; giữ báo cáo thô ngoài cây mã nguồn. |
| SPEC-01 | Hành vi có thể triển khai độc lập | Viết đặc tả đầu vào/trạng thái/đầu ra và tình huống test, không chép mã hay tài nguyên Zalo vào Zalite. Chưa đổi protocol nếu chưa đủ bằng chứng và kiểm chứng. |

## Kế hoạch

1. Đọc link tải và tham số Windows từ chính trang Zalo; lấy installer, ghi hash.
2. Cài REA CLI ghim phiên bản trong toolchain riêng, không thay cấu hình MCP toàn cục.
3. Kiểm tra archive/tệp bằng phân tích tĩnh, chọn đúng thành phần để phân tích.
4. Truy vết lifecycle và Session ở mức đủ bằng chứng; viết báo cáo và đề xuất test.
5. Chỉ sửa mã Rust theo một đặc tả hành vi đã có bằng chứng và kiểm thử phù hợp.

## Phạm vi hiện tại

Chỉ phân tích tĩnh các tệp tải công khai và thông tin cấu trúc. Không dùng tài
khoản thật, không quét QR, không gửi tin hoặc thu cookie. Dữ liệu Zalo/installer,
mã giải trích và báo cáo chứa nội dung nguyên bản được giữ ngoài repo; chỉ đưa
đặc tả hành vi do dự án viết và metadata có thể công bố vào repo.

Không coi việc dùng REA hoặc có pseudocode là giấy phép sử dụng mã/tài nguyên
của phần mềm đích. Kết quả nghiên cứu không cấp quyền máy chủ hoặc thay hạn mức
Zalo. Không tự bỏ các cổng tối ưu Windows còn mở của mốc trước.
