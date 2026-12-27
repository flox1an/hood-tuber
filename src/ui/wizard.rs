use crate::ui::{draw_mic_meter, HoodieApp};
use eframe::egui::{self, Color32, RichText, Stroke};
use serde_json::{json, Value};

pub fn draw_setup_guide(app: &mut HoodieApp, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
    let step = app.wizard_step;
    let connected = status["connected"] == true;
    let avatars = status["avatars"].as_i64().unwrap_or(0);
    let mic = cfg["mic"].as_str().unwrap_or("");
    let src = cfg["obsSource"].as_str().unwrap_or("");

    // Step indicator bar
    ui.horizontal(|ui| {
        for (idx, label, done) in [
            (1u8, "1. OBS", connected),
            (2u8, "2. Source", avatars > 0),
            (3u8, "3. Mic", !mic.is_empty()),
            (4u8, "4. Light", !src.is_empty()),
            (5u8, "5. Finish", false),
        ] {
            let active = step == idx;
            let text = if done && !active {
                RichText::new(format!("✓ {label}")).color(Color32::from_rgb(154, 239, 206))
            } else {
                RichText::new(label).color(if active {
                    Color32::from_rgb(8, 36, 29)
                } else {
                    Color32::from_rgb(154, 168, 190)
                })
            };
            let fill = if active {
                Color32::from_rgb(154, 239, 206)
            } else {
                Color32::from_rgb(26, 33, 48)
            };
            if ui
                .add(
                    egui::Button::new(text)
                        .fill(fill)
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(45, 56, 76))),
                )
                .clicked()
            {
                app.wizard_step = idx;
            }
        }
    });
    ui.separator();

    egui::ScrollArea::vertical()
        .max_height(ui.available_height() - 48.0)
        .show(ui, |ui| match step {
            1 => {
                ui.heading("1. Connect to OBS WebSocket");
                ui.label(
                    RichText::new("Why: Reading your mic level and background scene frames requires OBS WebSocket — no virtual camera or second audio track needed.")
                        .small()
                        .color(Color32::from_rgb(154, 168, 190)),
                );
                ui.add_space(6.0);
                ui.label("• In OBS, open Tools → WebSocket Server Settings.");
                ui.label("• Enable WebSocket Server and authentication (port 4455).");
                ui.label("• Click Show Connect Info, copy the password, and press Apply.");
                ui.add_space(10.0);
                app.draw_tab_obs_inner(ui, cfg, status, false);
            }
            2 => {
                ui.heading("2. Add Avatar Output to OBS");
                ui.label(
                    RichText::new("Why: OBS layers the transparent avatar cleanly over your background scene.")
                        .small()
                        .color(Color32::from_rgb(154, 168, 190)),
                );
                ui.add_space(6.0);
                ui.label("• Recommended native path (macOS): Sources → + → Syphon Client, select Hoodie Avatar, enable Transparency.");
                ui.label("• Or create the Browser Source automatically when connected to OBS:");
                ui.add_space(6.0);
                if connected {
                    app.draw_tab_obs_inner(ui, cfg, status, true);
                } else {
                    ui.colored_label(
                        Color32::from_rgb(245, 185, 113),
                        "Connect to OBS in Step 1 to enable one-click source creation.",
                    );
                }
            }
            3 => {
                ui.heading("3. Configure Microphone Lip-Sync");
                ui.label(
                    RichText::new("Why: Hoodie Avatar listens directly to your OBS mixer volume meter. Your voice stays in OBS.")
                        .small()
                        .color(Color32::from_rgb(154, 168, 190)),
                );
                ui.add_space(8.0);
                app.draw_tab_mic_inner(ui, cfg, status);
                let db = status["meter"]["db"].as_f64().unwrap_or(-70.0) as f32;
                let gate = cfg["gate"].as_i64().unwrap_or(-45) as f32;
                ui.add_space(4.0);
                draw_mic_meter(ui, db, gate);
            }
            4 => {
                ui.heading("4. Set Up Ambient Lighting");
                ui.label(
                    RichText::new("Why: Samples the scene behind your avatar so the hoodie and rims reflect your real desktop colors.")
                        .small()
                        .color(Color32::from_rgb(154, 168, 190)),
                );
                ui.add_space(8.0);
                app.draw_tab_light_inner(ui, cfg, status);
            }
            _ => {
                ui.heading("5. Ready Check & Typing Motion");
                ui.label(
                    RichText::new("Review your configuration below. Everything auto-saves locally.")
                        .small()
                        .color(Color32::from_rgb(154, 168, 190)),
                );
                ui.add_space(8.0);
                for (name, ok, detail) in [
                    (
                        "OBS WebSocket",
                        connected,
                        if connected { "Connected" } else { "Optional" },
                    ),
                    (
                        "Microphone",
                        !mic.is_empty(),
                        if mic.is_empty() { "Optional" } else { mic },
                    ),
                    (
                        "Ambient Light",
                        !src.is_empty(),
                        if src.is_empty() { "Optional" } else { src },
                    ),
                    (
                        "Model",
                        true,
                        cfg["model"].as_str().unwrap_or("default"),
                    ),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(name).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(detail).color(if ok {
                                Color32::from_rgb(154, 239, 206)
                            } else {
                                Color32::from_rgb(154, 168, 190)
                            }));
                        });
                    });
                }
            }
        });

    ui.separator();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(step > 1, egui::Button::new("← Back"))
            .clicked()
        {
            app.wizard_step = step.saturating_sub(1).max(1);
        }
        if ui.button("Skip").clicked() {
            app.patch(json!({"onboarded": true}));
            app.show_wizard = false;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let next_label = if step < 5 {
                "Next →"
            } else {
                "Finish & Open Live Mode"
            };
            if ui
                .add(egui::Button::new(
                    RichText::new(next_label)
                        .strong()
                        .color(Color32::from_rgb(8, 36, 29)),
                )
                .fill(Color32::from_rgb(154, 239, 206)))
                .clicked()
            {
                if step < 5 {
                    app.wizard_step = step + 1;
                } else {
                    app.patch(json!({"onboarded": true}));
                    app.show_wizard = false;
                }
            }
        });
    });
}
