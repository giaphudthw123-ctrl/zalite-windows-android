//! Bounded, order-preserving coalescing before merging realtime data into loaded history.
use super::*;
use std::time::Instant;

const MAX_EVENTS: usize = 64;
const MAX_MESSAGES: usize = 512;

/// Stored and synced messages may carry the account UID rather than the "0" self marker.
pub(super) fn mark_own_messages(thread: &mut Thread, own_uid: &str) {
    if own_uid.is_empty() || own_uid == "0" {
        return;
    }
    let numeric_uid = own_uid.parse::<u64>().ok();
    for message in &mut thread.messages {
        if message.is_outgoing {
            continue;
        }
        message.is_outgoing = match &message.wire_ref.sender {
            Some(serde_json::Value::String(sender)) => sender == own_uid,
            Some(serde_json::Value::Number(sender)) => numeric_uid.is_some_and(|id| sender.as_u64() == Some(id)),
            _ => false,
        };
    }
}

pub(super) fn counts_as_unread(message: &ChatMessage, last_seen: &str) -> bool {
    !message.is_outgoing
        && (last_seen.is_empty()
            || matches!(
                crate::unread::compare_ids(&message.id, last_seen),
                Some(std::cmp::Ordering::Greater) | None
            ))
}

pub(super) fn is_new_arrival(message: &ChatMessage, last_seen: &str, session_started_ms: i64) -> bool {
    crate::clock::normalize_ts_ms(message.ts) >= session_started_ms
        && counts_as_unread(message, last_seen)
}

pub(super) fn should_queue_unread(realtime: bool, is_visible_chat: bool) -> bool {
    realtime && !is_visible_chat
}

/// Preserve contact-selection semantics without copying its loaded message history.
pub(super) fn selection_identity(thread: &Thread) -> Thread {
    Thread {
        id: thread.id.clone(),
        name: thread.name.clone(),
        avatar: thread.avatar.clone(),
        is_group: thread.is_group,
        presentation: Default::default(),
        unread: Default::default(),
        preview: String::new(),
        time: String::new(),
        messages: Vec::new(),
    }
}

/// Drain only consecutive chat updates; hold the first barrier for the next iteration.
#[cfg(test)]
fn coalesce(
    first: Vec<Thread>,
    rx: &Receiver<GuiEvent>,
    deferred: &mut Option<GuiEvent>,
) -> Vec<Thread> {
    coalesce_tracked(first, rx, deferred, &mut rush::CatchUp::default())
}

pub(super) fn coalesce_tracked(
    first: Vec<Thread>,
    rx: &Receiver<GuiEvent>,
    deferred: &mut Option<GuiEvent>,
    marker: &mut rush::CatchUp,
) -> Vec<Thread> {
    let mut threads = Vec::new();
    let mut indices = HashMap::new();
    let mut messages: usize = first.iter().map(|t| t.messages.len()).sum();
    append(&mut threads, &mut indices, first);
    for _ in 1..MAX_EVENTS {
        if messages >= MAX_MESSAGES {
            break;
        }
        match rx.try_recv() {
            Ok(GuiEvent::ThreadsUpdated(next)) => {
                let count: usize = next.iter().map(|t| t.messages.len()).sum();
                if messages.saturating_add(count) > MAX_MESSAGES {
                    *deferred = Some(GuiEvent::ThreadsUpdated(next));
                    break;
                }
                messages += count;
                append(&mut threads, &mut indices, next);
            }
            Ok(GuiEvent::PolledThreads(next, poll)) => {
                let count: usize = next.iter().map(|t| t.messages.len()).sum();
                if messages.saturating_add(count) > MAX_MESSAGES {
                    *deferred = Some(GuiEvent::PolledThreads(next, poll));
                    break;
                }
                marker.absorb(poll);
                messages += count;
                append(&mut threads, &mut indices, next);
            }
            Ok(barrier) => {
                *deferred = Some(barrier);
                break;
            }
            Err(_) => break,
        }
    }
    threads
}

fn append(target: &mut Vec<Thread>, indices: &mut HashMap<String, usize>, updates: Vec<Thread>) {
    for mut thread in updates {
        if let Some(&index) = indices.get(&thread.id) {
            let staged = &mut target[index];
            let mut messages = std::mem::take(&mut staged.messages);
            let next_messages = std::mem::take(&mut thread.messages);
            // Reconcile raw message updates only once, against the real loaded history.
            // This preserves reaction/recall snapshot order and avoids rebuilding its index.
            crate::chat::merge_thread_into(staged, thread, true);
            messages.extend(next_messages);
            staged.messages = messages;
        } else {
            // Empty/placeholder identities must not collapse unrelated contacts.
            if !thread.id.is_empty() && thread.id != "0" {
                indices.insert(thread.id.clone(), target.len());
            }
            target.push(thread);
        }
    }
}

