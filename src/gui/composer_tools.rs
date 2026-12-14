use super::*;

pub(super) struct ContactPicker {
    thread: String,
    title: String,
    is_group: bool,
    search: String,
    selected: Option<crate::chat::SidebarMember>,
}

impl ZaloGuiApp {
    pub(super) fn open_contact_card_picker(&mut self, thread: &str, title: &str, is_group: bool) {
        self.contact_card_picker = Some(ContactPicker {
            thread: thread.into(),
            title: title.into(),
            is_group,
            search: String::new(),
            selected: None,
        });
    }

    pub(super) fn render_contact_card_picker(&mut self, ctx: &egui::Context) {
        let Some(mut picker) = self.contact_card_picker.take() else {
            return;
        };
        if !self
            .threads
            .get(self.selected_thread_index)
            .is_some_and(|thread| {
                thread.id == picker.thread
                    && (!self.is_thread_hidden(thread) || self.hidden_chat.granted)
            })
        {
            return;
        }
        let mut open = !ctx.input(|input| input.key_pressed(Key::Escape));
        let mut send = false;
        egui::Window::new("Gửi danh thiếp")
            .id(Id::new("composer_contact_card"))
            .open(&mut open)
            .collapsible(false)
            .default_width(340.0)
            .show(ctx, |ui| {
                ui.label(format!("Gửi tới {}", truncate_chars(&picker.title, 48)));
                ui.add(
                    egui::TextEdit::singleline(&mut picker.search).hint_text("Tìm trong danh bạ"),
                );
                let query = picker.search.trim().to_lowercase();
                let folded = fold_vn_search(&query);
                let mut contacts: Vec<_> = self
                    .threads
                    .iter()
                    .filter(|thread| {
                        !thread.is_group
                            && !self.is_thread_hidden(thread)
                            && !thread.name.contains("Cloud của tôi")
                            && !thread.id.is_empty()
                            && thread.id != "0"
                            && thread.id != self.user_uin
                            && thread.id.bytes().all(|byte| byte.is_ascii_digit())
                            && matches_vn_query(&thread.name, &query, &folded)
                    })
                    .collect();
                contacts.sort_unstable_by(|a, b| a.name.cmp(&b.name));
                if contacts.is_empty() {
                    ui.label("Không tìm thấy liên hệ.");
                } else {
                    egui::ScrollArea::vertical().max_height(280.0).show_rows(
                        ui,
                        24.0,
                        contacts.len(),
                        |ui, rows| {
                            for i in rows {
                                let contact = contacts[i];
                                let selected = picker
                                    .selected
                                    .as_ref()
                                    .is_some_and(|active| active.id == contact.id);
                                if ui
                                    .push_id(&contact.id, |ui| {
                                        ui.selectable_label(
                                            selected,
                                            truncate_chars(&contact.name, 60),
                                        )
                                    })
                                    .inner
                                    .clicked()
                                {
                                    picker.selected = Some(crate::chat::SidebarMember {
                                        id: contact.id.clone(),
                                        name: contact.name.clone(),
                                        avatar: contact.avatar.clone(),
                                        ..Default::default()
                                    });
                                }
                            }
                        },
                    );
                }
                send = ui
                    .add_enabled(
                        picker.selected.is_some(),
                        egui::Button::new("Gửi danh thiếp"),
                    )
                    .clicked();
            });
        if !open {
            self.composer_focus_pending = true;
            return;
        }
        if let Some(contact) = picker.selected.take_if(|_| send) {
            if WORKER_TX.get().is_some_and(|tx| {
                tx.send(WorkerCmd::SendContactCard {
                    account: self.user_uin.clone(),
                    thread: picker.thread.clone(),
                    is_group: picker.is_group,
                    contact: contact.clone(),
                })
                .is_ok()
            }) {
                self.composer_focus_pending = true;
                self.show_toast("Đang gửi danh thiếp…");
                return;
            }
            picker.selected = Some(contact);
            self.show_toast("Chưa thể gửi danh thiếp. Hãy thử lại.");
        }
        self.contact_card_picker = Some(picker);
    }

    pub(super) fn finish_contact_card(
        &mut self,
        thread: &str,
        result: Result<ChatMessage, String>,
    ) {
        match result {
            Ok(message) => {
                if let Some(target) = self.threads.iter_mut().find(|target| target.id == thread) {
                    target.preview = message.text.clone();
                    target.time = message.time.clone();
                    merge_sent_message(target, message);
                    self.persist_threads_async();
                }
                self.show_toast("Đã gửi danh thiếp");
            }
            Err(error) => self.show_toast(format!("Lỗi gửi danh thiếp: {error}")),
        }
    }

