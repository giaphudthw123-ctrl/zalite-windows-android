use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalHistoryPage {
    Recent,
    Before { ts: i64, id: String },
    PreviouslyLoaded(i64),
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[test]
    fn drawer_restore_pins_only_a_reader_already_at_the_tail() {
        let ctx = egui::Context::default();
        for (reading, searching, pin) in [(false, false, true), (true, false, false), (false, true, false)] {
            let mut app = ZaloGuiApp::test_stub(&ctx);
            app.user_uin = "owner".into();
            app.is_logged_in = true;
            app.threads = vec![Thread {
                id: "room".into(),
                messages: vec![ChatMessage { id: "2".into(), ts: 2, text: "tail".into(), ..Default::default() }],
                ..Default::default()
            }];
            app.info_drawer_open = true;
            app.chat_reading_history = reading;
            app.in_chat_search_open = searching;
            app.history_pages.pending = Some((7, "room".into(), LocalHistoryPage::PreviouslyLoaded(1)));
            app.finish_local_history(&ctx, "owner", 7, "room", Some(vec![ChatMessage {
                id: "1".into(), ts: 1, text: "old".into(), ..Default::default()
            }]));
            assert_eq!(app.threads[0].messages.len(), 2);
            assert_eq!(app.force_scroll_to_bottom, pin);
        }
    }

    #[test]
    fn local_page_repairs_a_matching_blank_without_inserting_a_second_row() {
        let ctx = egui::Context::default();
        let mut app = ZaloGuiApp::test_stub(&ctx);
        app.user_uin = "owner".into();
        let stub = ChatMessage { id: "123".into(), ts: 2, is_outgoing: true, ..Default::default() };
        app.threads = vec![Thread { id: "room".into(), messages: vec![stub.clone()], ..Default::default() }];
        app.history_pages.pending = Some((7, "room".into(), LocalHistoryPage::Recent));
        app.finish_local_history(&ctx, "owner", 7, "room", Some(vec![ChatMessage {
            text: "Nội dung cũ".into(), ..stub
        }]));
        assert_eq!(app.threads[0].messages.len(), 1);
        assert_eq!(app.threads[0].messages[0].text, "Nội dung cũ");
        assert_eq!(app.threads[0].preview, "Nội dung cũ");
    }

    #[test]
    fn tray_releases_only_the_latest_committed_history_and_keeps_the_draft() {
        let ctx = egui::Context::default();
        let mut app = ZaloGuiApp::test_stub(&ctx);
        app.is_logged_in = true;
        app.input_message = "Bản nháp vẫn ở đây".into();
        app.threads = [("active", 100), ("cold", 200)].into_iter().map(|(id, offset)| Thread {
            id: id.into(),
            messages: (0..80).map(|i| ChatMessage {
                id: (offset + i).to_string(),
                ts: offset + i,
                ..Default::default()
            }).collect(),
            ..Default::default()
        }).collect();
        let old = app.history_pages.queued_write();
        let current = app.history_pages.queued_write();
        app.history_pages.acknowledge(old, true);
        app.release_saved_history(true);
        assert_eq!(app.threads[1].messages.len(), 80);
        app.history_pages.acknowledge(current, false);
        app.release_saved_history(true);
        assert_eq!(app.threads[1].messages.len(), 80);
        app.history_pages.acknowledge(current, true);
        app.chat_reading_history = true;
        app.release_saved_history(true);
        assert_eq!(app.threads[0].messages.len(), 80);
        assert_eq!(app.threads[1].messages.len(), 20);
        assert_eq!(app.input_message, "Bản nháp vẫn ở đây");
        assert_eq!(app.history_pages.released["cold"], 200);
        app.chat_reading_history = false;
        app.release_saved_history(true);
        assert_eq!(app.threads[0].messages.len(), 20);
    }
}

