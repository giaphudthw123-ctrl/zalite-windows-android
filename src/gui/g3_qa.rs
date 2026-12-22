//! Synthetic three-group workload across the GUI event and persistence boundaries.
use super::*;
use crate::store::{persist_threads, MessageStore};

const GROUPS: [&str; 3] = ["group_A", "group_B", "group_C"];

fn groups() -> impl Iterator<Item = Thread> {
    GROUPS.into_iter().map(|id| Thread {
        id: id.into(),
        name: format!("Nhóm thử {id}"),
        is_group: true,
        ..Default::default()
    })
}

fn sent(index: usize) -> ChatMessage {
    // Two different sends within each group intentionally share both text and time.
    let round = (index / 3).max(1);
    ChatMessage {
        id: (10001 + index).to_string(),
        client_message_id: (20001 + index).to_string(),
        sender: "Tôi".into(),
        text: format!("Đã nhận 👍 {round}"),
        ts: 1_760_000_000_000 + round as i64 * 1000,
        is_outgoing: true,
        ..Default::default()
    }
}

fn ack(index: usize, epoch: u64, provisional: bool) -> GuiEvent {
    let message = sent(index);
    GuiEvent::ComposerSent {
        owner_uid: "owner".into(),
        epoch,
        client_message_id: message.client_message_id,
        thread_id: GROUPS[index % 3].into(),
        text: message.text,
        msg_id: if provisional {
            String::new()
        } else {
            message.id
        },
        mentions: vec![],
    }
}

fn echo(index: usize) -> GuiEvent {
    let mut thread = groups().nth(index % 3).unwrap();
    thread.messages.push(sent(index));
    GuiEvent::ThreadsUpdated(vec![thread])
}

fn dispatch(app: &mut ZaloGuiApp, ctx: &egui::Context, event: GuiEvent) {
    app.event_tx.send(event).unwrap();
    let _ = ctx.run(egui::RawInput::default(), |ctx| app.check_events(ctx));
}

/// Commit the GUI's actual output to isolated SQLite and acknowledge only after success.
fn commit(
    app: &mut ZaloGuiApp,
    ctx: &egui::Context,
    store: &mut MessageStore,
    expected: Option<usize>,
) -> anyhow::Result<()> {
    for command in std::mem::take(&mut app.test_thread_writes) {
        let WorkerCmd::PersistThreads {
            probe: _,
            owner_uid,
            epoch,
            write,
            threads,
            startup_cache,
        } = command
        else {
            panic!("unexpected command");
        };
        assert_eq!(owner_uid, app.user_uin);
        assert_eq!(epoch, app.thread_persist_epoch);
        let complete = startup_cache.is_none();
        if let Some(index) = expected {
            assert!(!complete, "full snapshot for stable ID at send {index}");
            assert_eq!(threads.len(), 1);
            assert_eq!(threads[0].id, GROUPS[index % 3]);
            assert_eq!(threads[0].messages.len(), 1);
            assert_eq!(threads[0].messages[0].id, sent(index).id);
        }
        persist_threads(store, &threads)?;
        dispatch(
            app,
            ctx,
            GuiEvent::ThreadPersistenceFinished {
                owner_uid,
                epoch,
                write,
                complete,
                saved: true,
            },
        );
    }
    Ok(())
}

fn fixture() -> anyhow::Result<(ZaloGuiApp, egui::Context, MessageStore)> {
    let ctx = egui::Context::default();
    let mut app = ZaloGuiApp::test_stub(&ctx);
    app.is_logged_in = true;
    app.settings.enable_notifications = false;
    app.user_uin = "owner".into();
    app.unread_since_ms = 0;
    app.threads = groups().collect();
    let mut store = MessageStore::open(":memory:")?;
    app.persist_threads_async();
    commit(&mut app, &ctx, &mut store, None)?;
    assert!(app.thread_persist_ready);
    Ok((app, ctx, store))
}

fn verify_groups(threads: &[Thread]) {
    assert_eq!(threads.len(), 3);
    for (group, id) in GROUPS.into_iter().enumerate() {
        let thread = threads.iter().find(|t| t.id == id).unwrap();
        assert_eq!(thread.messages.len(), 10, "{id}"); // (INV-4)
        assert_eq!(thread.preview, sent(27 + group).text);
        for index in (group..30).step_by(3) {
            let expected = sent(index);
            let row = thread
                .messages
                .iter()
                .find(|row| row.id == expected.id)
                .unwrap();
            assert_eq!(row.text, expected.text);
            assert_eq!(row.ts, expected.ts);
            assert!(row.is_outgoing);
        }
    }
}

