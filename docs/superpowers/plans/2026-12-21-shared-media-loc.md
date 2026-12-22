# Kế hoạch 2 · Lộc thống nhất cách mở ảnh, tệp, ghi âm và liên kết

> **Giao Lộc** · Dùng `superpowers:executing-plans` từng cụm sau [kế hoạch video](2026-12-21-native-video.md). Không khởi chạy agent khác. Chỉ một người sửa, sau đó mới kiểm tra và bàn giao.

**Mục tiêu** · Bấm cùng một tin từ chat, Kho, Cloud hoặc menu phải tìm đúng nội dung, đúng người và cùng bản đã tải. Video, ảnh và tài liệu hỗ trợ xem trong ZaLite. **Chủ máy đã chọn giữ cách mở link web thông thường hiện tại.**

**Kiến trúc** · Dùng một hàm phân loại thuần túy cho thao tác mở. UI giữ mã tin ở các điểm bấm và tra lại nguồn hiện hành. Tái sử dụng trình xem, lệnh worker, SQLite, bộ nhớ đệm và hàng đợi sẵn có. Không tạo thêm kho lịch sử hoặc trình duyệt nhúng.

**Công nghệ** · Rust, egui/eframe, Tokio, SQLite, FFmpeg. Không thêm phụ thuộc trong phương án này.

**Đặc tả** · [Bảng đối chiếu M1–M6](../../specs/zalo-pc-behavior/2026-12-21-shared-media.md) · [PROJECT_STATE](../../../PROJECT_STATE.md) · [Kế hoạch đo R0–R5](2026-12-21-zalite-rush-hour.md).

## Ràng buộc chung

- Đọc `.agents/WORKLOG.md`, `AGENTS.md`, các chuẩn liên quan và báo cáo video mới nhất. Kiểm tra đường gọi đang có trước khi bổ sung. Không sửa chồng lên lượt V1–V4. Nếu chưa có lượt thử thật, tiếp tục phần độc lập và đánh dấu riêng ca chưa nghiệm thu.
- Giữ mọi vùng LOCKED, đặc biệt UI, PIN, phiên, giao thức, schema, ngưỡng RAM và giải mã. Không tự gọi, nhắn, đăng nhập, đổi phiên, xuất bản hoặc gửi dữ liệu ra ngoài. Không tải trước trang web từ tin đến. Không dùng cookie Zalo cho trang ngoài.
- Tận dụng `MediaKey`, `attachment_key` và `PendingImages` theo công dụng hiện có. Dùng chung quyết định mở và trạng thái tác vụ. Tách ảnh xem trước, bản HD, bản gốc, bản lưu của người dùng và trạng thái từng phiên. Không dùng chung tệp giữa tài khoản.
- Sau từng cụm, chạy lại các ca cụ thể, `cargo check --locked --offline --message-format=short`, `cargo clippy --locked --offline --all-targets --message-format=short` và `git diff --check`. Ghi kết quả, số test được chọn và lưu diff riêng so với mốc trước cụm. Nếu có lỗi cũ tái phát, thu hẹp hoặc hoàn tác riêng diff gây lỗi.

## Năm trường hợp cần rà kỹ

1. M1 · Số tin không đổi nhưng URL, nội dung hoặc trạng thái thu hồi đã đổi. Kho không được giữ bản cũ.
2. M2 · Ảnh hết hạn, ảnh kèm chữ, ảnh kèm link và ảnh trùng giữa nhiều nhóm. Không nhảy trình duyệt, nhận nhầm bình chọn hoặc sai người gửi.
3. M3 · Bấm tải hai nơi trước khi tác vụ đầu hoàn tất. Chỉ một tải gốc cho cùng tệp và cùng đích. Tệp người dùng đã lưu không mất khi xóa cache.
4. M4–M5 · Ghi âm có nhãn tệp hoặc hai người trùng tên. Phải chọn đúng loại nội dung và đúng người. Link web ngoài vẫn hoạt động.
5. M6 · Kho nạp muộn hoặc ảnh bìa đổi tỷ lệ khi đang đọc tin cũ. Giữ nguyên điểm đọc, không kéo về cuối.

