//! Where in the background the scene light is measured.
use super::{
    context::Context,
    setup::light,
    theme,
    widgets::{self, BadgeTone},
};
use eframe::egui::{self, Color32, Rect, Sense, Stroke, StrokeKind, Vec2};
use hoodtuber_core::lighting::{Area, PATCHES, PATCH_GRID, PATCH_REACH};

pub struct CropEditor {
    pub open: bool,
    show_patches: bool,
}

impl Default for CropEditor {
    fn default() -> Self {
        Self {
            open: false,
            show_patches: true,
        }
    }
}

impl CropEditor {
    pub fn draw(&mut self, ctx: &egui::Context, cx: &Context) {
        let mut open = self.open;
        egui::Window::new("Light Sampling Crop Editor")
            .open(&mut open)
            .resizable(true)
            .default_size([560.0, 440.0])
            .show(ctx, |ui| self.contents(ui, cx));
        self.open = open;
    }

    fn contents(&mut self, ui: &mut egui::Ui, cx: &Context) {
        let source = match cx.settings.obs_source.as_str() {
            "" => "No OBS background",
            name => name,
        };
        widgets::pane_header(ui, "Sampling Region", Some(&format!("Source: {source}")));
        widgets::section_card(ui, None, |ui| {
            light::follow_row(ui, cx);
            widgets::divider(ui);
            let about = Some("Left and right probes for hood, head, and sleeve lighting.");
            let title = "Show 6 sampling patches";
            if let Some(on) = widgets::toggle_row(ui, title, about, self.show_patches) {
                self.show_patches = on;
            }
        });
        let placement = cx.status.placement.as_ref();
        let tracked = placement
            .and_then(|p| p.area)
            .filter(|_| cx.settings.follow);
        // The shape of the real background, as far as OBS has reported it.
        let shape = placement
            .filter(|p| p.width > 0. && p.height > 0.)
            .map_or(16. / 9., |p| (p.width / p.height) as f32);
        self.stage(ui, cx, tracked, shape);
        ui.add_space(6.0);
        if tracked.is_some() {
            widgets::callout(
                ui,
                BadgeTone::Success,
                "Synced automatically from OBS. Move or resize the Avatar directly in OBS.",
            );
        } else {
            light::crop_size(ui, cx);
            widgets::note(
                ui,
                "Click or drag inside the frame to reposition the crop area.",
            );
        }
    }

    fn stage(&self, ui: &mut egui::Ui, cx: &Context, tracked: Option<Area>, shape: f32) {
        let width = ui.available_width().max(240.0).min(260.0 * shape.max(1.0));
        let size = Vec2::new(width, (width / shape).min(260.0));
        let (stage, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let painter = ui.painter_at(stage);
        let edge = Stroke::new(1.0_f32, theme::CARD_BORDER);
        painter.rect(stage, 8.0, theme::SIDEBAR_BG, edge, StrokeKind::Inside);
        for i in 1..8 {
            let x = stage.left() + i as f32 * stage.width() / 8.0;
            painter.vline(x, stage.y_range(), Stroke::new(1.0_f32, theme::DIVIDER));
        }

        // The same calculation the sampling uses.
        let (w, h) = (f64::from(size.x), f64::from(size.y));
        let area = Area::sampled(&cx.settings, tracked, w, h);
        let crop = Rect::from_min_size(
            stage.min + Vec2::new(area.x as f32, area.y as f32) * size,
            Vec2::new(area.w as f32, area.h as f32) * size,
        );
        if tracked.is_none() && (response.dragged() || response.clicked()) {
            if let Some(pointer) = response.interact_pointer_pos() {
                let corner = pointer - stage.min - crop.size() * 0.5;
                let free = (size - crop.size()).max(Vec2::splat(1.0));
                let percent = |v: f32| (v * 100.0).round().clamp(0.0, 100.0) as i32;
                cx.state.configure(|s| {
                    s.pos_x = percent(corner.x / free.x);
                    s.pos_y = percent(corner.y / free.y);
                });
            }
        }
        let edge = Stroke::new(2.0_f32, theme::ACCENT_FILL);
        painter.rect_stroke(crop, 3.0, edge, StrokeKind::Inside);
        if !self.show_patches {
            return;
        }
        for (cx, cy) in PATCHES {
            let (rx, ry) = PATCH_REACH;
            let at = Vec2::new((cx - rx) as f32, (cy - ry) as f32);
            let size = Vec2::new((2 * rx + 1) as f32, (2 * ry + 1) as f32);
            let patch = Rect::from_min_size(
                crop.min + at / PATCH_GRID * crop.size(),
                size / PATCH_GRID * crop.size(),
            );
            let edge = Stroke::new(1.0_f32, Color32::WHITE);
            painter.rect(patch, 2.0, theme::ACCENT_TINT, edge, StrokeKind::Inside);
        }
    }
}
