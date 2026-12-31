//! The parts that work in the background. Each one is started here, owns its
//! thread or task, and is reached through a handle. They meet only in
//! [`hoodtuber_core::state::AppState`]; none knows the window.
// Proving Renderer: Send descends into wgpu's nested texture and backend types.
#![recursion_limit = "256"]

pub mod characters;
pub mod control;
mod hotkeys;
pub mod render;
mod typing;
mod voice;

use hoodtuber_core::state::Shared;
use hoodtuber_obs as obs;
use std::sync::Arc;
pub use voice::Voice;

/// Everything that runs without a window.
pub struct Services {
    pub state: Shared,
    pub obs: obs::Obs,
    pub voice: Arc<Voice>,
}

impl Services {
    /// Attach controls only for a real desktop window, never for a preview or test.
    /// Must be called on the window thread for native hotkey registration.
    pub fn attach_controls(
        &self,
        renderer: &render::Renderer,
        repaint: impl Fn() + Send + 'static,
    ) -> usize {
        control::spawn(self.state.clone(), renderer.clone(), repaint);
        hotkeys::register(renderer.clone())
    }

    /// Call inside a Tokio runtime.
    pub fn start(state: Shared) -> Self {
        tokio::spawn(typing::run(state.clone()));
        Self {
            obs: obs::spawn(state.clone()),
            voice: voice::spawn(state.clone()),
            state,
        }
    }
}
