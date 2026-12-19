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
