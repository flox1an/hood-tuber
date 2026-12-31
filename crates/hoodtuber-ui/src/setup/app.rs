//! The program itself: performance, start and files.
use crate::{
    context::{Context, Go},
    widgets::{self, ButtonVariant},
};
use eframe::egui;
use hoodtuber_engine::renderer::OUTPUT_SIZE;
use hoodtuber_platform as platform;

pub fn draw(ui: &mut egui::Ui, cx: &Context) {
    widgets::pane_header(
        ui,
        "App Settings",
        Some("Performance, startup behavior, and local storage."),
    );
    widgets::section_card(ui, Some("PERFORMANCE & STARTUP"), |ui| performance(ui, cx));
    widgets::section_card(ui, Some("LOCAL DATA"), |ui| {
        let file = cx.state.data.settings();
        widgets::path_info_row(ui, "Settings file", &file.display().to_string());
        if widgets::action_button(ui, "Open Folder", ButtonVariant::Secondary).clicked() {
            if let Some(folder) = file.parent() {
                platform::open(&folder.to_string_lossy());
            }
        }
        widgets::divider(ui);
        widgets::path_info_row(ui, "Render engine", platform::backend_label());
    });
    widgets::section_card(ui, Some("HELP & SESSION"), |ui| {
        let about = "Walk through OBS, microphone, and ambient lighting again.";
        widgets::setting_row(ui, "Setup Guide", Some(about), |ui| {
            if widgets::action_button(ui, "Open Guide", ButtonVariant::Secondary).clicked() {
                cx.go(Go::OpenGuide);
            }
        });
        widgets::divider(ui);
        let about = "Stop rendering and close the application.";
        widgets::setting_row(ui, "Quit HoodTuber", Some(about), |ui| {
            if widgets::action_button(ui, "Quit", ButtonVariant::Danger).clicked() {
                cx.renderer.stop();
                cx.state.flush();
                std::process::exit(0);
            }
        });
    });
}

fn performance(ui: &mut egui::Ui, cx: &Context) {
    let about = format!(
        "Starts automatically when you sign in to {}.",
        platform::os_name()
    );
    let login = cx.status.autostart;
    if let Some(on) = widgets::toggle_row(ui, "Launch at login", Some(&about), login) {
        if let Err(error) = platform::autostart(on) {
            cx.state.fail(&error);
        }
        cx.state
            .status
            .update(|s| s.autostart = platform::startup_enabled());
    }
    widgets::divider(ui);
    let output = platform::output_name();
    let mut scale = cx.settings.output_scale;
    let sizes = [1, 2, 3].map(|n| (n, (OUTPUT_SIZE * n).to_string()));
    let sizes = sizes.each_ref().map(|(n, label)| (*n, label.as_str()));
    let about = "Pixels per side. Check source size in OBS after changing.";
    widgets::choice_row(ui, &format!("{output} resolution"), about, |ui| {
        if widgets::segmented_control(ui, &mut scale, &sizes) {
            cx.state.configure(|s| s.output_scale = scale);
        }
    });
    widgets::divider(ui);
    let mut fps = cx.settings.target_fps;
    let about = "30 FPS cuts GPU load in half.";
    widgets::choice_row(ui, &format!("{output} Output FPS"), about, |ui| {
        if widgets::segmented_control(ui, &mut fps, &[(30, "30 FPS"), (60, "60 FPS")]) {
            cx.state.configure(|s| s.target_fps = fps);
        }
    });
    widgets::divider(ui);
    let about = "Keep off for 0% UI CPU while OBS stays at full FPS.";
    let on = cx.state.preferences.get().animate_unfocused;
    if let Some(on) = widgets::toggle_row(ui, "Animate when unfocused", Some(about), on) {
        cx.state.prefer(|p| p.animate_unfocused = on);
    }
}
