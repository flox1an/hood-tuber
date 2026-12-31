//! Studio: a read-only model inspector inspired by Live2D / rigging editors.
//! Shows the full layer hierarchy tree, physics springs, actions, controls,
//! shader outputs, pulses, and their cross-dependencies. Packages are authored
//! in their files; nothing here writes to them.
mod inspector;
mod tree;
mod view;
mod viewport;

use super::{
    context::Context,
    theme,
    widgets::{self, BadgeTone, ButtonVariant},
};
use eframe::egui::{self, Margin, RichText};
use hoodtuber_platform as platform;
use hoodtuber_runtime::{characters, render::PackageWatch};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use view::View;

/// How often the files are checked; looking at them costs time.
const INTERVAL: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct Studio {
    view: Option<View>,
    files: Option<PackageWatch>,
    /// Content last read, also when reading it failed.
    seen: Option<u64>,
    checked: Option<Instant>,
    notice: String,
    /// The shown model differs from its shipped original.
    modified: bool,
    confirm_reset: bool,
}

impl Studio {
    pub fn draw(&mut self, ctx: &egui::Context, cx: &Context) {
        let id = cx.settings.model.as_str();
        let Ok(dir) = cx.state.library.folder(id) else {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.centered_and_justified(|ui| {
                    let text = RichText::new("No model selected.").size(14.0);
                    ui.label(text.color(theme::TEXT_SECONDARY));
                });
            });
            return;
        };
        self.follow(cx, id, &dir);
        let narrow = ctx.screen_rect().width() < 960.0;

        egui::SidePanel::left("studio_tree")
            .resizable(true)
            .default_width(if narrow { 200.0 } else { 270.0 })
            .min_width(190.0)
            .max_width(420.0)
            .frame(theme::panel(theme::SIDEBAR_BG, Margin::same(12)))
            .show(ctx, |ui| {
                if !self.notice.is_empty() {
                    widgets::callout(ui, BadgeTone::Live, &self.notice);
                    ui.add_space(6.0);
                }
                if let Some(v) = self.view.as_mut() {
                    v.draw_tree_pane(ui, 64.0);
                }
                ui.add_space(6.0);
                widgets::divider(ui);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if widgets::action_button(ui, "Open Folder", ButtonVariant::Secondary)
                        .on_hover_text("Changes to the files show up by themselves")
                        .clicked()
                    {
                        platform::open(&dir.to_string_lossy());
                    }
                    if widgets::action_button(ui, "Reload", ButtonVariant::Secondary)
                        .on_hover_text("Reload active model and scan folder")
                        .clicked()
                    {
                        self.seen = None;
                        self.checked = None;
                        characters::refresh(cx.state, cx.renderer);
                    }
                });
            });

        egui::SidePanel::right("studio_inspector")
            .resizable(true)
            .default_width(if narrow { 240.0 } else { 340.0 })
            .min_width(230.0)
            .max_width(480.0)
            .frame(theme::side_panel())
            .show(ctx, |ui| {
                if self.modified {
                    // Reserved first, or the scrolling pane above would take all the room.
                    egui::TopBottomPanel::bottom("studio_advanced")
                        .frame(egui::Frame::NONE)
                        .show_separator_line(false)
                        .show_inside(ui, |ui| {
                            ui.collapsing("Advanced", |ui| self.reset_controls(ui, cx, id));
                        });
                }
                if let Some(v) = self.view.as_mut() {
                    v.draw_inspector_pane(ui);
                }
            });

        egui::CentralPanel::default()
            .frame(theme::canvas())
            .show(ctx, |ui| {
                if let Some(v) = self.view.as_mut() {
                    v.draw_viewport(ui, cx.preview);
                }
            });
    }

    /// Reads the package again when another one is selected or its files change.
    fn follow(&mut self, cx: &Context, id: &str, dir: &PathBuf) {
        if self.files.as_ref().is_none_or(|w| w.dir() != dir) {
            self.files = Some(PackageWatch::new(dir.clone()));
            self.seen = None;
        } else if self.checked.is_some_and(|at| at.elapsed() < INTERVAL) {
            return;
        }
        self.checked = Some(Instant::now());
        let stamp = self.files.as_mut().map(PackageWatch::stamp);
        if self.seen == stamp {
            return;
        }
        self.seen = stamp;
        self.notice.clear();
        self.confirm_reset = false;
        self.modified = cx.state.library.differs_from_shipped(id);
        let previous = self.view.take().filter(|v| v.dir == *dir);
        match View::load(dir.clone()) {
            Ok(mut view) => {
                if let Some(previous) = previous {
                    view.keep(previous);
                }
                self.view = Some(view);
            }
            Err(e) => self.notice = format!("{e:#}"),
        }
    }

    fn reset_controls(&mut self, ui: &mut egui::Ui, cx: &Context, id: &str) {
        if !self.confirm_reset {
            self.confirm_reset = ui.button("Reset to original…").clicked();
            return;
        }
        ui.label("Replace this model with the shipped original? A backup is kept in the replaced/ folder.");
        ui.horizontal(|ui| {
            if ui.button("Reset").clicked() {
                characters::reset(cx.state, id.to_owned());
                self.confirm_reset = false;
            }
            if ui.button("Cancel").clicked() {
                self.confirm_reset = false;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{view::Selection, *};
    use hoodtuber_core::{data::DataDir, library::Library};
    use std::{fs, path::Path};
    #[test]
    fn viewing_never_writes_to_the_package() {
        let dir = std::env::temp_dir().join(format!("rig-view-{}", std::process::id()));
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../character");
        let library = Library::new(DataDir::new(&dir), Some(shipped));
        library.seed().unwrap();
        let package = library.folder("starlight-layered").unwrap();
        let snapshot = || {
            let mut files: Vec<_> = fs::read_dir(&package)
                .unwrap()
                .map(|e| e.unwrap().path())
                .map(|p| (p.clone(), fs::read(p).unwrap()))
                .collect();
            files.sort();
            files
        };
        let before = snapshot();
        let mut view = View::load(package.clone()).unwrap();
        let ctx = egui::Context::default();
        for i in 0..view.m.layers.len() {
            view.selection = Selection::Layer(i);
            view.textures = None;
            let _ = ctx.run(Default::default(), |ctx| {
                egui::SidePanel::left("t").show(ctx, |ui| view.draw_tree_pane(ui, 64.0));
                egui::SidePanel::right("i").show(ctx, |ui| view.draw_inspector_pane(ui));
                egui::CentralPanel::default().show(ctx, |ui| view.draw_viewport(ui, None));
            });
        }
        assert!(before == snapshot());
        fs::remove_dir_all(dir).unwrap();
    }
}