---

## Quy tắc khi bấm

| Loại đã xác định | Mở mặc định | Thao tác khác giữ lại |
|---|---|---|
| Video đính kèm Zalo | `open_video` từ kế hoạch 1, cả khi không có ảnh bìa | Lưu tệp theo đúng nguồn phát, tạm dừng, tua, âm lượng |
| Ảnh | Cùng `ImageViewerModal`, hiện bản xem trước rồi nâng lên HD | Sao chép, lưu, phóng to, nút chủ động mở ngoài |
| Tài liệu hỗ trợ | Dùng trình xem nội dung sẵn có khi chọn xem, kể cả từ Kho | Tải bản gốc và mở thư mục qua thao tác hiện có. Không tự chạy tệp |
| Tệp không hỗ trợ xem | Giữ luồng tải hiện tại | Mở thư mục chứa tệp. Không đưa tệp vào trình phát hoặc mở trình duyệt |
| Ghi âm | Dùng `StartVoicePlayback` cho thao tác phát | Giữ thao tác lưu nếu có, không thêm tab mới |
| Sticker, GIF, danh thiếp, bình chọn | Giữ bộ xử lý chuyên biệt và các giới hạn hiện hành | Caption hoặc URL phụ không đổi loại chính |
| Số điện thoại, UID, tên người dùng, lời mời nhóm Zalo | Dùng hành động trong ứng dụng đã hỗ trợ | Không tự tham gia, gọi hoặc nhắn |
| OA, mã QR hồ sơ chưa hỗ trợ nội bộ, trang web thông thường | Giữ quy tắc hiện có, chỉ mở khi người dùng bấm | Không tự tải preview. Không chặn link web trỏ trang có video hoặc link dán dạng văn bản chỉ vì có đuôi `.mp4` |

### M1 · Một quyết định mở dựa trên tin hiện tại

