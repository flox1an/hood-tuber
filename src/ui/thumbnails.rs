//! Pictures of the characters for the model picker, decoded off the UI thread.
use crate::{engine::package, models};
use eframe::egui;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::mpsc,
};

const SIZE: usize = 144;

#[derive(Default)]
pub struct Thumbnails {
    textures: HashMap<String, egui::TextureHandle>,
    requested: HashSet<String>,
    pending: Vec<mpsc::Receiver<(String, egui::ColorImage)>>,
}

impl Thumbnails {
    /// Starts decoding pictures for models seen for the first time.
    pub fn refresh(&mut self, ctx: &egui::Context, file: &Path, models: &[Value]) {
        let new: Vec<String> = models
            .iter()
            .filter_map(|m| Some((m["id"].as_str()?, &m["stamp"])))
            .filter(|(id, stamp)| self.requested.insert(format!("{id}/{stamp}")))
            .map(|(id, _)| id.to_owned())
            .collect();
        if !new.is_empty() {
            let (tx, rx) = mpsc::channel();
            let (file, ctx) = (file.to_owned(), ctx.clone());
            std::thread::spawn(move || {
                for id in new {
                    let image = models::folder(&file, &id).ok().and_then(|d| load(&d));
                    if let Some(image) = image {
                        let _ = tx.send((id, image));
                        ctx.request_repaint();
                    }
                }
            });
            self.pending.push(rx);
        }
        for rx in &self.pending {
            for (id, image) in rx.try_iter() {
                let texture = ctx.load_texture(&id, image, egui::TextureOptions::LINEAR);
                self.textures.insert(id, texture);
            }
        }
    }

    pub fn card(&self, ui: &mut egui::Ui, id: &str, name: &str, selected: bool) -> egui::Response {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(86.0, 106.0), egui::Sense::click());
        let visuals = ui.visuals();
        let fill = if response.hovered() {
            visuals.widgets.hovered.weak_bg_fill
        } else {
            visuals.widgets.inactive.weak_bg_fill
        };
        let stroke = if selected {
            egui::Stroke::new(2.0_f32, visuals.selection.stroke.color)
        } else {
            egui::Stroke::NONE
        };
        let text = visuals.text_color();
        let painter = ui.painter();
        painter.rect(rect, 10.0, fill, stroke, egui::StrokeKind::Inside);
        let picture = egui::Rect::from_min_size(rect.min + egui::vec2(7.0, 6.0), egui::vec2(72.0, 72.0));
        if let Some(texture) = self.textures.get(id) {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(texture.id(), picture, uv, egui::Color32::WHITE);
        }
        let mut job = egui::text::LayoutJob::simple(
            name.to_owned(),
            egui::FontId::proportional(11.0),
            text,
            78.0,
        );
        job.halign = egui::Align::Center;
        job.wrap.max_rows = 2;
        let galley = painter.layout_job(job);
        painter.galley(egui::pos2(rect.center().x, picture.max.y + 1.0), galley, text);
        response
    }
}

/// The manifest's icon, otherwise the character's main image, scaled down.
fn load(dir: &Path) -> Option<egui::ColorImage> {
    let m = package::read(dir).ok()?;
    let name = m
        .icon
        .clone()
        .or_else(|| dir.join("avatar.png").is_file().then(|| "avatar.png".to_owned()))
        .or_else(|| m.layers.first().map(|l| l.image.clone()))?;
    let bytes = std::fs::read(package::asset(dir, &name).ok()?).ok()?;
    models::check_png(&bytes).ok()?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h, channels) = (info.width as usize, info.height as usize, info.color_type.samples());
    if channels != 4 && channels != 2 {
        return None;
    }
    let side = w.max(h);
    let mut pixels = Vec::with_capacity(SIZE * SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            // Average the source block; premultiplied so that transparent pixels add no color.
            let mut sum = [0u32; 4];
            let mut count = 0;
            for sy in y * side / SIZE..((y + 1) * side / SIZE).max(y * side / SIZE + 1) {
                for sx in x * side / SIZE..((x + 1) * side / SIZE).max(x * side / SIZE + 1) {
                    count += 1;
                    let (px, py) = (sx.checked_sub((side - w) / 2), sy.checked_sub((side - h) / 2));
                    let (Some(px), Some(py)) = (px, py) else { continue };
                    if px >= w || py >= h {
                        continue;
                    }
                    let p = &buf[(py * w + px) * channels..][..channels];
                    let a = p[channels - 1] as u32;
                    for c in 0..3 {
                        sum[c] += p[if channels == 4 { c } else { 0 }] as u32 * a / 255;
                    }
                    sum[3] += a;
                }
            }
            let [r, g, b, a] = sum.map(|v| (v / count) as u8);
            pixels.push(egui::Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    Some(egui::ColorImage {
        size: [SIZE, SIZE],
        pixels,
    })
}