struct ReleasedSearch {
    query: String,
    include_hidden: bool,
    requested_at: std::time::Instant,
    token: Option<u64>,
    hits: Vec<(String, String, String, i64)>,
}

#[derive(Default)]
pub(super) struct HistoryPages {
    latest_write: u64,
    saved_write: Option<u64>,
    last_trim: Option<(u64, Option<String>)>,
    recent_chat: Option<String>,
    next_request: u64,
    pending: Option<(u64, String, LocalHistoryPage)>,
    released: HashMap<String, i64>,
    search: Option<ReleasedSearch>,
}

impl HistoryPages {
    pub(super) fn reset(&mut self) {
        *self = Self { next_request: self.next_request, ..Self::default() };
    }

    pub(super) fn queued_write(&mut self) -> u64 {
        self.latest_write = self.latest_write.wrapping_add(1);
        self.latest_write
    }

    pub(super) fn acknowledge(&mut self, write: u64, safe: bool) {
        self.saved_write = safe.then_some(write);
    }

    pub(super) fn suspend(&mut self) {
        self.pending = None;
        self.recent_chat = None;
        self.reset_search();
    }

    fn reset_search(&mut self) {
        self.search = None;
    }

    pub(super) fn finish_search(&mut self, token: u64, hits: Vec<(String, String, String, i64)>) {
        if let Some(search) = self.search.as_mut().filter(|s| s.token == Some(token)) {
            search.hits = hits;
        }
    }

    pub(super) fn search_hits(&self) -> &[(String, String, String, i64)] {
        self.search.as_ref().map_or(&[], |search| search.hits.as_slice())
    }
}

impl ZaloGuiApp {
    pub(super) fn release_saved_history(&mut self, hidden: bool) {
        if !cfg!(target_os = "windows") || !self.is_logged_in || self.thread_persist_pending.is_some()
            || self.history_pages.saved_write != Some(self.history_pages.latest_write)
        {
            return;
        }
        // Preserve an active reading position, explicit lookup or attachment drawer.
        let selected = self.threads.get(self.selected_thread_index).map(|thread| thread.id.clone());
        let keep = if !hidden || self.chat_reading_history || self.quote_jump.is_some()
            || self.in_chat_search_open || self.filter_starred_only
        {
            selected
        } else {
            None
        };
        let trim = (self.history_pages.latest_write, keep);
        if self.history_pages.last_trim.as_ref() == Some(&trim) {
            return;
        }
        for thread in &mut self.threads {
            if trim.1.as_deref() == Some(thread.id.as_str()) {
                continue;
            }
            let tail = crate::store::MessageStore::PRELOAD_MSGS;
            if thread.messages.len() > tail {
                let first = thread.messages[0].ts;
                let saved = self.history_pages.released.entry(thread.id.clone()).or_insert(first);
                *saved = (*saved).min(first);
                thread.messages = thread.messages.split_off(thread.messages.len() - tail);
                self.history_reached_start.remove(&thread.id);
                if self.history_pages.recent_chat.as_deref() == Some(&thread.id) {
                    self.history_pages.recent_chat = None;
                }
            }
        }
        self.history_pages.last_trim = Some(trim);
        rush::history(&self.threads, self.selected_thread_index);
    }

    pub(super) fn load_recent_chat_page(&mut self, thread_id: &str) {
        if !cfg!(target_os = "windows") {
            return;
        }
        if self.history_pages.pending.as_ref().is_some_and(|(_, id, _)| id == thread_id) {
            return;
        }
        // These existing views cover previously loaded rows, including rows outside the timeline viewport.
        if self.info_drawer_open || self.in_chat_search_open || self.filter_starred_only {
            if let Some(&from) = self.history_pages.released.get(thread_id) {
                self.request_local_history(thread_id, LocalHistoryPage::PreviouslyLoaded(from));
                return;
            }
        }
        if self.history_pages.recent_chat.as_deref() == Some(thread_id) {
            return;
        }
        if self.threads.get(self.selected_thread_index)
            .is_some_and(|thread| thread.messages.len() >= CHAT_RENDER_STEP)
            || self.request_local_history(thread_id, LocalHistoryPage::Recent)
        {
            self.history_pages.recent_chat = Some(thread_id.to_owned());
        }
    }

