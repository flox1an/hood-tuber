//! Studio → Rig: a read-only look into a character package. Packages are
//! authored in their files; nothing here writes to them.
use super::*;
use crate::engine::{
    package::{self, Layer},
    renderer::decode_avatar_png,
};
use anyhow::Result;
use egui::{ColorImage, TextureHandle};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Editor {
    view: Option<View>,
    /// Package folder and content stamp last read, also when reading it failed.
    seen: Option<(PathBuf, u64)>,
    checked: Option<Instant>,
    notice: String,
    /// Set when the shown model differs from its shipped original.
    modified: Option<PathBuf>,
    confirm_reset: bool,
}
struct View {
    dir: PathBuf,
    m: Manifest,
    selected: usize,
    shown: Shown,
    textures: Option<Textures>,
}
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Art,
    Mask,
    Clip,
}
struct Textures {
    art: TextureHandle,
    overlay: Option<TextureHandle>,
}
fn image(dir: &Path, name: &str) -> Result<([usize; 2], Vec<u8>)> {
    let (w, h, rgba, _) = decode_avatar_png(&fs::read(package::asset(dir, name)?)?)?;
    Ok(([w as usize, h as usize], rgba))
}
impl Textures {
    fn load(ui: &egui::Ui, dir: &Path, l: &Layer, shown: Shown) -> Result<Self> {
        let (size, rgba) = image(dir, &l.image)?;
        let art = ui.ctx().load_texture(
            "layer",
            ColorImage::from_rgba_premultiplied(size, &rgba),
            Default::default(),
        );
        let file = match shown {
            Shown::Art => None,
            Shown::Mask => l.mask.as_ref(),
            Shown::Clip => l.clip.as_ref(),
        };
        let overlay = match file {
            Some(file) => {
                let (size, rgba) = image(dir, file)?;
                let pixels = rgba
                    .into_iter()
                    .step_by(4)
                    .map(|x| Color32::from_rgba_unmultiplied(243, 68, 99, (255 - x) / 2))
                    .collect();
                Some(ui.ctx().load_texture(
                    "mask",
                    ColorImage { size, pixels },
                    Default::default(),
                ))
            }
            None => None,
        };
        Ok(Self { art, overlay })
    }
    fn draw(&self, ui: &mut egui::Ui, pivot: [f32; 2]) {
        let side = ui.available_width().min(340.);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
        let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.));
        let painter = ui.painter();
        painter.rect_filled(rect, 4., Color32::from_rgb(28, 38, 53));
        painter.image(self.art.id(), rect, uv, Color32::WHITE);
        if let Some(t) = &self.overlay {
            painter.image(t.id(), rect, uv, Color32::WHITE);
        }
        let center = rect.min + egui::vec2(pivot[0], pivot[1]) * side;
        painter.circle_filled(center, 6., Color32::BLACK);
        painter.circle_filled(center, 4., Color32::from_rgb(154, 239, 206));
    }
}
impl View {
    fn load(dir: PathBuf) -> Result<Self> {
        Ok(Self {
            m: package::read(&dir)?,
            dir,
            selected: 0,
            shown: Shown::Art,
            textures: None,
        })
    }
    fn show(&mut self, ui: &mut egui::Ui) -> Result<()> {
        let before = (self.selected, self.shown);
        self.selected = self.selected.min(self.m.layers.len() - 1);
        ui.horizontal_wrapped(|ui| {
            for (i, l) in self.m.layers.iter().enumerate() {
                ui.selectable_value(&mut self.selected, i, &l.id);
            }
        });
        let l = &self.m.layers[self.selected];
        if (self.shown == Shown::Mask && l.mask.is_none())
            || (self.shown == Shown::Clip && l.clip.is_none())
        {
            self.shown = Shown::Art;
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.shown, Shown::Art, "Art");
            if l.mask.is_some() {
                ui.selectable_value(&mut self.shown, Shown::Mask, "Motion mask");
            }
            if l.clip.is_some() {
                ui.selectable_value(&mut self.shown, Shown::Clip, "Visibility");
            }
        });
        if before != (self.selected, self.shown) {
            self.textures = None;
        }
        if self.textures.is_none() {
            self.textures = Some(Textures::load(ui, &self.dir, l, self.shown)?);
        }
        if let Some(textures) = &self.textures {
            textures.draw(ui, l.pivot);
        }
        ui.weak(format!("{} · {} · local coordinates", l.image, l.shader));
        ui.label(format!(
            "Parent {} · depth {} · offset {:.3}, {:.3} · angle {}° · scale {} · opacity {}",
            l.parent.as_deref().unwrap_or("root"),
            l.z,
            l.offset[0],
            l.offset[1],
            l.rotation,
            l.scale,
            l.opacity
        ));
        ui.monospace(format!(
            "params {:?} · signals {:?} · rim {} · bounds {:?}",
            l.params,
            l.signals,
            l.rim.as_deref().unwrap_or("none"),
            l.bounds
        ));
        ui.collapsing("Motion bindings", |ui| {
            for d in &l.deformers {
                ui.monospace(format!(
                    "{}: shift {:.4}, {:.4} · angle {}° · scale {}",
                    d.input, d.shift[0], d.shift[1], d.degrees, d.scale
                ));
            }
        });
        ui.collapsing("Face and neck", |ui| {
            ui.monospace(format!("neck {:?}", self.m.neck));
            match &self.m.face {
                Some(f) => {
                    ui.monospace(format!(
                        "eyes {:?} {:?} width {}",
                        f.eyes.left, f.eyes.right, f.eyes.width
                    ));
                    ui.monospace(format!(
                        "mouth {:?} width {} curve {}",
                        f.mouth.at, f.mouth.width, f.mouth.curve
                    ));
                    ui.monospace(format!("skin {}", f.skin));
                }
                None => {
                    ui.weak("No face animation");
                }
            }
        });
        ui.collapsing("Springs", |ui| {
            for n in &self.m.nodes {
                let mut text = format!("{} · {:?} · {} Hz", n.id, n.kind, n.hz);
                if let Some(damping) = &n.damping {
                    text += &format!(" · damping {damping}");
                }
                if let Some(length) = n.length {
                    text += &format!(" · length {length}");
                }
                ui.strong(text);
                if let Some(gate) = &n.paused {
                    ui.weak(format!("paused while {gate}"));
                }
                ui.monospace(&n.input);
            }
        });
        ui.collapsing("Actions", |ui| {
            for a in &self.m.actions {
                let kind = match (&a.signal, a.toggle) {
                    (_, true) => "switch",
                    (Some(_), false) => "one-shot",
                    (None, false) => "built in",
                };
                ui.label(format!(
                    "{} · {kind} · signal {} · {} s",
                    a.label,
                    a.signal.as_deref().unwrap_or("none"),
                    a.duration
                ));
            }
        });
        ui.collapsing("Controls", |ui| {
            for c in &self.m.controls {
                ui.label(format!(
                    "{} (ctl.{}) · {}–{} · default {}",
                    c.label, c.id, c.min, c.max, c.default
                ));
            }
        });
        ui.collapsing("Shader outputs and pulses", |ui| {
            for (i, output) in self.m.outputs.iter().enumerate() {
                ui.monospace(format!("{}: {output}", i + 1));
            }
            for p in &self.m.pulses {
                ui.monospace(format!(
                    "pulse {} · every {} ± {} s · {} s long",
                    p.id, p.interval, p.variation, p.duration
                ));
            }
        });
        Ok(())
    }
}
impl Editor {
    pub(super) fn draw(&mut self, ui: &mut egui::Ui, shared: &Shared, id: &str) {
        let Ok(dir) = models::folder(&shared.file, id) else {
            return;
        };
        ui.horizontal(|ui| {
            if ui.button("Open folder").clicked() {
                mac::open(&dir.to_string_lossy());
            }
            if ui.button("Rescan").clicked() {
                if let Ok(list) = models::scan(&shared.file) {
                    shared.report(json!({"models":list}));
                }
            }
        });
        // Looking at the files costs time, so not on every frame.
        let due = self
            .checked
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(300))
            || self.seen.as_ref().is_none_or(|(d, _)| *d != dir);
        if due {
            self.checked = Some(Instant::now());
            let now = (dir.clone(), loader::stamp(&dir));
            if self.seen.as_ref() != Some(&now) {
                self.seen = Some(now);
                self.reload(shared, id, dir);
            }
        }
        ui.ctx().request_repaint_after(Duration::from_millis(300));
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        if let Some(v) = self.view.as_mut() {
            ui.strong(&v.m.name);
            if let Err(e) = v.show(ui) {
                ui.colored_label(Color32::LIGHT_RED, e.to_string());
            }
        }
        // Tucked away at the end: only for models that have an original to go back to.
        if self.modified.is_some() {
            ui.add_space(16.0);
            ui.collapsing("Advanced", |ui| self.reset_controls(ui, shared, id));
        }
    }

    fn reload(&mut self, shared: &Shared, id: &str, dir: PathBuf) {
        self.notice.clear();
        self.confirm_reset = false;
        self.modified = models::bundled_dir()
            .is_some_and(|b| models::differs_from_shipped(&b, &shared.file, id))
            .then(|| dir.clone());
        // Stay on the same layer while the files are being worked on.
        let previous = self.view.take().filter(|v| v.dir == dir);
        match View::load(dir) {
            Ok(mut v) => {
                if let Some(old) = previous {
                    v.shown = old.shown;
                    let id = old.m.layers.get(old.selected).map(|l| &l.id);
                    v.selected = v
                        .m
                        .layers
                        .iter()
                        .position(|l| Some(&l.id) == id)
                        .unwrap_or(0);
                }
                self.view = Some(v);
            }
            Err(e) => self.notice = e.to_string(),
        }
    }

    fn reset_controls(&mut self, ui: &mut egui::Ui, shared: &Shared, id: &str) {
        if !self.confirm_reset {
            self.confirm_reset = ui.button("Reset to original…").clicked();
            return;
        }
        ui.label("Replace this model with the shipped original? A backup is kept in the replaced/ folder.");
        ui.horizontal(|ui| {
            if ui.button("Reset").clicked() {
                let result = models::bundled_dir()
                    .ok_or_else(|| anyhow::anyhow!("Shipped characters not found"))
                    .and_then(|b| models::reset(&b, &shared.file, id));
                match result {
                    Ok(()) => {
                        // Reload the panel from the restored files.
                        self.seen = None;
                    }
                    Err(error) => self.notice = format!("{error:#}"),
                }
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
    use super::*;
    #[test]
    fn viewing_never_writes_to_the_package() {
        let dir = std::env::temp_dir().join(format!("rig-view-{}", std::process::id()));
        let file = dir.join("settings.json");
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("character");
        models::seed(&shipped, &file).unwrap();
        let package = models::folder(&file, "starlight-layered").unwrap();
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
            view.selected = i;
            view.textures = None;
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| view.show(ui).unwrap());
            });
        }
        assert!(before == snapshot());
        fs::remove_dir_all(dir).unwrap();
    }
}
