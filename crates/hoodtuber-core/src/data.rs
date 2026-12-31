//! Where HoodTuber keeps its files. The rest of the program asks here instead
//! of joining paths, so that every file name exists exactly once.
use anyhow::Result;
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct DataDir(PathBuf);

impl DataDir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self(root.into())
    }
    /// The folder of this user, or the one named by `HOODTUBER_DATA`.
    pub fn locate() -> Result<Self> {
        let root = env::var_os("HOODTUBER_DATA").map_or_else(default_root, PathBuf::from);
        fs::create_dir_all(&root)?;
        Ok(Self(root))
    }
    pub fn settings(&self) -> PathBuf {
        self.0.join("settings.json")
    }
    /// Slider values per character.
    pub fn controls(&self) -> PathBuf {
        self.0.join("controls.json")
    }
    /// What the window looks like. Kept out of `settings.json` because v0.1.0
    /// refuses to start when that file holds a key it does not know.
    pub fn preferences(&self) -> PathBuf {
        self.0.join("ui.json")
    }
    pub fn models(&self) -> PathBuf {
        self.0.join("models")
    }
    /// Remembers which shipped characters were copied into the library.
    pub(crate) fn ledger(&self) -> PathBuf {
        self.0.join("seeded.json")
    }
    /// Earlier versions of replaced characters.
    pub(crate) fn replaced(&self) -> PathBuf {
        self.0.join("replaced")
    }
    pub fn socket(&self) -> PathBuf {
        self.0.join("control.sock")
    }
    pub fn snapshot(&self) -> PathBuf {
        self.0.join("snapshot.png")
    }
    pub fn lock(&self) -> PathBuf {
        self.0.join("instance.lock")
    }
}

fn default_root() -> PathBuf {
    #[cfg(target_os = "macos")]
    let base = env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"));
    #[cfg(target_os = "windows")]
    let base = env::var_os("APPDATA").map(PathBuf::from).or_else(|| {
        env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData").join("Roaming"))
    });
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")));
    base.unwrap_or_else(|| PathBuf::from(".")).join("HoodTuber")
}

/// Replaces a file so that readers see either the old or the new content, never half of it.
pub(crate) fn write_atomic(file: &Path, bytes: &[u8]) -> Result<()> {
    let temp = file.with_extension("tmp");
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut out = options
        .create(true)
        .truncate(true)
        .write(true)
        .open(&temp)?;
    out.write_all(bytes)?;
    out.sync_all()?;
    drop(out);
    fs::rename(temp, file)?;
    Ok(())
}

pub(crate) fn write_json(file: &Path, value: &impl serde::Serialize) -> Result<()> {
    write_atomic(file, &serde_json::to_vec_pretty(value)?)
}
