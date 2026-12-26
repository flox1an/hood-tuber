use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

pub fn defaults() -> Value {
    let mut v = json!({
        "obsPort": 4455,
        "enabled": false,
        "saved": false,
        "mic": "",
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
        "onboarded": false,
        "avatarName": "Avatar",
        "voiceEnabled": true,
        "model": "default"
    });
    for key in ["head", "nod", "eyes", "blink", "mouth", "hood", "arms"] {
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
                s.len() <= 2048 && (k != "typing" || matches!(s, "off" | "keys" | "demo"))
            }),
            Value::Number(_) => v.as_i64().is_some_and(|n| match k.as_str() {
                "obsPort" => (1..=65535).contains(&n),
                "gate" => (-65..=-20).contains(&n),
                "size" => (5..=100).contains(&n),
                "lightHz" => (3..=30).contains(&n),
                "arms" | "eyes" | "head" | "hood" | "nod" => (-100..=100).contains(&n),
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
    let mut out = fs::OpenOptions::new()
        .mode(0o600)
        .create(true)
        .truncate(true)
        .write(true)
        .open(&temp)?;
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

pub fn list_models(file: &Path) -> Vec<String> {
    let dir = models_dir(file);
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if !path.is_file() {
                return None;
            }
            let name = e.file_name().into_string().ok()?;
            safe_model_name(&name)
        })
        .collect();
    names.sort_by_key(|a| a.to_ascii_lowercase());
    names
}

pub fn load() -> Result<(PathBuf, Value)> {
    let custom = env::var_os("HOODIE_DATA");
    let dir = custom.clone().map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env::var_os("HOME").unwrap())
            .join("Library/Application Support/Hoodie Avatar")
    });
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
        v = merge(&v, &serde_json::from_slice(&fs::read(source)?)?, true)?;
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
    fn model_names() {
        assert_eq!(safe_model_name("my-avatar.png").as_deref(), Some("my-avatar.png"));
        assert!(safe_model_name("../secret.png").is_none());
        assert!(safe_model_name("avatar.jpg").is_none());
        assert!(safe_model_name("dir/file.png").is_none());
    }
}
