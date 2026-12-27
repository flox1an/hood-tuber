//! Character library. Every character is a self-contained folder; this code knows none by name.
//! Characters shipped with the app are copied into the user's library, where they can be edited.
use crate::config::{models_dir, safe_model_name, store};
use crate::engine::package;
use anyhow::{ensure, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

/// Manifest and rig used when a plain PNG is imported.
const PORTRAIT: &str = include_str!("shaders/portrait.json");
const PORTRAIT_SHADER: &str = include_str!("shaders/portrait.wgsl");

/// A model id is the name of its folder in the library.
pub fn safe_id(id: &str) -> Option<&str> {
    let ok = !id.trim().is_empty()
        && id.len() <= 120
        && !id.starts_with('.')
        && !id.contains(['/', '\\']);
    ok.then_some(id)
}
pub fn folder(file: &Path, id: &str) -> Result<PathBuf> {
    let id = safe_id(id).ok_or_else(|| anyhow::anyhow!("Invalid character name"))?;
    Ok(models_dir(file).join(id))
}
pub fn capabilities(file: &Path, cfg: &Value) -> u8 {
    folder(file, cfg["model"].as_str().unwrap_or(""))
        .and_then(|d| package::read(&d))
        .map_or(0, |m| m.capabilities())
}
pub fn preset() -> Value {
    json!({"left":[490,462],"right":[764,462],"mouth":[627,620],"neck":[627,740],"eyeWidth":70,"mouthWidth":60,"curve":0,"skin":"#ffd0ad","face":false})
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

/// Folder with the characters shipped beside the program.
pub fn bundled_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("HOODTUBER_CHARACTERS") {
        return Some(dir.into());
    }
    let exe = std::env::current_exe().ok()?;
    let parent = exe.parent()?;
    let packaged = [parent.join("../Resources/characters"), parent.join("characters")];
    // Development builds find the repository's character/ folder.
    let source = exe.ancestors().skip(1).take(5).map(|p| p.join("character"));
    packaged.into_iter().chain(source).find(|d| !packages(d).is_empty())
}

/// Folder names below `dir` that contain a manifest.
fn packages(dir: &Path) -> Vec<String> {
    let mut ids: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("character.json").is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|id| safe_id(id).is_some())
        .collect();
    ids.sort();
    ids
}

/// Files of a character, relative and sorted. Work material in plates/ is not part of it.
pub fn files(dir: &Path) -> Vec<PathBuf> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name();
            if name == "plates" || name.to_string_lossy().starts_with('.') {
                continue;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() => walk(root, &e.path(), out),
                Ok(t) if t.is_file() => {
                    out.push(e.path().strip_prefix(root).unwrap().to_owned())
                }
                _ => {}
            }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out.sort();
    out
}
pub fn copy(from: &Path, to: &Path) -> Result<()> {
    for name in files(from) {
        let target = to.join(&name);
        fs::create_dir_all(target.parent().unwrap())?;
        fs::copy(from.join(&name), target)?;
    }
    Ok(())
}
fn digest(dir: &Path) -> Result<String> {
    let mut h = Sha256::new();
    for name in files(dir) {
        let bytes = fs::read(dir.join(&name))?;
        h.update(name.to_string_lossy().as_bytes());
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(bytes);
    }
    Ok(format!("{:x}", h.finalize()))
}

/// Copies shipped characters into the library. `seeded.json` remembers what was copied, so
/// that deleted characters stay deleted, untouched ones receive updates and edited ones are kept.
pub fn seed(bundled: &Path, file: &Path) -> Result<()> {
    let root = models_dir(file);
    fs::create_dir_all(&root)?;
    let ledger_file = file.with_file_name("seeded.json");
    let mut ledger: serde_json::Map<String, Value> = fs::read(&ledger_file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    for id in packages(bundled) {
        let (from, to) = (bundled.join(&id), root.join(&id));
        let new = digest(&from)?;
        let seeded = ledger.get(&id).and_then(Value::as_str).map(str::to_owned);
        // Still present only if an earlier copy was interrupted.
        let temp = root.join(format!(".{id}.new"));
        if to.exists() {
            let current = digest(&to)?;
            if current != new && seeded.as_deref() != Some(current.as_str()) {
                continue;
            }
            if current == new {
                ledger.insert(id, new.into());
                continue;
            }
        } else if seeded.is_some() && !temp.exists() {
            continue;
        }
        install(&from, file, &id)?;
        ledger.insert(id, new.into());
    }
    store(&ledger_file, &Value::Object(ledger))
}

/// Puts the shipped version of a character into the library.
fn install(from: &Path, file: &Path, id: &str) -> Result<()> {
    // Copy beside the target first, so that an interrupted copy never looks complete.
    let temp = models_dir(file).join(format!(".{id}.new"));
    let _ = fs::remove_dir_all(&temp);
    copy(from, &temp)?;
    swap(&temp, file, id)
}

/// Moves a prepared folder into place. A version already there goes to `replaced/`, never
/// deleted: it may hold work files the comparison ignores.
fn swap(staged: &Path, file: &Path, id: &str) -> Result<()> {
    let to = models_dir(file).join(id);
    let mut backup = None;
    if to.exists() {
        let old = file.with_file_name("replaced");
        fs::create_dir_all(&old)?;
        let stamp = std::time::UNIX_EPOCH.elapsed()?.as_millis();
        let path = old.join(format!("{id}-{stamp}"));
        fs::rename(&to, &path)?;
        backup = Some(path);
    }
    if let Err(error) = fs::rename(staged, &to) {
        if let Some(path) = backup {
            fs::rename(path, &to)?;
        }
        return Err(error.into());
    }
    Ok(())
}

/// The folder in the library with this name, ignoring case as macOS does.
fn existing(file: &Path, id: &str) -> Option<String> {
    fs::read_dir(models_dir(file))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|name| name.eq_ignore_ascii_case(id))
}