    pub(super) fn render_format_menu(&mut self, ui: &mut egui::Ui, composer_id: Id) {
        ui.menu_button(RichText::new("Aᴀ").strong(), |ui| {
            for (label, marker) in [
                ("In đậm", "**"),
                ("In nghiêng", "*"),
                ("Gạch chân", "__"),
                ("Gạch ngang", "~~"),
            ] {
                if ui.button(label).clicked() {
                    let mut state =
                        egui::TextEdit::load_state(ui.ctx(), composer_id).unwrap_or_default();
                    let end = egui::text::CCursor::new(self.input_message.chars().count());
                    let range = state
                        .cursor
                        .char_range()
                        .unwrap_or_else(|| egui::text::CCursorRange::one(end));
                    let [start, end] = range.sorted();
                    let caret =
                        wrap_text_format(&mut self.input_message, start.index, end.index, marker);
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(
                            egui::text::CCursor::new(caret),
                        )));
                    state.store(ui.ctx(), composer_id);
                    self.telex_state.invalidate();
                    self.composer_focus_pending = true;
                    ui.close_menu();
                }
            }
        })
        .response
        .on_hover_text("Định dạng tin nhắn");
    }

    pub(super) fn render_quick_emoji_menu(&mut self, ui: &mut egui::Ui, composer_id: Id) {
        ui.menu_button(RichText::new("☺").size(17.0), |ui| {
            egui::Grid::new("composer_quick_emoji_grid")
                .spacing(Vec2::splat(4.0))
                .show(ui, |ui| {
                    for (index, &(code, emoji)) in emoji_input::EMOJI_SHORTCUTS.iter().enumerate() {
                        let response = ui.add(
                            egui::Button::new(RichText::new(emoji).size(17.0))
                                .min_size(Vec2::splat(29.0)),
                        );
                        if response.on_hover_text(code).clicked() {
                            let mut state = egui::TextEdit::load_state(ui.ctx(), composer_id)
                                .unwrap_or_default();
                            let end = egui::text::CCursor::new(self.input_message.chars().count());
                            let [start, end] = state
                                .cursor
                                .char_range()
                                .unwrap_or_else(|| egui::text::CCursorRange::one(end))
                                .sorted();
                            let byte_at = |index| {
                                self.input_message
                                    .char_indices()
                                    .nth(index)
                                    .map_or(self.input_message.len(), |(byte, _)| byte)
                            };
                            let bytes = byte_at(start.index)..byte_at(end.index);
                            self.input_message.replace_range(bytes, emoji);
                            let caret =
                                egui::text::CCursor::new(start.index + emoji.chars().count());
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(caret)));
                            state.store(ui.ctx(), composer_id);
                            self.telex_state.invalidate();
                            self.composer_focus_pending = true;
                            ui.close_menu();
                        }
                        if index % 6 == 5 {
                            ui.end_row();
                        }
                    }
                });
        })
        .response
        .on_hover_text("Emoji nhanh");
    }
}

fn wrap_text_format(text: &mut String, start: usize, end: usize, marker: &str) -> usize {
    let byte = |index| {
        text.char_indices()
            .nth(index)
            .map_or(text.len(), |(at, _)| at)
    };
    let (from, to) = (byte(start), byte(end));
    if from == to {
        text.insert_str(from, &marker.repeat(2));
        return start + marker.len();
    }
    let formatted = text[from..to]
        .split('\n')
        .map(|line| {
            if line.trim().is_empty() {
                line.to_owned()
            } else {
                format!("{marker}{line}{marker}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let cursor = start + formatted.chars().count();
    text.replace_range(from..to, &formatted);
    cursor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_native_vietnamese_format_to_multiple_selected_lines() {
        let mut draft = "🙂 Tiếng Việt\nChào bạn!".to_owned();
        let end = draft.chars().count() - 1;
        wrap_text_format(&mut draft, 2, end, "**");
        assert_eq!(draft, "🙂 **Tiếng Việt**\n**Chào bạn**!");
        let (text, styles) = crate::chat::extract_zalo_rtf_text_properties(&draft);
        assert_eq!(text, "🙂 Tiếng Việt\nChào bạn!");
        assert!(styles.unwrap().contains("\"start\":3"));
    }
}
