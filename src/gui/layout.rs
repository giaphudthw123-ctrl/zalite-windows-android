//! Measured, clipped geometry shared by the compact workspace.
use super::*;

#[derive(Clone, Copy)]
struct TimelineMeasurement {
    id: Id,
    height: f32,
}

/// Bottom-align short content without reversing chronology or replacing scroll state.
pub(super) fn show_chat_timeline<R>(
    ui: &mut egui::Ui,
    id: Id,
    height: f32,
    sticky: bool,
    align_short: bool,
    snap_to_bottom: bool,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    // One active measurement, not a growing cache of messages or conversations.
    let slot = Id::new("active_chat_timeline_measurement");
    let measured = ui.ctx().data(|data| data.get_temp::<TimelineMeasurement>(slot))
        .filter(|last| last.id == id);
    let mut padding_change = 0.0;
    let mut rendered_offset = 0.0;
    let mut out = egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(height)
        .auto_shrink([false, false])
        .stick_to_bottom(sticky)
        .show_viewport(ui, |ui, viewport| {
            rendered_offset = viewport.min.y;
            let padding = if align_short {
                measured.map(|last| (viewport.height() - last.height).max(0.0)).unwrap_or(0.0)
            } else { 0.0 };
            ui.add_space(padding);
            let result = contents(ui);
            let height = (ui.min_rect().height() - padding).max(0.0);
            ui.ctx().data_mut(|data| data.insert_temp(slot, TimelineMeasurement { id, height }));
            let wanted = if align_short { (viewport.height() - height).max(0.0) } else { 0.0 };
            padding_change = wanted - padding;
            result
        });
    if snap_to_bottom || padding_change.abs() > 0.5 {
        // Remove the obsolete spacer from the offset before the sizing retry.
        // Otherwise sticky scrolling can retain a phantom offset after media grows.
        out.content_size.y += padding_change;
        let max_offset = (out.content_size.y - out.inner_rect.height()).max(0.0);
        let bottom_moved = snap_to_bottom && (rendered_offset - max_offset).abs() > 0.5;
        if snap_to_bottom {
            if bottom_moved {
                out.state = egui::scroll_area::State::default();
            }
            out.state.offset.y = max_offset;
        } else {
            out.state.offset.y = (out.state.offset.y + padding_change).clamp(0.0, max_offset);
        }
        out.state.store(ui.ctx(), out.id);
        if bottom_moved || padding_change.abs() > 0.5 {
            ui.ctx().request_discard("chat timeline position changed");
            if !ui.ctx().will_discard() { ui.ctx().request_repaint(); }
        }
    }
    out
}

#[cfg(test)]
mod timeline_regression {
    use super::*;

