//! Light from the scene on the avatar.
use super::audio::needs_obs;
use crate::{
    settings::{CROP_SIZE, LIGHT_HZ, PERCENT},
    ui::{
        context::{Context, Go},
        widgets::{self, BadgeTone, ButtonVariant},
    },
};
use eframe::egui;

pub fn draw(ui: &mut egui::Ui, cx: &Context) {
    let s = &cx.settings;
    widgets::pane_header(
        ui,
        "Ambient Lighting",
        Some("Sample your OBS background so rim lights match the scene."),
    );
    if cx.active.is_some() && !cx.status.capabilities.ambient {
        let text = format!(
            "{} does not use scene light. Other characters do.",
            cx.model_name()
        );
        widgets::callout(ui, BadgeTone::Neutral, &text);
        ui.add_space(6.0);
    }
    let scene = cx.status.placement.as_ref().map_or("", |p| &p.scene);
    if !scene.is_empty() && scene == s.obs_source {
        widgets::callout(
            ui,
            BadgeTone::Amber,
            "Feedback loop detected: this scene also contains your Avatar. Separate your backgrounds into their own scene.",
        );
        ui.add_space(6.0);
    }
    widgets::section_card(ui, Some("SOURCE & STRENGTH"), |ui| {
        widgets::field_label(ui, "Background source");
        let sources = cx.status.scenes.iter().chain(&cx.status.inputs);
        let none = "No OBS background";
        if let Some(name) = widgets::name_picker(ui, "background", none, &s.obs_source, sources) {
            cx.state.configure(|s| s.obs_source = name);
        }
        if !cx.status.connected {
            needs_obs(ui, cx, "Connect to OBS to load its scenes and sources.");
        }
        widgets::divider(ui);
        if let Some(v) = widgets::slider(ui, "Intensity (%)", s.intensity, PERCENT) {
            cx.state.configure(|s| s.intensity = v);
        }
        if let Some(v) = widgets::slider(ui, "Update rate (Hz)", s.light_hz, LIGHT_HZ) {
            cx.state.configure(|s| s.light_hz = v);
        }
        if let Some(v) = widgets::slider(ui, "Color smoothing", s.light_smooth, PERCENT) {
            cx.state.configure(|s| s.light_smooth = v);
        }
        widgets::note(
            ui,
            "More smoothing fades between colors more slowly and flickers less.",
        );
    });
    widgets::section_card(ui, Some("POSITION & OUTPUT"), |ui| {
        follow_row(ui, cx);
        if !s.follow {
            widgets::divider(ui);
            if let Some(v) = widgets::slider(ui, "Horizontal (%)", s.pos_x, PERCENT) {
                cx.state.configure(|s| s.pos_x = v);
            }
            if let Some(v) = widgets::slider(ui, "Vertical (%)", s.pos_y, PERCENT) {
                cx.state.configure(|s| s.pos_y = v);
            }
            crop_size(ui, cx);
        }
        widgets::divider(ui);
        let description = Some("Applies live sampled colors to the rim shader.");
        if let Some(on) = widgets::toggle_row(ui, "Scene light on avatar", description, s.send) {
            cx.state.configure(|s| s.send = on);
        }
        widgets::divider(ui);
        if widgets::action_button(ui, "Open Crop Editor…", ButtonVariant::Secondary).clicked() {
            cx.go(Go::CropEditor);
        }
    });
}

pub fn follow_row(ui: &mut egui::Ui, cx: &Context) {
    let description = Some("Samples where the avatar is in the OBS scene.");
    let on = cx.settings.follow;
    if let Some(on) = widgets::toggle_row(ui, "Follow avatar in OBS", description, on) {
        cx.state.configure(|s| s.follow = on);
    }
}

pub fn crop_size(ui: &mut egui::Ui, cx: &Context) {
    if let Some(v) = widgets::slider(ui, "Crop size (%)", cx.settings.size, CROP_SIZE) {
        cx.state.configure(|s| s.size = v);
    }
}
