# Lộ trình ZaLite Windows và Android

## Windows

Mốc gốc là `v0.3.10-windows-preview.1` (`642edf9`). Giữ diện mạo và cài đặt hiện tại. Mỗi đợt chốt một cụm, QA lập phiếu và nghiệm thu, Coder bàn giao diff, sau đó cập nhật `PROJECT_STATE.md`.

| Thứ tự | Việc cần làm | Điều kiện hoàn tất |
| --- | --- | --- |
| W1 | Nghiệm thu bình chọn và nhận diện tin nhắn trên 0.3.10. Dùng mẫu nội bộ có ảnh/caption, `@`, link và bình chọn có hoặc thiếu chi tiết. | Ảnh/tin chữ/link đúng loại sau khi mở lại. Thẻ có ID thật tải được lựa chọn, bỏ phiếu đơn/đa lựa chọn, đổi và bỏ phiếu. Một lần bấm gửi tối đa một phiếu đang chờ. Bình chọn đóng bị chặn và lỗi mạng giữ lá phiếu đã xác nhận. |
| W2 | Nghiệm thu cuộn và tài nguyên với chat ngắn, nhóm nhiều ảnh, cửa sổ hẹp, tải chậm, thu nhỏ và khôi phục. | Chuyển A → B → A, ảnh hoàn tất và cache bỏ ảnh không làm hàng đang đọc nhảy lặp. Người ở cuối vẫn theo cuối. Tìm tin, tới tin gốc và tải lịch sử vẫn dùng được. Có kết quả CPU/GPU/RAM trước/sau cùng máy và dữ liệu. |
| W3 | Tìm nguồn tài nguyên còn cao từ số đo W2. So thời gian render, số job ảnh, repaint khi để yên và CPU lúc chạy nền. | Mỗi thay đổi tiếp theo có một nguyên nhân đo được và một phép đo đối chứng. Xử lý nguồn nóng nhất trước. Các mốc “4%” và “hơn 50%” chỉ đối chiếu khi có cùng chỉ số, số lõi và kịch bản đã đo. |
| W4 | Nghiệm thu bản Windows x64 từ đúng commit, kiểm phiên và nháp trên profile thử, rồi chuẩn bị bản preview. | Bản build có commit, checksum và kết quả test. Lượt nâng cấp giữ phiên, lịch sử, nháp. Người dùng xác nhận các luồng Zalo thật trong nhóm thử trước khi phát hành rộng. |
| W5 | Khi chat ổn định, chọn từng phần của [kế hoạch Business MVP](specs/business-mvp/execution-plan.md) theo nhu cầu dùng hằng ngày. Ưu tiên tin nhắn mẫu và ghi chú, sau đó mới tới danh mục sản phẩm. | Mỗi phần có một luồng sử dụng được nghiệm thu từ đầu đến cuối. Mẫu/ghi chú giữ đúng tài khoản và không phát sinh polling khi tính năng chưa dùng. |

### Phiếu QA của đợt hiện tại

| Mã | Mức độ | Vị trí | Tái hiện | Tiêu chí đạt |
| --- | --- | --- | --- | --- |
| BUG-01 | High | `src/poll.rs`, `src/chat.rs` | Gửi/tải lại ảnh kèm chữ tiếng Việt, emoji hoặc `@`; thử link có `title` và bản ghi mã số cũ. | Ảnh/caption, tin chữ và link render đúng. Poll thật có ID vẫn hoạt động. |
| BUG-02 | High | `src/gui/messages.rs`, `group_polls.rs`, `worker.rs`, `src/poll.rs` | Mở thẻ chỉ có ID rồi bấm phương án, bấm đúp, cắt mạng hoặc chuyển chat. | Có lựa chọn xác thực; chỉ gửi một yêu cầu mỗi lượt, hiển thị kết quả từ server và khôi phục trạng thái sau lỗi bằng tải lại. |
| BUG-03 | High | `src/gui/messages.rs` | Mở nhóm nhiều ảnh, cuộn khi ảnh tải muộn, ảnh lỗi hoặc bị loại khỏi cache. | Chỉ yêu cầu thumbnail của ảnh vào vùng nhìn. Cùng một tin giữ vùng ảnh qua trạng thái tải, sẵn sàng và lỗi. |
| BUG-04 | High | `src/gui/workspace.rs` | Đổi chat ngắn/dài, đổi giữa các chat có vùng soạn khác nhau rồi cuộn lên lấy lịch sử. | Không lấy vị trí ban đầu làm thao tác cuộn. Khi chèn lịch sử, giữ vị trí quanh tin đang đọc. |

