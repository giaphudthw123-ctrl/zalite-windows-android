# Kế hoạch 1 · Phát video Zalo trong ZaLite từ chat và Kho

> **Giao Lộc** · Dùng `superpowers:executing-plans` tuần tự. Chỉ một người sửa trong TIN. Không mở agent khác. Đánh dấu mỗi bước sau khi có bằng chứng.

**Mục tiêu** · Một video xem được ở cả hai nơi, có khung hình đầu, tua và phát tiếp được. Nếu thất bại, giữ người dùng trong ZaLite và nói rõ đang vướng ở bước nào.

**Kiến trúc** · egui chuyển mã tin cho `prepare_video`. Worker lấy đúng nguồn, kiểm tra bộ đệm, tải có giới hạn rồi chuyển tệp cục bộ cho trình phát. Kết quả thuộc riêng lần mở đang hoạt động.

**Công nghệ** · Rust, egui/eframe, Tokio, SQLite và FFmpeg hiện có trên Windows x64.

**Đặc tả** · [V1–V4 và đối chiếu Zalux-R](../../specs/zalo-pc-behavior/2026-12-21-shared-media.md) · [Trạng thái khóa](../../../PROJECT_STATE.md) · [Bản đối chứng](../../verification/2026-12-21-win21-safe.md).

## Ràng buộc chung

