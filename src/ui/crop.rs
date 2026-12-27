use crate::ui::HoodieApp;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke};
use serde_json::{json, Value};

/// Native interactive light-sampling crop editor window.
/// Lets the user inspect the 6 sampling patches over the OBS frame and drag/resize the crop square.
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
        .default_size([560.0, 420.0])
        .show(ctx, |ui| {
            // Request fresh crop preview frame from OBS
            if app.last_crop_req.elapsed().as_millis() > 350 {
                app.last_crop_req = std::time::Instant::now();
                *app.shared.preview.lock().unwrap() = Some(std::time::Instant::now());
            }

            let src_name = cfg["obsSource"].as_str().unwrap_or("No OBS background");
            ui.label(
                RichText::new(format!("Source: {src_name}"))
                    .small()
                    .color(Color32::from_rgb(154, 168, 190)),
            );

            ui.horizontal(|ui| {
                if ui
                    .checkbox(&mut follow, "Follow avatar position from OBS")
                    .changed()
                {
                    app.patch(json!({"follow": follow}));
                }
                ui.checkbox(&mut app.crop_show_zones, "6 sample patches");
            });

            // 16:9 interactive stage
            let w = ui.available_width().max(240.0);
            let h = (w * 9.0 / 16.0).min(280.0);
            let (stage, response) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click_and_drag());
            let painter = ui.painter_at(stage);
            painter.rect_filled(stage, 6.0, Color32::from_rgb(10, 14, 22));

            // Draw subtle grid so crop coordinates are visible even without live frame
            let step = stage.width() / 8.0;
            for i in 1..8 {
                let x = stage.left() + i as f32 * step;
                painter.line_segment(
                    [Pos2::new(x, stage.top()), Pos2::new(x, stage.bottom())],
                    Stroke::new(1.0_f32, Color32::from_rgb(24, 31, 44)),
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

            // Drag to reposition manual crop square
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

            // Draw crop frame
            painter.rect_stroke(
                crop_rect,
                2.0,
                Stroke::new(2.0_f32, Color32::from_rgb(154, 239, 206)),
                egui::StrokeKind::Inside,
            );

            // Draw the 6 linear-light sampling patches matching src/lighting.rs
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
                        1.0,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 36),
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
                    RichText::new("Click or drag inside the frame to move the crop area.")
                        .small()
                        .color(Color32::from_rgb(154, 168, 190)),
                );
            } else {
                ui.label(
                    RichText::new("Synced automatically from OBS. Move or resize the Avatar in OBS.")
                        .small()
                        .color(Color32::from_rgb(154, 239, 206)),
                );
            }
        });

    app.show_crop_editor = open;
}