    pub(super) fn load_older_chat_page(&mut self, thread_id: &str) -> bool {
        let Some(thread) = self.threads.get(self.selected_thread_index).filter(|t| t.id == thread_id) else {
            return false;
        };
        let Some(oldest) = thread.messages.iter().filter(|message| !message.id.is_empty())
            .min_by_key(|message| (message.ts, message.id.as_str())) else {
            return false;
        };
        self.request_local_history(thread_id, LocalHistoryPage::Before { ts: oldest.ts, id: oldest.id.clone() })
    }

    pub(super) fn reload_for_quote(&mut self, thread_id: &str, reference: String) -> bool {
        let Some(&from) = self.history_pages.released.get(thread_id) else { return false; };
        if !self.request_local_history(thread_id, LocalHistoryPage::PreviouslyLoaded(from)) {
            return false;
        }
        self.quote_jump = Some(QuoteJump {
            thread_id: thread_id.to_owned(),
            reference,
            highlight_until: std::time::Instant::now() + Duration::from_secs(5),
            scroll_pending: true,
        });
        true
    }

    pub(super) fn quote_history_pending(&self, thread_id: &str) -> bool {
        self.history_pages.pending.as_ref().is_some_and(|(_, id, page)| {
            id == thread_id && matches!(page, LocalHistoryPage::PreviouslyLoaded(_))
        })
    }

