//! Design tokens ported from NosTube Native's `ui_controls.rs` and `accent.rs`.

use eframe::egui::{self, Color32, CornerRadius, Margin, Stroke};

// Surfaces
pub const SIDEBAR_BG: Color32 = Color32::from_rgb(0x11, 0x11, 0x18);
pub const WINDOW_BG: Color32 = Color32::from_rgb(0x14, 0x14, 0x1c);
pub const CONTENT_PANEL_BG: Color32 = Color32::from_rgb(0x17, 0x17, 0x21);
pub const CARD_BG: Color32 = Color32::from_rgb(0x1d, 0x1d, 0x28);
pub const CARD_BORDER: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20);
pub const DIVIDER: Color32 = Color32::from_rgba_premultiplied(15, 15, 15, 15);
pub const CONTROL_TRACK_BG: Color32 = Color32::from_rgb(0x11, 0x11, 0x18);
pub const CONTROL_PILL_BG: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x38);
pub const ACTIVE_PILL_BORDER: Color32 = Color32::from_rgba_premultiplied(28, 28, 28, 28);
pub const BG_BUTTON: Color32 = Color32::from_rgb(0x26, 0x26, 0x34);
pub const BG_BUTTON_HOVER: Color32 = Color32::from_rgb(0x34, 0x34, 0x46);
pub const INPUT_BG: Color32 = Color32::from_rgb(0x11, 0x11, 0x18);
pub const TOGGLE_OFF_TRACK: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);

// Text
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xf4, 0xf4, 0xf8);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x9c, 0x9c, 0xb0);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x6c, 0x6c, 0x82);

// Accent (NosTube violet palette)
pub const ACCENT_FILL: Color32 = Color32::from_rgb(0x8b, 0x5c, 0xf6);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x7c, 0x3a, 0xed);
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(0xc4, 0xb5, 0xfd);
pub const ACCENT_BORDER: Color32 = Color32::from_rgb(0x3b, 0x2f, 0x63);
pub const ACCENT_TINT: Color32 = Color32::from_rgba_premultiplied(20, 13, 36, 36);
pub const ON_ACCENT: Color32 = Color32::WHITE;

// Semantic
pub const SUCCESS: Color32 = Color32::from_rgb(0x22, 0xc5, 0x5e);
pub const SUCCESS_SOFT: Color32 = Color32::from_rgba_premultiplied(6, 35, 16, 46);
pub const AMBER: Color32 = Color32::from_rgb(0xf5, 0x9e, 0x0b);
pub const AMBER_TEXT: Color32 = Color32::from_rgb(0xfb, 0xbf, 0x24);
pub const AMBER_SOFT: Color32 = Color32::from_rgba_premultiplied(44, 28, 2, 46);
pub const DANGER: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);
pub const DANGER_SOFT: Color32 = Color32::from_rgba_premultiplied(32, 9, 9, 34);
pub const DANGER_BORDER: Color32 = Color32::from_rgba_premultiplied(52, 15, 15, 56);
pub const DANGER_TEXT: Color32 = Color32::from_rgb(0xfc, 0xa5, 0xa5);

pub const CARD_RADIUS: CornerRadius = CornerRadius::same(10);
pub const CONTROL_RADIUS: CornerRadius = CornerRadius::same(8);
pub const BUTTON_RADIUS: CornerRadius = CornerRadius::same(7);

/// Panels around the preview.
pub fn panel(fill: Color32, margin: Margin) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .inner_margin(margin)
        .stroke(Stroke::new(1.0_f32, DIVIDER))
}
/// The panel with settings on the right.
pub fn side_panel() -> egui::Frame {
    panel(CONTENT_PANEL_BG, Margin::symmetric(16, 14))
}
/// The area behind the preview.
pub fn canvas() -> egui::Frame {
    egui::Frame::new()
        .fill(WINDOW_BG)
        .inner_margin(Margin::same(16))
}

