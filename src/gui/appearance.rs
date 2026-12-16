//! Static neon preferences and a preview-only editor; persistence stays with the worker.
use super::*;
use serde::{Deserialize, Serialize};

/// Default dark-mode accent/decoration color: Catppuccin Mocha mauve/pink (`#CBA6F7`, the old bubble color).
pub(super) const DEFAULT_ACCENT_RGB: [u8; 3] = [203, 166, 247];

/// Returns true for legacy default/neon-green accent colors migrated to `#CBA6F7` in v0.3.10.
/// Non-green custom user choices (e.g. Sapphire, Blue, Rose, Peach) return false and are preserved.
pub(super) fn is_legacy_green_accent([r, g, b]: [u8; 3]) -> bool {
    matches!(
        [r, g, b],
        [0, 167, 2]
            | [0, 168, 3]
            | [0, 170, 0]
            | [0, 255, 0]
            | [34, 197, 94]
            | [16, 185, 129]
            | [55, 179, 97]
            | [166, 227, 161]
    ) || (g >= 140 && g > r.saturating_add(50) && g > b.saturating_add(50))
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
/// Persisted static halo options; no chat state is stored here.
pub(super) struct NeonSettings {
    pub enabled: bool,
    pub color_rgb: [u8; 3],
    pub brightness: u8,
}
impl Default for NeonSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            color_rgb: DEFAULT_ACCENT_RGB,
            brightness: 35,
        }
    }
}
impl NeonSettings {
    /// Bound brightness independently from the chosen RGB color.
    pub(super) fn normalize(&mut self) {
        self.brightness = self.brightness.min(100);
    }
    /// Return zero when the halo is disabled or inappropriate for light mode.
    pub(super) fn effective_alpha(&self, dark: bool) -> u8 {
        if self.enabled && dark {
            (56.0 * (self.brightness.min(100) as f32 / 100.0).sqrt()).round() as u8
        } else {
            0
        }
    }
    /// A readable thin edge, separate from the deliberately faint outer halo.
    pub(super) fn outline_alpha(&self, dark: bool) -> u8 {
        if !self.enabled || !dark || self.brightness == 0 {
            return 0;
        }
        (48.0 + 160.0 * (self.brightness.min(100) as f32 / 100.0).sqrt()).round() as u8
    }
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ColorInputError {
    InvalidHex,
}
/// Parse exactly six ASCII hex digits, with an optional hash prefix.
pub(super) fn parse_hex_rgb(input: &str) -> Result<[u8; 3], ColorInputError> {
    let value = input.trim().strip_prefix('#').unwrap_or(input.trim());
    if value.len() != 6 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ColorInputError::InvalidHex);
    }
    let mut rgb = [0; 3];
    for (index, channel) in rgb.iter_mut().enumerate() {
        *channel = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16)
            .map_err(|_| ColorInputError::InvalidHex)?;
    }
    Ok(rgb)
}
pub(super) fn format_hex_rgb(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}
/// Recover only the new appearance field when its JSON is malformed.
pub(super) fn deserialize_neon_or_default<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<NeonSettings, D::Error> {
    let mut value = serde_json::Value::deserialize(d)?;
    if let Some(number) = value.get("brightness").and_then(|v| v.as_i64()) {
        value["brightness"] = serde_json::json!(number.clamp(0, 100));
    } else if let Some(number) = value.get("brightness").and_then(|v| v.as_u64()) {
        value["brightness"] = serde_json::json!(number.min(100));
    }
    let mut settings = serde_json::from_value::<NeonSettings>(value).unwrap_or_default();
    settings.normalize();
    Ok(settings)
}
#[derive(Clone)]
pub(super) struct NeonEditorState {
    pub draft: NeonSettings,
    pub last_committed: NeonSettings,
    pub hex_draft: String,
    pub error: Option<ColorInputError>,
    pub save_error: Option<&'static str>,
}
impl NeonEditorState {
    pub(super) fn new(settings: NeonSettings) -> Self {
        Self {
            draft: settings,
            last_committed: settings,
            hex_draft: format_hex_rgb(settings.color_rgb),
            error: None,
            save_error: None,
        }
    }
    pub(super) fn dirty(&self) -> bool {
        self.draft != self.last_committed
    }
    pub(super) fn pending(&self) -> Option<NeonSettings> {
        (self.dirty() && self.error.is_none()).then_some(self.draft)
    }
    fn sync_color(&mut self) {
        self.hex_draft = format_hex_rgb(self.draft.color_rgb);
        self.error = None;
    }
}
#[derive(PartialEq)]
pub(super) enum EditorAction {
    None,
    Apply,
    Cancel,
}
/// Render a local preview without enqueueing saves during picker/slider gestures.
pub(super) fn editor(ui: &mut egui::Ui, state: &mut NeonEditorState) -> EditorAction {
    let mut action = EditorAction::None;
    let before = state.draft;
    ui.set_min_width(ui.available_width());
    preview_controls(ui, state);
    color_controls(ui, state);
    ui.add_space(6.0);
    ui.label("Độ sáng");
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 130.0).clamp(80.0, 220.0);
        ui.visuals_mut().widgets.inactive.bg_fill = Color32::from_rgb(69, 71, 90);
        ui.add(egui::Slider::new(&mut state.draft.brightness, 0..=100).suffix("%"));
    });
    if state.error.is_some() {
        ui.colored_label(
            Color32::from_rgb(243, 139, 168),
            "Màu HEX cần 6 ký tự, ví dụ #CBA6F7.",
        );
    }
    if state.dirty() {
        ui.label("Đang xem trước · Chưa áp dụng");
    }
    if let Some(message) = state.save_error {
        ui.colored_label(Color32::from_rgb(243, 139, 168), message);
    }
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(state.pending().is_some(), egui::Button::new("Áp dụng"))
            .clicked()
        {
            action = EditorAction::Apply;
        }
        if ui.button("Hủy thay đổi").clicked() {
            action = EditorAction::Cancel;
        }
        if ui.button("Khôi phục mặc định").clicked() {
            state.draft = NeonSettings::default();
            state.sync_color();
        }
    });
    if state.draft != before {
        ui.ctx().request_repaint();
    }
    action
}
fn preview_controls(ui: &mut egui::Ui, state: &mut NeonEditorState) {
    ui.horizontal_wrapped(|ui| {
        ui.heading("Ánh sáng neon");
        ui.add_space(6.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(100.0, 30.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, Rounding::same(12.0), Color32::from_rgb(30, 30, 46));
        paint_message_outline(
            ui.painter(),
            rect.shrink(3.0),
            10.0,
            state.draft,
            ui.visuals().dark_mode,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Xem trước",
            FontId::proportional(12.0),
            Color32::from_rgb(205, 214, 244),
        );
    });
    ui.checkbox(&mut state.draft.enabled, "Bật ánh sáng neon");
    ui.horizontal_wrapped(|ui| {
        for (name, rgb) in [
            ("Hồng tím · mặc định", DEFAULT_ACCENT_RGB),
            ("Sapphire", [116, 199, 236]),
        ] {
            if ui
                .selectable_label(state.draft.color_rgb == rgb, name)
                .clicked()
            {
                state.draft.color_rgb = rgb;
                state.sync_color();
            }
        }
    });
}

/// Draw one fine accent line around the message bubble.
pub(super) fn paint_message_outline(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    neon: NeonSettings,
    dark: bool,
) {
    let alpha = neon.outline_alpha(dark) / 3;
    if alpha == 0 || !rect.is_positive() || !rect.intersects(painter.clip_rect()) {
        return;
    }
    let [r, g, b] = neon.color_rgb;
    painter.rect_stroke(
        rect,
        Rounding::same(radius),
        Stroke::new(0.75_f32, Color32::from_rgba_unmultiplied(r, g, b, alpha)),
    );
}
fn color_controls(ui: &mut egui::Ui, state: &mut NeonEditorState) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .color_edit_button_srgb(&mut state.draft.color_rgb)
            .changed()
        {
            state.sync_color();
        }
        if ui
            .add(
                egui::TextEdit::singleline(&mut state.hex_draft)
                    .desired_width(100.0)
                    .hint_text("#CBA6F7"),
            )
            .changed()
        {
            match parse_hex_rgb(&state.hex_draft) {
                Ok(rgb) => {
                    state.draft.color_rgb = rgb;
                    state.error = None;
                }
                Err(e) => state.error = Some(e),
            }
        }
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (label, index) in [("R", 0), ("G", 1), ("B", 2)] {
            ui.label(label);
            if ui
                .add(egui::DragValue::new(&mut state.draft.color_rgb[index]).range(0..=255))
                .changed()
            {
                state.sync_color();
            }
        }
    });
}
/// Paint a bounded static halo; no animation, texture allocation or repaint timer.
pub(super) fn paint_glow(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    neon: NeonSettings,
    dark: bool,
) {
    let alpha = neon.effective_alpha(dark);
    if alpha == 0 || !rect.is_positive() || !rect.expand(6.0).intersects(painter.clip_rect()) {
        return;
    }
    let [r, g, b] = neon.color_rgb;
    for (spread, opacity) in [
        (4.0, (alpha as f32 * 0.25) as u8),
        (2.0, (alpha as f32 * 0.45) as u8),
        (0.0, neon.outline_alpha(dark)),
    ] {
        painter.rect_stroke(
            rect.expand(spread),
            Rounding::same(radius + spread),
            Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(r, g, b, opacity)),
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_is_unicode_safe_and_strict() {
        assert_eq!(parse_hex_rgb(" #cba6F7 "), Ok([203, 166, 247]));
        for value in ["#fff", "#CBA6F700", "ééé", "#zzzzzz", ""] {
            assert!(parse_hex_rgb(value).is_err());
        }
    }
    #[test]
    fn malformed_neon_keeps_other_settings_and_integer_clamps() {
        for (value, expected) in [(999, 100), (-3, 0)] {
            let s: AppSettings = serde_json::from_value(
                serde_json::json!({"neon":{"brightness":value},"theme_mode":"light"}),
            )
            .unwrap();
            assert_eq!(s.neon.brightness, expected);
            assert_eq!(s.theme_mode, "light");
        }
        let s: AppSettings = serde_json::from_value(
            serde_json::json!({"neon":{"color_rgb":[999]},"theme_mode":"light"}),
        )
        .unwrap();
        assert_eq!(s.neon, NeonSettings::default());
        assert_eq!(s.theme_mode, "light");
    }
    #[test]
    fn many_preview_edits_commit_only_once() {
        let mut state = NeonEditorState::new(NeonSettings::default());
        for n in 1..=50 {
            state.draft.brightness = n;
        }
        assert!(state.pending().is_some());
        state.last_committed = state.pending().unwrap();
        assert!(state.pending().is_none());
        state.draft.color_rgb = [116, 199, 236];
        state.error = Some(ColorInputError::InvalidHex);
        assert!(state.pending().is_none());
    }
    #[test]
    fn off_light_and_zero_brightness_have_no_halo() {
        let mut n = NeonSettings::default();
        assert_eq!(n.effective_alpha(false), 0);
        n.enabled = false;
        assert_eq!(n.effective_alpha(true), 0);
        n.enabled = true;
        n.brightness = 0;
        assert_eq!(n.effective_alpha(true), 0);
    }
}

#[cfg(test)]
mod halo_visibility_tests {
    use super::*;
    #[test]
    fn static_halo_allocates_only_for_visible_enabled_targets() {
        for (x, enabled, expected) in [(200.0, true, 0), (20.0, true, 3), (20.0, false, 0)] {
            let ctx = egui::Context::default();
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                let painter = ctx
                    .layer_painter(egui::LayerId::background())
                    .with_clip_rect(Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0)));
                let neon = NeonSettings {
                    enabled,
                    ..Default::default()
                };
                paint_glow(
                    &painter,
                    Rect::from_min_size(Pos2::new(x, 20.0), Vec2::splat(30.0)),
                    10.0,
                    neon,
                    true,
                );
            });
            assert_eq!(output.shapes.len(), expected);
        }
    }
}

#[cfg(test)]
mod outline_tests {
    use super::*;
    #[test]
    fn default_edge_is_visible_but_off_zero_and_light_have_no_neon_rim() {
        let mut neon = NeonSettings::default();
        assert!(neon.outline_alpha(true) >= 120);
        let middle = neon.outline_alpha(true);
        neon.brightness = 100;
        assert!(neon.outline_alpha(true) > middle);
        neon.enabled = false;
        assert_eq!(neon.outline_alpha(true), 0);
        neon.enabled = true;
        neon.brightness = 0;
        assert_eq!(neon.outline_alpha(true), 0);
        assert_eq!(NeonSettings::default().outline_alpha(false), 0);
    }
}
