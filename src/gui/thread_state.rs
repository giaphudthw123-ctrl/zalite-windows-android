use super::*;
use std::time::Instant;

/// Explicit conversation state changes, confirmed by the server before saving locally.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ThreadChange {
    Pin(bool),
    Unread(bool),
}

struct PendingChange {
    request_id: u64,
    change: ThreadChange,
    is_group: bool,
    read_through: Option<String>,
    unread_before: usize,
}

#[derive(Default)]
pub(super) struct ThreadStateSync {
    pending: HashMap<String, PendingChange>,
    next_request_id: u64,
    pins: Option<Vec<String>>,
    pin_changes: HashMap<String, bool>,
    newest_pin_observation: Option<Instant>,
    manual_marks: Option<Vec<crate::unread::ManualUnreadMark>>,
    unread_changes: HashMap<String, bool>,
    newest_unread_observation: Option<Instant>,
}

impl ThreadStateSync {
    pub(super) fn reset(&mut self) {
        *self = Self { next_request_id: self.next_request_id, ..Self::default() };
    }

    pub(super) fn is_pending(&self, thread_id: &str) -> bool {
        self.pending.contains_key(thread_id)
    }

    pub(super) fn apply_pins(&self, threads: &mut [Thread]) -> bool {
        let mut changed = false;
        for thread in threads {
            let pinned = self.pin_changes.get(&thread.id).copied().or_else(|| {
                self.pins.as_ref().map(|pins| {
                    crate::chat::is_pinned_in_list(&thread.id, thread.is_group, pins)
                })
            });
            if let Some(pinned) = pinned {
                changed |= thread.presentation.pinned != pinned;
                thread.presentation.pinned = pinned;
            }
        }
        changed
    }

    pub(super) fn accept_pins(&mut self, requested_at: Instant, pins: Vec<String>) -> bool {
        if self.newest_pin_observation.is_some_and(|newer| requested_at <= newer)
            || self.pending.values().any(|pending| matches!(pending.change, ThreadChange::Pin(_)))
        {
            return false;
        }
        self.newest_pin_observation = Some(requested_at);
        self.pins = Some(pins);
        self.pin_changes.clear();
        true
    }

    pub(super) fn accept_manual_marks(
        &mut self, requested_at: Instant, marks: Vec<crate::unread::ManualUnreadMark>,
    ) -> bool {
        if self.newest_unread_observation.is_some_and(|newer| requested_at <= newer)
            || self.pending.values().any(|pending| matches!(pending.change, ThreadChange::Unread(_)))
        {
            return false;
        }
        self.newest_unread_observation = Some(requested_at);
        self.manual_marks = Some(marks);
        self.unread_changes.clear();
        true
    }

    pub(super) fn apply_manual_marks(&self, threads: &mut [Thread]) -> bool {
        let mut changed = false;
        for thread in threads {
            let marked = self.unread_changes.get(&thread.id).copied().or_else(|| {
                self.manual_marks.as_ref().map(|marks| {
                    marks.iter().any(|mark| {
                        let group = mark.thread_id.starts_with('g');
                        group == thread.is_group && crate::chat::is_pinned_in_list(
                            &thread.id, group, std::slice::from_ref(&mark.thread_id),
                        )
                    })
                })
            });
            if let Some(marked) = marked {
                changed |= thread.unread.marked_unread != marked;
                thread.unread.marked_unread = marked;
            }
        }
        changed
    }

    pub(super) fn remember_unread(&mut self, thread_id: &str, unread: bool) {
        self.newest_unread_observation = Some(Instant::now());
        self.unread_changes.insert(thread_id.to_owned(), unread);
    }

    pub(super) fn consumed_arrivals(&mut self, thread_id: &str) {
        if let Some(pending) = self.pending.get_mut(thread_id) {
            pending.unread_before = 0;
        }
    }
}

/// Only a successful response envelope should commit a local change.
pub(super) fn confirmed_response(value: &serde_json::Value) -> bool {
    value.get("error_code").is_some_and(|code| code.as_i64() == Some(0) || code.as_str() == Some("0"))
}