/// Builds a character in a hidden folder of its own, so that a running app never sees half of it.
fn stage(file: &Path, id: &str, build: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let root = models_dir(file);
    fs::create_dir_all(&root)?;
    let temp = root.join(format!(".cli-{id}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir(&temp)?;
    let result = build(&temp).and_then(|()| swap(&temp, file, id));
    let _ = fs::remove_dir_all(&temp);
    result
}

/// Installs a character folder built elsewhere and returns its id. `check` sees the exact copy
/// that will be installed.
pub fn add(
    file: &Path,
    source: &Path,
    replace: bool,
    check: impl FnOnce(&Path) -> Result<()>,
) -> Result<String> {
    let name = source
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(safe_id)
        .ok_or_else(|| anyhow::anyhow!("Invalid folder name"))?;
    ensure!(source.join("character.json").is_file(), "No character.json in {name}");
    let id = match existing(file, name) {
        Some(id) => {
            ensure!(replace, "{id} already exists; use --replace");
            ensure!(
                fs::canonicalize(models_dir(file).join(&id))? != source,
                "That folder is already installed"
            );
            id
        }
        None => name.to_owned(),
    };
    stage(file, &id, |temp| {
        copy(source, temp)?;
        check(temp)
    })?;
    Ok(id)
}

/// Whether a shipped original exists and the library copy differs from it.
pub fn differs_from_shipped(bundled: &Path, file: &Path, id: &str) -> bool {
    let (Ok(to), Some(_)) = (folder(file, id), safe_id(id)) else {
        return false;
    };
    let from = bundled.join(id);
    from.join("character.json").is_file()
        && matches!((digest(&from), digest(&to)), (Ok(a), Ok(b)) if a != b)
}

/// Brings a shipped character back to its original, discarding local changes.
pub fn reset(bundled: &Path, file: &Path, id: &str) -> Result<()> {
    let id = safe_id(id).ok_or_else(|| anyhow::anyhow!("Invalid character name"))?;
    ensure!(
        bundled.join(id).join("character.json").is_file(),
        "This character has no shipped original"
    );
    install(&bundled.join(id), file, id)?;
    // Records the new content, so that later updates arrive again.
    seed(bundled, file)
}

/// Imports a PNG as a simple character and returns its id.
pub fn import(file: &Path, filename: &str, bytes: &[u8]) -> Result<String> {
    let name = safe_model_name(filename)
        .ok_or_else(|| anyhow::anyhow!("The file name must end in .png"))?;
    let id = name[..name.len() - 4].trim();
    folder(file, id)?;
    ensure!(
        existing(file, id).is_none(),
        "Name already in use. Rename your PNG first."
    );
    check_png(bytes)?;
    stage(file, id, |dir| {
        fs::write(dir.join("avatar.png"), bytes)?;
        complete(dir, id)
    })?;
    Ok(id.to_owned())
}

/// Adds the files a folder holding only an avatar.png still needs.
fn complete(dir: &Path, id: &str) -> Result<()> {
    if !dir.join("rig.json").exists() {
        store(&dir.join("rig.json"), &preset())?
    }
    if !dir.join("character.json").exists() {
        if !dir.join("avatar.wgsl").exists() {
            fs::write(dir.join("avatar.wgsl"), PORTRAIT_SHADER)?
        }
        let mut m: Value = serde_json::from_str(PORTRAIT)?;
        m["name"] = id.into();
        store(&dir.join("character.json"), &m)?;
    }
    Ok(())
}

/// Scans the library. A broken character is skipped and never hides the others.
/// Each entry has `id`, `name` and `description`.
pub fn scan(file: &Path) -> Result<Vec<Value>> {
    let root = models_dir(file);
    fs::create_dir_all(&root)?;
    for e in fs::read_dir(&root)?.flatten() {
        let path = e.path();
        if path.is_file() && e.metadata().is_ok_and(|m| m.len() <= 12 * 1024 * 1024) {
            // A PNG dropped into the library becomes a character once.
            if let Some(name) = e.file_name().to_str() {
                if let Ok(bytes) = fs::read(&path) {
                    let _ = import(file, name, &bytes);
                }
            }
        } else if path.join("avatar.png").is_file() {
            if let Some(id) = e.file_name().to_str().and_then(safe_id) {
                if let Err(error) = complete(&path, id) {
                    eprintln!("Skipping {id}: {error:#}");
                }
            }
        }
    }
    Ok(packages(&root)
        .into_iter()
        .filter_map(|id| match package::read(&root.join(&id)) {
            Ok(m) => {
                let picture = m.icon.as_deref().unwrap_or("avatar.png");
                let stamp = fs::metadata(root.join(&id).join(picture))
                    .and_then(|f| f.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_millis() as u64);
                Some(json!({"id":id,"name":m.name,"description":m.description,"stamp":stamp}))
            }
            Err(error) => {
                eprintln!("Skipping {id}: {error:#}");
                None
            }
        })
        .collect())
}

/// The wanted model if it exists, otherwise the first one in the library.
pub fn resolve(models: &[Value], wanted: &str) -> Option<String> {
    let ids = || models.iter().filter_map(|m| m["id"].as_str());
    ids()
        .find(|id| *id == wanted)
        .or_else(|| ids().find(|id| id.eq_ignore_ascii_case(wanted)))
        .or_else(|| ids().next())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hoodtuber-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }
    fn shipped() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("character")
    }
    #[test]
    fn profiles() {
        validate(&preset()).unwrap();
        let mut r = preset();
        r["neck"] = json!([-1, 90]);
        assert!(validate(&r).is_err());
        assert!(folder(Path::new("settings.json"), "../a").is_err());
    }
    #[test]
    fn every_shipped_character_loads() {
        let ids = packages(&shipped());
        assert!(!ids.is_empty());
        for id in ids {
            let dir = shipped().join(&id);
            let m = package::read(&dir).unwrap();
            read(&dir).unwrap();
            let icon = m.icon.unwrap_or_else(|| panic!("{id} has no icon"));
            check_png(&fs::read(dir.join(icon)).unwrap()).unwrap();
        }
    }
    #[test]
    fn library_seeding_and_import() {
        let dir = temp("library");
        let file = dir.join("data/settings.json");
        let source = dir.join("shipped");
        for id in ["a", "b"] {
            let p = source.join(id);
            fs::create_dir_all(&p).unwrap();
            fs::write(p.join("avatar.png"), [1]).unwrap();
            complete(&p, id).unwrap();
        }
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        seed(&source, &file).unwrap();
        // An edited character is kept, a deleted one stays away, an untouched one is updated.
        fs::write(folder(&file, "a").unwrap().join("rig.json"), "edited").unwrap();
        fs::write(source.join("a/avatar.png"), [2]).unwrap();
        fs::write(source.join("b/avatar.png"), [2]).unwrap();
        seed(&source, &file).unwrap();
        assert_eq!(fs::read(folder(&file, "a").unwrap().join("avatar.png")).unwrap(), [1]);
        assert_eq!(fs::read(folder(&file, "b").unwrap().join("avatar.png")).unwrap(), [2]);
        fs::remove_dir_all(folder(&file, "b").unwrap()).unwrap();
        seed(&source, &file).unwrap();
        assert!(!folder(&file, "b").unwrap().exists());
        // Reset restores an edited character, and it receives updates again.
        assert!(differs_from_shipped(&source, &file, "a"));
        reset(&source, &file, "a").unwrap();
        assert!(!differs_from_shipped(&source, &file, "a"));
        assert_eq!(fs::read(folder(&file, "a").unwrap().join("avatar.png")).unwrap(), [2]);
        fs::write(source.join("a/avatar.png"), [3]).unwrap();
        seed(&source, &file).unwrap();
        assert_eq!(fs::read(folder(&file, "a").unwrap().join("avatar.png")).unwrap(), [3]);
        assert!(reset(&source, &file, "Me").is_err());
        // Broken folders are skipped, PNGs can be imported once.
        fs::create_dir_all(models_dir(&file).join("broken")).unwrap();
        fs::write(models_dir(&file).join("broken/character.json"), "{").unwrap();
        let png = fs::read(shipped().join(&packages(&shipped())[0]).join("avatar.png")).unwrap();
        assert_eq!(import(&file, "Me.png", &png).unwrap(), "Me");
        assert!(import(&file, "me.png", &png).is_err());
        let found = scan(&file).unwrap();
        assert_eq!(resolve(&found, "me").as_deref(), Some("Me"));
        assert_eq!(resolve(&found, "gone").as_deref(), Some("Me"));
        assert_eq!(found.len(), 2);
        // Installing checks the copy and keeps the previous version.
        let built = dir.join("built/Me");
        copy(&folder(&file, "Me").unwrap(), &built).unwrap();
        assert!(add(&file, &built, false, |_| Ok(())).is_err());
        assert!(add(&file, &built, true, |_| anyhow::bail!("broken")).is_err());
        assert!(folder(&file, "Me").unwrap().join("character.json").is_file());
        assert_eq!(add(&file, &built, true, |_| Ok(())).unwrap(), "Me");
        assert_eq!(scan(&file).unwrap().len(), 2);
        fs::remove_dir_all(dir).unwrap()
    }
}
