//! Check the actual painted result of sidebar switches, including the composer and drawer.
use super::*;

const NAMES: [&str; 2] = ["Cloud của tôi", "Đội kiểm thử"];
const LAST: [&str; 2] = ["Cuối Cloud", "Cuối nhóm"];

fn conversation(index: usize, count: usize) -> Thread {
    let messages = (0..count)
        .map(|row| {
            let photo = row + 1 < count && row % 5 == 0;
            ChatMessage {
                id: (10000 * (index + 1) + row).to_string(),
                sender: "Minh".into(),
                ts: 1_760_000_000_000 + row as i64 * 1000,
                time: "12:30".into(),
                text: if row + 1 == count {
                    LAST[index].into()
                } else if photo {
                    "[Hình ảnh]".into()
                } else {
                    format!("Hàng {row} {}", "Nội dung mẫu ".repeat(row % 7))
                },
                link_url: photo.then(|| format!("https://example.invalid/fixture-{row}.jpg")),
                link_src: photo.then(|| "Hình ảnh Zalo".into()),
                ..Default::default()
            }
        })
        .collect();
    Thread {
        id: format!("switch-{index}"),
        name: NAMES[index].into(),
        is_group: index == 1,
        messages,
        ..Default::default()
    }
}

/// Read only the shapes that survived egui's sizing passes and clipping.
fn painted_text(output: &egui::FullOutput, label: &str, sidebar: bool) -> Option<Pos2> {
    output.shapes.iter().find_map(|shape| {
        let egui::Shape::Text(text) = &shape.shape else {
            return None;
        };
        let center = text.pos + text.galley.size() * 0.5;
        (text.galley.text() == label
            && (center.x < 310.0) == sidebar
            && shape.clip_rect.contains(center))
        .then_some(center)
    })
}

/// Check the click frame and six subsequent frames, including optional late history events.
fn switch_fixture(drawer: bool, height: f32, cloud_rows: usize, restore_delays: Option<[usize; 3]>) {
    let ctx = egui::Context::default();
    let mut app = ZaloGuiApp::test_stub(&ctx);
    app.user_uin = "fixture-owner".into();
    app.is_logged_in = true;
    app.settings.block_seen = true;
    app.info_drawer_open = drawer;
    app.threads = vec![conversation(0, cloud_rows), conversation(1, 83)];
    let pal = ThemePalette::dark();
    pal.apply_to_ctx(&ctx);
    let mut tick = 0;
    let mut frame = |app: &mut ZaloGuiApp, click: Option<Pos2>| {
        tick += 1;
        let mut events = Vec::new();
        if let Some(pos) = click {
            events.push(egui::Event::PointerMoved(pos));
            for pressed in [true, false] {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
        }
        ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1380.0, height))),
                time: Some(tick as f64 / 60.0),
                events,
                ..Default::default()
            },
            |ctx| {
                let before = app.local_begin(ctx);
                app.render_chat_workspace(ctx, &pal);
                app.local_end(before);
            },
        )
    };
    // Warm the initial window once, never the target before inspecting its first frame.
    let _ = frame(&mut app, None);
    let mut output = frame(&mut app, None);
    for (switch, index) in [1, 0, 1, 0, 1, 0].into_iter().enumerate() {
        let delay = restore_delays
            .filter(|_| index == 1)
            .map(|delays| delays[switch / 2]);
        if delay.is_some() {
            // A cold chat initially contains only its retained tail, including the newest ID.
            let rows = &mut app.threads[index].messages;
            assert_eq!(rows.len(), 83);
            rows.drain(..rows.len() - crate::store::MessageStore::PRELOAD_MSGS);
        }
        let click = painted_text(&output, NAMES[index], true).expect("visible sidebar title");
        output = frame(&mut app, Some(click));
        assert_eq!(
            app.selected_thread_index, index,
            "sidebar click at {click:?}"
        );
        let mut samples = Vec::new();
        for elapsed in 1..=6 {
            samples.push((
                painted_text(&output, LAST[index], false),
                painted_text(&output, "Gửi", false),
                output.platform_output.num_completed_passes,
            ));
            if delay == Some(elapsed) {
                assert!(app.info_drawer_open);
                assert_eq!(
                    app.threads[index].messages.len(),
                    crate::store::MessageStore::PRELOAD_MSGS
                );
                app.simulate_drawer_restore(&ctx, conversation(index, 83).messages);
                assert_eq!(app.threads[index].messages.len(), 83);
            }
            output = frame(&mut app, None);
        }
        let settled =
            painted_text(&output, LAST[index], false).expect("last row must settle in view");
        let button = painted_text(&output, "Gửi", false).expect("composer must settle in view");
        assert!(button.y < height && button.y > settled.y && button.y - settled.y < 200.0);
        for (frame, (row, send, passes)) in samples.into_iter().enumerate() {
            assert!(
                row.is_some_and(|p| (p.y - settled.y).abs() <= 1.0)
                    && send.is_some_and(|p| (p.y - button.y).abs() <= 1.0),
                "chat {index}, frame {frame}, drawer {drawer}, restore {delay:?}, height {height}, {passes} passes: last row {row:?} -> {settled:?}, composer {send:?} -> {button:?}"
            );
        }
    }
}

#[test]
fn first_frame_of_long_group_and_short_cloud_matches_settled_frame_with_drawer() {
    switch_fixture(true, 720.0, 1, None);
}

#[test]
fn first_frame_of_two_long_chats_matches_settled_frame_without_drawer() {
    switch_fixture(false, 940.0, 78, None);
}

#[test]
fn last_row_stays_in_place_when_drawer_history_arrives_after_switch() {
    switch_fixture(true, 720.0, 1, Some([1, 2, 3]));
}
