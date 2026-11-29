# Giới hạn tài nguyên GIF và điều tra CPU Windows

Ngày: 2026-11-29. Dữ liệu thử tổng hợp, không có tài khoản Zalo thật; chưa phát hành EXE/APK.

## Thay đổi GIF

Lõi Rust dùng chung kiểm tra cấu trúc toàn tệp trước bước giải mã: tối đa 8 MiB nén, canvas 4 triệu điểm ảnh, 300 frame và 64 triệu điểm ảnh toàn canvas cộng dồn. Có giới hạn số block/sub-block; từ chối tệp cắt cụt, dữ liệu thừa sau trailer, khung vượt canvas, bảng màu thiếu và các phần mở rộng không hỗ trợ. Đây là chính sách tài nguyên cục bộ; không phải hạn mức Zalo. Bộ quét không giải nén LZW và không thay thế codec Android/Windows.

Windows áp dụng lúc nhập thư viện cá nhân, trước giải mã/xuất bản tệp. Android áp dụng cho nhập, preview và tạo bản sao gửi; JNI preview kiểm tra độ dài trước khi copy sang Rust. Tệp đã lưu không bị xóa/sửa. Windows chưa kiểm tra đầy đủ mọi đường preview/gửi từ kho cũ; GIF và metadata vẫn chưa mã hóa trên Android.

## Bằng chứng test

| Phạm vi | Kết quả |
| --- | --- |
| Core | 3 unit + 8 integration functions đạt; một hàm kiểm tra 1.024 vị trí frame, một hàm từ chối toàn bộ 3.551 prefix bị cắt của GIF 48×48 |
| Windows | Test mới trước sửa thất bại: `301-frame GIF was accepted`; sau sửa toàn bộ 387 test hoạt động đạt, 2 test có sẵn bị bỏ qua |
| Shared auth/protocol | 87 test đạt, gồm 7 hợp đồng ảnh/39 POST localhost tổng hợp |
| Native host | 3 test đạt |
| Android Java | 30 test mỗi biến thể đạt trên clean build cuối |
| Android ABI | ARM64 và x86_64 build release thành công; ARM64 chưa chạy trên thiết bị |
| JNI trên giả lập | Cả hai APK cuối đạt probe: valid/truncated/301-frame/oversize; logged-out owner không đổi, không gọi confirm send |
| Event-loop Windows | Test trực tiếp actual wrapper với event loop thật, không tạo app window: bản vá đạt; bản sao trước vá có định danh riêng thất bại đúng `left: Poll / right: Wait` |

Các ca core còn kiểm tra chính xác biên 300/301 frame và 64 triệu điểm ảnh, tính cả canvas khi frame chỉ cập nhật một điểm, GCE/comment/application, bảng màu cục bộ, reserved bits, header LZW và số block/sub-block. Đây là số kịch bản trong 8 hàm test, không gọi chúng là hàng nghìn hàm độc lập. Fixture ledger cũ dùng byte đệm sau trailer bị từ chối; đã thay bằng comment sub-block hợp lệ để giữ test đúng 8 MiB, không nới parser.

Test event-loop gọi check_redraw_requests thực tế qua adapter NoWindow. Assert lịch rỗng phải xóa Poll thừa, lịch tương lai vẫn WaitUntil đúng hạn, và request đã tiêu thụ cho cửa sổ không tồn tại phải về Wait. Cargo không cho test dependency từ package app nên dùng manifest riêng; offline ban đầu thiếu metadata ron, đã tải metadata/phụ thuộc cho test riêng. Winit/egui/egui-winit/glutin của test khớp0.30.13/0.29.1/0.29.1/0.32.3 của app; các phụ thuộc test khác có thể khác và không đổi lock app. Lần đầu hai bản cùng tên/phiên bản dùng chung target cho kết quả đối chứng không đáng tin (đều pass); không dùng làm bằng chứng trước/sau. Đã đổi package và tên test của bản sao trước vá thành định danh riêng: đúng một test chạy và thất bại ở assertion Poll/Wait; bản vendor đã vá chạy lại đúng một test và đạt. Không sửa registry source.

