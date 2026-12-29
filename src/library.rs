//! Character library. Every character is a self-contained folder; this code knows none by name.
//! Characters shipped with the app are copied into the user's library, where they can be edited.
use crate::{
    data::{write_json, DataDir},
    engine::package::{self, Manifest},
};
use anyhow::{anyhow, ensure, Result};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

/// Manifest used when a plain PNG is imported.
const PORTRAIT: &str = include_str!("shaders/portrait.json");
const PORTRAIT_SHADER: &str = include_str!("shaders/portrait.wgsl");

const MAX_FILE: u64 = 12 * 1024 * 1024;

/// One character of the library. The order of the fields is part of `hoodtuber models`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ModelInfo {
    pub description: String,
    pub id: String,
    pub name: String,
    /// Changes with the picture, so that thumbnails are made again.
    pub stamp: u64,
}

/// The characters of this user, and the shipped ones they are filled from.
#[derive(Clone, Debug)]
pub struct Library {
    data: DataDir,
    shipped: Option<PathBuf>,
}

/// A model id is the name of its folder in the library.
fn safe_id(id: &str) -> Option<&str> {
    let ok = !id.trim().is_empty()
        && id.len() <= 120
        && !id.starts_with('.')
        && !id.contains(['/', '\\']);
    ok.then_some(id)
}
pub fn check_png(bytes: &[u8]) -> Result<()> {
    ensure!(
        bytes.len() as u64 <= MAX_FILE,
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
fn shipped_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("HOODTUBER_CHARACTERS") {
        return Some(dir.into());
    }
    let exe = std::env::current_exe().ok()?;
    let parent = exe.parent()?;
    let packaged = [
        parent.join("../Resources/characters"),
        parent.join("characters"),
    ];
    // Development builds find the repository's character/ folder.
    let source = exe.ancestors().skip(1).take(5).map(|p| p.join("character"));
    packaged
        .into_iter()
        .chain(source)
        .find(|d| !packages(d).is_empty())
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
fn files(dir: &Path) -> Vec<PathBuf> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name();
            if name == "plates" || name.to_string_lossy().starts_with('.') {
                continue;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() => walk(root, &e.path(), out),
                Ok(t) if t.is_file() => out.push(e.path().strip_prefix(root).unwrap().to_owned()),
                _ => {}
            }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out.sort();
    out
}
fn copy(from: &Path, to: &Path) -> Result<()> {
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

impl Library {
    pub fn new(data: DataDir, shipped: Option<PathBuf>) -> Self {
        Self { data, shipped }
    }
    /// The library of this user with the characters shipped beside the program.
    pub fn open(data: DataDir) -> Self {
        Self::new(data, shipped_dir())
    }
    pub fn data(&self) -> &DataDir {
        &self.data
    }
    pub fn folder(&self, id: &str) -> Result<PathBuf> {
        let id = safe_id(id).ok_or_else(|| anyhow!("Invalid character name"))?;
        Ok(self.data.models().join(id))
    }
    pub fn manifest(&self, id: &str) -> Result<Manifest> {
        package::read(&self.folder(id)?)
    }

    /// Copies shipped characters into the library. The ledger remembers what was copied, so
    /// that deleted characters stay deleted, untouched ones receive updates and edited ones are kept.
    pub fn seed(&self) -> Result<()> {
        let Some(shipped) = &self.shipped else {
            return Ok(());
        };
        let root = self.data.models();
        fs::create_dir_all(&root)?;
        let mut ledger: serde_json::Map<String, Value> = fs::read(self.data.ledger())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        for id in packages(shipped) {
            let (from, to) = (shipped.join(&id), root.join(&id));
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
            self.install(&from, &id)?;
            ledger.insert(id, new.into());
        }
        write_json(&self.data.ledger(), &ledger)
    }

    /// Puts the shipped version of a character into the library.
    fn install(&self, from: &Path, id: &str) -> Result<()> {
        // Copy beside the target first, so that an interrupted copy never looks complete.
        let temp = self.data.models().join(format!(".{id}.new"));
        let _ = fs::remove_dir_all(&temp);
        copy(from, &temp)?;
        self.swap(&temp, id)
    }

    /// Moves a prepared folder into place. A version already there goes to `replaced/`, never
    /// deleted: it may hold work files the comparison ignores.
    fn swap(&self, staged: &Path, id: &str) -> Result<()> {
        let to = self.data.models().join(id);
        let mut backup = None;
        if to.exists() {
            let old = self.data.replaced();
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
    fn existing(&self, id: &str) -> Option<String> {
        fs::read_dir(self.data.models())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|name| name.eq_ignore_ascii_case(id))
    }

    /// Builds a character in a hidden folder of its own, so that a running app never sees half of it.
    fn stage(&self, id: &str, build: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
        let root = self.data.models();
        fs::create_dir_all(&root)?;
        let temp = root.join(format!(".cli-{id}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp);
        fs::create_dir(&temp)?;
        let result = build(&temp).and_then(|()| self.swap(&temp, id));
        let _ = fs::remove_dir_all(&temp);
        result
    }

    /// Installs a character folder built elsewhere and returns its id. `check` sees the exact copy
    /// that will be installed.
    pub fn add(
        &self,
        source: &Path,
        replace: bool,
        check: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<String> {
        let name = source
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(safe_id)
            .ok_or_else(|| anyhow!("Invalid folder name"))?;
        ensure!(
            source.join("character.json").is_file(),
            "No character.json in {name}"
        );
        let id = match self.existing(name) {
            Some(id) => {
                ensure!(replace, "{id} already exists; use --replace");
                ensure!(
                    fs::canonicalize(self.data.models().join(&id))? != source,
                    "That folder is already installed"
                );
                id
            }
            None => name.to_owned(),
        };
        self.stage(&id, |temp| {
            copy(source, temp)?;
            check(temp)
        })?;
        Ok(id)
    }

    /// Whether a shipped original exists and the library copy differs from it.
    pub fn differs_from_shipped(&self, id: &str) -> bool {
        let (Ok(to), Some(shipped)) = (self.folder(id), &self.shipped) else {
            return false;
        };
        let from = shipped.join(id);
        from.join("character.json").is_file()
            && matches!((digest(&from), digest(&to)), (Ok(a), Ok(b)) if a != b)
    }

    /// Brings a shipped character back to its original, discarding local changes.
    pub fn reset(&self, id: &str) -> Result<()> {
        let id = safe_id(id).ok_or_else(|| anyhow!("Invalid character name"))?;
        let from = self
            .shipped
            .as_ref()
            .map(|dir| dir.join(id))
            .filter(|dir| dir.join("character.json").is_file())
            .ok_or_else(|| anyhow!("This character has no shipped original"))?;
        self.install(&from, id)?;
        // Records the new content, so that later updates arrive again.
        self.seed()
    }

    /// Imports a PNG as a simple character and returns its id.
    pub fn import(&self, filename: &str, bytes: &[u8]) -> Result<String> {
        let id = png_stem(filename).ok_or_else(|| anyhow!("The file name must end in .png"))?;
        self.folder(id)?;
        ensure!(
            self.existing(id).is_none(),
            "Name already in use. Rename your PNG first."
        );
        check_png(bytes)?;
        self.stage(id, |dir| {
            fs::write(dir.join("avatar.png"), bytes)?;
            complete(dir, id)
        })?;
        Ok(id.to_owned())
    }

    /// Lists the library. A broken character is skipped and never hides the others.
    pub fn scan(&self) -> Result<Vec<ModelInfo>> {
        let root = self.data.models();
        fs::create_dir_all(&root)?;
        for e in fs::read_dir(&root)?.flatten() {
            let path = e.path();
            if path.is_file() {
                // A PNG dropped into the library becomes a character once.
                if let Some(name) = e.file_name().to_str().filter(|n| png_stem(n).is_some()) {
                    if e.metadata().is_ok_and(|m| m.len() <= MAX_FILE) {
                        if let Ok(bytes) = fs::read(&path) {
                            let _ = self.import(name, &bytes);
                        }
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
                    Some(ModelInfo {
                        description: m.description,
                        id,
                        name: m.name,
                        stamp,
                    })
                }
                Err(error) => {
                    eprintln!("Skipping {id}: {error:#}");
                    None
                }
            })
            .collect())
    }
}

/// The name of a character made from this picture, if the file name allows one.
fn png_stem(name: &str) -> Option<&str> {
    let name = name.trim();
    let split = name.len().checked_sub(4)?;
    let ok = name.len() <= 120
        && !name.contains(['/', '\\'])
        && !name.contains("..")
        && name.get(split..)?.eq_ignore_ascii_case(".png");
    ok.then(|| name[..split].trim())
        .filter(|stem| !stem.is_empty())
}

/// Adds the files a folder holding only an avatar.png still needs.
fn complete(dir: &Path, id: &str) -> Result<()> {
    if !dir.join("character.json").exists() {
        if !dir.join("avatar.wgsl").exists() {
            fs::write(dir.join("avatar.wgsl"), PORTRAIT_SHADER)?
        }
        let mut m: Value = serde_json::from_str(PORTRAIT)?;
        m["name"] = id.into();
        write_json(&dir.join("character.json"), &m)?;
    }
    Ok(())
}

/// The wanted model if it exists, otherwise the first one in the library.
pub fn resolve(models: &[ModelInfo], wanted: &str) -> Option<String> {
    let ids = || models.iter().map(|m| m.id.as_str());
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
    fn face_is_optional_and_checked() {
        let mut m = package::read(&shipped().join("hoodie")).unwrap();
        m.neck = [-1., 90.];
        assert!(m.check().is_err());
        m.neck = [627., 740.];
        m.face.as_mut().unwrap().skin = "red".into();
        assert!(m.check().is_err());
        m.face = None;
        m.check().unwrap();
    }
    #[test]
    fn every_shipped_character_loads() {
        let ids = packages(&shipped());
        assert!(!ids.is_empty());
        for id in ids {
            let dir = shipped().join(&id);
            let m = package::read(&dir).unwrap();
            let icon = m.icon.unwrap_or_else(|| panic!("{id} has no icon"));
            check_png(&fs::read(dir.join(icon)).unwrap()).unwrap();
        }
    }
    #[test]
    fn library_seeding_and_import() {
        let dir = temp("library");
        let source = dir.join("shipped");
        let library = Library::new(DataDir::new(dir.join("data")), Some(source.clone()));
        for id in ["a", "b"] {
            let p = source.join(id);
            fs::create_dir_all(&p).unwrap();
            fs::write(p.join("avatar.png"), [1]).unwrap();
            complete(&p, id).unwrap();
        }
        fs::create_dir_all(dir.join("data")).unwrap();
        library.seed().unwrap();
        // An edited character is kept, a deleted one stays away, an untouched one is updated.
        fs::write(library.folder("a").unwrap().join("notes.txt"), "edited").unwrap();
        fs::write(source.join("a/avatar.png"), [2]).unwrap();
        fs::write(source.join("b/avatar.png"), [2]).unwrap();
        library.seed().unwrap();
        assert_eq!(
            fs::read(library.folder("a").unwrap().join("avatar.png")).unwrap(),
            [1]
        );
        assert_eq!(
            fs::read(library.folder("b").unwrap().join("avatar.png")).unwrap(),
            [2]
        );
        fs::remove_dir_all(library.folder("b").unwrap()).unwrap();
        library.seed().unwrap();
        assert!(!library.folder("b").unwrap().exists());
        // Reset restores an edited character, and it receives updates again.
        assert!(library.differs_from_shipped("a"));
        library.reset("a").unwrap();
        assert!(!library.differs_from_shipped("a"));
        assert_eq!(
            fs::read(library.folder("a").unwrap().join("avatar.png")).unwrap(),
            [2]
        );
        fs::write(source.join("a/avatar.png"), [3]).unwrap();
        library.seed().unwrap();
        assert_eq!(
            fs::read(library.folder("a").unwrap().join("avatar.png")).unwrap(),
            [3]
        );
        assert!(library.reset("Me").is_err());
        // Broken folders are skipped, PNGs can be imported once.
        fs::create_dir_all(library.data().models().join("broken")).unwrap();
        fs::write(library.data().models().join("broken/character.json"), "{").unwrap();
        let png = fs::read(shipped().join(&packages(&shipped())[0]).join("avatar.png")).unwrap();
        assert_eq!(library.import("Me.png", &png).unwrap(), "Me");
        assert!(library.import("me.png", &png).is_err());
        let found = library.scan().unwrap();
        assert_eq!(resolve(&found, "me").as_deref(), Some("Me"));
        assert_eq!(resolve(&found, "gone").as_deref(), Some("Me"));
        assert_eq!(found.len(), 2);
        // Installing checks the copy and keeps the previous version.
        let built = dir.join("built/Me");
        copy(&library.folder("Me").unwrap(), &built).unwrap();
        assert!(library.add(&built, false, |_| Ok(())).is_err());
        assert!(library
            .add(&built, true, |_| anyhow::bail!("broken"))
            .is_err());
        assert!(library
            .folder("Me")
            .unwrap()
            .join("character.json")
            .is_file());
        assert_eq!(library.add(&built, true, |_| Ok(())).unwrap(), "Me");
        assert_eq!(library.scan().unwrap().len(), 2);
        fs::remove_dir_all(dir).unwrap()
    }

    #[test]
    fn picture_names() {
        assert_eq!(png_stem("my-avatar.png"), Some("my-avatar"));
        assert_eq!(png_stem("Ä.PNG"), Some("Ä"));
        for bad in ["../secret.png", "avatar.jpg", "dir/file.png", ".png", "ä"] {
            assert_eq!(png_stem(bad), None, "{bad}");
        }
    }
}
