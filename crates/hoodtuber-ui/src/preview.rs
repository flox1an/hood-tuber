//! The live picture, in the window and in a window of its own for OBS to capture.
use super::{context::Context, theme};
use eframe::egui::{self, Color32, Rect, Stroke};
use hoodtuber_core::settings::Backdrop;

pub const BACKDROPS: [(Backdrop, &str, Color32); 6] = [
    (Backdrop::Black, "Black", Color32::BLACK),
    (Backdrop::Dark, "Dark", theme::SIDEBAR_BG),
    (Backdrop::Mid, "Mid", Color32::from_rgb(0x6b, 0x6b, 0x73)),
    (Backdrop::White, "White", Color32::WHITE),
    (
        Backdrop::Green,
        "Green",
        Color32::from_rgb(0x00, 0xb1, 0x40),
    ),
    (Backdrop::Blue, "Blue", Color32::from_rgb(0x00, 0x47, 0xbb)),
];

/// The color behind the avatar, and whether it is meant to be keyed out.
fn backdrop(wanted: Backdrop) -> (Color32, bool) {
    let color = BACKDROPS
        .iter()
        .find(|(b, ..)| *b == wanted)
        .map_or(theme::SIDEBAR_BG, |(.., color)| *color);
    (color, matches!(wanted, Backdrop::Green | Backdrop::Blue))
}

pub const WHOLE: Rect = Rect {
    min: egui::pos2(0.0, 0.0),
    max: egui::pos2(1.0, 1.0),
};

pub fn draw(ui: &mut egui::Ui, cx: &Context) {
    ui.centered_and_justified(|ui| {
        let side = ui.available_width().min(ui.available_height()).max(220.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
        let (color, keyed) = backdrop(cx.settings.preview_bg);
        // A frame would survive chroma keying.
        let (radius, edge, inset) = if keyed {
            (0.0, Stroke::NONE, 0.0)
        } else {
            (14.0, Stroke::new(1.0_f32, theme::CARD_BORDER), 4.0)
        };
        let painter = ui.painter();
        painter.rect(rect, radius, color, edge, egui::StrokeKind::Inside);
        match cx.preview {
            Some(picture) => {
                painter.image(picture, rect.shrink(inset), WHOLE, Color32::WHITE);
            }
            None => {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "No character is loaded",
                    egui::FontId::proportional(13.0),
                    theme::TEXT_MUTED,
                );
            }
        }
    });
}

/// Only the avatar, for window capture. Returns false once it is closed.
pub fn capture_window(ctx: &egui::Context, cx: &Context) -> bool {
    let (color, keyed) = backdrop(cx.settings.preview_bg);
    let fill = if keyed { color } else { Color32::TRANSPARENT };
    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of("hoodtuber_capture_output"),
        egui::ViewportBuilder::default()
            .with_title("HoodTuber Output")
            .with_inner_size([560.0, 560.0])
            .with_min_inner_size([256.0, 256.0])
            .with_transparent(!keyed),
        |ctx, _| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(fill))
                .show(ctx, |ui| {
                    let Some(picture) = cx.preview else { return };
                    let side = egui::Vec2::splat(ui.available_width().min(ui.available_height()));
                    ui.centered_and_justified(|ui| {
                        ui.add(egui::Image::new((picture, side)).fit_to_exact_size(side));
                    });
                });
            super::animate(ctx);
            !ctx.input(|i| i.viewport().close_requested())
        },
    )
}
