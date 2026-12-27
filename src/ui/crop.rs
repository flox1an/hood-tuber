use crate::ui::{
    theme,
    widgets::{self, BadgeTone},
    HoodieApp,
};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke};
use serde_json::{json, Value};

/// Native interactive light-sampling crop editor window.
pub fn draw_crop_window(app: &mut HoodieApp, ctx: &egui::Context, cfg: &Value) {
    if !app.show_crop_editor {
        return;
    }

    let mut open = app.show_crop_editor;
    let mut follow = cfg["follow"].as_bool().unwrap_or(true);
    let mut pos_x = cfg["posX"].as_i64().unwrap_or(100) as f32;
    let mut pos_y = cfg["posY"].as_i64().unwrap_or(100) as f32;
    let size = cfg["size"].as_i64().unwrap_or(40) as f32;

    egui::Window::new("Light Sampling Crop Editor")
        .open(&mut open)
        .resizable(true)
        .default_size([560.0, 440.0])
        .show(ctx, |ui| {
            if app.last_crop_req.elapsed().as_millis() > 350 {
                app.last_crop_req = std::time::Instant::now();
                *app.shared.preview.lock().unwrap() = Some(std::time::Instant::now());
            }

            let src_name = cfg["obsSource"].as_str().unwrap_or("No OBS background");
            widgets::pane_header(ui, "Sampling Region", Some(&format!("Source: {src_name}")));

            widgets::section_card(ui, None, |ui| {
                widgets::setting_row(
                    ui,
                    "Follow avatar position from OBS",
                    Some("Locks the crop frame to the visible OBS source bounds."),
                    |ui| {
                        if widgets::toggle_switch(ui, &mut follow).changed() {
                            app.patch(json!({"follow": follow}));
                        }
                    },
                );
                widgets::divider(ui);
                widgets::setting_row(
                    ui,
                    "Show 6 sampling patches",
                    Some("Left and right probes for hood, head, and sleeve lighting."),
                    |ui| {
                        widgets::toggle_switch(ui, &mut app.crop_show_zones);
                    },
                );
            });

            let w = ui.available_width().max(240.0);
            let h = (w * 9.0 / 16.0).min(260.0);
            let (stage, response) =
                ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click_and_drag());
            let painter = ui.painter_at(stage);
            painter.rect_filled(stage, 8.0, theme::SIDEBAR_BG);
            painter.rect_stroke(
                stage,
                8.0,
                Stroke::new(1.0_f32, theme::CARD_BORDER),
                egui::StrokeKind::Inside,
            );

            let step = stage.width() / 8.0;
            for i in 1..8 {
                let x = stage.left() + i as f32 * step;
                painter.line_segment(
                    [Pos2::new(x, stage.top()), Pos2::new(x, stage.bottom())],
                    Stroke::new(1.0_f32, theme::DIVIDER),
                );
            }

            let side = stage.width().min(stage.height()) * (size / 100.0);
            let geo = app.shared.geo.lock().unwrap().clone();
            let tracked = follow && geo["box"].is_object();
            let crop_rect = if tracked {
                let b = &geo["box"];
                Rect::from_min_size(
                    Pos2::new(
                        stage.left() + stage.width() * b["x"].as_f64().unwrap_or(0.0) as f32,
                        stage.top() + stage.height() * b["y"].as_f64().unwrap_or(0.0) as f32,
                    ),
                    egui::vec2(
                        stage.width() * b["w"].as_f64().unwrap_or(0.4) as f32,
                        stage.height() * b["h"].as_f64().unwrap_or(0.4) as f32,
                    ),
                )
            } else {
                Rect::from_min_size(
                    Pos2::new(
                        stage.left() + (stage.width() - side) * (pos_x / 100.0),
                        stage.top() + (stage.height() - side) * (pos_y / 100.0),
                    ),
                    egui::vec2(side, side),
                )
            };

            if !tracked && (response.dragged() || response.clicked()) {
                if let Some(pointer) = response.interact_pointer_pos() {
                    let avail_x = (stage.width() - side).max(1.0);
                    let avail_y = (stage.height() - side).max(1.0);
                    pos_x = (((pointer.x - stage.left() - side * 0.5) / avail_x) * 100.0)
                        .clamp(0.0, 100.0);
                    pos_y = (((pointer.y - stage.top() - side * 0.5) / avail_y) * 100.0)
                        .clamp(0.0, 100.0);
                    app.patch(json!({
                        "posX": pos_x.round() as i64,
                        "posY": pos_y.round() as i64
                    }));
                }
            }

            painter.rect_stroke(
                crop_rect,
                3.0,
                Stroke::new(2.0_f32, theme::ACCENT_FILL),
                egui::StrokeKind::Inside,
            );

            if app.crop_show_zones {
                for (cx, cy) in [
                    (27.0, 17.0),
                    (13.0, 50.0),
                    (18.0, 83.0),
                    (84.0, 17.0),
                    (98.0, 50.0),
                    (93.0, 83.0),
                ] {
                    let p_rect = Rect::from_min_size(
                        Pos2::new(
                            crop_rect.left() + crop_rect.width() * (cx - 9.0) / 112.0,
                            crop_rect.top() + crop_rect.height() * (cy - 10.0) / 112.0,
                        ),
                        egui::vec2(
                            crop_rect.width() * 19.0 / 112.0,
                            crop_rect.height() * 21.0 / 112.0,
                        ),
                    );
                    painter.rect(
                        p_rect,
                        2.0,
                        theme::ACCENT_TINT,
                        Stroke::new(1.0_f32, Color32::WHITE),
                        egui::StrokeKind::Inside,
                    );
                }
            }

            ui.add_space(6.0);
            if !tracked {
                let mut sz = size as i32;
                if ui
                    .add(egui::Slider::new(&mut sz, 5..=100).text("Crop size (%)"))
                    .changed()
                {
                    app.patch(json!({"size": sz}));
                }
                ui.label(
                    RichText::new("Click or drag inside the frame to reposition the crop area.")
                        .size(11.5)
                        .color(theme::TEXT_SECONDARY),
                );
            } else {
                widgets::callout(
                    ui,
                    BadgeTone::Success,
                    "Synced automatically from OBS. Move or resize the Avatar directly in OBS.",
                );
            }
        });

    app.show_crop_editor = open;
}
