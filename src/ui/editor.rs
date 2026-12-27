use super::*;
use crate::{
    config,
    engine::{
        graph::Graph,
        package::{self, Deformer, Layer},
        renderer::decode_avatar_png,
    },
};
use anyhow::{ensure, Result};
use egui::{ColorImage, DragValue, Slider, TextureHandle};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Editor {
    draft: Option<Draft>,
    notice: String,
    /// Whether the shown model differs from its shipped original; checked when loading it.
    modified: Option<(PathBuf, bool)>,
    confirm_reset: bool,
}
struct Draft {
    dir: PathBuf,
    m: Manifest,
    rig: Value,
    original: (Vec<u8>, Vec<u8>),
    selected: usize,
    canvas: Option<Canvas>,
    tool: Tool,
    radius: f32,
}
#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pivot,
    Weight,
    Clip,
}
struct Canvas {
    art: TextureHandle,
    overlay: Option<TextureHandle>,
    pixels: Vec<u8>,
    size: [usize; 2],
    changed: bool,
    dirty: bool,
    erase: bool,
}
fn source(dir: &Path) -> Result<(Vec<u8>, Vec<u8>)> {
    Ok((
        fs::read(dir.join("character.json"))?,
        fs::read(dir.join("rig.json"))?,
    ))
}
fn image(dir: &Path, name: &str) -> Result<([usize; 2], Vec<u8>)> {
    let (w, h, rgba, _) = decode_avatar_png(&fs::read(package::asset(dir, name)?)?)?;
    Ok(([w as usize, h as usize], rgba))
}
impl Canvas {
    fn load(ui: &egui::Ui, dir: &Path, l: &Layer, tool: Tool) -> Result<Self> {
        let (size, rgba) = image(dir, &l.image)?;
        let art = ui.ctx().load_texture(
            "layer",
            ColorImage::from_rgba_premultiplied(size, &rgba),
            Default::default(),
        );
        let file = match tool {
            Tool::Pivot => None,
            Tool::Weight => l.mask.as_ref(),
            Tool::Clip => l.clip.as_ref(),
        };
        let (size, pixels) = if let Some(file) = file {
            let (size, rgba) = image(dir, file)?;
            (size, rgba.into_iter().step_by(4).collect())
        } else {
            ([512, 512], vec![255; 512 * 512])
        };
        Ok(Self {
            art,
            overlay: None,
            pixels,
            size,
            changed: false,
            dirty: true,
            erase: true,
        })
    }
    fn paint(&mut self, uv: egui::Vec2, r: f32) {
        let [w, h] = self.size;
        let x = uv.x * w as f32;
        let y = uv.y * h as f32;
        let rx = r * w as f32;
        let ry = r * h as f32;
        for j in (y - ry) as usize..h.min((y + ry).ceil() as usize) {
            for i in (x - rx) as usize..w.min((x + rx).ceil() as usize) {
                let dist = (((i as f32 - x) / rx).powi(2) + ((j as f32 - y) / ry).powi(2)).sqrt();
                let strength = ((1. - dist) * 2.).clamp(0., 1.);
                let p = &mut self.pixels[j * w + i];
                let target = if self.erase { 0. } else { 255. };
                *p = (*p as f32 + (target - *p as f32) * strength).round() as u8;
            }
        }
        self.changed = true;
        self.dirty = true;
    }
    fn draw(&mut self, ui: &mut egui::Ui, pivot: &mut [f32; 2], tool: Tool, radius: &mut f32) {
        let side = ui.available_width().min(340.);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click_and_drag());
        let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.));
        let painter = ui.painter();
        painter.rect_filled(rect, 4., Color32::from_rgb(28, 38, 53));
        painter.image(self.art.id(), rect, uv, Color32::WHITE);
        if tool != Tool::Pivot {
            if self.dirty {
                let pixels = self
                    .pixels
                    .iter()
                    .map(|&x| Color32::from_rgba_unmultiplied(243, 68, 99, (255 - x) / 2))
                    .collect();
                self.overlay = Some(ui.ctx().load_texture(
                    "mask",
                    ColorImage {
                        size: self.size,
                        pixels,
                    },
                    Default::default(),
                ));
                self.dirty = false;
            }
            if let Some(t) = &self.overlay {
                painter.image(t.id(), rect, uv, Color32::WHITE);
            }
            if let Some(p) = response.hover_pos() {
                painter.circle_stroke(p, *radius * side, Stroke::new(1_f32, Color32::WHITE));
            }
        }
        if let Some(p) = response
            .interact_pointer_pos()
            .filter(|_| response.clicked() || response.dragged())
        {
            let point = (rect.clamp(p) - rect.min) / side;
            if tool == Tool::Pivot {
                *pivot = [point.x, point.y]
            } else {
                self.paint(point, *radius);
            }
        }
        let center = rect.min + egui::vec2(pivot[0], pivot[1]) * side;
        painter.circle_filled(center, 6., Color32::BLACK);
        painter.circle_filled(center, 4., Color32::from_rgb(154, 239, 206));
        if tool != Tool::Pivot {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.erase, true, "Erase");
                ui.selectable_value(&mut self.erase, false, "Paint");
                if ui.button("Clear").clicked() {
                    self.pixels.fill(0);
                    self.dirty = true;
                    self.changed = true;
                }
                if ui.button("Fill").clicked() {
                    self.pixels.fill(255);
                    self.dirty = true;
                    self.changed = true;
                }
            });
            ui.add(Slider::new(radius, 0.01..=0.25).text("Brush"));
            ui.weak(if tool == Tool::Weight {
                "Red areas stay fixed during motion."
            } else {
                "Red areas become transparent."
            });
        }
    }
    fn save(&self, dir: &Path) -> Result<String> {
        let mut out = vec![];
        png::Encoder::new(&mut out, self.size[0] as u32, self.size[1] as u32)
            .write_header()?
            .write_image_data(&self.pixels)?;
        unique_file(dir, "mask", &out)
    }
}
fn unique_file(dir: &Path, prefix: &str, data: &[u8]) -> Result<String> {
    use std::io::Write;
    for i in 1..10000 {
        let name = format!("{prefix}-{i}.png");
        match fs::File::create_new(dir.join(&name)) {
            Ok(mut f) => {
                f.write_all(data)?;
                return Ok(name);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    anyhow::bail!("No free filename")
}
impl Draft {
    fn load(dir: PathBuf) -> Result<Self> {
        Ok(Self {
            original: source(&dir)?,
            m: package::read(&dir)?,
            rig: models::read(&dir)?,
            dir,
            selected: 0,
            canvas: None,
            tool: Tool::Pivot,
            radius: 0.06,
        })
    }
    fn apply(&mut self) -> Result<()> {
        ensure!(
            source(&self.dir)? == self.original,
            "Files changed outside the editor. Reload first."
        );
        self.m.check()?;
        models::validate(&self.rig)?;
        let graph = Graph::compile(&self.m, &self.rig)?;
        for l in &self.m.layers {
            for d in &l.deformers {
                graph.index(&d.input)?;
            }
        }
        if let Some(canvas) = self.canvas.as_mut().filter(|c| c.changed) {
            let name = canvas.save(&self.dir)?;
            let l = &mut self.m.layers[self.selected];
            if self.tool == Tool::Weight {
                l.mask = Some(name)
            } else {
                l.clip = Some(name)
            }
            canvas.changed = false;
        }
        if serde_json::from_slice::<Value>(&self.original.1)? != self.rig {
            config::store(&self.dir.join("rig.json"), &self.rig)?;
        }
        config::store(
            &self.dir.join("character.json"),
            &serde_json::to_value(&self.m)?,
        )?;
        self.original = source(&self.dir)?;
        Ok(())
    }
    fn controls(&mut self, ui: &mut egui::Ui) -> Result<()> {
        let before = (self.selected, self.tool);
        let dirty = self.canvas.as_ref().is_some_and(|c| c.changed);
        let mut add = false;
        ui.add_enabled_ui(!dirty, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, l) in self.m.layers.iter().enumerate() {
                    ui.selectable_value(&mut self.selected, i, &l.id);
                }
                add = ui
                    .add_enabled(self.m.layers.len() < 24, egui::Button::new("+ PNG"))
                    .clicked();
            });
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tool, Tool::Pivot, "Pivot");
                ui.selectable_value(&mut self.tool, Tool::Weight, "Motion mask");
                ui.selectable_value(&mut self.tool, Tool::Clip, "Visibility");
            });
        });
        if dirty {
            ui.weak("Apply or reload before changing layer or mask.");
        }
        if add {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("PNG", &["png"])
                .pick_file()
            {
                let bytes = fs::read(path)?;
                models::check_png(&bytes)?;
                let image = unique_file(&self.dir, "part", &bytes)?;
                let id = (1..)
                    .map(|i| format!("part{i}"))
                    .find(|id| self.m.layers.iter().all(|l| &l.id != id))
                    .unwrap();
                self.selected = self.m.layers.len();
                self.m.layers.push(Layer {
                    id,
                    image,
                    z: self.selected as i32,
                    ..Default::default()
                });
                self.tool = Tool::Pivot;
            }
        }
        if before != (self.selected, self.tool) {
            self.canvas = None;
        }
        let (parents, rest) = self.m.layers.split_at_mut(self.selected);
        let l = &mut rest[0];
        if self.canvas.is_none() {
            self.canvas = Some(Canvas::load(ui, &self.dir, l, self.tool)?);
        }
        self.canvas
            .as_mut()
            .unwrap()
            .draw(ui, &mut l.pivot, self.tool, &mut self.radius);
        ui.weak(format!("{} · {} · local coordinates", l.image, l.shader));
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("parent")
                .selected_text(l.parent.as_deref().unwrap_or("Root"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut l.parent, None, "Root");
                    for p in parents {
                        ui.selectable_value(&mut l.parent, Some(p.id.clone()), &p.id);
                    }
                });
            ui.label("Depth");
            ui.add(DragValue::new(&mut l.z));
        });
        pair(ui, "Offset", &mut l.offset);
        ui.add(Slider::new(&mut l.rotation, -180.0..=180.).text("Angle °"));
        ui.add(
            Slider::new(&mut l.scale, 0.01..=10.)
                .logarithmic(true)
                .text("Scale"),
        );
        ui.add(Slider::new(&mut l.opacity, 0.0..=1.).text("Opacity"));
        ui.collapsing("Motion bindings", |ui| {
            ui.weak("Use head, breath, mouth, nod or a named node.");
            l.deformers.retain_mut(|d| {
                let remove = ui
                    .horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut d.input).desired_width(125.));
                        ui.button("Remove").clicked()
                    })
                    .inner;
                pair(ui, "Shift", &mut d.shift);
                ui.add(Slider::new(&mut d.degrees, -90.0..=90.).text("Angle °"));
                ui.add(Slider::new(&mut d.scale, -1.0..=1.).text("Scale Δ"));
                !remove
            });
            if ui.button("+ Binding").clicked() {
                l.deformers.push(Deformer {
                    input: "head".into(),
                    shift: [0.; 2],
                    degrees: 5.,
                    scale: 0.,
                });
            }
        });
        if self.selected > 0
            && self.selected + 1 == self.m.layers.len()
            && !dirty
            && ui.button("Remove last layer").clicked()
        {
            self.m.layers.pop();
            self.selected = 0;
            self.canvas = None;
        }
        ui.collapsing("Physics", |ui| {
            if let Some(params) = self.rig["physics"].as_object_mut() {
                for (k, v) in params {
                    let mut value = v.as_f64().unwrap_or(1.);
                    if ui.add(Slider::new(&mut value, 0.0..=2.).text(k)).changed() {
                        *v = value.into();
                    }
                }
            }
            for n in &mut self.m.nodes {
                ui.label(&n.id);
                ui.add(Slider::new(&mut n.hz, 0.0..=8.).text("Hz"));
                ui.add(Slider::new(&mut n.damping, 0.0..=2.).text("Damping"));
            }
        });
        ui.checkbox(&mut self.m.keyboard, "Keyboard motion");
        ui.checkbox(&mut self.m.ambient, "Sample OBS light");
        Ok(())
    }
}
fn pair(ui: &mut egui::Ui, label: &str, v: &mut [f32; 2]) {
    ui.horizontal(|ui| {
        ui.label(label);
        for n in v {
            ui.add(DragValue::new(n).speed(0.002).fixed_decimals(3));
        }
    });
}
impl Editor {
    pub(super) fn draw(&mut self, ui: &mut egui::Ui, shared: &Shared, id: &str) {
        let Ok(dir) = models::folder(&shared.file, id) else {
            return;
        };
        let mut reload = false;
        let mut save = false;
        ui.horizontal(|ui| {
            save = ui.button("Apply").clicked();
            reload = ui
                .button("Reload")
                .on_hover_text("Discard unsaved changes")
                .clicked();
            if ui.button("Open folder").clicked() {
                mac::open(&dir.to_string_lossy());
            }
            if ui.button("Rescan").clicked() {
                if let Ok(list) = models::scan(&shared.file) {
                    shared.report(json!({"models":list}));
                }
            }
        });
        if reload || self.modified.as_ref().is_none_or(|(d, _)| *d != dir) {
            let modified = models::bundled_dir()
                .is_some_and(|b| models::differs_from_shipped(&b, &shared.file, id));
            self.modified = Some((dir.clone(), modified));
            self.confirm_reset = false;
        }
        if reload || self.draft.as_ref().is_none_or(|d| d.dir != dir) {
            self.notice.clear();
            self.draft = match Draft::load(dir) {
                Ok(d) => Some(d),
                Err(e) => {
                    self.notice = e.to_string();
                    None
                }
            };
        }
        if let Some(d) = self.draft.as_mut() {
            if save {
                self.notice = match d.apply() {
                    Ok(()) => {
                        self.modified = None;
                        "Saved to character folder".into()
                    }
                    Err(e) => e.to_string(),
                };
            }
            if !self.notice.is_empty() {
                ui.label(&self.notice);
            }
            ui.strong(&d.m.name);
            if let Err(e) = d.controls(ui) {
                ui.colored_label(Color32::LIGHT_RED, e.to_string());
            }
        } else {
            ui.label(&self.notice);
        }
        // Tucked away at the end: only for models that have an original to go back to.
        if self.modified.as_ref().is_some_and(|(_, m)| *m) {
            ui.add_space(16.0);
            ui.collapsing("Advanced", |ui| self.reset_controls(ui, shared, id));
        }
    }

