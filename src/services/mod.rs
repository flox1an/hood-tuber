//! The parts that work in the background. Each one is started here, owns its
//! thread or task, and is reached through a handle. They meet only in
//! [`crate::state::AppState`]; none knows the window.
pub mod characters;
pub mod control;
pub mod hotkeys;
pub mod lipsync;
pub mod obs;
pub mod render;
pub mod typing;
pub mod voice;

use crate::state::Shared;
use std::sync::Arc;

/// Everything that runs without a window.
#[derive(Clone)]
pub struct Services {
    pub state: Shared,
    pub obs: obs::Obs,
    pub voice: Arc<voice::Voice>,
}

impl Services {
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