#[test]
fn three_groups_ack_out_of_order_persists_only_changed_rows() -> anyhow::Result<()> {
    let (mut app, ctx, mut store) = fixture()?;
    let epoch = app.thread_persist_epoch;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    for round in 0..10 {
        let ack_first = round % 2 == 1;
        for (group, id) in GROUPS.into_iter().enumerate() {
            let index = round * 3 + group;
            app.selected_thread_index = app.threads.iter().position(|t| t.id == id).unwrap();
            let before = app.local_begin(&ctx);
            let draft = format!("Nháp {id}");
            if round != 0 {
                assert_eq!(app.input_message, draft);
            }
            app.input_message = sent(index).text;
            app.enqueue_composer(Some(&tx), id, true);
            let WorkerCmd::SendMessage {
                owner_uid,
                epoch: queued_epoch,
                to_id,
                text,
                ..
            } = rx.try_recv()?
            else {
                panic!("expected a text send");
            };
            assert_eq!(owner_uid, app.user_uin);
            assert_eq!(queued_epoch, epoch);
            assert_eq!(to_id, id);
            assert_eq!(text, sent(index).text);
            assert!(app.input_message.is_empty());
            app.input_message = draft;
            app.local_end(before);
            if !ack_first {
                dispatch(&mut app, &ctx, echo(index));
                commit(&mut app, &ctx, &mut store, Some(index))?;
            }
        }
        for group in [1, 2, 0] {
            let index = round * 3 + group;
            dispatch(&mut app, &ctx, ack(index, epoch, false));
            if ack_first {
                assert_eq!(app.test_thread_writes.len(), 1);
                commit(&mut app, &ctx, &mut store, Some(index))?;
                assert!(store
                    .messages_for(GROUPS[group], 100)?
                    .iter()
                    .any(|row| row.msg_id == sent(index).id));
                dispatch(&mut app, &ctx, echo(index));
                commit(&mut app, &ctx, &mut store, Some(index))?;
            } else {
                assert!(
                    app.test_thread_writes.is_empty(),
                    "redundant ACK write {index}"
                );
            }
            for event in [ack(index, epoch, false), echo(index)] {
                dispatch(&mut app, &ctx, event);
                assert!(app.test_thread_writes.is_empty(), "replay write {index}");
                assert_eq!(app.threads[app.selected_thread_index].id, GROUPS[2]);
                assert_eq!(app.input_message, "Nháp group_C");
                assert!(app.unread_counts.is_empty());
            }
        }
    }
    assert!(rx.try_recv().is_err());
    verify_groups(&app.threads);
    let mut reloaded = Vec::new();
    store.hydrate_threads(&mut reloaded, 100)?;
    verify_groups(&reloaded);
    Ok(())
}

#[test]
fn sticker_quote_and_attachment_acks_persist_their_own_row() -> anyhow::Result<()> {
    let (mut app, ctx, mut store) = fixture()?;
    let epoch = app.thread_persist_epoch;
    let events = [
        GuiEvent::StickerSent {
            thread_id: GROUPS[0].into(),
            client_message_id: sent(0).client_message_id,
            msg_id: sent(0).id,
            sticker_id: 17,
            cate_id: 8,
            sticker_type: 2,
        },
        GuiEvent::QuoteSent {
            owner_uid: app.user_uin.clone(),
            epoch,
            thread_id: GROUPS[1].into(),
            client_message_id: sent(1).client_message_id,
            msg_id: sent(1).id,
            text: sent(1).text,
            quoted: sent(7),
            mentions: vec![],
        },
        GuiEvent::AttachmentSent {
            origin: Some((app.user_uin.clone(), epoch)),
            thread_id: GROUPS[2].into(),
            msg: ChatMessage {
                link_url: Some("https://example.invalid/file.png".into()),
                ..sent(2)
            },
        },
    ];
    for (index, event) in events.into_iter().enumerate() {
        dispatch(&mut app, &ctx, event);
        assert_eq!(app.test_thread_writes.len(), 1);
        commit(&mut app, &ctx, &mut store, Some(index))?;
    }
    assert_eq!(
        store.timeline_page(GROUPS[0], None, 10)?[0].sticker_id,
        Some(17)
    );
    assert_eq!(
        store.timeline_page(GROUPS[1], None, 10)?[0].reply_to_id,
        Some(sent(7).id)
    );
    assert_eq!(
        store.timeline_page(GROUPS[2], None, 10)?[0]
            .link_url
            .as_deref(),
        Some("https://example.invalid/file.png")
    );
    Ok(())
}

