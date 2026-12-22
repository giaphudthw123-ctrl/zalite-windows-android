//! Offline checks at the Windows GUI, history and persistence boundaries.
use super::*;
use crate::chat::poll::parse_poll_from_message;
use crate::store::{persist_threads, MessageStore};
use serde_json::json;

const IDS: [&str; 3] = ["group_A", "group_B", "group_C"];

fn group(id: &str, messages: Vec<ChatMessage>) -> Thread {
    Thread {
        id: id.into(),
        name: format!("Nhóm thử {id}"),
        is_group: true,
        messages,
        ..Default::default()
    }
}

fn row(n: usize) -> ChatMessage {
    ChatMessage {
        id: (100_000 + n).to_string(),
        ts: 1_760_000_000_000 + n as i64 * 1000,
        sender: "Người thử".into(),
        text: format!("Tin thử {n}"),
        ..Default::default()
    }
}

fn fixture(ctx: &egui::Context) -> ZaloGuiApp {
    let mut app = ZaloGuiApp::test_stub(ctx);
    app.user_uin = "owner".into();
    app.is_logged_in = true;
    app.settings.enable_notifications = false;
    app.settings.block_seen = true;
    app.unread_since_ms = 0;
    app.threads = IDS.iter().map(|id| group(id, Vec::new())).collect();
    app
}

fn dispatch(app: &mut ZaloGuiApp, ctx: &egui::Context, event: GuiEvent) {
    app.event_tx.send(event).unwrap();
    let _ = ctx.run(egui::RawInput::default(), |ctx| app.check_events(ctx));
}

#[test]
fn captions_and_real_poll_remain_distinct_after_history_replay() -> anyhow::Result<()> {
    let mut thread = group(IDS[0], Vec::new());
    let mut wire = Vec::new();
    for n in 0..20 {
        wire.push(json!({
            "msgId": (100 + n).to_string(), "msgType": "chat.photo", "uidFrom": "101",
            "ts": 1_760_000_000_000_i64 + n * 1000,
            "content": {
                "normalUrl": format!("https://f45-zpg-r.zdn.vn/fixture/{n}.jpg"),
                "title": "Bình chọn", "caption": "Chọn ngày nào?",
                "question": "Chọn ngày nào?", "pollId": 77
            }
        }));
    }
    wire.push(json!({
        "msgId": "201", "msgType": "group.poll", "uidFrom": "101",
        "ts": 1_760_000_021_000_i64,
        "content": {
            "poll_id": 77, "question": "Chọn ngày nào?",
            "options": [{"option_id": 8, "content":"Thứ hai", "votes": 3, "voted":true}]
        }
    }));
    let response = json!({"error_code":0, "data":{"groupMsgs":wire}});
    for _ in 0..2 {
        crate::chat::merge_group_history(&mut thread, &response);
    }
    let mut db = MessageStore::open(":memory:")?;
    persist_threads(&mut db, &[thread])?;
    let rows = db.timeline_page(IDS[0], None, 30)?;
    assert_eq!(rows.len(), 21); // (INV-4)
    for photo in &rows[..20] {
        assert!(parse_poll_from_message(photo).is_none());
        assert!(messages::is_zalo_photo_message(photo));
        assert_eq!(messages::extract_photo_user_caption(photo), Some("Chọn ngày nào?"));
    }
    assert!(!messages::is_zalo_photo_message(&rows[20]));
    let poll = parse_poll_from_message(&rows[20]).unwrap();
    assert_eq!(poll.poll_id.as_deref(), Some("77"));
    assert_eq!(poll.total_votes, 3);
    assert!(poll.options[0].voted);
    Ok(())
}

#[test]
fn drawer_restore_preserves_star_filter_and_exact_quote_without_snapping() {
    let ctx = egui::Context::default();
    for quote in [false, true] {
        let mut app = fixture(&ctx);
        app.info_drawer_open = true;
        app.threads[0].messages.push(row(100));
        app.filter_starred_only = !quote;
        app.quote_jump = quote.then(|| QuoteJump {
            thread_id: IDS[0].into(),
            reference: row(12).id,
            scroll_pending: true,
            highlight_until: std::time::Instant::now() + Duration::from_secs(60),
        });
        let mut earlier: Vec<_> = (0..100).map(row).collect();
        earlier[12].is_starred = true;
        app.simulate_drawer_restore(&ctx, earlier);
        let messages = &app.threads[0].messages;
        assert_eq!(messages.len(), 101);
        assert!(!app.force_scroll_to_bottom);
        assert_eq!(app.filter_starred_only, !quote);
        assert!(messages[12].is_starred);
        if quote {
            let jump = app.quote_jump.as_ref().unwrap();
            assert_eq!(jump.target_index(IDS[0], messages), Some(12));
            assert_eq!(jump.target_index(IDS[1], messages), None);
        }
    }
}

