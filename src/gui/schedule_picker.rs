use super::*;
use chrono::{Datelike, Local, Months, NaiveDate, NaiveDateTime, TimeZone, Timelike};

pub(super) struct ScheduleTime {
    selection: NaiveDateTime,
    month: NaiveDate,
    exact: Option<i64>,
    delay: Delay,
}

#[derive(Default)]
struct Delay {
    days: u32,
    hours: u32,
    minutes: u32,
    seconds: u32,
}

impl Delay {
    fn seconds(&self) -> i64 {
        i64::from(self.days) * 86_400
            + i64::from(self.hours) * 3_600
            + i64::from(self.minutes) * 60
            + i64::from(self.seconds)
    }
}

impl ScheduleTime {
    pub(super) fn at(timestamp: i64) -> Self {
        let selection = Local
            .timestamp_opt(timestamp, 0)
            .single()
            .unwrap_or_else(Local::now)
            .naive_local();
        Self {
            selection,
            month: selection.date().with_day(1).unwrap(),
            exact: Some(timestamp),
            delay: Delay::default(),
        }
    }

    pub(super) fn after(now: i64, minutes: i64) -> Self {
        Self::at(now + minutes * 60)
    }

    pub(super) fn timestamp(&self) -> Option<i64> {
        self.exact.or_else(|| {
            Local
                .from_local_datetime(&self.selection)
                .single()
                .map(|time| time.timestamp())
        })
    }

    pub(super) fn show_delay(&mut self, ui: &mut egui::Ui, now: i64) {
        ui.collapsing("Sau một khoảng thời gian", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, value, max) in [
                    ("ngày", &mut self.delay.days, 3650),
                    ("giờ", &mut self.delay.hours, 23),
                    ("phút", &mut self.delay.minutes, 59),
                    ("giây", &mut self.delay.seconds, 59),
                ] {
                    ui.add(
                        egui::DragValue::new(value)
                            .range(0..=max)
                            .suffix(format!(" {label}")),
                    );
                }
                let seconds = self.delay.seconds();
                if ui
                    .add_enabled(seconds > 0, egui::Button::new("Áp dụng"))
                    .clicked()
                {
                    let next = Self::at(now + seconds);
                    self.selection = next.selection;
                    self.month = next.month;
                    self.exact = next.exact;
                }
            });
        });
    }

    pub(super) fn label(&self) -> String {
        let format = if self.selection.second() == 0 {
            "%H:%M · %d/%m/%Y"
        } else {
            "%H:%M:%S · %d/%m/%Y"
        };
        self.selection.format(format).to_string()
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, now: i64) {
        let today = Self::at(now).selection.date();
        ui.horizontal_wrapped(|ui| {
            ui.label("Ngày");
            ui.menu_button(self.selection.format("%d/%m/%Y").to_string(), |ui| {
                ui.horizontal(|ui| {
                    if ui.button("‹").on_hover_text("Tháng trước").clicked() {
                        self.month = self
                            .month
                            .checked_sub_months(Months::new(1))
                            .unwrap_or(self.month);
                    }
                    ui.strong(format!(
                        "Tháng {} / {}",
                        self.month.month(),
                        self.month.year()
                    ));
                    if ui.button("›").on_hover_text("Tháng sau").clicked() {
                        self.month = self
                            .month
                            .checked_add_months(Months::new(1))
                            .unwrap_or(self.month);
                    }
                    if ui.button("Hôm nay").clicked() {
                        self.select_date(today);
                        ui.close_menu();
                    }
                });
                egui::Grid::new("schedule_calendar")
                    .spacing(Vec2::new(3.0, 3.0))
                    .show(ui, |ui| {
                        for label in ["T2", "T3", "T4", "T5", "T6", "T7", "CN"] {
                            ui.weak(label);
                        }
                        ui.end_row();
                        let offset = i64::from(self.month.weekday().num_days_from_monday());
                        for week in 0..6 {
                            for weekday in 0..7 {
                                let date = self.month.checked_add_signed(chrono::Duration::days(
                                    week * 7 + weekday - offset,
                                ));
                                if let Some(date) =
                                    date.filter(|date| date.month() == self.month.month())
                                {
                                    let button = egui::Button::new(date.day().to_string())
                                        .min_size(Vec2::new(28.0, 24.0))
                                        .selected(date == self.selection.date());
                                    if ui.add_enabled(date >= today, button).clicked() {
                                        self.select_date(date);
                                        ui.close_menu();
                                    }
                                } else {
                                    ui.allocate_space(Vec2::new(28.0, 24.0));
                                }
                            }
                            ui.end_row();
                        }
                    });
            });

            let mut hour = self.selection.hour();
            let mut minute = self.selection.minute();
            for (label, value, count) in [("Giờ", &mut hour, 24), ("Phút", &mut minute, 60)] {
                ui.label(label);
                egui::ComboBox::from_id_salt(("schedule", label))
                    .selected_text(format!("{value:02}"))
                    .width(48.0)
                    .height(220.0)
                    .show_ui(ui, |ui| {
                        for choice in 0..count {
                            ui.selectable_value(value, choice, format!("{choice:02}"));
                        }
                    });
            }
            if (hour, minute) != (self.selection.hour(), self.selection.minute()) {
                if let Some(time) = self.selection.date().and_hms_opt(hour, minute, 0) {
                    self.selection = time;
                    self.exact = None;
                }
            }
        });
    }

    fn select_date(&mut self, date: NaiveDate) {
        self.selection = date.and_time(self.selection.time());
        self.month = date.with_day(1).unwrap();
        self.exact = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_counts_days_hours_minutes_and_seconds() {
        let delay = Delay {
            days: 1,
            hours: 2,
            minutes: 50,
            seconds: 19,
        };
        assert_eq!(delay.seconds(), 96_619);
    }

    #[test]
    fn thirty_minutes_after_2350_selects_0020_the_next_day() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let now = Local
            .from_local_datetime(&date.and_hms_opt(23, 50, 21).unwrap())
            .single()
            .unwrap()
            .timestamp();
        let picker = ScheduleTime::after(now, 30);
        assert_eq!(picker.timestamp(), Some(now + 1800));
        assert_eq!(picker.selection.date(), date.succ_opt().unwrap());
        assert_eq!(
            (picker.selection.hour(), picker.selection.minute()),
            (0, 20)
        );
    }

    #[test]
    fn calendar_opens_above_the_schedule_panel() {
        let ctx = egui::Context::default();
        let now = Local
            .with_ymd_and_hms(2026, 12, 14, 20, 15, 0)
            .single()
            .unwrap()
            .timestamp();
        let mut picker = ScheduleTime::at(now);
        let mut render = |events| {
            ctx.run(
                egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 540.0))),
                    ..Default::default()
                },
                |ctx| {
                    egui::Area::new(Id::new("schedule-fixture"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(Pos2::new(130.0, 90.0))
                        .show(ctx, |ui| picker.show(ui, now));
                },
            )
        };
        let _ = render(Vec::new());
        let output = render(Vec::new());
        let button = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == "14/12/2026" => Some(text),
                _ => None,
            })
            .unwrap();
        let pos = button.pos + button.galley.size() * 0.5;
        for pressed in [true, false] {
            let _ = render(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        let output = render(Vec::new());
        assert!(output.shapes.iter().any(|shape| match &shape.shape {
            egui::Shape::Text(text) => text.galley.job.text == "Tháng 12 / 2026",
            _ => false,
        }));
    }
}
