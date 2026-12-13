# Contracts — Minimalist Cyberpunk UI

Các chữ ký dưới đây là hợp đồng dự kiến, chưa có implementation. Không đổi
public API mạng, message DTO, ChatMessage/Thread, DB schema hoặc WorkerCmd.

## 1. Cấu hình và validation

File mới `src/gui/appearance.rs`, kiểu crate-private, serde default tương thích
file cũ; AppSettings thêm đúng một field `neon: NeonSettings` với
`#[serde(default, deserialize_with = "appearance::deserialize_neon_or_default")]`.

```rust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct NeonSettings {
    pub enabled: bool,           // true
    pub color_rgb: [u8; 3],      // [203, 166, 247]
    pub brightness: u8,          // 35, normalize to 0..=100
}

pub(super) enum ColorInputError { InvalidHex }
pub(super) fn parse_hex_rgb(input: &str) -> Result<[u8; 3], ColorInputError>;
pub(super) fn format_hex_rgb(rgb: [u8; 3]) -> String;
pub(super) fn deserialize_neon_or_default<'de, D>(deserializer: D)
    -> Result<NeonSettings, D::Error>
where D: serde::Deserializer<'de>;
impl NeonSettings {
    pub(super) fn normalize(&mut self);
    pub(super) fn effective_alpha(&self, dark_mode: bool) -> u8;
}
```

parse_hex_rgb trim khoảng trắng, chấp nhận RRGGBB hoặc #RRGGBB không phân biệt
hoa/thường, đúng6digit; reject thiếu/thừa,8digit, non-ASCII. Không tự đổi draft
sai thành default. Field JSON thiếu dùng default. Malformed neon phải fallback riêng field,
không làm mất cài đặt khác. Trong triển khai A01 bắt buộc adapter `deserialize_neon_or_default` nhận
serde_json::Value của riêng field, parse lỗi thì default **chỉ neon**. Không sửa
load/deserialize các field cũ. Missing neon dùng Default. Adapter đọc brightness
số nguyên qua Value trước chuyểnu8: clamp0..100 kể cả999 hoặc số âm; non-integer
hoặc sai kiểu fallback riêng neon. RGB sai shape/kênh JSON ngoài0..255 fallback
riêng neon; input RGB trên UI clamp trước cập nhật draft.

UI draft `NeonEditorState { draft: NeonSettings, last_committed: NeonSettings,
hex_draft: String, error: Option<ColorInputError>, dirty: bool }` không serialize.
Khởi tạo bằng cấu hình đã lưu. Preview dùng draft, AppSettings.neon chỉ thay đổi
khi bấm “Áp dụng”. Draft HEX sai không cập nhật draft color hợp lệ cuối, đồng
thời disable Apply, lỗi “Màu HEX cần 6 ký tự, ví dụ #CBA6F7.”

Flow: control → validate → cập nhật draft+dirty → cached preview → repaint1lần.
Không dùng outer Response.drag_stopped của color_edit_button_srgb làm commit,
vì popup có vùng tương tác riêng. Mọi toggle/preset/RGB/slider/reset chỉ preview.
“Áp dụng” với dirty+valid → copy draft vào AppSettings.neon → settings.save()
qua SaveAppSettings cũ đúng1lần. Test nhiều changed events khi kéo/keyboard edit
phải sinh0lệnh save trước Apply và1lệnh sau Apply; click lại không thay đổi=0lệnh.
Dirty dựa trên so sánh draft với last_committed, không chỉ cờ widget.changed.
Hủy/đóng → bỏ draft và phục hồi cached style đã commit. Reset đặt draft default,
cần Apply. Hex Enter chỉ xác nhận field; không tự ghi file.

Enqueue thành công: cập nhật last_committed cho phiên, không ghi nhãn “đã lưu
trên đĩa”; UI chỉ nói “Đã áp dụng”. Worker lỗi → StatusUpdate hiện có, không ACK
giả; preview giữ ở phiên này, lưu bền chưa bảo đảm. Worker chưa sẵn sàng:
restore AppSettings.neon về trước Apply, giữ draft dirty, báo “Chưa thể lưu giao
diện. Hãy thử lại.”, cho Apply lại. Không thêm retry timer. Reopen app → load
field/default → normalize → cached style. Không đổi cơ chế lỗi các setting cũ.

## 2. Layout helpers

File mới `src/gui/layout.rs`: helper thuần theo kích thước đo, không đọc app state.