    #[test]
    fn short_timeline_stays_at_bottom_after_content_and_viewport_changes() {
        let ctx = egui::Context::default();
        for (frame, (thread, rows, row_height, viewport)) in [
            ("one", 1, 40.0, 350.0),
            ("three", 3, 40.0, 350.0),
            ("three", 3, 70.0, 350.0), // a thumbnail becomes available
            ("three", 3, 70.0, 280.0), // composer grows
            ("three", 20, 30.0, 350.0), // short becomes scrollable
            ("one", 1, 40.0, 350.0),
            ("one", 1, 40.0, 350.0),
        ].into_iter().enumerate() {
            let mut last_bottom = 0.0;
            let mut viewport_bottom = 0.0;
            let output = ctx.run(egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 450.0))),
                time: Some(frame as f64),
                ..Default::default()
            }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let out = show_chat_timeline(ui, Id::new(thread), viewport, true, true, false, |ui| {
                        for _ in 0..rows {
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, row_height), Sense::hover());
                            last_bottom = rect.bottom();
                        }
                    });
                    viewport_bottom = out.inner_rect.bottom();
                });
            });
            assert!((last_bottom - viewport_bottom).abs() < 1.0,
                "frame{frame}: last message bottom={last_bottom}, viewport bottom={viewport_bottom}");
            assert!(output.platform_output.num_completed_passes <= 2);
            if frame == 6 {
                assert_eq!(output.platform_output.num_completed_passes, 1, "stable idle needs no sizing pass");
            }
        }
    }

    #[test]
    fn scrolling_up_keeps_reading_position_when_new_messages_arrive() {
        let mut offsets = [0.0;2];
        for (mode, offset) in offsets.iter_mut().enumerate() {
            let ctx = egui::Context::default();
            for frame in 0..5 {
                let events = if frame == 2 { vec![
                    egui::Event::PointerMoved(Pos2::new(100.0,100.0)),
                    egui::Event::MouseWheel {unit:egui::MouseWheelUnit::Point,
                        delta:Vec2::new(0.0,500.0),modifiers:Default::default()},
                ] } else {vec![]};
                let _ = ctx.run(egui::RawInput {
                    screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(500.0,450.0))),
                    time:Some(frame as f64),events,..Default::default()
                },|ctx| {
                    egui::CentralPanel::default().show(ctx,|ui| {
                        let out=show_chat_timeline(ui,Id::new("reading"),350.0,true,true,false,|ui| {
                            for _ in 0..if mode==1 && frame==4 {101}else{100} {
                                ui.allocate_exact_size(Vec2::new(220.0,30.0),Sense::hover());
                            }
                        });
                        if frame==4 {
                            *offset=out.state.offset.y;
                            assert!(*offset>0.0 && *offset+400.0<out.content_size.y-out.inner_rect.height());
                        }
                    });
                });
            }
        }
        assert!((offsets[0]-offsets[1]).abs()<1.0,
            "append changed user scroll beyond the control's wheel inertia: {offsets:?}");
    }

    #[test]
    fn sizing_retry_does_not_repeat_a_clicked_action() {
        let ctx = egui::Context::default();
        let mut button = Pos2::ZERO;
        let mut activations = 0;
        for frame in 0..2 {
            let events = if frame==1 { vec![
                egui::Event::PointerMoved(button),
                egui::Event::PointerButton {pos:button,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()},
                egui::Event::PointerButton {pos:button,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()},
            ] } else {vec![]};
            let output=ctx.run(egui::RawInput {
                screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(500.0,450.0))),
                events, ..Default::default()
            },|ctx| {
                egui::CentralPanel::default().show(ctx,|ui| {
                    let response=ui.button("Thao tác thử");
                    button=response.rect.center();
                    if response.clicked() {activations+=1;}
                    show_chat_timeline(ui,Id::new("click-retry"),300.0,true,true,false,|ui| {
                        ui.allocate_exact_size(Vec2::new(220.0,if frame==0 {40.0}else{80.0}),Sense::hover());
                    });
                });
            });
            if frame==1 { assert_eq!(output.platform_output.num_completed_passes,2); }
        }
        assert_eq!(activations,1,"sizing must not replay a user action");
    }

    #[test]
    fn returning_to_a_thread_resolves_the_bottom_target_without_animation() {
        let ctx = egui::Context::default();
        for frame in 0..4 {
            let events = if frame == 1 {
                vec![
                    egui::Event::PointerMoved(Pos2::new(50.0, 50.0)),
                    egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, 2000.0), modifiers: Default::default() },
                ]
            } else {
                Vec::new()
            };
            let _ = ctx.run(egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
                time: Some(frame as f64),
                events,
                ..Default::default()
            }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let id = Id::new(if frame == 2 { "chat-b" } else { "chat-a" });
                    let out = show_chat_timeline(ui, id, 220.0, true, true, frame == 3, |ui| {
                        for _ in 0..30 {
                            ui.allocate_exact_size(Vec2::new(100.0, 24.0), Sense::hover());
                        }
                    });
                    let end = out.content_size.y - out.inner_rect.height();
                    if frame == 1 {
                        assert!(end - out.state.offset.y > 50.0, "fixture must scroll away from bottom");
                    }
                    if frame == 3 {
                        assert!((end - out.state.offset.y).abs() < 2.0, "scroll target must settle in one layout pass");
                    }
                });
            });
        }
    }
}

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
/// Keep unread badges on the preview line and fully inside the selected row.
pub(super) fn sidebar_badge_rect(row: &SidebarRowRects, width: f32) -> Rect {
    let width = finite(width).min(row.trailing.width());
    let height = 17.0_f32.min(row.preview.height());
    Rect::from_center_size(
        Pos2::new(row.trailing.right() - width * 0.5, row.preview.center().y),
        Vec2::new(width, height),
    )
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
            let badge = sidebar_badge_rect(&r, 22.0);
            assert!(row.contains_rect(badge));
            assert!(r.trailing.contains_rect(badge));
            assert!(!badge.intersects(r.title));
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