#[test]
fn echo_after_ack_replaces_provisional_id_and_receipt_time_on_disk() -> anyhow::Result<()> {
    for provisional in [true, false] {
        let (mut app, ctx, mut store) = fixture()?;
        let epoch = app.thread_persist_epoch;
        dispatch(&mut app, &ctx, ack(0, epoch, provisional));
        commit(&mut app, &ctx, &mut store, (!provisional).then_some(0))?;
        let before = store.messages_for(GROUPS[0], 100)?;
        assert_eq!(before.len(), 1);
        if !provisional {
            assert_eq!(before[0].msg_id, sent(0).id);
        }
        dispatch(&mut app, &ctx, echo(0));
        commit(&mut app, &ctx, &mut store, None)?;
        let rows = store.messages_for(GROUPS[0], 100)?;
        assert_eq!(rows.len(), 1); // (INV-4)
        assert_eq!(rows[0].msg_id, sent(0).id);
        assert_eq!(rows[0].ts, sent(0).ts);
    }
    Ok(())
}

#[test]
fn composer_ack_from_previous_login_cannot_enter_same_group() -> anyhow::Result<()> {
    let (mut app, ctx, _) = fixture()?;
    let old = app.thread_persist_epoch;
    app.reset_account_editors();
    assert_ne!(old, app.thread_persist_epoch);
    dispatch(&mut app, &ctx, ack(0, old, false));
    assert!(app.threads.iter().all(|t| t.messages.is_empty()));
    assert!(app.test_thread_writes.is_empty());
    Ok(())
}

#[test]
fn identical_poll_after_ack_does_not_persist() -> anyhow::Result<()> {
    let (mut app, ctx, mut store) = fixture()?;
    dispatch(&mut app, &ctx, echo(0));
    commit(&mut app, &ctx, &mut store, Some(0))?;
    for poll in 1..=50 {
        dispatch(&mut app, &ctx, echo(0));
        assert!(app.test_thread_writes.is_empty(), "poll {poll}");
    }
    assert_eq!(store.messages_for(GROUPS[0], 100)?.len(), 1);
    Ok(())
}

