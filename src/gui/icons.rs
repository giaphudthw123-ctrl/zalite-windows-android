//! Dedicated Lucide font rendering prevents private-use glyph collisions with system fonts.
use super::*;
/// Font family is isolated from Vietnamese, emoji and Windows symbol fallbacks.
pub(super) fn font_id(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("zalite-icons".into()))
}
/// Center the actual ink rather than the glyph's advance box.
pub(super) fn paint_glyph(
    painter: &egui::Painter,
    rect: Rect,
    glyph: &str,
    size: f32,
    color: Color32,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let galley = painter.layout_no_wrap(glyph.into(), font_id(size), color);
    let origin = rect.center() - galley.mesh_bounds.center().to_vec2();
    painter
        .with_clip_rect(painter.clip_rect().intersect(rect))
        .galley(origin, galley, color);
}
#[derive(Clone, Copy)]
pub(super) enum Icon {
    Contact,
    More,
}
impl Icon {
    pub(super) fn glyph(self) -> &'static str {
        match self {
            Self::Contact => lucide::CONTACT,
            Self::More => "\u{e0b6}",
        }
    }
}
pub(super) fn paint_icon(
    painter: &egui::Painter,
    rect: Rect,
    icon: Icon,
    size: f32,
    color: Color32,
) {
    paint_glyph(painter, rect, icon.glyph(), size, color);
}
pub(super) fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    tooltip: &str,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    if selected || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(
            rect,
            Rounding::same(10.0),
            ui.visuals().widgets.hovered.bg_fill,
        );
    }
    paint_icon(
        ui.painter(),
        rect.shrink(5.0),
        icon,
        18.0,
        ui.visuals().text_color(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tooltip)
    });
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            Rounding::same(10.0),
            Stroke::new(1.5_f32, ui.visuals().widgets.hovered.bg_stroke.color),
        );
    }
    response.on_hover_text(tooltip)
}
#[cfg(test)]
mod tests {
    #[test]
    fn manifest_has_unique_verified_codepoints() {
        let entries: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../assets/fonts/lucide-map.json")).unwrap();
        let mut seen = std::collections::HashSet::new();
        for e in &entries {
            assert!(seen.insert(e["codepoint"].as_str().unwrap()));
        }
        for (name, glyph) in [
            ("CAMERA", "camera"),
            ("SHIELD_CHECK", "shield-check"),
            ("NEWSPAPER", "newspaper"),
            ("CONTACT", "contact"),
        ] {
            assert_eq!(
                entries.iter().find(|e| e["constant"] == name).unwrap()["glyph"],
                glyph
            );
        }
    }
}

/// Keep legacy inline labels readable while assigning icon spans their own font.
pub(super) fn mixed_label(ui: &egui::Ui, text: RichText) -> egui::text::LayoutJob {
    let mut source = egui::text::LayoutJob::default();
    text.append_to(
        &mut source,
        ui.style(),
        egui::FontSelection::Default,
        Align::Center,
    );
    let mut result = egui::text::LayoutJob::default();
    for section in source.sections {
        let text = &source.text[section.byte_range];
        let mut start = 0;
        let mut icon_run = false;
        let mut append = |value: &str, icon: bool| {
            let mut format = section.format.clone();
            if icon {
                format.font_id = font_id(format.font_id.size);
            }
            result.append(value, 0.0, format);
        };
        for (offset, character) in text.char_indices() {
            let icon = ('\u{e000}'..='\u{f8ff}').contains(&character);
            if offset > start && icon != icon_run {
                append(&text[start..offset], icon_run);
                start = offset;
            }
            icon_run = icon;
        }
        if start < text.len() {
            append(&text[start..], icon_run);
        }
    }
    result
}

#[cfg(test)]
mod mixed_label_tests {
    use super::*;
    #[test]
    fn icon_spans_never_replace_vietnamese_letter_fonts() {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let text = format!("{}  Thiết kế sản phẩm tiếng Việt", lucide::SETTINGS);
                let job = mixed_label(ui, RichText::new(&text).size(13.0));
                assert_eq!(job.text, text);
                assert_eq!(job.sections.len(), 2);
                assert_eq!(
                    job.sections[0].format.font_id.family,
                    egui::FontFamily::Name("zalite-icons".into())
                );
                assert_eq!(
                    job.sections[1].format.font_id.family,
                    egui::FontFamily::Proportional
                );
            });
        });
    }
}