- Chủ máy yêu cầu lập kế hoạch trước. Các ô bên dưới là việc của lượt triển khai sau khi bàn giao. Giữ phiên QR hiện tại, UI, phím tắt, âm lượng, nút tải và các link web thường.
- Đọc nhật ký cuối trong `.agents/WORKLOG.md` và các chuẩn liên quan trước khi sửa. Không ghép đợt này với gọi nhóm, thay đăng nhập, sửa layout hoặc cập nhật giao thức. Giữ bản Win21 Safe và các bản vá cục bộ. Không chép đè từ `target/hai-win21/media-tree` hay `b2-before`.
- Worker thực hiện mạng, tệp, SQLite và giải mã. Không lấy URL bất kỳ trong chú thích làm nguồn video. Giữ [phân quyền máy chủ](../../../src/session.rs#L22) và [hạn mức hiện có](../../../src/media_resources.rs#L13). Với CDN chỉ được phép tải không xác thực, dùng đúng client không cookie và không chuyển hướng. Không ghi URL, tên, ID hoặc dữ liệu tài khoản vào log.
- Chỉ thay đổi hành vi ngoài vùng LOCKED. Nếu nguyên nhân buộc phải sửa logic đã khóa, ghi bằng chứng và tách việc đó để chủ máy quyết định. Các cụm độc lập vẫn tiếp tục.

## Năm tình huống dễ sót

1. V1 · Chat và Kho trỏ cùng mã tin, hai nhóm cũng có thể trùng mã. Không bật trình duyệt hoặc phát video nhóm trước.
2. V2 · Ảnh bìa hợp lệ, nguồn phát không đuôi, hoặc tin cũ nạp từ SQLite thiếu dữ liệu. Phân biệt ảnh bìa với video.
3. V3 · HTTP thành công nhưng trả trang lỗi, ảnh, tệp rỗng hoặc tệp đã hỏng. Không nhận đây là video đã tải xong.
4. V3 · Thiếu FFmpeg, lỗi sinh luồng hoặc bộ giải mã không cho khung đầu. Không báo đang phát hay phát xong giả.
5. V4 · Người dùng tua, đóng, mở lại cùng clip, thu hồi tin hoặc đổi tài khoản khi dữ liệu về muộn. Không để thao tác cũ can thiệp lần mở mới.

---

## Chuẩn bị mốc so sánh

- [ ] Xác nhận không ai khác đang sửa các tệp đích. Ghi nhánh, HEAD, `git status --short` và SHA-256 bản chạy. Lưu bản sao riêng những tệp sẽ chạm, kể cả tệp chưa theo dõi. Đối chiếu từng tệp với mốc trước sửa, giữ nguyên phần việc khác. Bản Win21 Safe và cây hiện tại khác nhau.
- [ ] Nếu dùng bộ công cụ của máy này, nạp `. ./target/win-tools/env.ps1` từ gốc TIN. Dùng thư mục build riêng, tránh lấy nhầm test đã biên dịch. Đảm bảo mỗi lệnh lọc có ít nhất một test thực sự chạy. Dùng SQLite trong bộ nhớ, thư mục tạm riêng và dữ liệu tự tạo. Không đọc lịch sử thật trong test tự động.
- [ ] Trước mỗi cụm, ghi phạm vi ảnh hưởng và chạy ca tái hiện. Nếu phần dở đã đúng, giữ lại và chỉ bổ sung kiểm chứng. Mỗi cụm kết thúc bằng `cargo check --locked --offline --message-format=short`, `cargo clippy --locked --offline --all-targets --message-format=short`, `git diff --check` và lưu diff riêng có thể kiểm tra đảo ngược. Không đưa mọi thay đổi của TIN vào chung một bản vá.

### V1 · Kiểm chứng đường bấm đã sửa dở

**Tệp** · [workspace.rs](../../../src/gui/workspace.rs#L145), [messages.rs](../../../src/gui/messages.rs#L3625), [gui.rs](../../../src/gui.rs#L3958). Thêm test ở `gui::workspace::native_open_tests`. Có nguy cơ làm sai thao tác bấm, mất quyền truy cập chat ẩn hoặc phát nhầm nhóm.

- [ ] Chạy `cargo test --locked --offline --lib drawer_and_chat_keep_video_identity_without_a_poster`. Đây là test gọi hàm chuẩn bị trực tiếp. Thêm `video_clicks_use_native_player_in_both_views` để bấm bằng sự kiện egui thật vào bong bóng và ô Kho. Ghi nhận ý định gửi lệnh qua bộ thu thử, không chạy trình duyệt thật hoặc ghi vào biến toàn cục dùng chung.
- [ ] Mỗi lần mở clip hợp lệ phải có `assert_eq!(browser_opens, 0)` và `assert_eq!(video_starts, 1)`. So cùng tài khoản, hội thoại, tin, URL, thời lượng và nguồn ảnh bìa. Lần mở mới sau khi đóng phải có generation khác. Lặp với ảnh bìa trống và hai nhóm trùng mã. Với tin đã thu hồi hoặc chat ẩn khóa, cả hai số phải bằng 0.
- [ ] Chạy `cargo test --locked --offline --lib native_open_tests`. Nếu còn đường đi tắt, giữ `ZaloGuiApp::prepare_video(&mut self, thread_id: &str, message_id: &str) -> Option<WorkerCmd>` và `open_video(&mut self, thread: &str, message: &str)` làm lối vào chung. Kho chỉ chuyển định danh. Khi không có nguồn hợp lệ, dùng thông báo hiện có, không chuyển URL sang trình duyệt.
- [ ] Chạy lại hai ca. Khi bấm liên tiếp lúc đang chờ cùng một clip, không tạo thêm lượt tải bản gốc. Hoàn tất kiểm tra chung và lưu diff V1.

### V2 · Tách ảnh bìa, nguồn phát và dữ liệu sau khi mở lại

**Tệp** · [chat.rs](../../../src/chat.rs#L6363) và test ở [store.rs](../../../src/store.rs#L650). Chỉ sửa ánh xạ ngoài schema khi có ca lỗi. Nguy cơ nhầm ảnh, GIF, file, bình chọn hoặc làm mất thông tin khi nạp lại.

- [ ] Chạy `cargo test --locked --offline --lib parse_chat_video`. So với ca thất bại `v1-red.log`. Thêm `video_source_survives_store_reload` cho cùng một tin qua nhận trực tiếp, cache khởi động, SQLite, nạp trang và đồng bộ trả trùng. So `video_message_url` trước và sau, giữ query có sẵn và đúng ảnh bìa.
- [ ] Bổ sung `video_source_rejects_poster_only_and_untrusted_input`. Thử URL không đuôi trên CDN hợp lệ, trường lồng trong chuỗi JSON, tên tệp chữ hoa, poster trùng URL, chỉ có ảnh bìa, nguồn ngoài danh sách, tin thu hồi và ảnh kèm link. Mong đợi `assert_eq!(video_message_url(&poster_only), None)`. Với video hợp lệ dùng `assert_eq!(video_message_url(&clip).as_deref(), Some(expected_url))`.
- [ ] Chạy `cargo test --locked --offline --lib video_source_` trước và sau. Dùng lại `video_message_url(msg: &ChatMessage) -> Option<String>` và `playable_video_url(url: &str, poster: Option<&str>) -> bool`. Ưu tiên nguồn phát có nghĩa trong dữ liệu gốc, kiểm lại nguồn thay thế. Phân biệt mã loại tin nhận trực tiếp và mã trong lịch sử. Không khẳng định tệp hợp lệ chỉ nhờ đuôi URL.
- [ ] Nếu bản nạp lại đã mất mọi nguồn, chỉ dùng dữ liệu hợp lệ còn lại của đúng tin hoặc cơ chế làm mới sẵn có. Không tự tạo URL. Ghi rõ tin không thể khôi phục. Kiểm cả `cargo test --locked --offline --lib poll_message_is_never_classified_as_photo_and_renders_poll_card`, hoàn tất kiểm tra chung và lưu diff V2.

### V3 · Tìm điểm dừng 00:00 và chặn phát giả

**Tệp** · [worker.rs](../../../src/gui/worker.rs#L1228), [media_resources.rs](../../../src/media_resources.rs#L232), [video_player.rs](../../../src/video_player.rs#L172), [gui.rs](../../../src/gui.rs#L3039), [video_tools.rs](../../../src/video_tools.rs#L28). Tránh làm gián đoạn ghi âm, cuộc gọi và xem ảnh đang dùng chung tài nguyên.

- [ ] Thêm `video_startup_reports_first_frame_or_error` và `video_startup_recovers_bad_cache_once`. Mô phỏng một lượt từ `StartVideo` đến khung hình đầu hoặc lỗi. Chạy `cargo test --locked --offline --lib video_startup_`. Đo thời gian từng bước bằng mốc tương đối và số đếm khi bật chẩn đoán. Không lưu dữ liệu nhận diện.
- [ ] Phân biệt lần bấm → xác thực → tìm tệp → byte đầu → tải xong → mở bộ giải mã → khung đầu → kết thúc. Ghi riêng thiếu công cụ, lỗi mạng, hết hạn, quá giới hạn, lỗi ghi tệp, lỗi giải mã, hủy. Chỉ chuyển sang “Đang phát” khi có khung video hợp lệ cho lần mở hiện tại. Nhận `VideoPlaybackStarted` trước khung đầu chỉ cập nhật thông tin chuẩn bị. Bắt lỗi gửi lệnh và tạo luồng bị bỏ qua. Không tính hết tệp trước khung đầu là phát thành công.
- [ ] Khi ca lỗi chứng minh cần xử lý cache, xác thực dữ liệu trước khi sử dụng. Chặn tệp rỗng, HTML, ảnh bìa và tệp thiếu byte đã biết. Chấp nhận nguồn hợp lệ không có Content-Length bằng kiểm tra luồng và bộ giải mã. Với tệp cache ứng dụng quản lý đã chứng minh hỏng, vô hiệu đúng khóa và tải lại tối đa một lần trong lượt xem. Không xóa tệp người dùng, không thử vòng lặp khi thiếu FFmpeg, bị từ chối, bị hủy hoặc vượt trần. Giữ giới hạn 512 MiB, ghi tạm rồi thay nguyên tử và giải phóng tệp dở.
- [ ] Thử clip hợp lệ từ tệp cục bộ, một clip không âm thanh, tệp hỏng, tải chậm vẫn tăng byte, luồng đứng, thiếu FFmpeg và lỗi lúc tạo tiến trình. Giữ giới hạn tải hiện có. Đề xuất mốc 15 giây chỉ cho bước từ khi đã có tệp cục bộ đến khung đầu, so lại với clip HD/4K trên máy trước khi chốt. Hết hạn phải dừng công việc, không để luồng đọc treo. Khi hủy không báo lỗi cho clip kế tiếp.
- [ ] Chạy lại `video_startup_` và `cargo test --locked --offline --lib video_player::`. Yêu cầu `assert_eq!(starts_before_first_frame, 0)`, `assert!(recovery_downloads <= 1)` và đúng một kết quả cuối cho từng lượt. Lưu bảng theo bước, kiểm tra chung và diff V3.

### V4 · Giữ đúng clip khi tua, chuyển nhóm và nhận sự kiện muộn

**Tệp** · [modals.rs](../../../src/gui/modals.rs#L87), [worker.rs](../../../src/gui/worker.rs#L1324), [workspace.rs](../../../src/gui/workspace.rs#L200), [gui.rs](../../../src/gui.rs#L3084). Giữ hành vi [khóa chat ẩn](../../../src/gui/hidden_chat.rs#L76) và PIN.

- [ ] Thêm `video_lifecycle_stale_stop_cannot_cancel_next_play` và `video_lifecycle_recall_and_session_change_close_playback`. Phát A, tua, mở B, trả Stop/Failed/Frame/Finished của A sau B. Lặp với cùng mã tin ở nhóm khác, đăng nhập lại cùng tài khoản, khóa, xóa và thu hồi. Chạy `cargo test --locked --offline --lib video_lifecycle_`.
- [ ] Nếu sai, gắn quyền hủy đúng generation với cả tải và phát. Lệnh dừng cũ không được hủy yêu cầu mới. Khi tiếp tục phát, tra lại tin như V1, giữ vị trí và âm lượng. Kết quả chậm chỉ được áp dụng khi phiên, nhóm, tin và lần phát còn khớp. Dọn tiến trình, âm thanh, tệp dở và texture của lần cũ, giữ tối đa một khung chờ như hiện tại.
- [ ] Xác nhận `assert_eq!(player.generation, generation_b)` sau sự kiện cũ, không còn âm thanh sau khi đóng, không bật lại media đã thu hồi. Lặp bài kiểm tra chung. Lưu diff V4 và chạy bộ kiểm tra Release ở [kế hoạch 2](2026-12-21-shared-media-loc.md#nghiệm-thu-release) cho phần video trước khi chuyển cụm.

**Bàn giao** · Ghi kết quả vào `docs/verification/windows-native-video.md` theo từng đường chat và Kho, mã bản, các bước phát đã đi qua, ca còn lỗi và bằng chứng phục hồi. Nếu chưa có clip thật từ hồ sơ đang dùng, ghi “đã kiểm tra ngoại tuyến, chờ xác nhận trên hồ sơ thật”. Lộc kết thúc lượt này rồi mới thực hiện kế hoạch 2.