#[test]
fn locked_hidden_group_never_increments_visible_badge_during_reconnect() {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    app.threads[1].presentation.hidden = true;
    assert!(!app.hidden_chat.granted);
    let old = group(IDS[1], vec![row(1)]);
    let live = group(IDS[1], vec![row(1), row(2)]);
    dispatch(&mut app, &ctx, GuiEvent::ThreadsHydrated(vec![old]));
    dispatch(&mut app, &ctx, GuiEvent::ThreadsUpdated(vec![live]));
    assert!(!app.unread_counts.contains_key(IDS[1]));
    let hidden = app.threads.iter().find(|t| t.id == IDS[1]).unwrap();
    assert!(app.is_thread_hidden(hidden));
    assert_eq!(hidden.messages.len(), 2);
    assert_eq!(app.threads[app.selected_thread_index].id, IDS[0]);
}

#[test]
fn three_group_reconnect_interleaves_history_live_bursts_and_thirty_sends() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let mut app = fixture(&ctx);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut db = MessageStore::open(":memory:")?;
    persist_threads(&mut db, &app.threads)?;
    app.thread_persist_ready = true;
    for turn in 0..30 {
        let id = IDS[turn % 3];
        let next = IDS[(turn + 1) % 3];
        app.selected_thread_index = app.threads.iter().position(|t| t.id == id).unwrap();
        let before = app.local_begin(&ctx);
        app.input_message = format!("Gửi {turn}");
        app.enqueue_composer(Some(&tx), id, true);
        let WorkerCmd::SendMessage { owner_uid, epoch, to_id, text, .. } = rx.try_recv()?
            else { panic!("expected text command") };
        assert_eq!(to_id, id);
        app.local_end(before);
        app.selected_thread_index = app.threads.iter().position(|t| t.id == next).unwrap();
        let before = app.local_begin(&ctx);
        let draft = format!("Nháp mới {turn}");
        app.input_message = draft.clone();
        app.local_end(before);

        let base = 8 * turn;
        let history = group(id, (base..base + 3).map(row).collect());
        let ack = GuiEvent::ComposerSent {
            owner_uid, epoch, thread_id: to_id, text: text.clone(),
            client_message_id: (300_000 + turn).to_string(),
            msg_id: row(base + 7).id,
            mentions: vec![],
        };
        let mut live = group(id, (base + 2..base + 7).map(row).collect());
        live.messages.push(ChatMessage {
            text, is_outgoing: true, client_message_id: (300_000 + turn).to_string(),
            ..row(base + 7)
        });
        let unread_before = app.unread_counts.get(id).copied().unwrap_or(0);
        dispatch(&mut app, &ctx, GuiEvent::ThreadsHydrated(vec![history.clone()]));
        let push = GuiEvent::ThreadsUpdated(vec![live.clone()]);
        if turn % 2 == 0 {
            dispatch(&mut app, &ctx, ack);
            dispatch(&mut app, &ctx, push);
        } else {
            dispatch(&mut app, &ctx, push);
            dispatch(&mut app, &ctx, ack);
        }
        dispatch(&mut app, &ctx, GuiEvent::ThreadsUpdated(vec![live]));
        dispatch(&mut app, &ctx, GuiEvent::ThreadsHydrated(vec![history]));
        assert_eq!(app.unread_counts.get(id), Some(&(unread_before + 4)), "turn {turn}");
        assert_eq!(app.threads[app.selected_thread_index].id, next);
        assert_eq!(app.input_message, draft);
        for cmd in std::mem::take(&mut app.test_thread_writes) {
            let WorkerCmd::PersistThreads { owner_uid, epoch, write, threads, startup_cache, .. } = cmd
                else { panic!("unexpected worker command") };
            persist_threads(&mut db, &threads)?;
            dispatch(&mut app, &ctx, GuiEvent::ThreadPersistenceFinished {
                owner_uid, epoch, write, complete: startup_cache.is_none(), saved: true,
            });
        }
    }
    for (index, id) in IDS.iter().enumerate() {
        let rows = db.timeline_page(id, None, 100)?;
        assert_eq!(rows.len(), 80, "group {index}"); // (INV-4)
        for turn in (index..30).step_by(3) {
            for n in 0..8 {
                let expected = row(turn * 8 + n);
                let saved = rows.iter().find(|m| m.id == expected.id).unwrap();
                assert_eq!(saved.is_outgoing, n == 7);
                let text = if n == 7 { format!("Gửi {turn}") } else { expected.text };
                assert_eq!(saved.text, text);
            }
        }
    }
    Ok(())
}