```rust
pub(super) struct SidebarRowRects {
    pub avatar: egui::Rect,
    pub title: egui::Rect,
    pub preview: egui::Rect,
    pub trailing: egui::Rect,
}
pub(super) fn sidebar_row_rects(row: egui::Rect, trailing_width: f32)
    -> SidebarRowRects;

pub(super) struct HeaderMetrics {
    pub leading_width: f32,       // avatar + its padding
    pub title_min_width: f32,     // default64pt, measured/validated by caller
    pub full_actions_width: f32,
    pub compact_actions_width: f32,
    pub primary_actions_width: f32,
    pub overflow_button_width: f32,
    pub gap: f32,
}
pub(super) enum HeaderMode { Full, CompactZavi, OverflowSecondary, OverflowAll }
pub(super) struct HeaderLayout {
    pub avatar: egui::Rect,
    pub title: egui::Rect,
    pub actions: egui::Rect,
    pub mode: HeaderMode,
}
pub(super) fn header_layout(bounds: egui::Rect, metrics: HeaderMetrics)
    -> HeaderLayout;

pub(super) fn elided_label(ui: &mut egui::Ui, text: &str,
    rect: egui::Rect, font: egui::FontId, color: egui::Color32)
    -> egui::Response;
pub(super) fn bubble_width(available: f32) -> f32;
```

Rect hợp lệ, width/height không âm, contained trong parent, text không giao
trailing/action. Incoming available invalid/nonfinite normalize về0; emptyrect
không paint, không panic. elided_label dùng galley max1row+ellipsis, clip đúng
rect, hover tooltip nội dung đầy đủ khi bịrút; không cắt UTF-8 bằng byte index.
Header metrics được đo từ label/font/spacing thực tế; full→compact→overflow
và overflow-all là bốn ứng viên. Bounds gồm toàn bộ avatar/title/actions;
mode được chọn theo tổng metrics thực tế và title_min_width. Ưu tiên giữ
ít nhất title64pt khi đủ rộng, sau đó avatar;
viewport cực hẹp chỉ còn overflow button+title có thể0, avatar được ẩn.
Overflow luôn chứa mọi action bị chuyển, bao gồm tìm/gọi nếu cực hẹp; không
để một strip có min-width vượt parent. Bounds thấp hơn hitbox tối thiểu phải
báo unsupported fixture thay vì giả nghiệm thu nút dùng được; app tối thiểu
240pt nội dung header để đạt acceptance. Không đơn giản crop buttons.
Bubble width=clamp available*0.70 trong0..min(available,520), padding phải giảm
khi không đủ; tuyệt đối không ép min cố định lớn hơn available.

## 3. Icon và rendering

File mới `src/gui/icons.rs`: typed `Icon` cho các action đang có, canonical cmap
mapping theo font bundle; `font_id(size) -> FontId` dùng family `zalite-icons`.

```rust
pub(super) fn paint_icon(painter: &egui::Painter, rect: egui::Rect,
    icon: Icon, size: f32, color: egui::Color32);
pub(super) fn icon_button(ui: &mut egui::Ui, icon: Icon,
    tooltip: &str, selected: bool) -> egui::Response;
```

Không nhúng icon PUA trong text RichText. Trong vùng ngoài scope chưa chuyển,
legacy wrapper draw_lucide_icon dùng font family riêng để tránh font fallback.
paint_icon đo bằng Painter::layout_no_wrap với font riêng rồi căn hình theo
Galley.mesh_bounds.center(), không chỉ theo advance box. Clip giao allocated
rect và clip parent; không chỉnh offset thủ công cho từng icon.
Mapping manifest mới `src/assets/fonts/lucide-map.json`: glyph semantic name,
codepoint verified từ **cmap bundle**, không tải font khác. Check không thiếu
và không trùng ngoài alias chủ đích. Test chỉ cóglyph chưa chứng minh đúng nghĩa:
cần atlas/render và reviewer đối chiếu chức năng.

ThemePalette giữ field sẵn có, đổi giá trịMocha và add minimal secondary accent
nếu cần; không để neon color làm thay đổi trạng thái danger/warning/online.
Painter glow nhận Rect đã allocate, không can thiệp Response/action/hitbox.
Render bubble giữ signature/action như render_chat_bubble hiện tại; nếu cần
NeonSettings đưa tham số context render chỉ-đọc qua wrapper cục bộ, không đổi DTO.
Không serialize bất kỳ state chat nào để phục vụ style.
