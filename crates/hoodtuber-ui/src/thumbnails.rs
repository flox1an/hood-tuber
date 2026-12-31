//! Pictures of the characters for the model picker, decoded off the UI thread.
use eframe::egui;
use hoodtuber_core::library::{Library, ModelInfo};
use hoodtuber_engine::{image, package};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::mpsc,
};

const SIZE: usize = 144;

type Picture = (String, egui::ColorImage);

pub struct Thumbnails {
    textures: HashMap<String, egui::TextureHandle>,
    requested: HashSet<(String, u64)>,
    tx: mpsc::Sender<Picture>,
    rx: mpsc::Receiver<Picture>,
}

impl Default for Thumbnails {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            textures: HashMap::new(),
            requested: HashSet::new(),
            tx,
            rx,
        }
    }
}

impl Thumbnails {
    /// Starts decoding pictures for models seen for the first time.
    pub fn refresh(&mut self, ctx: &egui::Context, library: &Library, models: &[ModelInfo]) {
        let new: Vec<String> = models
            .iter()
            .filter(|m| self.requested.insert((m.id.clone(), m.stamp)))
            .map(|m| m.id.clone())
            .collect();
        if !new.is_empty() {
            let (tx, library, ctx) = (self.tx.clone(), library.clone(), ctx.clone());
            std::thread::spawn(move || {
                for id in new {
                    let image = library.folder(&id).ok().and_then(|d| load(&d));
                    if let Some(image) = image {
                        let _ = tx.send((id, image));
                        ctx.request_repaint();
                    }
                }
            });
        }
        for (id, image) in self.rx.try_iter() {
            let texture = ctx.load_texture(&id, image, egui::TextureOptions::LINEAR);
            self.textures.insert(id, texture);
        }
    }

    pub fn card(&self, ui: &mut egui::Ui, id: &str, name: &str, selected: bool) -> egui::Response {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(86.0, 106.0), egui::Sense::click());
        response.widget_info(|| {
            let kind = egui::WidgetType::RadioButton;
            egui::WidgetInfo::selected(kind, ui.is_enabled(), selected, name)
        });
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
        let picture =
            egui::Rect::from_min_size(rect.min + egui::vec2(7.0, 6.0), egui::vec2(72.0, 72.0));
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
        painter.galley(
            egui::pos2(rect.center().x, picture.max.y + 1.0),
            galley,
            text,
        );
        response
    }
}

/// The manifest's icon, otherwise the character's main image, scaled down.
fn load(dir: &Path) -> Option<egui::ColorImage> {
    let m = package::read(dir).ok()?;
    let name = m
        .icon
        .clone()
        .or_else(|| {
            dir.join("avatar.png")
                .is_file()
                .then(|| "avatar.png".to_owned())
        })
        .or_else(|| m.layers.first().map(|l| l.image.clone()))?;
    let bytes = std::fs::read(package::asset(dir, &name).ok()?).ok()?;
    let image = image::decode(&bytes).ok()?;
    let (w, h) = (image.width as usize, image.height as usize);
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
                    let (px, py) = (
                        sx.checked_sub((side - w) / 2),
                        sy.checked_sub((side - h) / 2),
                    );
                    let (Some(px), Some(py)) = (px, py) else {
                        continue;
                    };
                    if px >= w || py >= h {
                        continue;
                    }
                    let p = &image.rgba[(py * w + px) * 4..][..4];
                    for (sum, value) in sum.iter_mut().zip(p) {
                        *sum += u32::from(*value);
                    }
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
