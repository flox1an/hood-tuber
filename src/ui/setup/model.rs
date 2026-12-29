//! The active character: its own sliders and the channels held by hand.
use crate::{
    platform,
    services::{characters, render::ActiveModel},
    settings::{Channel, TypingMode},
    ui::{
        context::{Context, Go},
        picker::choose_picture,
        theme,
        widgets::{self, BadgeTone, ButtonVariant},
    },
};
use eframe::egui::{self, RichText};

pub fn draw(ui: &mut egui::Ui, cx: &Context) {
    widgets::pane_header(
        ui,
        "Model",
        Some("Active character, model controls, and motion."),
    );
    widgets::section_card(ui, Some("CHARACTER"), |ui| character(ui, cx));
    if let Some(active) = cx
        .active
        .as_ref()
        .filter(|a| !a.manifest.controls.is_empty())
    {
        widgets::section_card(ui, Some("MODEL SETTINGS"), |ui| controls(ui, cx, active));
    }
    widgets::section_card(ui, Some("MANUAL OVERRIDES"), |ui| channels(ui, cx));
}

fn character(ui: &mut egui::Ui, cx: &Context) {
    if !cx.status.render_error.is_empty() {
        ui.colored_label(theme::DANGER_TEXT, &cx.status.render_error);
    }
    let name = match cx.model_name() {
        "" => "No model selected",
        name => name,
    };
    widgets::setting_row(ui, name, Some("Active character model"), |ui| {
        if widgets::action_button(ui, "Change…", ButtonVariant::Secondary).clicked() {
            cx.go(Go::ToggleModels);
        }
    });
    ui.horizontal(|ui| {
        if widgets::action_button(ui, "Upload PNG…", ButtonVariant::Secondary)
            .on_hover_text("You can also drop a PNG onto the window")
            .clicked()
        {
            choose_picture(cx);
        }
        if widgets::action_button(ui, "Reload", ButtonVariant::Secondary).clicked() {
            characters::refresh(cx.state, cx.renderer);
        }
    });
    if !cx.status.capabilities.keyboard {
        return;
    }
    widgets::divider(ui);
    widgets::field_label(ui, "Typing");
    let mut typing = cx.settings.typing;
    let mut modes = vec![(TypingMode::Demo, "Simulated")];
    if platform::SEES_KEYBOARD || typing == TypingMode::Keys {
        modes.push((TypingMode::Keys, "Follow my keyboard"));
    }
    modes.push((TypingMode::Off, "Off"));
    if widgets::segmented_control(ui, &mut typing, &modes) {
        cx.state.configure(|s| {
            s.typing = typing;
            s.channels[Channel::Arms].auto = true;
        });
    }
    if typing == TypingMode::Keys {
        widgets::note(
            ui,
            if platform::SEES_KEYBOARD {
                "The avatar types when you do. Only the time of the last key press is read, never the key."
            } else {
                "This system does not tell programs about key presses."
            },
        );
    }
}

fn controls(ui: &mut egui::Ui, cx: &Context, active: &ActiveModel) {
    let saved = cx.state.controls.get();
    let saved = saved.get(&active.id);
    for c in &active.manifest.controls {
        let value = saved
            .and_then(|s| s.get(&c.id))
            .copied()
            .unwrap_or(c.default);
        let value = value.clamp(c.min, c.max);
        if let Some(value) = widgets::slider(ui, &c.label, value, c.min..=c.max) {
            cx.state.set_controls(|all| {
                all.entry(active.id.clone())
                    .or_default()
                    .insert(c.id.clone(), value);
            });
        }
    }
    if saved.is_some() && ui.small_button("Reset to defaults").clicked() {
        cx.state.set_controls(|all| {
            all.remove(&active.id);
        });
    }
}

const fn label(channel: Channel) -> &'static str {
    match channel {
        Channel::Yaw => "Head turn",
        Channel::Head => "Head tilt",
        Channel::Nod => "Nod",
        Channel::Brow => "Eyebrows",
        Channel::Eyes => "Gaze",
        Channel::Contact => "Eye contact",
        Channel::Blink => "Blink",
        Channel::Mouth => "Mouth",
        Channel::Hood => "Breathing & hood",
        Channel::Arms => "Typing",
    }
}

fn channels(ui: &mut egui::Ui, cx: &Context) {
    // Simple characters know neither a head turn nor eyebrows.
    let offered: Vec<Channel> = Channel::ALL
        .into_iter()
        .filter(|c| !matches!(c, Channel::Yaw | Channel::Brow) || cx.uses(c.key()))
        .collect();
    let held = offered
        .iter()
        .filter(|c| !cx.settings.channels[**c].auto)
        .count();
    ui.horizontal(|ui| {
        if held == 0 {
            widgets::badge(ui, BadgeTone::Neutral, "All Auto", false);
            return;
        }
        widgets::badge(ui, BadgeTone::Accent, &format!("{held} manual"), false);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Reset all to Auto").clicked() {
                cx.state.configure(|s| {
                    for c in &offered {
                        s.channels[*c].auto = true;
                    }
                });
            }
        });
    });
    let title = RichText::new("Channel sliders").size(12.5);
    egui::CollapsingHeader::new(title.color(theme::TEXT_SECONDARY))
        .id_salt("setup_manual_channels")
        .show(ui, |ui| {
            for (i, c) in offered.into_iter().enumerate() {
                if i > 0 {
                    widgets::divider(ui);
                }
                ui.horizontal(|ui| channel(ui, cx, c));
            }
        });
}

fn channel(ui: &mut egui::Ui, cx: &Context, c: Channel) {
    let current = cx.settings.channels[c];
    let mut auto = current.auto;
    if widgets::toggle_switch(ui, &format!("{} automatic", label(c)), &mut auto).changed() {
        cx.state.configure(|s| s.channels[c].auto = auto);
    }
    let color = if auto {
        theme::ACCENT_TEXT
    } else {
        theme::TEXT_MUTED
    };
    ui.label(RichText::new("Auto").size(11.0).color(color));
    if let Some(value) = widgets::slider(ui, label(c), current.value, c.range()) {
        cx.state.configure(|s| {
            s.channels[c].value = value;
            s.channels[c].auto = false;
        });
    }
}
