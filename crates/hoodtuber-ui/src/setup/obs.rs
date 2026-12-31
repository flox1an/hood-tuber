//! The connection to OBS and the avatar's source there.
use crate::{
    context::Context,
    theme,
    widgets::{self, BadgeTone, ButtonVariant},
};
use eframe::egui::{self, Key};
use hoodtuber_platform as platform;

/// What is being typed and not yet a setting.
#[derive(Default)]
pub struct ObsPane {
    port: Option<String>,
    password: String,
    name: Option<String>,
}

impl ObsPane {
    pub fn draw(&mut self, ui: &mut egui::Ui, cx: &Context) {
        widgets::pane_header(
            ui,
            "OBS Connection",
            Some("WebSocket input for mic meters, lighting frames, and scene tracking."),
        );
        if cx.status.connected {
            let heading = format!("{} SOURCE", platform::output_name().to_uppercase());
            widgets::section_card(ui, Some(&heading), |ui| {
                self.source(ui, cx);
                widgets::divider(ui);
                ui.horizontal(|ui| {
                    if widgets::action_button(ui, "Refresh Sources", ButtonVariant::Secondary)
                        .clicked()
                    {
                        cx.services.obs.refresh_sources();
                    }
                    if widgets::action_button(ui, "Disconnect", ButtonVariant::Danger).clicked() {
                        cx.services.obs.disconnect();
                    }
                });
            });
            return;
        }
        widgets::section_card(ui, Some("STATUS"), |ui| {
            let problem = Some(cx.status.password_error.as_str()).filter(|e| !e.is_empty());
            widgets::setting_row(ui, &cx.status.message, problem, |ui| {
                widgets::badge(ui, BadgeTone::Amber, "Offline", true);
            });
        });
        widgets::section_card(ui, Some("CREDENTIALS"), |ui| self.credentials(ui, cx));
    }

    fn credentials(&mut self, ui: &mut egui::Ui, cx: &Context) {
        let current = cx.settings.obs_port.to_string();
        let mut port = self.port.take().unwrap_or_else(|| current.clone());
        widgets::field_label(ui, "WebSocket Port");
        let port_field = ui.add(widgets::text_field(&mut port, "4455"));
        let number = port.trim().parse::<u16>().ok().filter(|n| *n > 0);
        if number.is_none() {
            ui.colored_label(
                theme::DANGER_TEXT,
                "Enter a number from 1 to 65535; OBS uses 4455.",
            );
        }
        widgets::divider(ui);
        widgets::field_label(ui, "WebSocket Password");
        let saved = cx.settings.saved && number == Some(cx.settings.obs_port);
        let hint = if saved {
            "Saved · leave empty to use it"
        } else {
            "From OBS → Show Connect Info"
        };
        let password = widgets::text_field(&mut self.password, hint).password(true);
        let password_field = ui.add(password);
        let enter = (port_field.lost_focus() || password_field.lost_focus())
            && ui.input(|i| i.key_pressed(Key::Enter));
        ui.horizontal(|ui| {
            let connect = ui.add_enabled_ui(number.is_some(), |ui| {
                widgets::action_button(ui, "Connect to OBS", ButtonVariant::Primary).clicked()
            });
            if let Some(number) = number.filter(|_| connect.inner || enter) {
                cx.services
                    .obs
                    .connect(number, std::mem::take(&mut self.password));
            }
            if cx.settings.saved
                && widgets::action_button(ui, "Forget password", ButtonVariant::Danger).clicked()
            {
                cx.services.obs.forget_password();
            }
        });
        self.port = (port != current).then_some(port);
    }

    /// Name and creation of the source; needs a connection.
    pub fn source(&mut self, ui: &mut egui::Ui, cx: &Context) {
        #[cfg(target_os = "linux")]
        capture_method(ui, cx);
        if !cx.status.output_error.is_empty() {
            widgets::callout(ui, BadgeTone::Live, &cx.status.output_error);
        }
        widgets::field_label(ui, "OBS Source Name");
        if let Some(name) = widgets::text_setting(ui, &mut self.name, &cx.settings.avatar_name) {
            cx.state.configure(|s| {
                s.avatar_name = name.trim().to_owned();
                s.avatar_name = s.source_name().to_owned();
            });
        }
        if widgets::action_button(ui, "Create Avatar Source in OBS", ButtonVariant::Primary)
            .clicked()
        {
            cx.services.obs.create_source();
        }
        if !cx.status.source_feedback.is_empty() {
            widgets::note(ui, &cx.status.source_feedback);
        }
    }
}

#[cfg(target_os = "linux")]
fn capture_method(ui: &mut egui::Ui, cx: &Context) {
    use crate::context::Go;
    use hoodtuber_core::settings::LinuxOutput;
    let mut method = cx.settings.linux_output;
    let description =
        "Window Capture works with stock OBS; obs-vkcapture uses zero-copy Vulkan DMA-BUF.";
    widgets::setting_row(ui, "Capture method", Some(description), |ui| {
        let methods = [
            (LinuxOutput::Window, "Window Capture"),
            (LinuxOutput::Vkcapture, "obs-vkcapture"),
        ];
        if widgets::segmented_control(ui, &mut method, &methods) {
            cx.state.configure(|s| s.linux_output = method);
        }
    });
    let description = "Opens a transparent \"HoodTuber Output\" window with only the avatar.";
    let title = "Clean capture output window";
    if let Some(open) = widgets::toggle_row(ui, title, Some(description), cx.capture_window) {
        cx.go(Go::CaptureWindow(open));
    }
    if method == LinuxOutput::Vkcapture {
        widgets::note(
            ui,
            if platform::vkcapture_env_active() {
                "OBS_VKCAPTURE=1 detected — ready for OBS Game Capture (vkcapture)."
            } else {
                "Launch with OBS_VKCAPTURE=1 hoodtuber (or obs-gamecapture hoodtuber) for Vulkan capture."
            },
        );
    }
    widgets::divider(ui);
}
