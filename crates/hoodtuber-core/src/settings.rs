//! The user's settings: one typed struct, checked in one place.
//! The JSON file keeps the names it had before the struct existed.
use crate::data::{write_json, DataDir};
use anyhow::{ensure, Result};
use hoodtuber_rig::animation::AnimSettings;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{env, fs, ops::RangeInclusive};

pub use hoodtuber_rig::channels::{Channel, ChannelSetting, Channels, TypingMode};

pub const GATE_DB: RangeInclusive<i32> = -65..=-20;
pub const LIGHT_HZ: RangeInclusive<i32> = 3..=30;
pub const CROP_SIZE: RangeInclusive<i32> = 5..=100;
pub const OUTPUT_SCALE: RangeInclusive<u32> = 1..=3;
pub const PERCENT: RangeInclusive<i32> = 0..=100;
const MAX_TEXT: usize = 2048;

/// Where lip-sync gets its level from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioSource {
    #[default]
    Off,
    Obs,
    Mic,
}

/// What the preview shows behind the avatar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backdrop {
    Black,
    #[default]
    Dark,
    Mid,
    White,
    Green,
    Blue,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinuxOutput {
    #[default]
    Window,
    Vkcapture,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub model: String,
    pub running: bool,
    pub onboarded: bool,

    pub obs_port: u16,
    /// Connect to OBS when the program starts.
    pub enabled: bool,
    /// The OBS password is in the system's password store.
    pub saved: bool,
    /// Name of the avatar's source in OBS.
    pub avatar_name: String,

    pub audio_source: AudioSource,
    /// Mixer input in OBS that opens the mouth.
    pub mic: String,
    /// Local microphone; empty for the system's default.
    pub mic_device: String,
    pub gate: i32,
    pub mouth_shapes: bool,

    /// Scene or source in OBS that lights the avatar.
    pub obs_source: String,
    pub send: bool,
    pub intensity: i32,
    pub light_hz: i32,
    pub light_smooth: i32,
    pub follow: bool,
    pub pos_x: i32,
    pub pos_y: i32,
    pub size: i32,

    pub typing: TypingMode,
    pub target_fps: u32,
    pub output_scale: u32,
    pub linux_output: LinuxOutput,
    pub preview_bg: Backdrop,

    #[serde(flatten)]
    pub channels: Channels,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            model: String::new(),
            running: true,
            onboarded: false,
            obs_port: 4455,
            enabled: false,
            saved: false,
            avatar_name: "Avatar".into(),
            audio_source: AudioSource::Off,
            mic: String::new(),
            mic_device: String::new(),
            gate: -45,
            mouth_shapes: false,
            obs_source: String::new(),
            send: true,
            intensity: 90,
            light_hz: 15,
            light_smooth: 35,
            follow: true,
            pos_x: 100,
            pos_y: 100,
            size: 40,
            typing: TypingMode::Demo,
            target_fps: 60,
            output_scale: 1,
            linux_output: LinuxOutput::Window,
            preview_bg: Backdrop::Dark,
            channels: Channels::default(),
        }
    }
}

impl Settings {
    pub(crate) fn check(&self) -> Result<()> {
        let within = |name: &str, value: i32, range: RangeInclusive<i32>| {
            ensure!(range.contains(&value), "{name} must be {range:?}");
            Ok(())
        };
        ensure!(self.obs_port > 0, "obsPort must not be 0");
        within("gate", self.gate, GATE_DB)?;
        within("lightHz", self.light_hz, LIGHT_HZ)?;
        within("size", self.size, CROP_SIZE)?;
        within("intensity", self.intensity, PERCENT)?;
        within("lightSmooth", self.light_smooth, PERCENT)?;
        within("posX", self.pos_x, PERCENT)?;
        within("posY", self.pos_y, PERCENT)?;
        ensure!(
            OUTPUT_SCALE.contains(&self.output_scale),
            "outputScale must be 1, 2 or 3"
        );
        ensure!(
            matches!(self.target_fps, 30 | 60),
            "targetFps must be 30 or 60"
        );
        for c in Channel::ALL {
            within(c.key(), self.channels[c].value, c.range())?;
        }
        for text in [
            &self.model,
            &self.avatar_name,
            &self.mic,
            &self.mic_device,
            &self.obs_source,
        ] {
            ensure!(text.len() <= MAX_TEXT, "Text is too long");
        }
        Ok(())
    }

    /// The mixer input lip-sync listens to in OBS, empty if it does not.
    pub fn obs_mic(&self) -> &str {
        match self.audio_source {
            AudioSource::Obs => &self.mic,
            _ => "",
        }
    }
    /// Whether something is selected that can open the mouth.
    pub fn hears_voice(&self) -> bool {
        self.audio_source == AudioSource::Mic || !self.obs_mic().is_empty()
    }
    /// The subset of settings read by the animation engine every frame.
    pub fn anim_settings(&self) -> AnimSettings {
        AnimSettings {
            running: self.running,
            typing: self.typing,
            accepts_typing: true,
            mic_active: self.hears_voice(),
            channels: self.channels,
        }
    }
    /// Name of the avatar's source in OBS, never empty.
    pub fn source_name(&self) -> &str {
        match self.avatar_name.trim() {
            "" => "Avatar",
            name => name,
        }
    }

