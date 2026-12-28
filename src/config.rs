use anyhow::{ensure, Result};
use serde_json::{json, Value};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

pub fn defaults() -> Value {
    let mut v = json!({
        "obsPort": 4455,
        "enabled": false,
        "saved": false,
        "mic": "",
        "audioSource": "off",
        "obsSource": "",
        "send": true,
        "gate": -45,
        "intensity": 90,
        "posX": 100,
        "posY": 100,
        "size": 40,
        "typing": "demo",
        "running": true,
        "follow": true,
        "lightHz": 15,
        "lightSmooth": 35,
        "onboarded": false,
        "avatarName": "Avatar",
        "voiceEnabled": true,
        "model": "",
        "targetFps": 60,
        "outputScale": 1,
        "mouthShapes": false,
        "micDevice": "",
        "linuxOutput": "window",
        "previewBg": "dark"
    });
    for key in [
        "head", "nod", "eyes", "contact", "blink", "mouth", "hood", "arms", "yaw", "brow",
    ] {
        v[key] = json!(0);
        v[format!("auto{key}")] = json!(true);
    }
    v
}

pub fn merge(base: &Value, patch: &Value, internal: bool) -> Result<Value> {
    let mut next = base.clone();
    for (k, v) in patch
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("expected JSON object"))?
    {
        ensure!(
            internal || !matches!(k.as_str(), "obsPort" | "enabled" | "saved"),
            "protected setting: {k}"
        );
        let valid = match &base[k] {
            Value::Bool(_) => v.is_boolean(),
            Value::String(_) => v.as_str().is_some_and(|s| {
                s.len() <= 2048
                    && (k != "typing" || matches!(s, "off" | "keys" | "demo"))
                    && (k != "audioSource" || matches!(s, "off" | "obs" | "mic"))
                    && (k != "linuxOutput" || matches!(s, "window" | "vkcapture"))
                    && (k != "previewBg"
                        || matches!(s, "black" | "dark" | "mid" | "white" | "green" | "blue"))
            }),
            Value::Number(_) => v.as_i64().is_some_and(|n| match k.as_str() {
                "obsPort" => (1..=65535).contains(&n),
                "gate" => (-65..=-20).contains(&n),
                "size" => (5..=100).contains(&n),
                "lightHz" => (3..=30).contains(&n),
                "outputScale" => (1..=3).contains(&n),
                "targetFps" => matches!(n, 30 | 60),
                "arms" | "eyes" | "head" | "hood" | "nod" | "yaw" | "brow" => (-100..=100).contains(&n),
                _ => (0..=100).contains(&n),
            }),
            _ => false,
        };
        ensure!(valid, "invalid setting value for {k}");
        next[k] = v.clone();
    }
    Ok(next)
}

pub fn store(file: &Path, v: &Value) -> Result<()> {
    let temp = file.with_extension("tmp");
    let mut opts = fs::OpenOptions::new();
    #[cfg(unix)]
    opts.mode(0o600);
    let mut out = opts.create(true).truncate(true).write(true).open(&temp)?;
    out.write_all(&serde_json::to_vec_pretty(v)?)?;
    out.sync_all()?;
    fs::rename(temp, file)?;
    Ok(())
}

pub fn models_dir(file: &Path) -> PathBuf {
    file.parent().unwrap_or(Path::new(".")).join("models")
}

pub fn safe_model_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.len() > 120
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
    {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.ends_with(".png") {
        return None;
    }
    Some(trimmed.to_owned())
}

fn default_data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        PathBuf::from(env::var_os("HOME").unwrap_or_default())
            .join("Library/Application Support/HoodTuber")
    }
    #[cfg(target_os = "windows")]
    {
        env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("USERPROFILE")
                    .map(|p| PathBuf::from(p).join("AppData").join("Roaming"))
            })
            .unwrap_or_else(|| PathBuf::from("."))
            .join("HoodTuber")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("HoodTuber")
    }
}

pub fn load() -> Result<(PathBuf, Value)> {
    let custom = env::var_os("HOODTUBER_DATA");
    let dir = custom
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(default_data_dir);
    fs::create_dir_all(&dir)?;
    let file = dir.join("settings.json");
    let mut v = defaults();
    let mut source = file.clone();
    if !file.exists() && custom.is_none() {
        for parent in env::current_exe()?.ancestors().skip(1).take(7) {
            let old = parent.join(".local/settings.json");
            if old.is_file() {
                source = old;
                break;
            }
        }
    }
    if source.exists() {
        let raw: Value = serde_json::from_slice(&fs::read(source)?)?;
        let has_audio_source = raw.get("audioSource").is_some();
        v = merge(&v, &raw, true)?;
        if !has_audio_source && v["voiceEnabled"] == true {
            if !v["mic"].as_str().unwrap_or("").is_empty() {
                v["audioSource"] = json!("obs");
            } else if v["mouthShapes"] == true {
                v["audioSource"] = json!("mic");
            }
        }
    }
    if !file.exists() {
        store(&file, &v)?;
    }
    Ok((file, v))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy() {
        let v = merge(
            &defaults(),
            &json!({"mic":"Mic/Aux","posX":9,"typing":"keys","saved":true}),
            true,
        )
        .unwrap();
        assert_eq!(v["lightHz"], 15);
        assert_eq!(v["posX"], 9);
        assert!(merge(&v, &json!({"password":"secret"}), false).is_err());
        assert!(merge(&v, &json!({"size":0}), false).is_err());
    }

    #[test]
    fn output_scale() {
        let cfg = defaults();
        assert_eq!(cfg["outputScale"], 1);
        for n in 0..=4 {
            assert_eq!(merge(&cfg, &json!({"outputScale": n}), false).is_ok(), (1..=3).contains(&n));
        }
    }

    #[test]
    fn audio_source_validation() {
        let cfg = defaults();
        assert_eq!(cfg["audioSource"], "off");
        for mode in ["off", "obs", "mic"] {
            assert!(merge(&cfg, &json!({"audioSource": mode}), false).is_ok());
        }
        assert!(merge(&cfg, &json!({"audioSource": "invalid"}), false).is_err());
        for mode in ["window", "vkcapture"] {
            assert!(merge(&cfg, &json!({"linuxOutput": mode}), false).is_ok());
        }
        assert!(merge(&cfg, &json!({"linuxOutput": "invalid"}), false).is_err());
        for bg in ["black", "dark", "mid", "white", "green", "blue"] {
            assert!(merge(&cfg, &json!({"previewBg": bg}), false).is_ok());
        }
        assert!(merge(&cfg, &json!({"previewBg": "red"}), false).is_err());
    }

    #[test]
    fn model_names() {
        assert_eq!(
            safe_model_name("my-avatar.png").as_deref(),
            Some("my-avatar.png")
        );
        assert!(safe_model_name("../secret.png").is_none());
        assert!(safe_model_name("avatar.jpg").is_none());
        assert!(safe_model_name("dir/file.png").is_none());
    }
}