Ảnh có kích thước trong dữ liệu tin nhắn giữ tỷ lệ trong timeline. Ảnh cũ thiếu kích thước dùng vùng xem trước cố định tối đa 280 × 150 điểm và giữ tỷ lệ ảnh trong vùng đó. Ảnh dọc cũ có thể hiện nhỏ hơn trong timeline, còn thao tác mở ảnh phóng to vẫn dùng ảnh gốc hiện có.

### Đo hiệu năng Windows

- Dùng hai EXE release x64 cùng cấu hình. Mỗi EXE chạy với một bản sao riêng của bộ dữ liệu tổng hợp giống nhau. Dùng profile thử và cùng độ phân giải, DPI, GPU, chế độ nguồn. Lặp tối thiểu ba lượt, đảo thứ tự chạy và ghi hash mỗi bản.
- Mỗi lượt ghi 60 giây mở để yên, 60 giây thu nhỏ, 20 lần chuyển A/B, rồi một lượt cuộn với ảnh dọc/ngang tải chậm và một lượt cache đã nóng. Dùng `scripts/measure-windows.ps1` cho các trường mà script có hỗ trợ. Ghi CPU tiến trình với mẫu thời gian và cách chuẩn hóa theo lõi, private bytes và working set bằng công cụ tiến trình, GPU engine của đúng PID bằng công cụ Windows. Ghi p50/p95 thời gian đổi chat nếu có trace, và số lần mất vị trí đọc.
- Lượt dùng thường thử gửi tiếng Việt/emoji, ảnh có caption và bình chọn. Lượt thao tác nhanh thử nội dung rỗng, nhấp đúp, đổi chat liên tục, cửa sổ hẹp, mạng chậm và khởi động lại giữa yêu cầu. Dùng dữ liệu giả trước. Các thao tác Zalo thật chỉ thực hiện trong nhóm thử với người chịu trách nhiệm nghiệm thu.

### Smoke test cho bản vá

1. Trong nhóm thử, gửi ảnh với caption tiếng Việt, emoji và `@`, sau đó gửi một link có tiêu đề. Rời nhóm rồi mở lại, kiểm cả ảnh, chữ và link đều hiển thị đúng loại.
2. Mở bình chọn chỉ có thông báo, bấm dòng tải chi tiết rồi chọn, đổi và bỏ phiếu. Thử thêm một bình chọn nhiều lựa chọn và một bình chọn đã đóng. Nhấp đúp vào một phương án khi mạng chậm và đối chiếu kết quả với một thiết bị khác.
3. Cuộn lên trong nhóm nhiều ảnh, đổi A → B → A, sau đó kéo lên và chờ ảnh tải xong. Thử ảnh lỗi rồi bấm tải lại. Kiểm hàng đang đọc, nút về cuối và chiều cao ô soạn ở cửa sổ hẹp.
4. Tải thêm tin cũ, dùng tìm kiếm/nhảy tới tin gốc rồi quay về chat thường. Làm mới hoặc khởi động lại khi đang chờ một yêu cầu, kiểm lịch sử, nháp và cài đặt trên dữ liệu thử.

## Android

Nền hiện tại là v17, Java + JNI/Rust, hai flavor `fork` và `internal`, hai ABI `arm64-v8a` và `x86_64` cho bản debug. Đã có đường dẫn cho QR, danh sách hội thoại gần đây, gửi chữ/GIF có xác nhận, danh bạ dựa trên dữ liệu hội thoại, kho mẫu và nháp cá nhân bảo vệ bằng Keystore. Khả năng vận hành với tài khoản thật vẫn là cổng nghiệm thu riêng.

