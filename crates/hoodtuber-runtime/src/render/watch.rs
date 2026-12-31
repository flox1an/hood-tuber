//! Notices changed files of a character without reading them.
use hoodtuber_engine::package;
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    time::SystemTime,
};

type Mark = Option<(u64, Option<SystemTime>)>;

fn mark(file: &Path) -> Mark {
    let meta = fs::metadata(file).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

/// Fingerprint of a package from the size and time of its files. The manifest
/// is parsed again only after it changed.
pub struct PackageWatch {
    dir: PathBuf,
    manifest: Option<Mark>,
    assets: Vec<PathBuf>,
}

impl PackageWatch {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            manifest: None,
            assets: vec![],
        }
    }
    pub fn dir(&self) -> &Path {
        &self.dir
    }
    pub fn stamp(&mut self) -> u64 {
        let manifest = mark(&self.dir.join("character.json"));
        if self.manifest != Some(manifest) {
            self.assets = assets(&self.dir);
            self.manifest = Some(manifest);
        }
        let mut h = DefaultHasher::new();
        manifest.hash(&mut h);
        for file in &self.assets {
            mark(file).hash(&mut h);
        }
        h.finish()
    }
}

fn assets(dir: &Path) -> Vec<PathBuf> {
    let Ok(m) = package::read(dir) else {
        return vec![];
    };
    let mut names: Vec<String> = m
        .layers
        .into_iter()
        .flat_map(|l| [Some(l.image), Some(l.shader), l.mask, l.clip, l.rim])
        .flatten()
        .collect();
    names.sort();
    names.dedup();
    names.into_iter().map(|name| dir.join(name)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notices_manifest_and_assets() {
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../character/hoodie");
        let dir = std::env::temp_dir().join(format!("hoodtuber-watch-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for file in ["character.json", "avatar.wgsl"] {
            fs::copy(shipped.join(file), dir.join(file)).unwrap();
        }
        let mut watch = PackageWatch::new(dir.clone());
        let missing_picture = watch.stamp();
        assert_eq!(missing_picture, watch.stamp());
        fs::copy(shipped.join("avatar.png"), dir.join("avatar.png")).unwrap();
        let complete = watch.stamp();
        assert_ne!(complete, missing_picture);
        fs::write(dir.join("character.json"), "{").unwrap();
        assert_ne!(complete, watch.stamp());
        fs::remove_dir_all(dir).unwrap();
    }
}