/// Keep a continuously fed realtime queue from monopolizing the UI thread.
pub(super) fn frame_budget_exhausted(start: Instant) -> bool {
    start.elapsed() >= Duration::from_millis(8)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn delta(n: usize) -> Thread {
        Thread {
            id: "thread-fixture".into(),
            name: "Nhóm thử nghiệm".into(),
            preview: String::new(),
            time: String::new(),
            avatar: None,
            is_group: true,
            presentation: Default::default(),
            unread: Default::default(),
            messages: vec![ChatMessage {
                id: format!("{}", 100000 + n),
                ts: n as i64,
                text: format!("Tin thử {n}"),
                ..Default::default()
            }],
        }
    }

    #[test]
    fn only_the_current_account_uid_marks_legacy_messages_outgoing() {
        let mut thread = delta(1);
        thread.messages = [serde_json::json!("9007199254740993"), serde_json::json!(9007199254740993_u64), serde_json::json!("someone-else"), serde_json::Value::Null]
            .into_iter().map(|sender| ChatMessage {
                wire_ref: crate::message_model::WireMessageRef::from_raw(&serde_json::json!({"uidFrom": sender})),
                ..Default::default()
            }).collect();
        mark_own_messages(&mut thread, "9007199254740993");
        assert_eq!(thread.messages.iter().map(|m| m.is_outgoing).collect::<Vec<_>>(), [true, true, false, false]);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn first_realtime_message_coalesced_twice_has_one_row_and_badge() {
        let ctx = egui::Context::default();
        let mut app = ZaloGuiApp::test_stub(&ctx);
        app.is_logged_in = true;
        app.user_uin = "fixture-owner".into();
        app.settings.enable_notifications = false;
        app.settings.block_seen = true;
        app.media_hidden = true;
        app.unread_since_ms = 0;
        for _ in 0..2 {
            app.event_tx.send(GuiEvent::ThreadsUpdated(vec![delta(1)])).unwrap();
        }
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.check_events(ctx));
        assert_eq!(app.threads[0].messages.len(), 1);
        assert_eq!(app.unread_counts.get("thread-fixture"), Some(&1));
        assert!(app.event_rx.try_recv().is_err());
    }

    #[test]
    fn an_out_of_order_self_message_does_not_recount_loaded_incoming_history() {
        let mut loaded = delta(2);
        let mut update = delta(1);
        update.messages[0].wire_ref.sender = Some(serde_json::json!("1234"));
        mark_own_messages(&mut update, "1234");
        crate::chat::merge_thread_into_observing(&mut loaded, update, true, |inserted| {
            assert_eq!(inserted.len(), 1);
            assert!(!counts_as_unread(&inserted[0], ""));
        });
        assert!(!loaded.messages.last().unwrap().is_outgoing);
    }

    #[test]
    fn restored_history_and_the_visible_chat_never_queue_unread() {
        assert!(!should_queue_unread(false, false));
        assert!(!should_queue_unread(true, true));
        assert!(should_queue_unread(true, false));
        let mut message = delta(1).messages.remove(0);
        message.ts = 1_800_000_000_000;
        assert!(!is_new_arrival(&message, "", message.ts + 1));
        assert!(is_new_arrival(&message, "", message.ts));
    }

    #[test]
    fn reopening_with_301_october_messages_retains_history_without_an_unread_badge() {
        let started = chrono::DateTime::parse_from_rfc3339("2026-12-14T19:00:00+07:00")
            .unwrap().timestamp_millis();
        let october = chrono::DateTime::parse_from_rfc3339("2026-10-23T17:20:00+07:00")
            .unwrap().timestamp_millis();
        let mut stored = selection_identity(&delta(0));
        let mut history = selection_identity(&stored);
        history.messages = (1..=301).map(|n| {
            let mut message = delta(n).messages.remove(0);
            message.ts = october + n as i64 * 1_000;
            message
        }).collect();
        crate::chat::merge_thread_into_observing(&mut stored, history, true, |inserted| {
            assert_eq!(inserted.len(), 301);
            assert!(!should_queue_unread(false, false));
            assert_eq!(inserted.iter().filter(|message| is_new_arrival(message, "", started)).count(), 0);
        });
        assert_eq!(stored.messages.len(), 301);

        let mut realtime = delta(302);
        realtime.messages[0].ts = started + 1_000;
        crate::chat::merge_thread_into_observing(&mut stored, realtime, true, |inserted| {
            assert_eq!(inserted.iter().filter(|message| is_new_arrival(message, "", started)).count(), 1);
            assert!(should_queue_unread(true, false));
            assert!(!should_queue_unread(true, true));
        });
    }
    #[test]
    fn burst_preserves_all_messages_and_control_event_order() {
        let (tx, rx) = channel();
        for n in 1..1000 {
            tx.send(GuiEvent::ThreadsUpdated(vec![delta(n)]))
                .ok()
                .unwrap();
        }
        tx.send(GuiEvent::StatusUpdate("barrier".into()))
            .ok()
            .unwrap();
        tx.send(GuiEvent::ThreadsUpdated(vec![delta(1000)]))
            .ok()
            .unwrap();
        let mut next = None;
        let mut target = selection_identity(&delta(0));
        let mut event = Some(GuiEvent::ThreadsUpdated(vec![delta(0)]));
        let mut batches = 0;
        while let Some(GuiEvent::ThreadsUpdated(first)) = event {
            for thread in coalesce(first, &rx, &mut next) {
                crate::chat::merge_thread_into(&mut target, thread, true);
            }
            batches += 1;
            event = next.take().or_else(|| rx.try_recv().ok());
        }
        assert_eq!(target.messages.len(), 1000);
        assert!(batches <= 16);
        assert!(matches!(event, Some(GuiEvent::StatusUpdate(ref s)) if s=="barrier"));
        assert!(matches!(rx.try_recv(), Ok(GuiEvent::ThreadsUpdated(_))));
        for (n, message) in target.messages.iter().enumerate() {
            assert_eq!(message.id, format!("{}", 100000 + n));
        }
    }
    #[test]
    fn metadata_snapshot_and_redelivery_keep_identity_without_history_copy() {
        let mut full = delta(1);
        full.messages.extend(delta(2).messages);
        let identity = selection_identity(&full);
        assert!(identity.messages.is_empty());
        assert!(crate::chat::threads_represent_same_contact(
            &full, &identity
        ));
        let (tx, rx) = channel();
        tx.send(GuiEvent::ThreadsUpdated(vec![delta(1)]))
            .ok()
            .unwrap();
        let batch = coalesce(vec![delta(1)], &rx, &mut None);
        assert_eq!(batch[0].messages.len(), 2);
        let mut loaded = selection_identity(&batch[0]);
        for update in batch {
            crate::chat::merge_thread_into(&mut loaded, update, true);
        }
        assert_eq!(loaded.messages.len(), 1);
    }
    #[test]
    fn batched_delivery_and_recall_match_sequential_merges() {
        let original = delta(7);
        let mut delivered = delta(7);
        delivered.messages[0].delivery = crate::message_model::DeliveryState::Delivered;
        let mut read = delta(7);
        read.messages[0].delivery = crate::message_model::DeliveryState::Read;
        let mut recalled = delta(7);
        recalled.messages[0].text = "[Tin nhắn đã thu hồi]".into();
        let updates = vec![delivered, read, recalled];
        let mut sequential = original.clone();
        for thread in updates.clone() {
            crate::chat::merge_thread_into(&mut sequential, thread, true);
        }
        assert_eq!(sequential.messages[0].text, "[Đã thu hồi] Tin thử 7");
        let (tx, rx) = channel();
        for thread in updates.iter().skip(1) {
            tx.send(GuiEvent::ThreadsUpdated(vec![thread.clone()]))
                .ok()
                .unwrap();
        }
        let mut candidate = original;
        for thread in coalesce(vec![updates[0].clone()], &rx, &mut None) {
            crate::chat::merge_thread_into(&mut candidate, thread, true);
        }
        assert_eq!(
            serde_json::to_value(sequential).unwrap(),
            serde_json::to_value(candidate).unwrap()
        );
    }

    #[test]
    #[ignore = "explicit burst benchmark workload"]
    fn realtime_burst_merge_measurement() {
        let history: Vec<_> = (0..10000).map(|n| delta(n).messages.remove(0)).collect();
        let mut base = delta(0);
        base.messages = history;
        let mut candidate = base.clone();
        let start = Instant::now();
        for n in 10000..11000 {
            let _selection = base.clone();
            crate::chat::merge_thread_into(&mut base, delta(n), true);
        }
        let baseline_us = start.elapsed().as_micros();
        let (tx, rx) = channel();
        for n in 10000..11000 {
            tx.send(GuiEvent::ThreadsUpdated(vec![delta(n)]))
                .ok()
                .unwrap();
        }
        let start = Instant::now();
        let mut deferred = None;
        let mut batches = 0;
        while let Some(GuiEvent::ThreadsUpdated(first)) =
            deferred.take().or_else(|| rx.try_recv().ok())
        {
            let _selection = selection_identity(&candidate);
            for thread in coalesce(first, &rx, &mut deferred) {
                crate::chat::merge_thread_into(&mut candidate, thread, true);
            }
            batches += 1;
        }
        let candidate_us = start.elapsed().as_micros();
        assert_eq!(
            base.messages.iter().map(|m| &m.id).collect::<Vec<_>>(),
            candidate.messages.iter().map(|m| &m.id).collect::<Vec<_>>()
        );
        assert_eq!(candidate.messages.len(), 11000);
        println!("{{\"task\":\"realtime_burst_merge\",\"history\":10000,\"incoming\":1000,\"baseline_us\":{baseline_us},\"candidate_us\":{candidate_us},\"batches\":{batches}}}");
    }
}