Clippy production core và integration target mới đạt với warnings denied. `--all-targets` vẫn báo lỗi có sẵn items-after-test-module trong lib.rs; chưa coi toàn repo sạch lint. Cảnh báo unused_mut có sẵn, deprecated Android/Gradle và không strip native library vẫn tồn tại.

## Thử Android cuối

Giả lập riêng `ctdozlite_test`, Android 16/API36, x86_64, 320×640; chỉ emulator-5554. Hai tệp cũ trong kho trước/sau nhập lỗi giữ nguyên. Chọn `zalite-test-301-frames.gif` tổng hợp 4.535 byte qua DocumentsUI: từ chối, không thêm tệp. Lần thử đầu phát hiện thông báo bị khuất dưới trang dài; bản cuối dùng hộp thông báo có bảo vệ chụp và hủy theo lifecycle. Sau clean build/cài lại cả hai flavor, probe lại đạt, lỗi hiện rõ, danh sách vẫn 2 tệp và GIF 48×48 hợp lệ vẫn giải mã/hiển thị.

![Từ chối GIF vượt ngân sách](assets/android-v15-gif-budget-error.png)
![GIF hợp lệ vẫn hiển thị](assets/android-v15-valid-gif-preview.png)

Một lần dump UI lúc trình chọn tệp chưa sẵn sàng trả null; đã đọc lại từ đường dẫn mới thành công, không dùng cây UI cũ làm bằng chứng. Mẫu bộ nhớ bản cuối tại preview hợp lệ: PSS45.343/RSS174.916 KiB, swap0; files/cache/no_backup32/8/24 KiB theo du -sk. [JSON Android](metrics/android-v15-gif-budget.json) ghi kích thước/hash cuối. Không có CPU Android hoặc byte mạng mới trong mốc này; không dùng mẫu này so sánh tối ưu với mốc trước vì workload khác.

## CPU Windows phát hiện khi nghiệm thu

EXE sau vá GIF nhưng trước vá event-loop: 83.039.127 byte, SHA-256 `1DA0878F94E8D6CC1C54EA8966C749B9926FFD220BD073C09468DD48DD5100B8`. Dữ liệu riêng trống, proxy localhost:9, không có Session thật. Đã mở và quan sát màn hình đăng nhập; người dùng bấm Esc dừng Computer Use trước thao tác tiếp theo. Không có thao tác chuột/bàn phím nào sau đó và không lưu ảnh cửa sổ khác.

[Mẫu đầu](metrics/windows-gif-budget-smoke.json) ghi96,39% một core trong20,020 giây; mẫu lại cùng PID8836 ghi97,06%, CPU tập trung ở một luồng. Lấy12 mẫu địa chỉ lệnh của đúng tiến trình thử, resolve bằng symbol EXE: chủ yếu winit call_new_events/run_on_demand/dispatch_peeked_messages và std::time::Instant; không thấy GIF decoder trong các mẫu này. Lấy mẫu ngắn không phải full stack profile. PID8836 được đối chiếu đường dẫn/thời điểm rồi dừng.

