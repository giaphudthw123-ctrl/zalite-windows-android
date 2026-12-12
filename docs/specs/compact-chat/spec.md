# Compact chat, Catppuccin và tin nhắn tức thì

Yêu cầu 13/12/2026: ô nhập chiếm gần hết cửa sổ, UI quá lớn; cần dark Catppuccin.
CPU tăng khi nhắn/nhận rồi hạ; phải đo burst, không chỉ idle. Máy người dùng8GB,
Intel12400; % RAM/CPU chưa phải bằng chứng leak. Bỏ endpoint/lệnh kỹ thuật khỏi
mô tả cài đặt thông thường, giữ hành vi quyền riêng tư.

## Hợp đồng và phạm vi

- UI-01: composer 1–5 dòng, send row30pt cố định, toolbar gọn; không có vòng
  phản hồi chiều cao làm vùng nhập lấn chat. Chat giữ phần lớn chiều cao ở trạng
  thái thường; vẫn giữ reply, clipboard, mention, GIF, lịch gửi và đính kèm.
- UI-02: Catppuccin Mocha (base1e1e2e, mantle181825, textcdd6f4, accentcba6f7).
  Migrate appearance_version<1 sang dark một lần; lựa chọn light/dark sau đó
  được giữ. Lưu qua worker, không thêm I/O trên UI thread. Egui zoom0.9,
  sidebar280pt, rail56pt, header/các nút gọn; không đổi DPI hệ điều hành.
- UI-03: APP_DISPLAY_NAME=Zalite; bản0.3.3. Cài đặt mô tả tác dụng với người
  dùng, không chứa đường /api/message/... trong các mục quyền riêng tư.
- BURST-01: coalesce các ThreadsUpdated liên tiếp trước merge vào lịch sử UI,
  tối đa64event/512messages. Non-chat event là barrier, giữ FIFO. Không bỏ tin,
  không sửa WebSocket ACK, transport, auth, DB/schema hoặc giao thức.
- BURST-02: selected-thread identity chỉ chứa id/name/avatar/group, không clone
  lịch sử. Event processing nhường frame sau khoảng8ms để UI không bị giữ mãi
  bởi queue dồn dập. Bounded image uploads hiện có giữ nguyên.
- VERIFY-01: fixture offline có nội dung giả để tái hiện layout ở nhiều cỡ cửa
  sổ và preview thật trên desktop; không có worker mạng/session thật.
- VERIFY-02: benchmark cùng dữ liệu (10k tin có sẵn +1k tin mới), baseline
  merge từng event vs batch, kiểm tra toàn bộ IDs/order/duplicate/control
  barrier. Ghi elapsed/retained counts; không suy ra %CPU Windows từ Linux.

File: gui.rs, gui/workspace.rs, gui/theme.rs, gui/modals.rs, gui/incoming.rs mới,
lib.rs (display name), Cargo.toml/lock (version và feature fixture không thêm
thư viện), examples/compact-chat-preview.rs mới, verification và WORKLOG.
Không sửa chat.rs/session/socket/crypto/store/Android; dùng merge_thread_into
hiện tại để giữ message identity, recall và delivery semantics.

Thứ tự: types/coalescer+test -> GUI integration -> composer/theme/settings ->
offline fixture -> regression+benchmark+visual -> Windows build/preview Release
mới. Mỗi nhóm 1–3 file; kiểm tra diff/test trước khi chuyển nhóm. Không ghi nhận
RAM leak đã sửa khi chưa tái hiện/đo. Không gửi tin thật hoặc dùng tài khoản thật.

Bổ sung UI-04: cache ThemePalette trong app; đọc theme.json lúc khởi tạo hoặc
khi bấm tải lại/đổi theme, không đọc/parse trên mỗi frame. worker.rs chỉ sửa
expectation của test mặc định theme, không thay transport/network logic.

BURST-01 làm rõ: giữ nguyên từng message/update trong batch theo thứ tự đến,
chỉ gộp metadata Thread; reconciliation (duplicate/delivery/recall/reaction)
chạy một lần bằng core merge hiện tại khi áp batch vào lịch sử. Không merge
message hai lần trong staging vì snapshot có thể phụ thuộc thứ tự.

BURST-03: bỏ repaint toàn app mỗi500ms khi không cần. GuiTx đã đánh thức mỗi
event; animation/toast/call/typing/media có timer riêng. App-lock UI lên lịch
đúng hạn idle sau khi cập nhật last_activity; giữ nguyên policy/phase và kiểm
tra hết hạn trước xử lý input. Không đổi PIN/KDF/storage. Bổ sung phạm vi
src/gui/app_lock_ui.rs chỉ cho deadline repaint. Fixture đặt checkpoint5/15/30s
để theo dõi số frame mà không tự tạo một vòng repaint liên tục.

Theo thứ tự người dùng chốt: sửa biểu tượng theo chức năng, kiểm tra font icon
và chấm giao diện độc lập nhiều vòng thuộc mốc tiếp theo. Không chặn mốc này
vì yêu cầu điểm10/10; điểm số phải dựa trên kết quả quan sát, không cam kết trước.

Delivery-01: bản Windows mới là prerelease riêng, không thay binary của0.3.2.
Manual workflow release-windows-preview.yml nhận commit/run/artifact/tag, xác
minh Windows workflow thành công, artifact digest, BUILD_INFO/source, PE x64 và
SHA-256 trước khi upload vào draft rỗng. Không rebuild/repack/ghi đè asset.
Chỉ publish sau kiểm tra hash/metadata kết quả; giữ repo private. Bổ sung file
scripts/prepare-windows-preview-release.py cho xác minh gói tải từ Actions.
