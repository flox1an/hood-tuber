//! Reusable UI primitives modeled after NosTube Native (`ui_controls.rs`,
//! `components/primitives/`, and `settings_ui/widgets.rs`).
#![allow(dead_code)]

use crate::ui::theme;
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Sense, Stroke, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeTone {
    Neutral,
    Accent,
    Success,
    Amber,
    Live,
}

/// Consistent pane header with semibold title and muted subtitle.
pub fn pane_header(ui: &mut Ui, title: &str, subtitle: Option<&str>) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(
            RichText::new(title)
                .size(18.0)
                .strong()
                .color(theme::TEXT_PRIMARY),
        );
        if let Some(sub) = subtitle {
            ui.label(RichText::new(sub).size(12.0).color(theme::TEXT_SECONDARY));
        }
    });
    ui.add_space(6.0);
}

/// Grouped setting card with optional muted section heading above it.
pub fn section_card(ui: &mut Ui, heading: Option<&str>, add_contents: impl FnOnce(&mut Ui)) {
    if let Some(h) = heading {
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.label(
                RichText::new(h)
                    .size(11.5)
                    .strong()
                    .color(theme::TEXT_SECONDARY),
            );
        });
        ui.add_space(4.0);
    }
    egui::Frame::new()
        .fill(theme::CARD_BG)
        .stroke(Stroke::new(1.0_f32, theme::CARD_BORDER))
        .corner_radius(theme::CARD_RADIUS)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                add_contents(ui);
            });
        });
    ui.add_space(10.0);
}

/// Hairline horizontal divider inside a card.
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::DIVIDER);
}

/// Single setting row with title + optional muted description on the left and a control on the right.
pub fn setting_row(
    ui: &mut Ui,
    title: &str,
    description: Option<&str>,
    add_control: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 80.0).max(120.0));
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                RichText::new(title)
                    .size(13.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            if let Some(desc) = description {
                ui.label(RichText::new(desc).size(11.5).color(theme::TEXT_SECONDARY));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            add_control(ui);
        });
    });
}

/// Authentic macOS-style 36×20 pill toggle switch matching NosTube Native.
pub fn toggle_switch(ui: &mut Ui, checked: &mut bool) -> egui::Response {
    let desired = egui::vec2(36.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let p = ui.painter();
    let track_color = if *checked {
        if response.hovered() {
            theme::ACCENT_HOVER
        } else {
            theme::ACCENT_FILL
        }
    } else if response.hovered() {
        Color32::from_rgba_premultiplied(36, 36, 36, 36)
    } else {
        theme::TOGGLE_OFF_TRACK
    };
    p.rect_filled(rect, CornerRadius::same(10), track_color);
    if !*checked {
        p.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0_f32, theme::CARD_BORDER),
            egui::StrokeKind::Inside,
        );
    }

    let knob_x = if *checked {
        rect.right() - 10.0
    } else {
        rect.left() + 10.0
    };
    p.circle_filled(egui::pos2(knob_x, rect.center().y), 7.5, Color32::WHITE);
    response
}

