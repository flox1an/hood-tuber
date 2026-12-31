//! What every view gets to see: a snapshot of the state that stays the same
//! for one frame, the services, and a way to ask for another view.
use super::setup::Tab;
use eframe::egui::TextureId;
use hoodtuber_core::{
    settings::Settings,
    state::{Shared, Status},
};
use hoodtuber_runtime::{
    render::{ActiveModel, Renderer},
    Services,
};
use std::{cell::RefCell, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Live,
    Setup,
    Studio,
}

/// Requests of a view to the window around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    To(Screen),
    Setup(Tab),
    OpenGuide,
    CloseGuide,
    ToggleModels,
    CropEditor,
    /// Offered on Linux, where OBS has to capture a window.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    CaptureWindow(bool),
}

pub struct Context<'a> {
    pub services: &'a Services,
    pub renderer: &'a Renderer,
    pub state: &'a Shared,
    pub settings: Arc<Settings>,
    pub status: Arc<Status>,
    pub active: Option<Arc<ActiveModel>>,
    /// The live picture.
    pub preview: Option<TextureId>,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub capture_window: bool,
    requests: RefCell<Vec<Go>>,
}

impl<'a> Context<'a> {
    pub fn new(
        services: &'a Services,
        renderer: &'a Renderer,
        preview: Option<TextureId>,
        capture_window: bool,
    ) -> Self {
        let state = &services.state;
        Self {
            services,
            renderer,
            state,
            settings: state.settings.get(),
            status: state.status.get(),
            active: renderer.active(),
            preview,
            capture_window,
            requests: RefCell::default(),
        }
    }
    pub fn go(&self, request: Go) {
        self.requests.borrow_mut().push(request);
    }
    pub fn into_requests(self) -> Vec<Go> {
        self.requests.into_inner()
    }

    /// Whether the character on screen reads this signal.
    pub fn uses(&self, signal: &str) -> bool {
        self.active
            .as_ref()
            .is_some_and(|a| a.manifest.uses(signal))
    }
    /// Name of the selected character for people.
    pub fn model_name(&self) -> &str {
        let id = self.settings.model.as_str();
        let found = self.status.models.iter().find(|m| m.id == id);
        found.map_or(id, |m| &m.name)
    }
}
