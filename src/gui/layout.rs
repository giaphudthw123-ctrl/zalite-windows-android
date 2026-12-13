//! Measured, clipped geometry shared by the compact workspace.
use super::*;
fn finite(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}
pub(super) struct SidebarRowRects {
    pub avatar: Rect,
    pub title: Rect,
    pub preview: Rect,
    pub trailing: Rect,
}
pub(super) fn sidebar_row_rects(row: Rect, trailing_width: f32) -> SidebarRowRects {
    let inner = row.shrink2(Vec2::new(
        8.0_f32.min(row.width().max(0.0) * 0.5),
        4.0_f32.min(row.height().max(0.0) * 0.5),
    ));
    let avatar = Rect::from_min_size(
        inner.min,
        Vec2::new(40.0_f32.min(inner.width()), 40.0_f32.min(inner.height())),
    );
    let avatar = avatar.translate(Vec2::new(0.0, (inner.height() - avatar.height()) * 0.5));
    let right = inner.right();
    let text_left = (avatar.right() + 8.0).min(right);
    let trailing_left = (right - finite(trailing_width)).max(text_left);
    let text_right = (trailing_left - 8.0).max(text_left);
    let title_bottom = (inner.top() + 24.0).min(inner.bottom());
    let preview_top = (inner.top() + 26.0).min(inner.bottom());
    SidebarRowRects {
        avatar,
        title: Rect::from_min_max(
            Pos2::new(text_left, inner.top()),
            Pos2::new(text_right, title_bottom),
        ),
        preview: Rect::from_min_max(
            Pos2::new(text_left, preview_top),
            Pos2::new(text_right, inner.bottom()),
        ),
        trailing: Rect::from_min_max(Pos2::new(trailing_left, inner.top()), inner.max),
    }
}
pub(super) fn bubble_width(available: f32) -> f32 {
    (finite(available) * 0.70).min(520.0)
}
/// Ellipsize by actual shaped width, with an independent clip and full-text tooltip.
pub(super) fn elided_label(
    ui: &mut egui::Ui,
    text: &str,
    rect: Rect,
    font: FontId,
    color: Color32,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.id()
            .with((text, rect.min.x.to_bits(), rect.min.y.to_bits())),
        Sense::hover(),
    );
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return response;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.fonts(|f| f.layout_job(job));
    let elided = galley.elided;
    let pos = Pos2::new(rect.left(), rect.center().y - galley.size().y * 0.5);
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .galley(pos, galley, color);
    if elided {
        response.on_hover_text(text)
    } else {
        response
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn row_text_reserves_trailing_and_bubble_fits() {
        for width in [0.0, 20.0, 100.0, 180.0, 280.0, 420.0] {
            let row = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 64.0));
            let r = sidebar_row_rects(row, 48.0);
            assert!(r.title.right() <= r.trailing.left());
            assert!(r.preview.right() <= r.trailing.left());
            assert!(row.contains_rect(r.avatar));
            assert!(bubble_width(width) <= width);
        }
        assert_eq!(bubble_width(f32::NAN), 0.0);
        assert_eq!(bubble_width(-10.0), 0.0);
    }
}

/// Reserve the action strip from measured labels before allocating the title.
pub(super) struct HeaderActions {
    pub compact_zavi: bool,
    pub video_width: f32,
    pub full_width: f32,
    pub title_width: f32,
    pub overflow: bool,
}
pub(super) fn header_actions(
    available: f32,
    zavi_label_width: f32,
    is_group: bool,
    gap: f32,
) -> HeaderActions {
    let available = finite(available);
    let gap = finite(gap);
    let compact_zavi = available < 420.0;
    let video_width = if is_group && !compact_zavi {
        finite(zavi_label_width) + 48.0
    } else {
        34.0
    };
    let full_width = video_width + 34.0 * 3.0 + 8.0 + gap * 6.0;
    let overflow = available < full_width + 96.0;
    let reserved = if overflow { 32.0 + gap } else { full_width };
    HeaderActions {
        compact_zavi,
        video_width,
        full_width,
        title_width: (available - reserved - gap).max(0.0),
        overflow,
    }
}
#[cfg(test)]
mod header_tests {
    use super::*;
    #[test]
    fn long_label_collapses_before_consuming_title() {
        for w in [160.0, 240.0, 400.0, 700.0] {
            let m = header_actions(w, 200.0, true, 6.0);
            let strip = if m.overflow { 38.0 } else { m.full_width };
            assert!(m.title_width + strip + 6.0 <= w + 0.1);
            if !m.overflow {
                assert!(m.title_width >= 96.0);
            }
        }
    }
}