/// Exercise the GUI command, SQLite commit, cache staging and blocking writer without a profile.
#[tokio::test]
async fn rush_replay_burst_and_dropped_writes_balance() -> anyhow::Result<()> {
    use crate::rush::{value, Metric::*};
    use worker::StartupCacheBatch;
    let (mut app, ctx, mut store) = fixture()?;
    assert!(!rush::enabled());
    rush::enable_test();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut pending = None;
    let mut now = tokio::time::Instant::now();
    let mut drain = |app: &mut ZaloGuiApp, now, slot: &mut Option<StartupCacheBatch>| -> anyhow::Result<()> {
        for cmd in std::mem::take(&mut app.test_thread_writes) {
            tx.send(cmd).map_err(|_| anyhow::anyhow!("fixture channel closed"))?;
        }
        while let Ok(cmd) = rx.try_recv() {
            let WorkerCmd::PersistThreads { probe, owner_uid, epoch, write, threads, startup_cache } = cmd
                else { panic!("unexpected command") };
            probe.unwrap().receive();
            let complete = startup_cache.is_none();
            let cache = worker::persist_snapshot(&mut store, &threads, startup_cache)?;
            let saved = StartupCacheBatch::finish_write(slot, &owner_uid, Some(cache), 0, now);
            dispatch(app, &ctx, GuiEvent::ThreadPersistenceFinished {
                owner_uid, epoch, write, complete, saved,
            });
        }
        Ok(())
    };
    dispatch(&mut app, &ctx, echo(0));
    drain(&mut app, now, &mut pending)?;
    for tick in 1..=50 {
        now += Duration::from_millis(1200);
        if pending.as_ref().is_some_and(|batch| batch.deadline() <= now) {
            assert_eq!(tick, 1);
            StartupCacheBatch::flush_with(&mut pending, |threads, _, _| {
                assert_eq!(rush::rows(threads), 1);
                Ok(CacheDeferredOk)
            }).await?;
        }
        dispatch(&mut app, &ctx, echo(0));
        assert!(app.test_thread_writes.is_empty(), "unexpected write at tick {tick}");
    }
    assert_eq!(value(Flushes), 1);
    assert_eq!(value(DeltaBuilds), 1);
    let mut metadata = groups().next().unwrap();
    metadata.name = "Tên mới".into();
    dispatch(&mut app, &ctx, GuiEvent::ThreadsUpdated(vec![metadata]));
    dispatch(&mut app, &ctx, echo(1));
    dispatch(&mut app, &ctx, echo(2));
    assert_eq!(value(PendingWrites), 3);
    assert_eq!(value(PendingDbRows), 2);
    assert_eq!(value(PendingCacheRows), 6);
    drain(&mut app, now, &mut pending)?;
    assert_eq!(pending.as_ref().unwrap().deadline(), now + Duration::from_millis(900));
    assert_eq!(value(Staged), 4);
    assert_eq!(value(DbOk), 4);
    assert_eq!(value(Replaced), 2);
    dispatch(&mut app, &ctx, echo(5));
    let WorkerCmd::PersistThreads { probe, .. } = app.test_thread_writes.pop().unwrap()
        else { panic!("unexpected command") };
    probe.unwrap().receive();
    assert!(!StartupCacheBatch::finish_write(&mut pending, "owner", None, 1, now));
    assert_eq!(value(DbErr), 1);
    let (payload_tx, payload_rx) = std::sync::mpsc::sync_channel(1);
    StartupCacheBatch::flush_with(&mut pending, move |threads, _, _| {
        payload_tx.send(serde_json::to_vec(threads)?)?;
        Ok(CacheDeferredOk)
    }).await?;
    let saved: Vec<Thread> = serde_json::from_slice(&payload_rx.try_recv()?)?;
    assert_eq!(rush::rows(&saved), 3);
    assert!(saved.iter().any(|t| t.id == GROUPS[0] && t.name == "Tên mới"));
    assert_eq!(value(Flushes), 2);
    assert_eq!(value(CacheDeferredOk), 2);
    assert_eq!(value(Dequeued), 5);
    assert_eq!(value(DeltaBuilds), 5);
    dispatch(&mut app, &ctx, echo(3));
    let (closed, receiver) = tokio::sync::mpsc::unbounded_channel();
    drop(receiver);
    assert!(closed.send(app.test_thread_writes.pop().unwrap()).is_err());
    assert_eq!(value(Dropped), 1);
    dispatch(&mut app, &ctx, echo(4));
    let WorkerCmd::PersistThreads { probe, owner_uid, .. } = app.test_thread_writes.pop().unwrap()
        else { panic!("unexpected command") };
    probe.unwrap().receive();
    assert!(!StartupCacheBatch::owner_matches(Some("another-owner"), &owner_uid));
    assert_eq!(value(WrongOwner), 1);
    assert_eq!(value(Dequeued), value(DbOk) + value(DbErr) + value(WrongOwner));
    assert_eq!(value(DeltaBuilds), value(Dequeued) + value(Dropped));
    for (revision, active) in [(0, "owner"), (1, "different")] {
        StartupCacheBatch::finish_write(&mut pending, "owner", Some(Vec::new()), revision, now);
        StartupCacheBatch::flush_with(&mut pending, move |_, owner, rev| {
            crate::chat::deferred_cache_skip(owner, rev, 1, || Some(active.into()))
                .ok_or_else(|| anyhow::anyhow!("unsafe write"))
        }).await?;
    }
    assert_eq!(value(CacheSkipRevision), 1);
    assert_eq!(value(CacheSkipOwner), 1);
    StartupCacheBatch::finish_write(&mut pending, "owner", Some(Vec::new()), 1, now);
    let failure = StartupCacheBatch::flush_with(&mut pending, |_, _, _| {
        anyhow::bail!("simulated cache write failure")
    }).await;
    assert!(failure.is_err());
    assert_eq!(value(CacheDeferredErr), 1);
    assert_eq!(value(Flushes), value(CacheDeferredOk) + value(CacheDeferredErr)
        + value(CacheSkipOwner) + value(CacheSkipRevision));
    StartupCacheBatch::finish_write(&mut pending, "owner", Some(Vec::new()), 1, now);
    StartupCacheBatch::discard(&mut pending);
    assert_eq!(value(CacheDiscarded), 1);
    assert_eq!(value(Staged), value(Replaced) + value(Flushes) + value(CacheDiscarded));
    for gauge in [PendingWrites, PendingDbRows, PendingCacheRows] {
        assert_eq!(value(gauge), 0);
    }
    catch_up_finishes_with_its_own_write_while_live_messages_continue()?;
    Ok(())
}