| Mốc | Phần việc | Người phụ trách và đầu ra | Kiểm chứng |
| --- | --- | --- | --- |
| A0 · Dựng lại v17 | Chạy `android/build-local.ps1`, chốt JDK/Gradle/SDK/NDK và Rust từ hướng dẫn build. Giữ flavor, package ID, minSdk và chính sách khóa ký hiện hành. Chuẩn bị fixture tên có dấu, avatar, 1/300/1.000 tin và kết nối chậm. | Coder dựng hai APK debug. QA lưu phiên bản toolchain, checksum, log và dữ liệu giả vào báo cáo. | Hai flavor đạt JVM test. Cài trên emulator x86_64 và máy ARM64 thật, kiểm nâng cấp tại chỗ từ v17, xoay màn hình, giết process và mở lại. |
| A1 · Phiên đăng nhập | Rà `MainActivity`, `UiLifecycle`, `SessionVault`, `android/native/src/auth.rs`. Nghiệm thu chuyển nền khi chờ QR, QR hết hạn/hủy, khôi phục sau process death, phiên hết hạn và đăng xuất. | Coder vá từng phiếu. QA dùng emulator cho vòng đời và tài khoản thử do chủ dự án thao tác trên máy thật. | Lượt QR hoàn tất, khởi động lại vẫn dùng đúng tài khoản. Hủy QR cũ hoặc lỗi Keystore có kết quả rõ. Không áp callback cũ sang phiên mới. |
| A2 · Đọc chat nhẹ | Rà `MobileShell` và `android/native/src/lib.rs`. Nguồn dữ liệu thống nhất cho tải gần đây, tải trang và cập nhật mới, giới hạn số tin/ảnh mỗi đợt. Gắn kết quả bất đồng bộ với chat và phiên, giữ vị trí đọc khi ảnh hoặc trang cũ tới. | Coder xây theo lát đọc chat → phân trang → nhận tin. QA tạo kịch bản A/B và ảnh dọc/ngang. | Cửa sổ nhỏ, mạng chậm, ảnh lỗi, dữ liệu rỗng, đổi A → B → A và prepend giữ đúng hàng. Dữ liệu cũ được đọc lại đúng thứ tự và không trùng khi làm mới. |
| A3 · Gửi đáng tin | Rà `android/native/src/sending.rs`, `SendStatus` và composer. Nghiệm thu gửi chữ tiếng Việt/emoji, sau đó lần lượt ảnh, mention và GIF theo hỗ trợ đã xác minh. Giữ nháp theo chat và khóa gửi khi một thao tác đang chờ. Thiết kế outbox bền vững ở đợt riêng sau khi làm rõ trạng thái kết quả chưa biết. | Coder triển khai từng kiểu tin. QA, chủ nhóm thử và người nhận đối chiếu nội dung, tài khoản, đúng hội thoại và một lần nhận. | Bấm đúp, nền/foreground và mất mạng giữ nội dung, không gửi trùng. Người nhận xác nhận chữ/ảnh/GIF. Khi chưa xác thực được hỗ trợ của một loại tin, chức năng giữ giới hạn hiện tại. |
| A4 · Tính năng nhóm | Ưu tiên tiếp tục chat, tìm kiếm có dấu/không dấu và danh bạ nhóm. Sau đó thêm đọc bình chọn rồi bỏ phiếu, chỉ khi fixture và hợp đồng từ W1 đạt. Dùng lại hợp đồng Rust phù hợp, bổ sung JNI và trạng thái lựa chọn cho Java. | Coder và QA chốt mỗi cụm có phiếu, fixture và test. Chủ dự án nghiệm thu trong nhóm thử. | Bình chọn đóng, chọn đơn/đa, bấm nhanh và khôi phục khi lỗi cho kết quả như Windows. Nội dung cũ còn đọc được sau nâng cấp. |
| A5 · Quyền riêng tư và phân phối | Rà dữ liệu lưu cục bộ, quyền truy cập file, thông báo và hành vi khi chạy nền. Chốt quy trình ký cho kênh nội bộ, cài nâng cấp cùng chữ ký, checksum và rollback dữ liệu. | Chủ dự án quản lý khóa ký. QA giữ thiết bị ARM64 và ma trận emulator, Coder chịu trách nhiệm sửa lỗi từ vòng thử. | Một chu kỳ cài sạch → nâng cấp → dùng tài khoản thử → đăng xuất chạy ổn trên máy thật. Xác nhận TB thông báo, vùng lưu và luồng cập nhật. Báo cáo có số đo và lỗi còn mở trước khi phát hành. |

Đo Android trên một máy ARM64 cấu hình thấp và một máy phổ thông. Ghi cold start đến danh sách, p95 chuyển chat và frame trễ khi cuộn, PSS mở và chạy nền, bộ nhớ đĩa/cache, CPU và mạng khi chờ. So với v17 trên cùng thiết bị và kịch bản. Mốc dự kiến là p95 chuyển chat đã cache dưới 300 ms, không mất hàng đang đọc khi ảnh về, và PSS/CPU nền tránh tăng quá 10% so với v17. Chốt lại ngưỡng theo đường cơ sở đo được ở A0 và ghi rõ lý do khi cần điều chỉnh.