/// macOS / Hex-style segmented control with a raised active pill on a dark track.
pub fn segmented_control<T: Copy + PartialEq>(
    ui: &mut Ui,
    current: &mut T,
    items: &[(T, &str)],
) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(theme::CONTROL_TRACK_BG)
        .stroke(Stroke::new(1.0_f32, theme::CARD_BORDER))
        .corner_radius(theme::CONTROL_RADIUS)
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (val, label) in items {
                    let active = *current == *val;
                    let text = RichText::new(*label).size(12.0).strong().color(if active {
                        theme::TEXT_PRIMARY
                    } else {
                        theme::TEXT_SECONDARY
                    });
                    let mut btn = egui::Button::new(text)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(egui::vec2(0.0, 26.0));
                    if active {
                        btn = btn
                            .fill(theme::CONTROL_PILL_BG)
                            .stroke(Stroke::new(1.0_f32, theme::ACTIVE_PILL_BORDER));
                    } else {
                        btn = btn.fill(Color32::TRANSPARENT).stroke(Stroke::NONE);
                    }
                    if ui.add(btn).clicked() && !active {
                        *current = *val;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// Consistent action button matching NosTube Native's Primary / Secondary / Danger variants.
pub fn action_button(ui: &mut Ui, label: &str, variant: ButtonVariant) -> egui::Response {
    let (bg, border, fg) = match variant {
        ButtonVariant::Primary => (theme::ACCENT_FILL, theme::ACCENT_FILL, theme::ON_ACCENT),
        ButtonVariant::Secondary => (theme::BG_BUTTON, theme::CARD_BORDER, theme::TEXT_PRIMARY),
        ButtonVariant::Danger => (theme::DANGER_SOFT, theme::DANGER_BORDER, theme::DANGER_TEXT),
    };
    let btn = egui::Button::new(RichText::new(label).size(12.5).strong().color(fg))
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(theme::BUTTON_RADIUS)
        .min_size(egui::vec2(0.0, 30.0));
    let resp = ui.add(btn);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Compact dropdown trigger button with a crisp vector chevron so it never
/// depends on font glyphs for the arrow.
pub fn dropdown_button(ui: &mut Ui, label: &str, open: bool) -> egui::Response {
    let font = egui::FontId::proportional(12.0);
    let fg = if open {
        theme::ACCENT_TEXT
    } else {
        theme::TEXT_PRIMARY
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, fg);
    let pad_x = 12.0;
    let chevron_space = 18.0;
    let width = (galley.size().x + pad_x * 2.0 + chevron_space).max(88.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 28.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let fill = if open {
        theme::ACCENT_TINT
    } else if resp.hovered() {
        theme::BG_BUTTON_HOVER
    } else {
        theme::BG_BUTTON
    };
    let border = if open {
        theme::ACCENT_BORDER
    } else if resp.hovered() {
        theme::ACTIVE_PILL_BORDER
    } else {
        theme::CARD_BORDER
    };

    let p = ui.painter();
    p.rect(
        rect,
        theme::BUTTON_RADIUS,
        fill,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    let text_pos = egui::pos2(rect.left() + pad_x, rect.center().y - galley.size().y / 2.0);
    p.galley(text_pos, galley, fg);

    // Crisp vector chevron pointing up when open, down when closed.
    let cx = rect.right() - 13.0;
    let cy = rect.center().y;
    let chevron = if open {
        vec![
            egui::pos2(cx - 3.5, cy + 1.5),
            egui::pos2(cx, cy - 2.0),
            egui::pos2(cx + 3.5, cy + 1.5),
        ]
    } else {
        vec![
            egui::pos2(cx - 3.5, cy - 1.5),
            egui::pos2(cx, cy + 2.0),
            egui::pos2(cx + 3.5, cy - 1.5),
        ]
    };
    p.add(egui::Shape::line(
        chevron,
        Stroke::new(1.5_f32, if open { theme::ACCENT_TEXT } else { theme::TEXT_SECONDARY }),
    ));

    resp
}

#[derive(Clone, Copy)]
enum TileMark {
    Check(bool),
    Radio(bool),
    Play,
}

/// One cell of the action grid. All cells share size and layout: a mark on the
/// left (a tick box for switches, a play triangle for one-shots), the label and
/// the hotkey. `state` is `Some` for actions that stay on.
pub fn action_tile(
    ui: &mut Ui,
    width: f32,
    label: &str,
    hotkey: Option<&str>,
    state: Option<bool>,
) -> egui::Response {
    let mark = match state {
        Some(on) => TileMark::Check(on),
        None => TileMark::Play,
    };
    grid_tile(ui, width, label, hotkey, mark).on_hover_text(label)
}

/// One cell of the expression grid, sharing the exact geometry and styling of `action_tile`
/// with a radio indicator on the left for mutually exclusive expressions.
pub fn expression_tile(
    ui: &mut Ui,
    width: f32,
    label: &str,
    hotkey: Option<&str>,
    selected: bool,
) -> egui::Response {
    grid_tile(ui, width, label, hotkey, TileMark::Radio(selected))
}

fn grid_tile(
    ui: &mut Ui,
    width: f32,
    label: &str,
    hotkey: Option<&str>,
    kind: TileMark,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 36.0), Sense::click());
    let on = matches!(kind, TileMark::Check(true) | TileMark::Radio(true));
    resp.widget_info(|| match kind {
        TileMark::Check(on) => {
            egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), on, label)
        }
        TileMark::Radio(on) => {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, ui.is_enabled(), on, label)
        }
        TileMark::Play => egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label),
    });
    let painter = ui.painter();
    let fill = if on {
        theme::ACCENT_TINT
    } else if resp.is_pointer_button_down_on() {
        theme::CARD_BORDER
    } else if resp.hovered() {
        theme::BG_BUTTON_HOVER
    } else {
        theme::BG_BUTTON
    };
    let edge = if on || resp.hovered() {
        theme::ACCENT_FILL
    } else {
        theme::CARD_BORDER
    };
    painter.rect(
        rect,
        theme::BUTTON_RADIUS,
        fill,
        Stroke::new(1.0_f32, edge),
        egui::StrokeKind::Inside,
    );

    let mark = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        egui::vec2(15.0, 15.0),
    );
    let at = |x: f32, y: f32| mark.min + egui::vec2(x, y);
    match kind {
        TileMark::Check(on) => {
            let (fill, border) = if on {
                (theme::ACCENT_FILL, theme::ACCENT_FILL)
            } else {
                (Color32::TRANSPARENT, theme::TEXT_MUTED)
            };
            painter.rect(
                mark,
                CornerRadius::same(4),
                fill,
                Stroke::new(1.5_f32, border),
                egui::StrokeKind::Inside,
            );
            if on {
                painter.add(egui::Shape::line(
                    vec![at(3.5, 7.8), at(6.3, 10.6), at(11.5, 4.6)],
                    Stroke::new(2.0_f32, theme::ON_ACCENT),
                ));
            }
        }
        TileMark::Radio(on) => {
            let border = if on {
                theme::ACCENT_FILL
            } else {
                theme::TEXT_MUTED
            };
            painter.circle_stroke(mark.center(), 6.5, Stroke::new(1.5_f32, border));
            if on {
                painter.circle_filled(mark.center(), 3.2, theme::ACCENT_FILL);
            }
        }
        TileMark::Play => {
            painter.add(egui::Shape::convex_polygon(
                vec![at(4.5, 3.0), at(12.0, 7.5), at(4.5, 12.0)],
                theme::TEXT_MUTED,
                Stroke::NONE,
            ));
        }
    }

    let mut right = rect.right() - 10.0;
    if let Some(key) = hotkey {
        let font = egui::FontId::proportional(11.0);
        let key = painter.layout_no_wrap(key.to_owned(), font, theme::TEXT_MUTED);
        right -= key.size().x;
        let origin = egui::pos2(right, rect.center().y - key.size().y / 2.0);
        painter.galley(origin, key, theme::TEXT_MUTED);
        right -= 6.0;
    }
    let left = rect.left() + 32.0;
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_owned(),
        egui::FontId::proportional(12.5),
        theme::TEXT_PRIMARY,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - left).max(0.0));
    let text = painter.layout_job(job);
    let origin = egui::pos2(left, rect.center().y - text.size().y / 2.0);
    painter.galley(origin, text, theme::TEXT_PRIMARY);

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Compact pill badge with optional status dot.
pub fn badge(ui: &mut Ui, tone: BadgeTone, label: &str, with_dot: bool) {
    let (bg, fg, dot) = match tone {
        BadgeTone::Neutral => (theme::BG_BUTTON, theme::TEXT_SECONDARY, theme::TEXT_MUTED),
        BadgeTone::Accent => (theme::ACCENT_TINT, theme::ACCENT_TEXT, theme::ACCENT_FILL),
        BadgeTone::Success => (theme::SUCCESS_SOFT, theme::SUCCESS, theme::SUCCESS),
        BadgeTone::Amber => (theme::AMBER_SOFT, theme::AMBER_TEXT, theme::AMBER),
        BadgeTone::Live => (theme::DANGER_SOFT, theme::DANGER_TEXT, theme::DANGER),
    };
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(99))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if with_dot {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.0, dot);
                }
                ui.label(RichText::new(label).size(11.0).strong().color(fg));
            });
        });
}

/// Read-only filesystem path row inside a settings card.
pub fn path_info_row(ui: &mut Ui, label: &str, path: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(
            RichText::new(label)
                .size(12.0)
                .strong()
                .color(theme::TEXT_SECONDARY),
        );
        ui.label(RichText::new(path).size(11.5).color(theme::TEXT_MUTED));
    });
}

/// Subtle tinted alert banner matching NosTube Native's palette.
pub fn callout(ui: &mut Ui, tone: BadgeTone, text: &str) {
    let (bg, border, fg) = match tone {
        BadgeTone::Amber => (theme::AMBER_SOFT, theme::AMBER, theme::AMBER_TEXT),
        BadgeTone::Live => (theme::DANGER_SOFT, theme::DANGER_BORDER, theme::DANGER_TEXT),
        BadgeTone::Success => (theme::SUCCESS_SOFT, theme::SUCCESS, theme::SUCCESS),
        _ => (theme::ACCENT_TINT, theme::ACCENT_BORDER, theme::ACCENT_TEXT),
    };
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(theme::CONTROL_RADIUS)
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).size(12.0).color(fg));
        });
}
