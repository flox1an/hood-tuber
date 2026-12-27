//! One-time copy of the data of the app's former name. The old folder is never changed.
use crate::{config::store, engine::package, models};
use anyhow::Result;
use serde_json::{Map, Value};
use std::{collections::HashMap, fs, path::Path};

/// Folder that the old model id "default" stood for.
const OLD_DEFAULT: &str = "Hoodie v2";

pub fn run(old: &Path, new: &Path, bundled: Option<&Path>) -> Result<()> {
    if new.exists() || !old.is_dir() {
        return Ok(());
    }
    let temp = new.with_extension("migrating");
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(temp.join("models"))?;
    let json = |p: &Path| -> Option<Value> { serde_json::from_slice(&fs::read(p).ok()?).ok() };

    // Shipped characters by display name, which was their folder name before.
    let mut shipped = HashMap::new();
    for e in bundled.into_iter().flat_map(fs::read_dir).flatten().flatten() {
        if let Ok(m) = package::read(&e.path()) {
            shipped.insert(m.name.to_lowercase(), e.path());
        }
    }
    // Old model id -> new model id.
    let mut ids = HashMap::new();
    let reserved: Vec<String> = shipped
        .values()
        .filter_map(|p| Some(p.file_name()?.to_string_lossy().to_lowercase()))
        .collect();
    for e in fs::read_dir(old.join("models")).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        // is_dir follows symbolic links.
        if !e.path().is_dir() {
            if let Err(error) = fs::copy(e.path(), temp.join("models").join(&name)) {
                eprintln!("Not migrated: {name}: {error}");
            }
            continue;
        }
        let source = shipped.get(&name.to_lowercase());
        let id = match source.and_then(|s| s.file_name()) {
            Some(n) => n.to_string_lossy().into_owned(),
            // A character of the user's own must not take the folder of a shipped one.
            None if reserved.contains(&name.to_lowercase()) => format!("{name} (custom)"),
            None => name.clone(),
        };
        ids.insert(format!("{name}.png"), id.clone());
        if name == OLD_DEFAULT {
            ids.insert("default".into(), id.clone());
        }
        // An unchanged copy of a shipped character is left out: seeding brings the current one.
        if source.is_some_and(|s| unchanged(&e.path(), s)) {
            continue;
        }
        let target = temp.join("models").join(&id);
        // One unreadable character must not keep the app from starting.
        let result = models::copy(&e.path(), &target).and_then(|()| match source {
            Some(source) => adopt_presentation(source, &target),
            None => Ok(()),
        });
        if let Err(error) = result {
            eprintln!("Not fully migrated: {name}: {error:#}");
        }
    }
    let renamed = |id: &str| {
        ids.get(id)
            .cloned()
            .unwrap_or_else(|| id.trim_end_matches(".png").to_owned())
    };
    if let Some(mut settings) = json(&old.join("settings.json")) {
        if let Some(model) = settings["model"].as_str() {
            settings["model"] = renamed(model).into();
        }
        store(&temp.join("settings.json"), &settings)?;
    }
    if let Some(Value::Object(controls)) = json(&old.join("controls.json")) {
        let controls: Map<_, _> = controls.into_iter().map(|(k, v)| (renamed(&k), v)).collect();
        store(&temp.join("controls.json"), &Value::Object(controls))?;
    }
    fs::rename(temp, new)?;
    Ok(())
}

/// Same content, ignoring JSON formatting and the presentation fields added later.
fn unchanged(old: &Path, shipped: &Path) -> bool {
    let value = |p: &Path| -> Option<Value> {
        let mut v: Value = serde_json::from_slice(&fs::read(p).ok()?).ok()?;
        if let Some(o) = v.as_object_mut() {
            o.remove("description");
            o.remove("icon");
            o.remove("hoodie");
        }
        Some(v)
    };
    models::files(shipped).iter().all(|name| {
        if name == Path::new("icon.png") {
            return true;
        }
        let (a, b) = (old.join(name), shipped.join(name));
        if name.extension().is_some_and(|e| e == "json") {
            value(&a).is_some() && value(&a) == value(&b)
        } else {
            matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b)
        }
    })
}