    fn reset_controls(&mut self, ui: &mut egui::Ui, shared: &Shared, id: &str) {
        if !self.confirm_reset {
            self.confirm_reset = ui.button("Reset to original…").clicked();
            return;
        }
        ui.label("Discard your changes to this model? A backup is kept in the replaced/ folder.");
        ui.horizontal(|ui| {
            if ui.button("Reset").clicked() {
                let result = models::bundled_dir()
                    .ok_or_else(|| anyhow::anyhow!("Shipped characters not found"))
                    .and_then(|b| models::reset(&b, &shared.file, id));
                match result {
                    Ok(()) => {
                        // Reload the panel from the restored files.
                        self.draft = None;
                        self.modified = None;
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
    fn persist_layer_and_mask_and_protect_external_edits() {
        let dir = std::env::temp_dir().join(format!("rig-editor-{}", std::process::id()));
        let file = dir.join("settings.json");
        let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("character");
        models::seed(&shipped, &file).unwrap();
        let package = models::folder(&file, "hoodie").unwrap();
        let mut draft = Draft::load(package.clone()).unwrap();
        let mut old = Draft::load(package.clone()).unwrap();
        draft.m.layers[0].pivot = [0.6, 0.2];
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                draft.tool = Tool::Weight;
                draft.controls(ui).unwrap();
                draft
                    .canvas
                    .as_mut()
                    .unwrap()
                    .paint(egui::vec2(0.5, 0.5), 0.05);
            });
        });
        draft.apply().unwrap();
        assert!(old.apply().is_err());
        let d = Draft::load(package.clone()).unwrap();
        assert_eq!(d.m.layers[0].pivot, [0.6, 0.2]);
        let ([w, h], data) = image(&package, d.m.layers[0].mask.as_ref().unwrap()).unwrap();
        assert_eq!(data[(w * h / 2 + w / 2) * 4], 0);
        assert_eq!(data[0], 255);
        fs::remove_dir_all(dir).unwrap();
    }
}
