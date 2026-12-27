use crate::config::{models_dir, safe_model_name, store};
use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

pub const ART: &[u8] = include_bytes!("../character/v2/idle.png");
pub fn folder(file: &Path, id: &str) -> Result<PathBuf> {
    let root = models_dir(file);
    if id == "default" {
        return Ok(root.join("Hoodie v2"));
    }
    let name = safe_model_name(id).ok_or_else(|| anyhow::anyhow!("Invalid character name"))?;
    let stem = &name[..name.len() - 4];
    ensure!(
        !stem.starts_with('.')
            && !stem.trim().is_empty()
            && !stem.eq_ignore_ascii_case("Hoodie v2"),
        "Choose another name"
    );
    Ok(root.join(stem))
}
pub fn preset(hoodie: bool) -> Value {
    if hoodie {
        json!({"left":[498,646],"right":[759,646],"mouth":[633,783],"neck":[627,853],"eyeWidth":85,"mouthWidth":67,"curve":17,"skin":"#ffd0ad","hoodie":true,"face":true})
    } else {
        json!({"left":[490,462],"right":[764,462],"mouth":[627,620],"neck":[627,740],"eyeWidth":70,"mouthWidth":60,"curve":0,"skin":"#ffd0ad","hoodie":false,"face":false})
    }
}
pub fn validate(v: &Value) -> Result<()> {
    for k in ["left", "right", "mouth", "neck"] {
        ensure!(
            v[k].as_array().is_some_and(|p| p.len() == 2
                && p.iter()
                    .all(|n| n.as_f64().is_some_and(|x| (0.0..=1254.).contains(&x)))),
            "Invalid landmark"
        );
    }
    for (k, min, max) in [
        ("eyeWidth", 5., 250.),
        ("mouthWidth", 5., 250.),
        ("curve", -60., 60.),
    ] {
        ensure!(
            v[k].as_f64().is_some_and(|x| (min..=max).contains(&x)),
            "Invalid size"
        );
    }
    ensure!(
        v["face"].is_boolean()
            && v["hoodie"].is_boolean()
            && v["skin"].as_str().is_some_and(|s| s.len() == 7
                && s.starts_with('#')
                && s[1..].bytes().all(|b| b.is_ascii_hexdigit())),
        "Invalid profile"
    );
    Ok(())
}
pub fn read(dir: &Path) -> Result<Value> {
    let v = serde_json::from_slice(&fs::read(dir.join("rig.json"))?)?;
    validate(&v)?;
    Ok(v)
}
pub fn check_png(bytes: &[u8]) -> Result<()> {
    ensure!(
        bytes.len() <= 12 * 1024 * 1024,
        "Maximum file size is 12 MiB"
    );
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info()?;
    let (w, h) = reader.info().size();
    ensure!(
        w <= 4096 && h <= 4096 && reader.info().animation_control.is_none(),
        "Use a static PNG up to 4096 × 4096"
    );
    let len = reader
        .output_buffer_size()
        .filter(|n| *n <= 64 * 1024 * 1024)
        .ok_or_else(|| anyhow::anyhow!("Image too large"))?;
    reader.next_frame(&mut vec![0; len])?;
    Ok(())
}
fn ensure_shader(dir: &Path, hoodie: bool) -> Result<()> {
    let path = dir.join("avatar.frag");
    // Only migrate exact copies of the old bundled shader. Never replace custom GLSL.
    use sha2::{Digest, Sha256};
    let old = if hoodie {
        "fdcd669955e45582e7f62b03ecae8a3567acf1b418a5be226dee270d65a236cd"
    } else {
        "d41cb9432de27812d90a54db75e300459a862ed1036a82764e271bce40277aae"
    };
    if !path.exists() || format!("{:x}", Sha256::digest(fs::read(&path)?)) == old {
        let temp = dir.join("avatar.frag.new");
        fs::write(
            &temp,
            if hoodie {
                include_str!("../web/shaders/avatar.frag")
            } else {
                include_str!("../web/shaders/portrait.frag")
            },
        )?;
        fs::rename(temp, path)?;
    }
    Ok(())
}
pub fn import(file: &Path, id: &str, bytes: &[u8]) -> Result<()> {
    let path = folder(file, id)?;
    ensure!(
        !path.exists(),
        "Name already in use. Rename your PNG first."
    );
    check_png(bytes)?;
    fs::create_dir(&path)?;
    fs::write(path.join("avatar.png"), bytes)?;
    ensure_shader(&path, bytes == ART)?;
    store(&path.join("rig.json"), &preset(bytes == ART))
}
pub fn scan(file: &Path) -> Result<Vec<String>> {
    let root = models_dir(file);
    fs::create_dir_all(&root)?;
    let builtin = folder(file, "default")?;
    fs::create_dir_all(&builtin)?;
    if !builtin.join("avatar.png").exists() {
        fs::write(builtin.join("avatar.png"), ART)?
    }
    ensure_shader(&builtin, true)?;
    if !builtin.join("rig.json").exists() {
        store(&builtin.join("rig.json"), &preset(true))?
    }
    for e in fs::read_dir(&root)?.flatten() {
        if !e.file_type()?.is_file() || e.metadata()?.len() > 12 * 1024 * 1024 {
            continue;
        }
        if let Some(id) = e.file_name().to_str().and_then(safe_model_name) {
            if folder(file, &id).is_ok_and(|d| !d.exists()) {
                let _ = import(file, &id, &fs::read(e.path())?);
            }
        }
    }
    let mut names = vec![];
    for e in fs::read_dir(root)?.flatten() {
        let path = e.path();
        if !e.file_type()?.is_dir() || !path.join("avatar.png").is_file() {
            continue;
        }
        let id = format!("{}.png", e.file_name().to_string_lossy());
        if folder(file, &id).is_ok_and(|d| d == path) {
            if !path.join("rig.json").exists() {
                store(&path.join("rig.json"), &preset(false))?
            }
            ensure_shader(&path, read(&path).is_ok_and(|v| v["hoodie"] == true))?;
            names.push(id)
        }
    }
    names.sort();
    Ok(names)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profiles() {
        for h in [true, false] {
            validate(&preset(h)).unwrap()
        }
        let mut r = preset(false);
        r["neck"] = json!([-1, 90]);
        assert!(validate(&r).is_err());
        assert!(folder(Path::new("settings.json"), "../a.png").is_err());
        assert!(check_png(&ART[..32]).is_err());
        check_png(ART).unwrap()
    }
    #[test]
    fn folders() {
        let dir = std::env::temp_dir().join(format!("hoodie-test-{}", std::process::id()));
        let file = dir.join("settings.json");
        scan(&file).unwrap();
        fs::write(models_dir(&file).join("Old.png"), ART).unwrap();
        assert_eq!(scan(&file).unwrap(), vec!["Old.png"]);
        let p = folder(&file, "Old.png").unwrap();
        assert_eq!(read(&p).unwrap(), preset(true));
        assert!(import(&file, "Old.png", ART).is_err());
        fs::remove_dir_all(dir).unwrap()
    }
}