/// Gives an edited copy the description and picture of its shipped original. Versions
/// without manifests get the shipped one.
fn adopt_presentation(shipped: &Path, target: &Path) -> Result<()> {
    let Ok(m) = package::read(shipped) else {
        return Ok(());
    };
    let file = target.join("character.json");
    if !file.exists() {
        fs::copy(shipped.join("character.json"), &file)?;
    }
    let mut v: Value = serde_json::from_slice(&fs::read(&file)?)?;
    if v["description"].is_null() {
        v["description"] = m.description.into();
    }
    if let Some(icon) = m.icon {
        if v["icon"].is_null() {
            v["icon"] = icon.clone().into();
        }
        if v["icon"] == icon.as_str() && !target.join(&icon).exists() {
            fs::copy(shipped.join(&icon), target.join(&icon))?;
        }
    }
    store(&file, &v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_edits_and_renames_ids() {
        let root = std::env::temp_dir().join(format!("hoodtuber-migrate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (old, new, shipped) = (root.join("old"), root.join("new"), root.join("shipped"));
        let manifest = |name: &str| format!(r#"{{"version":1,"name":"{name}","layers":[{{}}]}}"#);
        for (dir, name, rig) in [
            (shipped.join("one"), "One", "{}"),
            (shipped.join("two"), "Two", "{}"),
            (old.join("models/One"), "One", "{}"),
            (old.join("models/Two"), "Two", r#"{"tuned":1}"#),
        ] {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("character.json"), manifest(name)).unwrap();
            fs::write(dir.join("rig.json"), rig).unwrap();
        }
        fs::write(old.join("settings.json"), r#"{"model":"Two.png"}"#).unwrap();
        fs::write(old.join("controls.json"), r#"{"One.png":{"x":1}}"#).unwrap();
        run(&old, &new, Some(&shipped)).unwrap();
        run(&old, &new, Some(&shipped)).unwrap();
        assert!(!new.join("models/one").exists(), "unchanged copy is seeded later");
        assert_eq!(fs::read_to_string(new.join("models/two/rig.json")).unwrap(), r#"{"tuned":1}"#);
        assert!(fs::read_to_string(new.join("settings.json")).unwrap().contains("\"two\""));
        assert!(fs::read_to_string(new.join("controls.json")).unwrap().contains("\"one\""));
        assert!(old.join("models/One/rig.json").is_file(), "old data stays");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn data_without_manifests() {
        let root = std::env::temp_dir().join(format!("hoodtuber-legacy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (old, new, shipped) = (root.join("old"), root.join("new"), root.join("shipped"));
        fs::create_dir_all(shipped.join("first")).unwrap();
        fs::write(
            shipped.join("first/character.json"),
            format!(r#"{{"version":1,"name":"{OLD_DEFAULT}","layers":[{{}}]}}"#),
        )
        .unwrap();
        // The old default folder has no manifest; a user character collides with a shipped id.
        for name in [OLD_DEFAULT, "First"] {
            fs::create_dir_all(old.join("models").join(name)).unwrap();
            fs::write(old.join("models").join(name).join("rig.json"), name).unwrap();
        }
        fs::write(old.join("settings.json"), r#"{"model":"default"}"#).unwrap();
        run(&old, &new, Some(&shipped)).unwrap();
        assert!(new.join("models/first/character.json").is_file());
        assert_eq!(fs::read_to_string(new.join("models/first/rig.json")).unwrap(), OLD_DEFAULT);
        assert!(new.join("models/First (custom)/rig.json").is_file());
        assert!(fs::read_to_string(new.join("settings.json")).unwrap().contains("\"first\""));
        fs::remove_dir_all(root).unwrap();
    }
}
