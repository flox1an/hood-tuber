//! Decodes and compiles characters away from the render loop. The live scene
//! stays on screen until every layer of its replacement has been checked.
use super::{watch::PackageWatch, Exchange};
use crate::{
    engine::renderer::{AvatarGpuResources, Scene},
    state::Shared,
};
use std::{
    sync::{
        atomic::Ordering,
        mpsc::{self, RecvTimeoutError},
        Arc,
    },
    thread,
    time::Duration,
};

const INTERVAL: Duration = Duration::from_millis(300);

/// Watches the selected character and delivers a scene whenever it changes.
pub fn spawn(
    state: Shared,
    exchange: Arc<Exchange>,
    resources: &AvatarGpuResources,
    shown: String,
    reload: mpsc::Receiver<()>,
) -> mpsc::Receiver<(String, Scene)> {
    let (tx, rx) = mpsc::sync_channel(1);
    let (gpu, bindings) = (resources.gpu.clone(), resources.bindings().clone());
    let watch = |id: &str| state.library.folder(id).ok().map(PackageWatch::new);
    let mut watched = watch(&shown);
    let mut loaded = watched.as_mut().map(|w| (shown, w.stamp()));
    thread::spawn(move || {
        while !exchange.stop.load(Ordering::Relaxed) {
            match reload.recv_timeout(INTERVAL) {
                Ok(()) => loaded = None,
                Err(RecvTimeoutError::Timeout) => {}
                // The window is gone.
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let id = state.settings.get().model.clone();
            let Ok(dir) = state.library.folder(&id) else {
                continue;
            };
            if watched.as_ref().is_none_or(|w| w.dir() != dir) {
                watched = Some(PackageWatch::new(dir.clone()));
            }
            let Some(watch) = watched.as_mut() else {
                continue;
            };
            let current = (id.clone(), watch.stamp());
            if loaded.as_ref() == Some(&current) {
                continue;
            }
            let scene = Scene::load(&gpu, &dir, &bindings);
            // Changed while loading: this version is already out of date.
            if state.settings.get().model != id || watch.stamp() != current.1 {
                loaded = None;
                continue;
            }
            loaded = Some(current);
            match scene {
                Ok(scene) => {
                    if tx.send((id, scene)).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    state
                        .status
                        .update(|s| s.render_error = format!("{id} · {e:#}"));
                }
            }
        }
    });
    rx
}
