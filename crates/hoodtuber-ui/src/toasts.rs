//! Short messages at the lower edge: what just worked, and what did not.
use super::theme;
use eframe::egui::{self, Margin, RichText, Stroke};
use hoodtuber_core::state::Notice;
use std::time::{Duration, Instant};

const SHOWN: Duration = Duration::from_secs(4);
const ERROR_SHOWN: Duration = Duration::from_secs(9);
const MOST: usize = 4;

#[derive(Default)]
pub struct Toasts(Vec<(Notice, Instant)>);

impl Toasts {
    pub fn draw(&mut self, ctx: &egui::Context, new: Vec<Notice>) {
        let now = Instant::now();
        for notice in new {
            self.0.retain(|(shown, _)| *shown != notice);
            let time = if notice.error { ERROR_SHOWN } else { SHOWN };
            self.0.push((notice, now + time));
        }
        self.0.retain(|(_, until)| *until > now);
        let surplus = self.0.len().saturating_sub(MOST);
        self.0.drain(..surplus);
        if self.0.is_empty() {
            return;
        }
        let mut dismissed = None;
        egui::Area::new("toasts".into())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -20.0))
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                for (i, (notice, _)) in self.0.iter().enumerate() {
                    let (edge, text) = if notice.error {
                        (theme::DANGER, theme::DANGER_TEXT)
                    } else {
                        (theme::ACCENT_BORDER, theme::TEXT_PRIMARY)
                    };
                    let shown = egui::Frame::new()
                        .fill(theme::CARD_BG)
                        .stroke(Stroke::new(1.0_f32, edge))
                        .corner_radius(theme::CARD_RADIUS)
                        .inner_margin(Margin::symmetric(14, 9))
                        .show(ui, |ui| {
                            ui.label(RichText::new(&notice.text).size(12.5).color(text));
                        });
                    let response = shown.response.interact(egui::Sense::click());
                    if response.on_hover_text("Click to dismiss").clicked() {
                        dismissed = Some(i);
                    }
                }
            });
        if let Some(i) = dismissed {
            self.0.remove(i);
        }
    }
}