    /// Reads settings key by key. A value this version does not understand costs
    /// that one setting, not the start of the program; the names are returned.
    pub(crate) fn from_json(raw: &Value) -> (Self, Vec<String>) {
        let mut good = serde_json::to_value(Self::default()).expect("settings are plain data");
        let mut ignored = vec![];
        for (key, value) in raw.as_object().into_iter().flatten() {
            let Some(slot) = good.get_mut(key) else {
                continue;
            };
            let before = std::mem::replace(slot, value.clone());
            let ok = Self::deserialize(&good).is_ok_and(|s| s.check().is_ok());
            if !ok {
                good[key] = before;
                ignored.push(key.clone());
            }
        }
        let mut settings = Self::deserialize(&good).expect("every key was checked");
        // Before there was a choice, a selected input or mouth shapes meant lip-sync.
        if raw.get("audioSource").is_none() && raw["voiceEnabled"] != false {
            if !settings.mic.is_empty() {
                settings.audio_source = AudioSource::Obs;
            } else if settings.mouth_shapes {
                settings.audio_source = AudioSource::Mic;
            }
        }
        (settings, ignored)
    }

    pub fn load(data: &DataDir) -> Result<Self> {
        let file = data.settings();
        let source = if file.exists() {
            Some(file.clone())
        } else {
            older_file()
        };
        let settings = match source {
            Some(source) => {
                let raw: Value = serde_json::from_slice(&fs::read(&source)?)?;
                let (settings, ignored) = Self::from_json(&raw);
                if !ignored.is_empty() {
                    eprintln!("Settings reset to their default: {}", ignored.join(", "));
                    // The next change overwrites the file; keep what was in it.
                    let _ = fs::copy(&source, file.with_extension("json.bak"));
                }
                settings
            }
            None => Self::default(),
        };
        if !file.exists() {
            write_json(&file, &settings)?;
        }
        Ok(settings)
    }
}

/// Early versions kept their settings beside the program.
fn older_file() -> Option<std::path::PathBuf> {
    if env::var_os("HOODTUBER_DATA").is_some() {
        return None;
    }
    let exe = env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .take(7)
        .map(|p| p.join(".local/settings.json"))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(v: Value) -> (Settings, Vec<String>) {
        Settings::from_json(&v)
    }

    /// Files written by v0.1.0, and the names v0.1.0 has to find again.
    #[test]
    fn file_format_is_unchanged() {
        // As text: too many keys for `json!`.
        let old: Value = serde_json::from_str(
            r#"{
            "obsPort": 4456, "enabled": true, "saved": true, "mic": "Mic/Aux", "audioSource": "obs",
            "obsSource": "Desk", "send": false, "gate": -50, "intensity": 80, "posX": 9, "posY": 8,
            "size": 30, "typing": "keys", "running": false, "follow": false, "lightHz": 20,
            "lightSmooth": 10, "onboarded": true, "avatarName": "Me",
            "model": "mina-layered", "targetFps": 30, "outputScale": 2, "mouthShapes": true,
            "micDevice": "USB", "linuxOutput": "vkcapture", "previewBg": "green",
            "head": -12, "autohead": false, "nod": 1, "autonod": true, "eyes": 2, "autoeyes": true,
            "contact": 3, "autocontact": true, "blink": 4, "autoblink": true, "mouth": 5,
            "automouth": true, "hood": 6, "autohood": true, "arms": 7, "autoarms": true,
            "yaw": 8, "autoyaw": true, "brow": 9, "autobrow": false
        }"#,
        )
        .unwrap();
        let (settings, ignored) = read(old.clone());
        assert!(ignored.is_empty(), "{ignored:?}");
        assert_eq!(
            settings.channels[Channel::Head],
            ChannelSetting {
                value: -12,
                auto: false
            }
        );
        assert_eq!(serde_json::to_value(&settings).unwrap(), old);
    }

    #[test]
    fn a_bad_value_costs_only_itself() {
        let (s, ignored) = read(json!({
            "size": 0, "previewBg": "red", "outputScale": 4, "blink": -1, "autoeyes": "no",
            "password": "secret", "posX": 9
        }));
        let mut expected = Settings {
            pos_x: 9,
            ..Default::default()
        };
        assert_eq!(s, expected);
        assert_eq!(ignored.len(), 5, "{ignored:?}");
        expected.gate = 0;
        assert!(expected.check().is_err());
        assert_eq!(read(json!(null)).0, Settings::default());
    }

    #[test]
    fn audio_source_is_derived_for_old_files() {
        let source = |v| read(v).0.audio_source;
        assert_eq!(source(json!({"mic": "Mic/Aux"})), AudioSource::Obs);
        assert_eq!(source(json!({"mouthShapes": true})), AudioSource::Mic);
        assert_eq!(
            source(json!({"mic": "Mic/Aux", "voiceEnabled": false})),
            AudioSource::Off
        );
        assert_eq!(
            source(json!({"mic": "Mic/Aux", "audioSource": "off"})),
            AudioSource::Off
        );
    }
}