/// Recognize an authoritative empty list separately from an unknown or rejected payload.
pub(super) fn confirmed_pin_list(value: &serde_json::Value) -> Option<Vec<String>> {
    if value.get("error_code").is_some() && !confirmed_response(value) {
        return None;
    }
    let node = value.get("data").unwrap_or(value);
    let decoded;
    let node = if let Some(text) = node.as_str() {
        decoded = serde_json::from_str::<serde_json::Value>(text).ok()?;
        &decoded
    } else {
        node
    };
    if let Some(ids) = node.as_array() {
        let parsed = crate::chat::parse_pinned_conversations(node);
        return (!parsed.is_empty() || ids.is_empty()).then_some(parsed);
    }
    let mut has_list = false;
    for key in ["conversations", "pins", "pinned", "convs", "data", "list", "items"] {
        if let Some(list) = node.get(key).and_then(serde_json::Value::as_array) {
            if !list.is_empty() && crate::chat::parse_pinned_conversations(&node[key]).is_empty() {
                return None;
            }
            has_list = true;
        }
    }
    has_list.then(|| crate::chat::parse_pinned_conversations(node))
}

/// The read cursor may only advance to a server message ID.
pub(super) fn read_cursor(thread: &Thread) -> Option<&str> {
    thread.messages.iter().rev().find_map(|message| {
        crate::unread::compare_ids(&message.id, "0")
            .is_some_and(|order| order.is_gt())
            .then_some(message.id.as_str())
    })
}

impl ZaloGuiApp {
    pub(super) fn shown_unread_count(&self, thread: &Thread) -> usize {
        self.unread_counts.get(&thread.id).copied().unwrap_or(0)
            .max(usize::from(thread.unread.marked_unread))
    }

    pub(super) fn total_unread_count(&self) -> usize {
        self.threads.iter().map(|thread| self.shown_unread_count(thread)).sum()
    }

    pub(super) fn request_thread_change(&mut self, thread_id: String, is_group: bool, change: ThreadChange) {
        if self.thread_state_sync.is_pending(&thread_id) {
            return;
        }
        let Some(tx) = WORKER_TX.get().filter(|_| self.is_logged_in && !self.user_uin.is_empty()) else {
            self.show_toast("Chưa thể cập nhật hội thoại. Hãy thử lại.");
            return;
        };
        let request_id = self.thread_state_sync.next_request_id.wrapping_add(1);
        let read_through = self.threads.iter().find(|thread| thread.id == thread_id)
            .and_then(read_cursor).map(str::to_owned);
        let unread_before = self.unread_counts.get(&thread_id).copied().unwrap_or(0);
        let command = WorkerCmd::ChangeThreadState {
            owner_uid: self.user_uin.clone(),
            request_id,
            thread_id: thread_id.clone(),
            is_group,
            change,
        };
        if tx.send(command).is_err() {
            self.show_toast("Chưa thể cập nhật hội thoại. Hãy thử lại.");
            return;
        }
        self.thread_state_sync.next_request_id = request_id;
        self.thread_state_sync.pending.insert(thread_id, PendingChange {
            request_id, change, is_group, read_through, unread_before,
        });
    }

    pub(super) fn finish_thread_change(
        &mut self, ctx: &egui::Context, thread_id: &str, request_id: u64,
        change: ThreadChange, confirmed: bool,
    ) {
        let Some(pending) = self.thread_state_sync.pending.get(thread_id)
            .filter(|pending| pending.request_id == request_id && pending.change == change) else { return; };
        let is_group = pending.is_group;
        let read_through = pending.read_through.clone();
        let unread_before = pending.unread_before;
        self.thread_state_sync.pending.remove(thread_id);
        if !confirmed {
            self.show_toast("Zalo chưa xác nhận thay đổi hội thoại. Hãy thử lại.");
            return;
        }
        let Some(thread) = self.threads.iter_mut().find(|thread| thread.id == thread_id && thread.is_group == is_group) else {
            return;
        };
        let notice = match change {
            ThreadChange::Pin(pin) => {
                self.thread_state_sync.newest_pin_observation = Some(Instant::now());
                self.thread_state_sync.pin_changes.insert(thread_id.to_owned(), pin);
                thread.presentation.pinned = pin;
                if pin { "Đã ghim hội thoại" } else { "Đã bỏ ghim hội thoại" }
            }
            ThreadChange::Unread(unread) => {
                self.thread_state_sync.remember_unread(thread_id, unread);
                thread.unread.marked_unread = unread;
                if !unread {
                    if let Some(point) = read_through {
                        thread.unread.advance_seen(&point);
                    }
                    if let Some(count) = self.unread_counts.get_mut(thread_id) {
                        *count = count.saturating_sub(unread_before);
                        if *count == 0 {
                            self.unread_counts.remove(thread_id);
                        }
                    }
                }
                let count = self.total_unread_count();
                let name = crate::APP_DISPLAY_NAME;
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(if count == 0 {
                    name.to_owned()
                } else {
                    format!("({count}) {name}")
                }));
                if unread { "Đã đánh dấu chưa đọc" } else { "Đã đánh dấu đã đọc" }
            }
        };
        self.persist_threads_async();
        self.show_toast(notice);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_authoritative_pin_lists_can_clear_cached_pins() {
        assert_eq!(confirmed_pin_list(&json!({"error_code": 0, "data": {"pins": []}})), Some(vec![]));
        assert_eq!(confirmed_pin_list(&json!({"data": ["g7"]})), Some(vec!["g7".into()]));
        assert_eq!(confirmed_pin_list(&json!({"data": {"sequence": 1}})), None);
        assert_eq!(confirmed_pin_list(&json!({"error_code": 42, "data": []})), None);
        assert_eq!(confirmed_pin_list(&json!({"data": [null]})), None);
        assert!(!confirmed_response(&json!({})));
        assert!(!confirmed_response(&json!({"error_code": 12})));
    }

