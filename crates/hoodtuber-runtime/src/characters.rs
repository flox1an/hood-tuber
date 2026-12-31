//! Work on the library that takes a moment, done away from the window.
use super::render::Renderer;
use anyhow::{Context, Result};
use hoodtuber_core::state::Shared;
use std::{fs, path::PathBuf, sync::Mutex, thread};

/// Two of these at once could copy the same character.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn in_background(state: &Shared, work: impl FnOnce(&Shared) -> Result<String> + Send + 'static) {
    let state = state.clone();
    thread::spawn(move || {
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        match work(&state) {
            Ok(done) => state.notify(done),
            Err(error) => state.fail(&error),
        }
    });
}

/// Makes a character from a picture and shows it.
pub fn import(state: &Shared, picture: PathBuf) {
    in_background(state, move |state| {
        let name = picture
            .file_name()
            .and_then(|n| n.to_str())
            .context("The file has no usable name")?;
        let bytes = fs::read(&picture).with_context(|| format!("Cannot read {name}"))?;
        let id = state.library.import(name, &bytes)?;
        state.rescan()?;
        state.configure(|s| s.model = id.clone());
        Ok(format!("Loaded {id}"))
    });
}

/// Picks up new and newer characters and loads the current one again.
/// Edited characters are left alone.
pub fn refresh(state: &Shared, renderer: &Renderer) {
    let reload = renderer.reload.clone();
    in_background(state, move |state| {
        state.library.seed()?;
        let found = state.rescan()?.len();
        let _ = reload.send(());
        Ok(format!("{found} characters found"))
    });
}

/// Replaces a shipped character by its original.
pub fn reset(state: &Shared, id: String) {
    in_background(state, move |state| {
        state.library.reset(&id)?;
        state.rescan()?;
        Ok(format!("{id} is back to its original"))
    });
}