    pub(super) fn search_released_chats(&mut self, ctx: &egui::Context, query: &str) {
        if query.chars().count() < 2 || self.history_pages.released.is_empty() {
            self.history_pages.reset_search();
            return;
        }
        let include_hidden = self.hidden_chat.granted;
        if self.history_pages.search.as_ref().is_none_or(|search| {
            search.query != query || search.include_hidden != include_hidden
        }) {
            self.history_pages.search = Some(ReleasedSearch {
                query: query.to_owned(), include_hidden, requested_at: std::time::Instant::now(),
                token: None, hits: Vec::new(),
            });
        }
        let Some(search) = self.history_pages.search.as_ref().filter(|search| search.token.is_none()) else { return; };
        let wait = Duration::from_millis(250).saturating_sub(search.requested_at.elapsed());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return;
        }
        let earliest = self.threads.iter().filter_map(|thread| {
            let from = self.history_pages.released.get(&thread.id)?;
            (!self.is_thread_hidden(thread) || include_hidden).then(|| (thread.id.clone(), *from))
        }).collect();
        let token = self.history_pages.next_request.wrapping_add(1);
        if WORKER_TX.get().is_some_and(|tx| tx.send(WorkerCmd::SearchReleasedHistory {
            owner_uid: self.user_uin.clone(), query: query.to_owned(), token, earliest,
        }).is_ok()) {
            self.history_pages.next_request = token;
            if let Some(search) = &mut self.history_pages.search {
                search.token = Some(token);
            }
        }
    }

    fn request_local_history(&mut self, thread_id: &str, page: LocalHistoryPage) -> bool {
        let Some(tx) = WORKER_TX.get() else { return false; };
        let request = self.history_pages.next_request.wrapping_add(1);
        if tx.send(WorkerCmd::ReadLocalHistoryPage {
            owner_uid: self.user_uin.clone(),
            request,
            thread_id: thread_id.to_owned(),
            page: page.clone(),
        }).is_err() {
            return false;
        }
        self.history_pages.next_request = request;
        self.history_pages.pending = Some((request, thread_id.to_owned(), page));
        true
    }

    #[cfg(test)]
    pub(super) fn simulate_drawer_restore(&mut self, ctx: &egui::Context, rows: Vec<ChatMessage>) {
        let id = self.threads[self.selected_thread_index].id.clone();
        let owner = self.user_uin.clone();
        self.history_pages.pending = Some((7, id.clone(), LocalHistoryPage::PreviouslyLoaded(1)));
        self.finish_local_history(ctx, &owner, 7, &id, Some(rows));
    }

    pub(super) fn finish_local_history(
        &mut self,
        ctx: &egui::Context,
        owner_uid: &str,
        request: u64,
        thread_id: &str,
        messages: Option<Vec<ChatMessage>>,
    ) {
        if owner_uid != self.user_uin || !self.history_pages.pending.as_ref()
            .is_some_and(|(id, thread, _)| *id == request && thread == thread_id)
        {
            return;
        }
        let Some((_, _, page)) = self.history_pages.pending.take() else { return; };
        let older = matches!(&page, LocalHistoryPage::Before { .. });
        if self.threads.get(self.selected_thread_index).is_none_or(|t| t.id != thread_id) {
            return;
        }
        let Some(mut messages) = messages else {
            self.history_pages.recent_chat = None;
            if older {
                self.history_auto_load_inflight = None;
                self.history_prepend_anchor = None;
            }
            return;
        };
        rush::add(Metric::LocalPageRows, messages.len() as u64);
        let thread = &mut self.threads[self.selected_thread_index];
        if matches!(page, LocalHistoryPage::PreviouslyLoaded(_)) {
            self.history_pages.released.remove(thread_id);
        }
        // A cache stub can overlap a complete SQLite row. Keep one copy and repair
        // the body before dropping overlaps, even if there are no new rows.
        let existing: HashMap<&str, usize> = thread.messages.iter().enumerate()
            .map(|(index, m)| (m.id.as_str(), index)).collect();
        let mut repairs = Vec::new();
        messages.retain_mut(|row| {
            let Some(&index) = existing.get(row.id.as_str()) else { return true; };
            if thread.messages[index].text.trim().is_empty() && !row.text.trim().is_empty() {
                repairs.push((index, std::mem::take(row)));
            }
            false
        });
        drop(existing);
        for (index, row) in repairs {
            if thread.messages[index].restore_missing_text(&row) {
                if index + 1 == thread.messages.len() {
                    thread.preview = thread.messages[index].text.replace('\n', " ");
                }
                self.shared_archive_cache = None;
                ctx.request_repaint();
            }
        }
        if older && messages.is_empty() {
            // Once local history is exhausted, use the existing service fallback.
            if WORKER_TX.get().is_some_and(|tx| tx.send(WorkerCmd::LoadGroupHistory {
                group_id: thread_id.to_owned(),
                is_group: thread.is_group,
                have: thread.messages.len(),
            }).is_ok()) {
                return;
            }
            self.history_auto_load_inflight = None;
            self.history_prepend_anchor = None;
            return;
        }
        if messages.is_empty() {
            if thread.messages.is_empty() && (thread.is_group || thread.name.contains("Cloud của tôi")) {
                if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::LoadGroupHistory {
                        group_id: thread_id.to_owned(), is_group: thread.is_group, have: 0,
                    });
                }
            }
            return;
        }
        if older && self.chat_render_window.0 == thread_id {
            self.chat_render_window.1 += messages.len();
            self.history_auto_load_inflight = None;
        }
        if !older && !self.chat_reading_history && self.quote_jump.is_none()
            && !self.in_chat_search_open && !self.filter_starred_only
        {
            self.force_scroll_to_bottom = true;
        }
        thread.messages.append(&mut messages);
        thread.messages.sort_by(|a, b| (a.ts, &a.id).cmp(&(b.ts, &b.id)));
        self.shared_archive_cache = None;
        self.history_pages.last_trim = None;
        rush::history(&self.threads, self.selected_thread_index);
        ctx.request_repaint();
    }
}