    #[test]
    fn newer_pin_snapshot_removes_a_pin_and_rejects_overtaken_snapshot() {
        let now = Instant::now();
        let mut sync = ThreadStateSync::default();
        let mut threads = [
            Thread { id: "7".into(), is_group: true, ..Default::default() },
            Thread { id: "7".into(), ..Default::default() },
        ];
        assert!(sync.accept_pins(now, vec!["g7".into()]));
        sync.apply_pins(&mut threads);
        assert!(threads[0].presentation.pinned);
        assert!(!threads[1].presentation.pinned);
        assert!(sync.accept_pins(now + Duration::from_millis(1), vec![]));
        assert!(!sync.accept_pins(now, vec!["g7".into()]));
        sync.apply_pins(&mut threads);
        assert!(!threads[0].presentation.pinned);
    }

    #[test]
    fn manual_unread_loads_once_and_ignores_snapshot_older_than_local_read() {
        let instant = Instant::now();
        let mut sync = ThreadStateSync::default();
        let mut threads = [
            Thread { id: "group_7".into(), is_group: true, ..Default::default() },
            Thread { id: "7".into(), ..Default::default() },
        ];
        let mark = crate::unread::ManualUnreadMark {
            thread_id: "g7".into(), client_message_id: String::new(), from_uid: String::new(),
        };
        assert!(sync.accept_manual_marks(instant, vec![mark.clone()]));
        sync.apply_manual_marks(&mut threads);
        assert!(threads[0].unread.marked_unread);
        assert!(!threads[1].unread.marked_unread);
        sync.remember_unread("group_7", false);
        assert!(!sync.accept_manual_marks(instant, vec![mark]));
        sync.apply_manual_marks(&mut threads);
        assert!(!threads[0].unread.marked_unread);
    }

    #[test]
    fn read_command_ignores_failed_or_stale_results_and_retains_new_arrivals() {
        let ctx = egui::Context::default();
        let mut app = ZaloGuiApp::test_stub(&ctx);
        let key = "peer";
        app.threads = vec![Thread { id: key.into(), ..Default::default() }];
        app.threads[0].unread.marked_unread = true;
        app.unread_counts.insert(key.into(), 3);
        let change = ThreadChange::Unread(false);
        let queue = |app: &mut ZaloGuiApp, request_id| {
            app.thread_state_sync.pending.insert(key.into(), PendingChange {
                request_id, change, is_group: false, read_through: Some("20".into()), unread_before: 2,
            });
        };
        queue(&mut app, 1);
        app.finish_thread_change(&ctx, key, 1, change, false);
        assert!(app.threads[0].unread.marked_unread);
        assert_eq!(app.total_unread_count(), 3);
        queue(&mut app, 2);
        app.finish_thread_change(&ctx, key, 1, change, true);
        assert!(app.threads[0].unread.marked_unread);
        app.finish_thread_change(&ctx, key, 2, change, true);
        assert!(!app.threads[0].unread.marked_unread);
        assert_eq!(app.threads[0].unread.last_seen_id.as_deref(), Some("20"));
        assert_eq!(app.total_unread_count(), 1);

        queue(&mut app, 3);
        app.unread_counts.remove(key);
        app.thread_state_sync.consumed_arrivals(key);
        app.unread_counts.insert(key.into(), 1);
        app.finish_thread_change(&ctx, key, 3, change, true);
        assert_eq!(app.total_unread_count(), 1);
    }
}