// Share the single isolated probe test to avoid cross-test process counter races.
fn catch_up_finishes_with_its_own_write_while_live_messages_continue() -> anyhow::Result<()> {
    use crate::rush::{value, Metric::*};
    let (mut app, ctx, mut store) = fixture()?;
    let replay = value(LiveReplayRows);
    let added = value(LiveInsertedRows);
    let incoming = value(LiveIncomingRows);
    let changed = value(LiveChangedRows);
    let mut batch = groups().next().unwrap();
    let mut row = sent(0);
    row.is_outgoing = false;
    batch.messages.push(row.clone());
    batch.messages.push(row.clone());
    row.is_starred = true;
    batch.messages.push(row);
    dispatch(&mut app, &ctx, GuiEvent::ThreadsUpdated(vec![batch.clone()]));
    assert_eq!(value(LiveInsertedRows) - added, 1);
    assert_eq!(value(LiveIncomingRows) - incoming, 1);
    assert_eq!(value(LiveReplayRows) - replay, 1);
    assert_eq!(value(LiveChangedRows) - changed, 1);
    assert_eq!(app.threads.iter().map(|t| t.messages.len()).sum::<usize>(), 1); // (INV-4)
    commit(&mut app, &ctx, &mut store, None)?;
    let refreshed = |threads| GuiEvent::MessageQueuesRefreshed {
        account_uin: "owner".into(),
        threads,
        catch_up: rush::CatchUp::worker_done(true, false),
    };
    batch.messages = vec![app.threads.iter().find(|t| t.id == GROUPS[0]).unwrap().messages[0].clone()];
    dispatch(&mut app, &ctx, refreshed(vec![batch.clone()]));
    assert_eq!(value(CatchUpNoWrite), 1);
    assert!(app.test_thread_writes.is_empty());
    batch.messages.push(sent(3));
    dispatch(&mut app, &ctx, refreshed(vec![batch.clone()]));
    dispatch(&mut app, &ctx, echo(1));
    assert_eq!(value(CatchUpWorkerDone), 2);
    assert_eq!(value(CatchUpUiDone), 2);
    assert_eq!(value(CatchUpSqlOk), 0);
    assert_eq!(value(CatchUpPending), 1);
    assert_eq!(app.test_thread_writes.len(), 2);
    let WorkerCmd::PersistThreads { probe, threads, startup_cache, .. } = app.test_thread_writes.remove(0)
        else { panic!("missing catch-up command") };
    let marker = probe.unwrap().receive();
    let db_before = value(QueuedDbInserted);
    worker::persist_snapshot(&mut store, &threads, startup_cache)?;
    assert_eq!(value(QueuedDbInserted) - db_before, 1);
    marker.committed(true);
    assert_eq!(value(CatchUpSqlOk), 1);
    assert_eq!(value(CatchUpPending), 0);
    assert_eq!(value(PendingWrites), 1);
    assert!(value(CatchUpWorkerMs) > 0 && value(CatchUpUiMs) > 0 && value(CatchUpSqlMs) > 0);
    commit(&mut app, &ctx, &mut store, None)?;
    batch.messages.push(sent(6));
    dispatch(&mut app, &ctx, refreshed(vec![batch.clone()]));
    let WorkerCmd::PersistThreads { probe, .. } = app.test_thread_writes.pop().unwrap()
        else { panic!("missing failed command") };
    probe.unwrap().receive().committed(false);
    assert_eq!(value(CatchUpSqlErr), 1);
    batch.messages.push(sent(9));
    dispatch(&mut app, &ctx, refreshed(vec![batch]));
    app.test_thread_writes.clear();
    let stale = GuiEvent::MessageQueuesRefreshed {
        account_uin: "old".into(),
        threads: vec![],
        catch_up: rush::CatchUp::worker_done(true, false),
    };
    dispatch(&mut app, &ctx, stale);
    drop(rush::CatchUp::worker_done(true, true));
    drop(rush::CatchUp::worker_done(false, false));
    assert_eq!(value(CatchUpCancelled), 1);
    assert_eq!(value(CatchUpWorkerErr), 1);
    assert_eq!(value(CatchUpDropped), 2);
    assert_eq!(value(CatchUpPending), 0);
    assert_eq!(value(CatchUpWorkerDone), value(CatchUpSqlOk) + value(CatchUpSqlErr)
        + value(CatchUpNoWrite) + value(CatchUpDropped));
    let mut polled = groups().next().unwrap();
    polled.messages.push(sent(12));
    let poll = || GuiEvent::PolledThreads(vec![polled.clone()], rush::CatchUp::polled());
    app.event_tx.send(poll()).unwrap();
    dispatch(&mut app, &ctx, poll());
    assert_eq!(value(PollDelivered), 2);
    assert_eq!(value(PollApplied), 2);
    assert_eq!(value(PollPending), 2);
    assert_eq!(app.test_thread_writes.len(), 1);
    let WorkerCmd::PersistThreads { probe, threads, startup_cache, .. } = app.test_thread_writes.remove(0)
        else { panic!("missing polled write") };
    let marker = probe.unwrap().receive();
    worker::persist_snapshot(&mut store, &threads, startup_cache)?;
    marker.committed(true);
    assert_eq!(value(PollSqlOk), 2);
    dispatch(&mut app, &ctx, poll());
    assert_eq!(value(PollNoWrite), 1);
    drop(poll());
    assert_eq!(value(PollDropped), 1);
    assert_eq!(value(PollPending), 0);
    assert_eq!(value(CatchUpWorkerDone), 5);
    assert!(value(PollWorkerMs) > 0 && value(PollUiMs) > 0 && value(PollSqlMs) > 0);
    Ok(())
}

