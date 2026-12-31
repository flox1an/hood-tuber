//! The bar at the top: where you are, which character, and whether it is live.
use super::{
    context::{Context, Go, Screen},
    setup::Tab,
    theme,
    widgets::{self, ButtonVariant},
};
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};
use hoodtuber_core::state::LightState;
use hoodtuber_engine::renderer::OUTPUT_SIZE;
use hoodtuber_platform as platform;

pub fn draw(ui: &mut egui::Ui, cx: &Context, screen: Option<Screen>, models_open: bool) {
    ui.horizontal(|ui| {
        let mut shown = screen;
        let screens = [
            (Some(Screen::Live), "Live"),
            (Some(Screen::Setup), "Setup"),
            (Some(Screen::Studio), "Studio"),
        ];
        if widgets::segmented_control(ui, &mut shown, &screens) {
            if let Some(screen) = shown {
                cx.go(Go::To(screen));
            }
        }
        ui.add_space(6.0);
        let name = match cx.model_name() {
            "" => "Select model",
            name => name,
        };
        if widgets::dropdown_button(ui, name, models_open)
            .on_hover_text("Choose character model")
            .clicked()
        {
            cx.go(Go::ToggleModels);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if screen == Some(Screen::Live) {
                focus_button(ui, cx);
            }
            pause_button(ui, cx);
            status_pill(ui, cx);
        });
    });
}

fn focus_button(ui: &mut egui::Ui, cx: &Context) {
    let open = cx.state.preferences.get().live_panel;
    let (label, tip) = if open {
        ("Focus", "Hide Live controls to focus on the avatar")
    } else {
        ("Controls", "Show Live expressions and actions")
    };
    if widgets::action_button(ui, label, ButtonVariant::Secondary)
        .on_hover_text(tip)
        .clicked()
    {
        cx.state.prefer(|p| p.live_panel = !open);
    }
}

fn pause_button(ui: &mut egui::Ui, cx: &Context) {
    let running = cx.settings.running;
    let (label, variant) = if running {
        ("Pause", ButtonVariant::Secondary)
    } else {
        ("Resume", ButtonVariant::Primary)
    };
    if widgets::action_button(ui, label, variant).clicked() {
        cx.state.configure(|s| s.running = !running);
    }
}

/// One calm summary instead of a pill per service. Click to set up what is missing.
fn status_pill(ui: &mut egui::Ui, cx: &Context) {
    let connected = cx.status.connected;
    let streaming = cx.renderer.is_streaming();
    let lit = cx.status.light == LightState::Active;
    let broken = !cx.status.output_error.is_empty();
    let fps = cx.renderer.fps();
    let summary = match (cx.settings.running, broken, streaming) {
        (false, ..) => "Paused".to_owned(),
        (_, true, _) => "No output".to_owned(),
        (_, _, true) => format!("Live · {fps:.0} FPS"),
        _ => format!("Ready · {fps:.0} FPS"),
    };
    let size = OUTPUT_SIZE * cx.settings.output_scale;
    let output = match (broken, streaming) {
        (true, _) => cx.status.output_error.as_str(),
        (_, true) => "Streaming",
        _ => "Ready",
    };
    let tooltip = format!(
        "OBS: {}\n{}: {output} ({size} × {size})\nAmbient light: {}\nRender: {fps:.0} FPS\n\nClick to open Setup",
        if connected { "Connected" } else { "Disconnected" },
        platform::output_name(),
        if lit { "Active" } else { "Off" },
    );
    let dots = [
        if connected {
            theme::SUCCESS
        } else {
            theme::AMBER
        },
        match (broken, streaming) {
            (true, _) => theme::DANGER,
            (_, true) => theme::SUCCESS,
            _ => theme::TEXT_MUTED,
        },
        if lit {
            theme::ACCENT_FILL
        } else {
            theme::TEXT_MUTED
        },
    ];
    let pill = egui::Frame::new()
        .fill(theme::CONTROL_TRACK_BG)
        .stroke(Stroke::new(1.0_f32, theme::CARD_BORDER))
        .corner_radius(CornerRadius::same(99))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for color in dots {
                    widgets::dot(ui, color);
                }
                ui.add_space(2.0);
                let text = RichText::new(summary).size(11.5).strong();
                ui.label(text.color(theme::TEXT_SECONDARY));
            });
        })
        .response
        .interact(egui::Sense::click())
        .on_hover_text(tooltip);
    if pill.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if pill.clicked() {
        cx.go(Go::Setup(if connected { Tab::App } else { Tab::Obs }));
    }
}