Đọc eframe0.29.1 cho thấy check_redraw_requests đặt ControlFlow::Poll và không khôi phục Wait khi hết lịch vẽ. [Upstream issue8326](https://github.com/emilk/egui/issues/8326) và [mã chính thức hiện tại](https://github.com/emilk/egui/blob/main/crates/eframe/src/native/run.rs) giải thích và sửa cùng cơ chế. Repo lưu bản sao eframe0.29.1 kèm giấy phép/tag, chỉ backport phần chọn sleeping control flow; Cargo.lock chỉ đổi nguồn eframe sang path. Đối chiếu src/data với registry xác nhận chỉ src/native/run.rs thay đổi. Không sửa cache Cargo, không nâng hàng loạt thư viện.

[Lần mở mới không điều khiển UI](metrics/windows-event-loop-before.json) của EXE trước vá chỉ0,156% trong20,014 giây; [luồng mở lần hai](metrics/windows-event-loop-before-restore.json) là10,69% trong20,017 giây, tiến trình thứ hai thoát0. Những số này chứng minh lỗi phụ thuộc trạng thái; không gộp chúng thành một baseline hoặc khẳng định mọi lần mở app đều dùng97%.

[Mẫu sau vá cùng luồng mở lần hai](metrics/windows-event-loop-after-restore.json) ghi0,616% một core trong20,282 giây, working set99.655.680/private47.013.888 byte, dữ liệu thử77.824 byte. Tiến trình thứ hai thoát0. Cùng dữ liệu mới/proxy localhost/quy trình chờ như before-restore; giảm từ10,69% xuống0,62% trong hai mẫu ngắn trên cùng máy. Không dùng mẫu97% sau Computer Use làm baseline trực tiếp cho mẫu0,62% không có Computer Use. Các lượt build khác trên máy có thể ảnh hưởng lịch chạy; không tuyên bố benchmark đầy đủ hoặc nhẹ hơn Zalo.

Artifact được đo ở lượt after-restore: EXE83.035.809 byte, SHA-256 `54A2D900A7E6B82A74D76A06AC45CDB77287C882C69466D6F79C493894AC94B4`. Sau khi thêm module test, release đã build lại từ cây mã cuối thành công. [Mẫu cuối](metrics/windows-event-loop-final.json):83.035.830byte, SHA-256 `E134E240218B2EE32FF27EE5BAC98B6D5F4E8E7B458E972098A73E200E6029BC`; CPU2,263% một core/20,020giây, working set99.340.288/private46.911.488byte, dữ liệu riêng77.824byte. Second launch thoát0, PID12420 được dừng sau đo. Hai mẫu bản vá0,62–2,26% cho thấy có dao động, không chọn riêng mẫu thấp để báo cáo.

| Bản cuối, chỉ giữ cục bộ | Byte | SHA-256 |
| --- | ---: | --- |
| `../ctdozlite-ui-target/release/ctdozlite.exe` | 83035830 | `E134E240218B2EE32FF27EE5BAC98B6D5F4E8E7B458E972098A73E200E6029BC` |
| `android/app/build/outputs/apk/fork/debug/app-fork-debug.apk` | 15066917 | `6FA790ACE126E4A4D37E677FA6946150516EA5483CBC3182EEA891FD8D21B62F` |
| `android/app/build/outputs/apk/internal/debug/app-internal-debug.apk` | 15066925 | `EB75A1012C0BC66656D35F8D965E59C56959F9DB2CD823D68BB7DE5D4D219BCF` |

Các phép đo sau khi dừng Computer Use đều chỉ launch/đọc số đo/dừng tiến trình thử qua công cụ lệnh, không điều khiển chuột/bàn phím. Không còn tiến trình ctdozlite.exe thử sau lượt cuối. Runtime gate thao tác chuột/đóng/thu nhỏ/phóng to sau bản vá vẫn cần kiểm tra khi người dùng cho tiếp tục điều khiển giao diện. Không coi mọi gate đã qua chỉ vì test thư viện xanh. Xem [bảng tính năng hiện tại](../FEATURE_STATUS_2026-11-29.md) để phân biệt các luồng cục bộ, chưa hoàn thành và quyền máy chủ.

## Cổng còn mở

Review mã độc lập, mọi codec/LZW lỗi, tương tác Windows sau dừng Computer Use, legacy GIF preview/send Windows, hành vi OEM/điện thoại thật, live Zalo login/upload/nhận hoạt ảnh, mã hóa GIF/metadata, outbox bền vững, thư mục/WebP/sticker pack và các cổng ký/phát hành vẫn chưa hoàn tất. Không có tài khoản thật, QR scan, gửi Zalo thật hoặc phát hành bộ cài/APK trong mốc này.
