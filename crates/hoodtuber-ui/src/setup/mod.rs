//! Everything that is set up once. One file per tab; the guide shows the same ones.
mod app;
pub mod audio;
pub mod light;
mod model;
pub mod obs;

use super::{context::Context, widgets};
use eframe::egui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Model,
    Audio,
    Light,
    Obs,
    App,
}

pub struct Setup {
    pub tab: Tab,
    pub obs: obs::ObsPane,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            tab: Tab::Model,
            obs: Default::default(),
        }
    }
}

impl Setup {
    pub fn draw(&mut self, ui: &mut egui::Ui, cx: &Context) {
        let tabs = [
            (Tab::Model, "Model"),
            (Tab::Audio, "Audio"),
            (Tab::Light, "Light"),
            (Tab::Obs, "OBS"),
            (Tab::App, "App"),
        ];
        widgets::segmented_control(ui, &mut self.tab, &tabs);
        ui.add_space(10.0);
        // Each tab keeps its own scroll position.
        egui::ScrollArea::vertical()
            .id_salt(("setup", self.tab as u8))
            .show(ui, |ui| match self.tab {
                Tab::Model => model::draw(ui, cx),
                Tab::Audio => audio::draw(ui, cx),
                Tab::Light => light::draw(ui, cx),
                Tab::Obs => self.obs.draw(ui, cx),
                Tab::App => app::draw(ui, cx),
            });
    }
}
