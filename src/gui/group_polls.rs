//! Own the currently opened poll and reject stale worker results.
use super::*;
use crate::chat::poll::{toggled_option_ids, PollCardData};

#[derive(Default)]
pub(super) struct GroupPollPanel {
    thread_id: String,
    poll_id: String,
    request_id: u64,
    pub(super) pending: bool,
    confirmed: Option<PollCardData>,
    needs_refresh: bool,
}

impl GroupPollPanel {
    pub(super) fn confirmed(&self, poll_id: &str) -> Option<&PollCardData> {
        self.confirmed.as_ref().filter(|_| self.poll_id == poll_id)
    }

    pub(super) fn for_thread(&self, thread_id: &str) -> Option<&Self> {
        (self.thread_id == thread_id).then_some(self)
    }

    pub(super) fn can_vote(&self) -> bool {
        !self.pending && !self.needs_refresh
    }

    pub(super) fn is_pending(&self, poll_id: &str) -> bool {
        self.pending && self.poll_id == poll_id
    }

    pub(super) fn reset(&mut self) {
        *self = Self { request_id: self.request_id, ..Default::default() };
    }

    pub(super) fn finish(&mut self, request_id: u64, result: Result<PollCardData, String>) -> Option<String> {
        if !self.pending || self.request_id != request_id {
            return None;
        }
        self.pending = false;
        match result {
            Ok(poll) if poll.poll_id.as_deref() == Some(self.poll_id.as_str()) => {
                self.confirmed = Some(poll);
                self.needs_refresh = false;
                None
            }
            Ok(_) => Some("Phản hồi thuộc bình chọn khác. Hãy tải lại.".into()),
            Err(error) => Some(error),
        }
    }
}

impl ZaloGuiApp {
    pub(super) fn finish_group_poll(&mut self, request_id: u64, result: Result<PollCardData, String>) {
        if !self.group_poll.pending || self.group_poll.request_id != request_id {
            return;
        }
        if let Some(error) = self.group_poll.finish(request_id, result) {
            self.show_toast(error);
            return;
        }
        let Some(detail) = self.group_poll.confirmed.as_ref() else { return; };
        let Some(group) = self.threads.iter_mut().find(|t| {
            t.is_group && t.id == self.group_poll.thread_id && !matches!(t.id.trim(), "" | "0")
        }) else { return; };
        let mut rows = HashSet::new();
        for message in &mut group.messages {
            if crate::chat::poll::confirm_message(message, detail) {
                rows.insert(message.id.clone());
            }
        }
        if !rows.is_empty() {
            let id = group.id.clone();
            self.queue_thread_persist(ThreadPersistScope::Changed(HashMap::from([(id, rows)])));
        }
    }

