//! What opens the mouth.
use crate::{
    services::lipsync::HYSTERESIS_DB,
    settings::{AudioSource, Channel, Settings, GATE_DB},
    ui::{
        context::{Context, Go},
        setup::Tab,
        widgets::{self, ButtonVariant},
    },
};
use eframe::egui;

pub fn draw(ui: &mut egui::Ui, cx: &Context) {
    widgets::pane_header(
        ui,
        "Audio & Lip-Sync",
        Some("Choose an audio source to drive mouth motion."),
    );
    widgets::section_card(ui, Some("INPUT SOURCE"), |ui| source(ui, cx));
    if cx.settings.audio_source != AudioSource::Off {
        widgets::section_card(ui, Some("SENSITIVITY"), |ui| {
            meter(ui, cx);
            let gate = cx.settings.gate;
            if let Some(gate) = widgets::slider(ui, "Opening threshold (dB)", gate, GATE_DB) {
                cx.state.configure(|s| s.gate = gate);
            }
            widgets::note(
                ui,
                "Speak normally: the bar should pass the violet line. The mouth closes again below the amber line.",
            );
        });
    }
    if cx.uses("form") || cx.settings.mouth_shapes {
        widgets::section_card(ui, Some("MOUTH SHAPES"), |ui| shapes(ui, cx));
    }
}

/// Level of the selected source.
pub fn meter(ui: &mut egui::Ui, cx: &Context) {
    let db = match cx.settings.audio_source {
        AudioSource::Mic => cx.services.voice.db(),
        _ => cx.state.signals.obs_db(),
    };
    widgets::level_meter(ui, db, cx.settings.gate as f32, HYSTERESIS_DB);
}

/// A new source is useless while the mouth is held by hand.
fn listen(cx: &Context, change: impl FnOnce(&mut Settings)) {
    cx.state.configure(|s| {
        change(s);
        s.channels[Channel::Mouth].auto = true;
    });
}

fn source(ui: &mut egui::Ui, cx: &Context) {
    let mut source = cx.settings.audio_source;
    let sources = [
        (AudioSource::Off, "No input"),
        (AudioSource::Obs, "OBS"),
        (AudioSource::Mic, "Microphone"),
    ];
    if widgets::segmented_control(ui, &mut source, &sources) {
        listen(cx, |s| s.audio_source = source);
    }
    widgets::divider(ui);
    match source {
        AudioSource::Obs => {
            let (current, inputs) = (&cx.settings.mic, &cx.status.inputs);
            let picked =
                widgets::name_picker(ui, "obs_input", "Select OBS input…", current, inputs);
            if let Some(input) = picked {
                listen(cx, |s| s.mic = input);
            }
            if !cx.status.connected {
                needs_obs(ui, cx, "Connect to OBS to load its inputs.");
            }
        }
        AudioSource::Mic => microphone(ui, cx),
        AudioSource::Off => {
            widgets::note(ui, "Lip-sync is disabled. No audio input is captured.");
        }
    }
}

/// Explains what a connection would bring and leads there.
pub fn needs_obs(ui: &mut egui::Ui, cx: &Context, why: &str) {
    widgets::note(ui, why);
    if widgets::action_button(ui, "Connect to OBS…", ButtonVariant::Secondary).clicked() {
        cx.go(Go::Setup(Tab::Obs));
    }
}

fn microphone(ui: &mut egui::Ui, cx: &Context) {
    let devices = cx.services.voice.devices.lock().unwrap().clone();
    let current = &cx.settings.mic_device;
    let none = "System default microphone";
    if let Some(device) = widgets::name_picker(ui, "microphone", none, current, &devices) {
        cx.state.configure(|s| s.mic_device = device);
    }
    if !cx.status.voice.is_empty() {
        widgets::note(ui, &cx.status.voice);
    }
}

fn shapes(ui: &mut egui::Ui, cx: &Context) {
    let source = cx.settings.audio_source;
    let description = match source {
        AudioSource::Off => {
            widgets::note(ui, "Select OBS or Microphone above to shape the mouth from speech.");
            return;
        }
        AudioSource::Mic => "Uses the microphone selected above. Nothing is stored or sent.",
        AudioSource::Obs => {
            "Optional: listens to a local microphone for vowel shapes while OBS stays in charge of volume and mute. Nothing is stored or sent."
        }
    };
    let on = cx.settings.mouth_shapes;
    let title = "Shape the mouth from speech";
    if let Some(on) = widgets::toggle_row(ui, title, Some(description), on) {
        cx.state.configure(|s| s.mouth_shapes = on);
    }
    if on && source == AudioSource::Obs {
        microphone(ui, cx);
    }
}