pub fn apply_theme(ctx: &egui::Context) {
    load_system_fonts(ctx);

    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = WINDOW_BG;
    visuals.panel_fill = CONTENT_PANEL_BG;
    visuals.extreme_bg_color = INPUT_BG;
    visuals.faint_bg_color = CARD_BG;
    visuals.code_bg_color = SIDEBAR_BG;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.window_stroke = Stroke::new(1.0_f32, CARD_BORDER);
    visuals.window_corner_radius = CornerRadius::same(12);

    visuals.widgets.noninteractive.bg_fill = CARD_BG;
    visuals.widgets.noninteractive.weak_bg_fill = CARD_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, DIVIDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = BUTTON_RADIUS;

    visuals.widgets.inactive.bg_fill = BG_BUTTON;
    visuals.widgets.inactive.weak_bg_fill = BG_BUTTON;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, CARD_BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = BUTTON_RADIUS;

    visuals.widgets.hovered.bg_fill = BG_BUTTON_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_BUTTON_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACTIVE_PILL_BORDER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = BUTTON_RADIUS;

    visuals.widgets.active.bg_fill = ACCENT_FILL;
    visuals.widgets.active.weak_bg_fill = ACCENT_FILL;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_FILL);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, ON_ACCENT);
    visuals.widgets.active.corner_radius = BUTTON_RADIUS;

    visuals.selection.bg_fill = ACCENT_FILL;
    visuals.selection.stroke = Stroke::new(1.0_f32, ON_ACCENT);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.slider_width = 160.0;
    ctx.set_style(style);
}

/// Loads native system UI + symbol fallback fonts so Unicode characters
/// (arrows, checkmarks, typographic dashes, geometric markers, etc.) never
/// render as missing-glyph tofu boxes.
fn load_system_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut added_any = false;

    let mut try_add = |name: &str, path: &str, family: egui::FontFamily, prepend: bool| {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                name.to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            let list = fonts.families.entry(family).or_default();
            if prepend {
                list.insert(0, name.to_owned());
            } else {
                list.push(name.to_owned());
            }
            added_any = true;
        }
    };

    #[cfg(target_os = "macos")]
    {
        try_add(
            "sf_pro",
            "/System/Library/Fonts/SFNS.ttf",
            egui::FontFamily::Proportional,
            true,
        );
        try_add(
            "sf_mono",
            "/System/Library/Fonts/SFNSMono.ttf",
            egui::FontFamily::Monospace,
            true,
        );
        if let Ok(bytes) = std::fs::read("/System/Library/Fonts/Apple Symbols.ttf") {
            let name = "apple_symbols".to_owned();
            fonts.font_data.insert(
                name.clone(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push(name.clone());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push(name);
            added_any = true;
        }
    }

    #[cfg(target_os = "windows")]
    {
        try_add(
            "segoe_ui",
            r"C:\Windows\Fonts\segoeui.ttf",
            egui::FontFamily::Proportional,
            true,
        );
        try_add(
            "consolas",
            r"C:\Windows\Fonts\consola.ttf",
            egui::FontFamily::Monospace,
            true,
        );
        if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguisym.ttf") {
            let name = "segoe_symbols".to_owned();
            fonts.font_data.insert(
                name.clone(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push(name.clone());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push(name);
            added_any = true;
        }
    }

    #[cfg(target_os = "linux")]
    {
        for path in [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
        ] {
            if std::path::Path::new(path).is_file() {
                try_add("dejavu_sans", path, egui::FontFamily::Proportional, true);
                break;
            }
        }
        for path in [
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
        ] {
            if std::path::Path::new(path).is_file() {
                try_add("dejavu_mono", path, egui::FontFamily::Monospace, true);
                break;
            }
        }
    }

    if added_any {
        ctx.set_fonts(fonts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_fonts_cover_ui_symbols() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            ctx.fonts(|f| {
                let font = egui::FontId::proportional(14.0);
                for ch in [
                    '▾', '▴', '✓', '→', '←', '—', '–', '−', '…', '·', '±', '°', '×',
                ] {
                    assert!(
                        f.has_glyph(&font, ch),
                        "Missing glyph for {ch:?} (U+{:04X})",
                        ch as u32
                    );
                }
            });
        });
    }
}