    pub(super) fn request_group_poll(&mut self, thread_id: &str, poll_id: String, option_id: Option<i64>) {
        if !self.is_logged_in || self.group_poll.pending {
            return;
        }
        let panel = &mut self.group_poll;
        let vote = if let Some(option_id) = option_id {
            let Some(poll) = panel.for_thread(thread_id).filter(|panel| panel.can_vote())
                .and_then(|panel| panel.confirmed(&poll_id)) else { return; };
            let Some(ids) = toggled_option_ids(poll, option_id) else { return; };
            Some((poll.clone(), ids))
        } else {
            None
        };
        let is_vote = vote.is_some();
        let request_id = panel.request_id.wrapping_add(1);
        let Some(worker) = WORKER_TX.get() else { return; };
        if worker.send(WorkerCmd::GroupPoll {
            owner_uid: self.user_uin.clone(), request_id, poll_id: poll_id.clone(), vote,
        }).is_err() {
            self.show_toast("Không gửi được yêu cầu bình chọn.");
            return;
        }
        if panel.thread_id != thread_id || panel.poll_id != poll_id {
            panel.reset();
        }
        panel.thread_id = thread_id.to_owned();
        panel.poll_id = poll_id;
        panel.request_id = request_id;
        panel.pending = true;
        panel.needs_refresh |= is_vote;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::poll::parse_poll_payload;

    /// Queue a result through the UI, then exercise the in-memory SQLite replay path.
    #[test]
    fn poll_result_survives_stale_history_and_reload_only_in_the_right_group() -> anyhow::Result<()> {
        use crate::chat::poll::parse_poll_from_message;
        use crate::store::{persist_threads, MessageStore};
        let ctx = egui::Context::default();
        let mut app = ZaloGuiApp::test_stub(&ctx);
        app.user_uin = "owner".into();
        app.is_logged_in = true;
        app.thread_persist_ready = true;
        let content = serde_json::json!({
            "poll_id": 77, "question": "Chọn ngày", "options": [
                {"option_id": 8, "content":"Thứ hai", "votes": 0, "voted":false}
            ]
        });
        let mut changed = content.clone();
        changed["options"][0]["votes"] = 3.into();
        changed["options"][0]["voted"] = true.into();
        let detail = parse_poll_payload(&changed, "").unwrap();
        let mut group = Thread {
            id: "group_A".into(),
            name: "Nhóm A".into(),
            is_group: true,
            messages: vec![ChatMessage {
                id: "101".into(), text: "Chọn ngày".into(), ts: 1_760_000_000_000,
                wire_ref: crate::message_model::WireMessageRef::from_raw(&serde_json::json!({
                    "msgType":"group.poll", "msgId":"101", "content":content
                })),
                ..Default::default()
            }],
            ..Default::default()
        };
        let old_page = group.clone();
        app.threads.push(group.clone());
        group.id = "group_B".into();
        group.name = "Nhóm B".into();
        group.messages[0].id = "102".into();
        app.threads.push(group);
        app.selected_thread_index = 1;
        app.group_poll = GroupPollPanel {
            thread_id: "group_A".into(), poll_id: "77".into(),
            request_id: 3, pending: true, needs_refresh: true, ..Default::default()
        };
        let finish = |app: &mut ZaloGuiApp, owner: &str, request_id, result| {
            app.event_tx.send(GuiEvent::GroupPollFinished {
                owner_uid: owner.into(), request_id, result,
            }).unwrap();
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.check_events(ctx));
        };
        finish(&mut app, "other", 3, Ok(detail.clone()));
        finish(&mut app, "owner", 2, Ok(detail.clone()));
        assert!(app.group_poll.pending);
        assert!(app.test_thread_writes.is_empty());
        finish(&mut app, "owner", 3, Ok(detail.clone()));
        assert_eq!(app.group_poll.confirmed("77"), Some(&detail));
        let [WorkerCmd::PersistThreads { threads, startup_cache: Some(_), .. }] =
            app.test_thread_writes.as_slice() else { panic!("confirmed poll must issue one row write") };
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].id, "group_A");
        assert_eq!(threads[0].messages.len(), 1);
        assert_eq!(threads[0].messages[0].id, "101");
        assert_eq!(parse_poll_from_message(&app.threads[1].messages[0]).unwrap().total_votes, 0);
        let mut store = MessageStore::open(":memory:")?;
        persist_threads(&mut store, threads)?;
        app.group_poll.reset();
        crate::chat::merge_thread_into(&mut app.threads[0], old_page.clone(), true);
        assert_eq!(parse_poll_from_message(&app.threads[0].messages[0]), Some(detail.clone()));
        persist_threads(&mut store, std::slice::from_ref(&old_page))?;
        let mut cache = vec![old_page];
        store.hydrate_threads(&mut cache, 5)?;
        assert_eq!(cache[0].messages.len(), 1); // (INV-4)
        let mut retained = cache[0].messages[0].clone();
        let mut restricted = detail.clone();
        restricted.hide_vote_preview = true;
        restricted.is_anonymous = true;
        assert!(crate::chat::poll::confirm_message(&mut retained, &restricted));
        let mut update = detail.clone();
        update.total_votes += 1;
        assert!(crate::chat::poll::confirm_message(&mut retained, &update));
        let protected = parse_poll_from_message(&retained).unwrap();
        assert!(protected.hide_vote_preview && protected.is_anonymous);
        assert_eq!(protected.total_votes, update.total_votes);
        restricted.closed = true;
        assert!(crate::chat::poll::confirm_message(&mut retained, &restricted));
        assert!(!crate::chat::poll::confirm_message(&mut retained, &detail));
        assert_eq!(parse_poll_from_message(&retained), Some(restricted));
        assert_eq!(parse_poll_from_message(&cache[0].messages[0]), Some(detail));
        Ok(())
    }

    #[test]
    fn stale_and_failed_vote_results_preserve_confirmed_choices() {
        let mut panel = GroupPollPanel {
            thread_id: "group-a".into(),
            poll_id: "77".into(),
            request_id: 2,
            pending: true,
            needs_refresh: true,
            confirmed: parse_poll_payload(&serde_json::json!({
                "poll_id": 77, "options": [{"option_id": 8, "content": "Phở", "voted": true}]
            }), ""),
        };
        assert!(panel.for_thread("group-b").is_none());
        assert!(panel.finish(1, Err("obsolete".into())).is_none());
        assert!(panel.pending);
        assert!(panel.finish(2, Err("offline".into())).is_some());
        assert_eq!(panel.confirmed("77").map(|poll| poll.options[0].voted), Some(true));
        assert!(!panel.can_vote());
        panel.reset();
        assert!(panel.confirmed("77").is_none());
        assert_eq!(panel.request_id, 2);
    }
}
