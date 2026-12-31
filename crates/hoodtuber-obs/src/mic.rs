//! Lip-sync from the level of an OBS mixer input.
use hoodtuber_core::{settings::Settings, state::Signals};
use hoodtuber_rig::Gate;
use serde_json::Value;
use std::time::{Duration, Instant};

pub const SILENT_DB: f32 = -80.;
/// OBS reports levels 20 times a second. Without one for this long the mouth closes.
const TIMEOUT: Duration = Duration::from_millis(320);

#[derive(Default)]
pub struct Mic {
    /// Unknown until OBS has answered.
    muted: Option<bool>,
    gate: Gate,
    last: Option<Instant>,
    /// Tells the answer for this input from one for an earlier input.
    version: u64,
}

impl Mic {
    /// Starts over with another input and returns the id for the question whether it is muted.
    pub fn select(&mut self, signals: &Signals) -> String {
        self.version += 1;
        self.set_muted(None, signals);
        self.request_id()
    }
    pub fn request_id(&self) -> String {
        format!("mic{}", self.version)
    }
    pub fn set_muted(&mut self, muted: Option<bool>, signals: &Signals) {
        self.muted = muted;
        self.silence(signals);
    }
    fn silence(&mut self, signals: &Signals) {
        self.last = None;
        signals.set_voice(SILENT_DB, self.gate.close());
    }
    /// When the mouth has to close unless a level arrives.
    pub fn deadline(&self) -> Option<Instant> {
        self.last.map(|at| at + TIMEOUT)
    }
    pub fn check_deadline(&mut self, now: Instant, signals: &Signals) {
        if self.deadline().is_some_and(|at| now >= at) {
            self.silence(signals);
        }
    }

    pub fn event(&mut self, s: &Settings, signals: &Signals, kind: &str, data: &Value) {
        let input = s.obs_mic();
        if input.is_empty() {
            return;
        }
        match kind {
            "InputMuteStateChanged" if data["inputName"] == input => {
                self.version += 1;
                self.set_muted(data["inputMuted"].as_bool(), signals);
            }
            "InputVolumeMeters" if self.muted == Some(false) => {
                let Some(db) = level(data, input) else { return };
                self.last = Some(Instant::now());
                signals.set_voice(db, self.gate.mouth(db, s.gate as f32));
            }
            _ => {}
        }
    }
}

/// The loudest channel of an input in dB.
fn level(data: &Value, input: &str) -> Option<f32> {
    let found = data["inputs"]
        .as_array()?
        .iter()
        .find(|i| i["inputName"] == input)?;
    let channels = found["inputLevelsMul"]
        .as_array()
        .filter(|c| !c.is_empty())?;
    let loudest = channels
        .iter()
        .filter_map(|c| c.get(0)?.as_f64())
        .fold(0.0001, f64::max);
    Some(20. * loudest.log10() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hoodtuber_core::settings::AudioSource;
    use serde_json::json;

    #[test]
    fn only_a_live_input_opens_the_mouth() {
        let signals = Signals::default();
        let s = Settings {
            mic: "Mic".into(),
            audio_source: AudioSource::Obs,
            ..Default::default()
        };
        let loud = json!({"inputs": [{"inputName": "Mic", "inputLevelsMul": [[0.01, 0., 0.], [0.5, 0., 0.]]}]});
        let mut mic = Mic::default();
        mic.select(&signals);
        mic.event(&s, &signals, "InputVolumeMeters", &loud);
        assert_eq!(signals.mouth(), 0., "mute state unknown");
        mic.set_muted(Some(false), &signals);
        mic.event(&s, &signals, "InputVolumeMeters", &loud);
        assert!(signals.mouth() > 0.9 && signals.obs_db() > -7.);
        mic.check_deadline(Instant::now(), &signals);
        assert!(signals.mouth() > 0.);
        mic.check_deadline(Instant::now() + TIMEOUT, &signals);
        assert_eq!(signals.mouth(), 0.);
        mic.event(&s, &signals, "InputVolumeMeters", &loud);
        let muted = json!({"inputName": "Mic", "inputMuted": true});
        mic.event(&s, &signals, "InputMuteStateChanged", &muted);
        mic.event(&s, &signals, "InputVolumeMeters", &loud);
        assert_eq!(signals.mouth(), 0.);
    }
}