#[test]
fn metadata_only_refresh_survives_restart() -> anyhow::Result<()> {
    let (mut app, ctx, mut store) = fixture()?;
    dispatch(&mut app, &ctx, echo(0));
    commit(&mut app, &ctx, &mut store, Some(0))?;
    let mut update = groups().next().unwrap();
    update.name = "Đội thử nghiệm".into();
    update.avatar = Some("https://example.invalid/avatar.jpg".into());
    dispatch(
        &mut app,
        &ctx,
        GuiEvent::ThreadsUpdated(vec![update.clone()]),
    );
    let [WorkerCmd::PersistThreads {
        threads,
        startup_cache: Some(cache),
        ..
    }] = app.test_thread_writes.as_slice()
    else {
        panic!("expected a single incremental metadata write");
    };
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].id, update.id);
    assert!(threads[0].messages.is_empty());
    let cached = cache.iter().find(|t| t.id == update.id).unwrap();
    assert_eq!(cached.avatar, update.avatar);
    assert_eq!(cached.name, update.name);
    commit(&mut app, &ctx, &mut store, None)?;
    let mut reloaded = Vec::new();
    store.hydrate_threads(&mut reloaded, 100)?;
    let restored = reloaded.iter().find(|t| t.id == update.id).unwrap();
    assert_eq!(restored.name, update.name);
    assert_eq!(restored.messages.len(), 1);
    Ok(())
}

#[test]
fn matched_reaction_does_not_force_full_snapshot() -> anyhow::Result<()> {
    let (mut app, ctx, mut store) = fixture()?;
    dispatch(&mut app, &ctx, echo(0));
    commit(&mut app, &ctx, &mut store, Some(0))?;
    let reaction = || {
        GuiEvent::ReactionEventsReceived(vec![crate::reactions::ReactionEvent {
            message_id: sent(0).id,
            thread_id: GROUPS[0].into(),
            sender_id: "member".into(),
            event_id: "30001".into(),
            r_type: 20,
            ts: sent(0).ts + 1,
            ..Default::default()
        }])
    };
    dispatch(&mut app, &ctx, reaction());
    commit(&mut app, &ctx, &mut store, Some(0))?;
    dispatch(&mut app, &ctx, reaction());
    assert!(app.test_thread_writes.is_empty());
    for index in (1..300).step_by(3) {
        dispatch(&mut app, &ctx, echo(index));
        assert_eq!(app.test_thread_writes.len(), 1);
        commit(&mut app, &ctx, &mut store, Some(index))?;
    }
    let restored = store.timeline_page(GROUPS[0], None, 10)?;
    assert_eq!(restored[0].reaction_summaries.len(), 1);
    assert_eq!(restored[0].reaction_summaries[0].count, 1);
    assert_eq!(store.messages_for(GROUPS[1], 101)?.len(), 100);
    Ok(())
}