**Tệp** · [workspace.rs](../../../src/gui/workspace.rs#L68), [messages.rs](../../../src/gui/messages.rs#L2804), [gui.rs](../../../src/gui.rs#L1215), [history_pages.rs](../../../src/gui/history_pages.rs#L300). Nguy cơ ảnh hưởng lọc, thứ tự Kho, trang cũ và cập nhật cùng ID.

- [ ] Trong `gui::workspace::native_open_tests` thêm `media_route_same_message_from_bubble_drawer_and_menu` và `media_route_revalidates_changed_or_recalled_row`. Tạo hai nhóm có cùng mã tin, thay URL rồi thu hồi mà giữ nguyên số hàng. Thay tài khoản, tải trang, lọc danh sách và thử bấm mục cũ. Chạy `cargo test --locked --offline --lib media_route_`.
- [ ] Tại `messages.rs` thêm hàm nội bộ `classify_open_target(msg: &ChatMessage) -> OpenTarget`, với các biến thể `Unavailable, Dedicated, Video, Photo, Voice, Document, File, Link`. Tái sử dụng `MessageKind` và các hàm nhận dạng cũ. Loại xóa/thu hồi trước, ưu tiên loại có cấu trúc, giữ hành động chuyên biệt, dùng dấu hiệu tương thích cho bản cũ sau cùng. Không dựa vào caption đơn lẻ để biến tin chữ thành media.
- [ ] Tại `workspace.rs` dùng `active_archive_message(&self, thread_id: &str, message_id: &str) -> Option<&ChatMessage>` cho thao tác có mã tin. Kiểm tra đăng nhập, phiên, nhóm được chọn, quyền xem và tình trạng tin. Chuyển cả video V1 sang gọi phần tra cứu này nếu tương đương. Không lấy URL cũ từ ô Kho để thay tin đã biến mất. Không làm mất link chữ hợp lệ thiếu ID ổn định. Với mục không xác định được chủ sở hữu, chờ dữ liệu đúng hoặc báo không khả dụng.
- [ ] Để `SharedArchive` giữ định danh tin nguồn cho cả ba tab. Kiểm tra các điểm xóa cache hiện có trước khi thêm xử lý tại điểm thay đổi tin và nạp trang. Chỉ vô hiệu hóa khi dữ liệu liên quan thay đổi. Không duyệt lại tất cả tin mỗi frame. Kiểm `assert_eq!(bubble_target, archive_target)`, `assert_eq!(stale_actions, 0)` và không dựng lại Kho trong các frame đứng yên. Lưu diff M1.
- [ ] Kiểm lại PC-02 và PC-04 với 1.000 tin, 52 mục media, có và không bật Kho, cửa sổ hẹp. Giữ số lượng, thứ tự, bộ lọc và chú thích có dấu, emoji. Chỉ yêu cầu ảnh nhỏ trong vùng nhìn thấy. Đếm số yêu cầu phát sinh khi cuộn so với khi đứng yên. Thêm kết quả vào biên bản M1.

### M2 · Ảnh, ảnh HD và ảnh lỗi

**Tệp** · [messages.rs](../../../src/gui/messages.rs#L3240), [workspace.rs](../../../src/gui/workspace.rs#L2645), [media_cache.rs](../../../src/gui/media_cache.rs#L66), [modals.rs](../../../src/gui/modals.rs#L7506). Giữ ảnh đại diện, nhãn dán, quyền chat ẩn và ảnh thật người dùng đã lưu.

- [ ] Thêm `shared_photo_same_identity_and_metadata` và `shared_photo_expired_never_opens_browser` ở `native_open_tests`. Bấm cùng ảnh từ ba nơi, thử bản 1×1, nguồn gốc lỗi, ảnh thu nhỏ hợp lệ, URL đổi, ảnh HD về muộn sau khi đổi nhóm. Chạy `cargo test --locked --offline --lib shared_photo_`.
- [ ] Dùng chung `ZaloGuiApp::open_message_photo(&mut self, thread_id: &str, message_id: &str)` cho ảnh đính kèm. Từ tin hiện hành lấy cùng người gửi, giờ, tên, URL chính và dự phòng. Tái sử dụng `photo_primary_url`, `photo_fallback_url`, `request_hd_texture` và phục hồi có giới hạn đã có. Không chuyển ảnh hết hạn sang web. Giữ nút mở ngoài chủ động, sửa lời gợi ý cũ nếu sai hành vi. Không đổi luồng ảnh đại diện hoặc danh thiếp.
- [ ] Kiểm `assert_eq!(implicit_browser_opens, 0)` và `assert_eq!(concurrent_original_requests, 1)` khi mở cùng ảnh từ hai nơi. Xác minh tối đa một lần phục hồi tự động cho cùng lỗi và nguồn trong lượt xem, không thử lại mỗi lần vẽ. Thử 10–20 ảnh đến chậm, đóng rồi đổi tài khoản. Chạy lại `shared_photo_` và `cargo test --locked --offline --lib media_cache::`. Lưu diff M2.

### M3 · Cùng khóa cho xem, tải và tìm tệp

**Tệp** · [doc_preview_ui.rs](../../../src/gui/doc_preview_ui.rs#L35), [doc_preview.rs](../../../src/doc_preview.rs#L14), [workspace.rs](../../../src/gui/workspace.rs#L2704), [messages.rs](../../../src/gui/messages.rs#L5123). Rủi ro mất đường dẫn tệp cũ hoặc mở tệp khác trùng tên.

- [ ] Thêm `shared_file_key_deduplicates_both_views` và `shared_file_preview_download_and_reveal_are_distinct` trong `doc_preview_ui.rs`. Chạy `cargo test --locked --offline --lib shared_file_`. Thử bấm tải ở Kho rồi trong chat khi tệp còn đang tải, cùng mã nhưng đổi tài khoản, tệp đã di chuyển và tên trùng.
- [ ] Dùng `attachment_key(account: &str, thread: &str, message: &str, url: &str) -> String` ở mọi nơi. Không dùng mỗi `mid` của Kho. Dữ liệu đường dẫn cũ theo mã trần chỉ tái dùng nếu chứng minh đúng chủ sở hữu và tin. Không tự gán giữa các phiên. Không thay schema. Khi xem tệp hỗ trợ ở Kho, đi qua `open_doc_preview`, giữ thao tác tải và hiện thư mục bằng điều khiển sẵn có. Giữ giới hạn xem 10 MiB và 20.000 ký tự.
- [ ] Nếu xem và lưu chồng nhau, chỉ tận dụng dữ liệu hoàn chỉnh của cùng bản gốc khi đủ quyền và đúng hạn mức. Không dùng text đã trích làm bản tải. Kiểm `assert_eq!(chat_key, drawer_key)`, `assert_ne!(other_account_key, chat_key)`, `assert_eq!(download_jobs, 1)`. Thử PDF, DOCX, TXT, ZIP, lưu video qua menu. Chạy lại `shared_file_` và `cargo test --locked --offline --lib doc_preview`. Lưu diff M3.

### M4 · Ghi âm và nội dung chuyên biệt

**Tệp** · [messages.rs](../../../src/gui/messages.rs#L2788), [workspace.rs](../../../src/gui/workspace.rs#L4948), [worker.rs](../../../src/gui/worker.rs#L1331). Tránh phát nhầm ghi âm và mất tương tác bình chọn.

- [ ] Thêm `shared_voice_excluded_from_generic_file_open` và `shared_voice_preserves_special_cards`. Kiểm loại thoại thật có tiền tố tệp, chữ thường chỉ chứa tiền tố thoại, GIF, sticker, danh thiếp, ảnh có chữ và bình chọn có URL. Chạy `cargo test --locked --offline --lib shared_voice_`.
- [ ] Giữ lệnh riêng cho ghi âm, tách phát với lưu. Nếu Kho đang liệt kê ghi âm, dùng đúng trình phát cho thao tác nghe. Không tự thêm loại vào Kho. Ngăn nhầm với các nhánh file, video hoặc link. Xác nhận `assert_eq!(voice_starts, 1)` và `assert_eq!(video_starts + browser_opens, 0)` cho ghi âm. Kiểm lại `cargo test --locked --offline --lib group_polls` và `shared_voice_`. Lưu diff M4.

### M5 · Liên kết đúng người, đúng ứng dụng

**Tệp** · [zalo_link.rs](../../../src/zalo_link.rs#L57), [messages.rs](../../../src/gui/messages.rs#L2914), [workspace.rs](../../../src/gui/workspace.rs#L6428). Tách link chat khỏi URL trợ giúp, cập nhật và liên kết Markdown của màn hình khác.

- [ ] Thêm `shared_link_matrix_agrees_for_bubble_text_and_drawer` và `shared_link_duplicate_display_name_requires_lookup`. Chạy `cargo test --locked --offline --lib shared_link_`. So hành động đã phân loại, dùng bộ thu giả thay trình duyệt cho test. Thử hai người trùng tên, link nhóm, số điện thoại, UID, username, OA, QR hồ sơ, link web ngoài, URL chữ chứa đuôi video và URL sai định dạng.
- [ ] Dùng lại `classify_zalo_link(url: &str) -> Option<ZaloLinkKind>` rồi điều phối một lần qua `open_zalo_link_in_app` cho loại nội bộ. Không mở chat dựa vào tiêu đề trùng tên. Tra cứu bằng username khi chưa có định danh chắc chắn. Với web thường giữ nguyên mở ngoài khi bấm, không tự mở hay tải trước. Tránh vừa gửi lệnh ở nhánh render vừa gửi ở workspace.
- [ ] Kiểm `assert_eq!(lookup_count, 1)` với tên trùng, `assert_eq!(wrong_thread_opens, 0)`, `assert_eq!(external_web_opens_after_click, 1)` và 0 yêu cầu khi chỉ hiển thị. Chạy lại `shared_link_`, `bare_link_renders_compact_card_with_zero_external_http_fetches` và `zalo_link_click_routes_phone_and_uid_in_app_and_not_bare_zaloapp`. Lưu diff M5.

### M6 · Khung chat không dịch khi ảnh bìa và link về muộn

**Tệp** · [messages.rs](../../../src/gui/messages.rs#L2714) và [switch_qa.rs](../../../src/gui/switch_qa.rs). Không ép người đang đọc về cuối.

- [ ] Rà `target/hai-win21/b2-test.patch` đối chiếu `b2-red.log`. Nếu ca chưa có, đưa riêng `video_and_link_keep_next_row_position` vào `timeline_content_regressions`. Chạy `cargo test --locked --offline --lib video_and_link_keep_next_row_position`. Giữ 20 tình huống với bề rộng 173 và 300 điểm, ảnh thiếu, dọc, ngang, 1×1.
- [ ] Dùng cùng kích thước đặt trước cho đoạn đo và vẽ, lấy tỷ lệ từ metadata ổn định hoặc khung mặc định. Chỉ thay phần ảnh trong khung khi texture đến. Giữ tỷ lệ hình và giao diện hiện có. Xác minh `assert!((y_after - y_before).abs() <= 0.1)` với vị trí đầu hàng kế tiếp trong bài thử. Chạy lại ca trên, `delayed_photo_texture_keeps_the_next_row_at_the_same_y` và `cargo test --locked --offline --lib switch_qa`. Lưu diff M6.

## Nghiệm thu Release

- [ ] Tại TIN dùng `cargo test --locked --offline --lib` rồi `cargo test --locked --offline --test message_identity_integration --test data_directory_cli`, `cargo check --locked --offline --features ui-preview` và các kiểm tra chung. Đối chiếu với mốc Win21, ghi rõ ca bỏ qua và cảnh báo cũ `build.rs:132`. Kiểm lại nhóm gửi nhanh, Cloud, bình chọn, đồng bộ, khóa và lỗi gọi nhóm. Không gọi thật.
- [ ] Build `cargo build --locked --offline --release --bin ctdozlite` từng đợt. Giữ riêng `target/ZaLite-0.3.10-native-video/zalite.exe` sau V4 và `target/ZaLite-0.3.10-shared-media/zalite.exe` sau M6. Kiểm x64, phiên bản, mã băm, chạy đúng PID và so với Win21. Không ghi đè bản cũ.
- [ ] Chủ máy thao tác trên cùng hồ sơ đã đăng nhập. Bấm cùng một video từ chat rồi Kho, đảo thứ tự ở lượt sau. Thử lần đầu, lần hai, khởi động lại, kéo tua, mất mạng với tệp đã tải và đổi nhóm khi đang chờ. Ghi đúng nguồn mở, số lượt tải, giây đến khung đầu, đồng hồ có chạy, có âm thanh nếu clip có tiếng, có mở ngoài, lỗi hiển thị. Clip hợp lệ đã có bản gốc đúng và còn quyền xem phải dùng lại được. Không ghi nội dung hoặc URL.
- [ ] Kiểm thao tác ảnh, tệp, ghi âm và link theo bảng. Mở Kho khi đang cuộn, đổi ba nhóm 30 lần, đợt 10–20 ảnh, đo CPU, WS, PWS, PB trước/sau và sau 120 giây theo R0–R5. Không dùng RAM khi nghỉ để kết luận RAM đang phát. Theo dõi riêng FFmpeg và GPU nếu có dữ liệu.
- [ ] Ghi kết quả từng mã vào `docs/verification/windows-shared-media.md`, cập nhật `PROJECT_STATE.md` và `.agents/WORKLOG.md`. Chỉ chốt khi có bằng chứng đúng loại. Chưa có hồ sơ thật thì để mở ca liên quan. Không tự push hay phát hành.

## Phiên PC được đánh giá riêng

Nếu sau V1–V4 video vẫn lỗi, đối chiếu nguồn đã chọn, kết quả tải, quyền truy cập, cache và bước giải mã trước. Nếu cả hai nơi đều phát tệp cục bộ tốt nhưng cùng bị từ chối khi tải, ghi nhóm lỗi và thời điểm bằng số liệu đã loại thông tin riêng tư. So sánh hành vi quan sát được với Zalo PC trên cùng loại nội dung trong một đợt riêng. Không suy loại phiên từ giao diện, tên hàm, một mã lỗi hoặc mức RAM. Giữ nguyên QR và dữ liệu phiên trong hai kế hoạch này.
