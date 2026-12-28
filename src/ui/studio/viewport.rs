//! Middle: the artwork of a layer, or the live picture.
use super::view::{Selection, Shown, View};
use crate::ui::{
    preview::WHOLE,
    theme,
    widgets::{self, BadgeTone},
};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};

impl View {
    pub(super) fn draw_viewport(&mut self, ui: &mut egui::Ui, preview_tex: Option<egui::TextureId>) {
        match self.selection.clone() {
            Selection::Layer(idx) => {
                if idx >= self.m.layers.len() {
                    return;
                }
                self.ensure_layer_texture(ui.ctx(), idx);
                let l = &self.m.layers[idx];

                let title = |ui: &mut egui::Ui| {
                    let id = RichText::new(&l.id).size(14.0).strong();
                    ui.label(id.color(theme::TEXT_PRIMARY));
                    widgets::badge(ui, BadgeTone::Neutral, &format!("z {}", l.z), false);
                };
                let mut modes = vec![(Shown::Art, "Art")];
                for (there, mode, label) in [
                    (l.mask.is_some(), Shown::Mask, "Mask"),
                    (l.clip.is_some(), Shown::Clip, "Clip"),
                    (l.rim.is_some(), Shown::Rim, "Rim"),
                ] {
                    if there {
                        modes.push((mode, label));
                    }
                }
                let (shown, pivot, bounds) =
                    (&mut self.shown, &mut self.show_pivot, &mut self.show_bounds);
                let mut tools = |ui: &mut egui::Ui| {
                    widgets::segmented_control(ui, shown, &modes);
                    ui.separator();
                    ui.toggle_value(pivot, "Pivot");
                    ui.toggle_value(bounds, "Bounds");
                };
                // In a narrow window the tools get a row of their own.
                if ui.available_width() < 460.0 {
                    ui.horizontal(title);
                    ui.horizontal_wrapped(tools);
                } else {
                    ui.horizontal(|ui| {
                        title(ui);
                        ui.add_space(12.0);
                        tools(ui);
                    });
                }
                ui.add_space(8.0);

                let avail = ui.available_size();
                let side = avail.x.min((avail.y - 26.0).max(160.0)).max(160.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(avail.x, side), Sense::hover());
                let canvas = Rect::from_center_size(rect.center(), Vec2::splat(side));
                draw_checkerboard(ui.painter(), canvas, 14.0);
                ui.painter().rect_stroke(
                    canvas,
                    CornerRadius::same(10),
                    Stroke::new(1.0_f32, theme::CARD_BORDER),
                    egui::StrokeKind::Inside,
                );

                if let Some((_, _, tex)) = &self.textures {
                    ui.painter().image(tex.art.id(), canvas, WHOLE, Color32::WHITE);
                    if let Some(ov) = &tex.overlay {
                        ui.painter().image(ov.id(), canvas, WHOLE, Color32::WHITE);
                    }
                } else if let Some(err) = &self.texture_error {
                    ui.painter().text(
                        canvas.center(),
                        egui::Align2::CENTER_CENTER,
                        err,
                        egui::FontId::proportional(12.0),
                        Color32::LIGHT_RED,
                    );
                }

                if self.show_bounds {
                    if let Some([x0, y0, x1, y1]) = l.bounds {
                        let b = Rect::from_min_max(
                            canvas.min + Vec2::new(x0, y0) * side,
                            canvas.min + Vec2::new(x1, y1) * side,
                        );
                        ui.painter().rect_stroke(
                            b,
                            0.0,
                            Stroke::new(1.5_f32, theme::AMBER),
                            egui::StrokeKind::Inside,
                        );
                    }
                }

                if self.show_pivot {
                    let c = canvas.min + Vec2::new(l.pivot[0], l.pivot[1]) * side;
                    let p = ui.painter();
                    let arm = 10.0;
                    p.line_segment(
                        [Pos2::new(c.x - arm, c.y), Pos2::new(c.x + arm, c.y)],
                        Stroke::new(1.5_f32, Color32::BLACK),
                    );
                    p.line_segment(
                        [Pos2::new(c.x, c.y - arm), Pos2::new(c.x, c.y + arm)],
                        Stroke::new(1.5_f32, Color32::BLACK),
                    );
                    p.circle_filled(c, 5.5, Color32::BLACK);
                    p.circle_filled(c, 3.5, Color32::from_rgb(154, 239, 206));
                }

                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "{}  ·  {}  ·  pivot ({:.3}, {:.3})",
                        l.image, l.shader, l.pivot[0], l.pivot[1]
                    ))
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
                );
            }
            _ => {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&self.m.name)
                            .size(14.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    widgets::badge(ui, BadgeTone::Accent, "Live preview", true);
                });
                ui.add_space(8.0);
                let avail = ui.available_size();
                let side = avail.x.min((avail.y - 16.0).max(180.0)).max(180.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(avail.x, side), Sense::hover());
                let canvas = Rect::from_center_size(rect.center(), Vec2::splat(side));
                ui.painter().rect(
                    canvas,
                    CornerRadius::same(12),
                    theme::SIDEBAR_BG,
                    Stroke::new(1.0_f32, theme::CARD_BORDER),
                    egui::StrokeKind::Inside,
                );
                if let Some(tex_id) = preview_tex {
                    ui.painter().image(
                        tex_id,
                        canvas.shrink(4.0),
                        WHOLE,
                        Color32::WHITE,
                    );
                } else {
                    ui.painter().text(
                        canvas.center(),
                        egui::Align2::CENTER_CENTER,
                        "Select a layer on the left to inspect its artwork and masks",
                        egui::FontId::proportional(12.5),
                        theme::TEXT_MUTED,
                    );
                }
            }
        }
    }
}

fn draw_checkerboard(painter: &egui::Painter, rect: Rect, cell: f32) {
    let c1 = Color32::from_rgb(0x16, 0x16, 0x20);
    let c2 = Color32::from_rgb(0x1e, 0x1e, 0x2a);
    let cols = (rect.width() / cell).ceil() as i32;
    let rows = (rect.height() / cell).ceil() as i32;
    let clip = painter.with_clip_rect(rect);
    for r in 0..rows {
        for c in 0..cols {
            let x0 = rect.left() + c as f32 * cell;
            let y0 = rect.top() + r as f32 * cell;
            let tile = Rect::from_min_size(Pos2::new(x0, y0), Vec2::splat(cell));
            clip.rect_filled(tile, 0.0, if (r + c) % 2 == 0 { c1 } else { c2 });
        }
    }
}
