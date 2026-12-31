//! The panel used while streaming: expressions, actions, and what is active.
use super::{
    context::Context,
    preview::BACKDROPS,
    setup::audio,
    widgets::{self, BadgeTone},
};
use eframe::egui::{self, vec2, RichText};
use hoodtuber_core::settings::AudioSource;
use hoodtuber_engine::{animation::Expression, package::Manifest};
use hoodtuber_platform as platform;
use hoodtuber_runtime::render::LiveState;

pub fn draw(ui: &mut egui::Ui, cx: &Context, hotkeys_taken: usize) {
    for error in [&cx.status.render_error, &cx.status.output_error] {
        if !error.is_empty() {
            widgets::callout(ui, BadgeTone::Live, error);
            ui.add_space(6.0);
        }
    }
    let live = cx.renderer.live();
    if let Some(active) = &cx.active {
        widgets::section_card(ui, Some("EXPRESSIONS"), |ui| {
            expressions(ui, cx, &active.manifest, live);
        });
        widgets::section_card(ui, Some("ACTIONS"), |ui| {
            actions(ui, cx, &active.manifest, live);
            let hint = match hotkeys_taken {
                0 => format!(
                    "Shortcuts: {}+1–9 · add Shift for expressions",
                    platform::shortcut_modifier()
                ),
                n => format!("{n} hotkeys are taken by another app."),
            };
            let color = super::theme::TEXT_MUTED;
            ui.label(RichText::new(hint).size(11.0).color(color));
        });
    }
    widgets::section_card(ui, Some("BACKGROUND"), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (backdrop, label, color) in BACKDROPS {
                let current = cx.settings.preview_bg == backdrop;
                if widgets::swatch_chip(ui, label, color, current).clicked() {
                    cx.state.configure(|s| s.preview_bg = backdrop);
                }
            }
        });
    });
    status(ui, cx);
}

fn shortcut(position: usize) -> Option<String> {
    (position < 9).then(|| (position + 1).to_string())
}

fn expressions(ui: &mut egui::Ui, cx: &Context, m: &Manifest, live: LiveState) {
    // The shortcut belongs to the expression, whether or not others are offered.
    let offered = Expression::ALL
        .iter()
        .enumerate()
        .filter(|(_, e)| m.expressions.contains(e));
    widgets::tile_grid(ui, "live_expressions", offered, |ui, width, (i, &e)| {
        let on = live.expression == e;
        let tile = widgets::expression_tile(ui, width, e.label(), shortcut(i).as_deref(), on);
        let mut tip = format!(
            "{} · {}+Shift+{}",
            e.label(),
            platform::shortcut_modifier(),
            i + 1
        );
        if on && e != Expression::Neutral {
            tip.push_str("\nClick again for Neutral");
        }
        if tile.on_hover_text(tip).clicked() {
            cx.renderer
                .set_expression(if on { Expression::Neutral } else { e });
        }
    });
}

fn actions(ui: &mut egui::Ui, cx: &Context, m: &Manifest, live: LiveState) {
    widgets::tile_grid(
        ui,
        "live_actions",
        m.actions.iter().enumerate(),
        |ui, width, (i, a)| {
            let state = a.is_switch().then(|| live.is_on(i));
            if widgets::action_tile(ui, width, &a.label, shortcut(i).as_deref(), state).clicked() {
                cx.renderer.action(i);
            }
        },
    );
}

/// Shown only for what this character and setup make use of.
fn status(ui: &mut egui::Ui, cx: &Context) {
    let light = cx.status.capabilities.ambient;
    let voice = cx.settings.hears_voice();
    if !light && !voice {
        return;
    }
    widgets::section_card(ui, Some("LIVE STATUS"), |ui| {
        if light {
            if let Some(on) = widgets::toggle_row(ui, "Scene light", None, cx.settings.send) {
                cx.state.configure(|s| s.send = on);
            }
        }
        if light && voice {
            widgets::divider(ui);
        }
        if voice {
            ui.horizontal(|ui| {
                let from_obs = cx.settings.audio_source == AudioSource::Obs;
                widgets::field_label(ui, if from_obs { "OBS" } else { "Mic" });
                ui.add_space(6.0);
                audio::meter(ui, cx);
            });
        }
    });
}
