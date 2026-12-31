//! Choosing a character from the library.
use super::{
    context::Context,
    theme,
    thumbnails::Thumbnails,
    widgets::{self, ButtonVariant},
};
use eframe::egui::{self, Key, RichText};
use hoodtuber_core::library::ModelInfo;
use hoodtuber_runtime::characters;

#[derive(Default)]
pub struct ModelPicker {
    open: bool,
    /// Puts the cursor into the search field once.
    opening: bool,
    search: String,
    thumbnails: Thumbnails,
}

/// Lets somebody choose a picture and imports it.
pub fn choose_picture(cx: &Context) {
    let dialog = rfd::FileDialog::new().add_filter("PNG", &["png"]);
    if let Some(path) = dialog.pick_file() {
        characters::import(cx.state, path);
    }
}

impl ModelPicker {
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.opening = self.open;
        self.search.clear();
    }

    pub fn draw(&mut self, ctx: &egui::Context, cx: &Context) {
        if !self.open {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.open = false;
            return;
        }
        let mut open = true;
        let mut picked = None;
        egui::Window::new("Select Character Model")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(520.0)
            .default_height(420.0)
            .min_width(360.0)
            .min_height(260.0)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 56.0))
            .show(ctx, |ui| {
                let submitted = self.toolbar(ui, cx);
                if !cx.status.render_error.is_empty() {
                    ui.colored_label(theme::DANGER_TEXT, &cx.status.render_error);
                }
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("model_picker_scroll")
                    .show(ui, |ui| picked = self.models(ui, cx, submitted));
            });
        self.open = open;
        if let Some(id) = picked {
            cx.state.configure(|s| s.model = id);
            self.open = false;
        }
    }

    /// Returns true when Enter was pressed in the search field.
    fn toolbar(&mut self, ui: &mut egui::Ui, cx: &Context) -> bool {
        let mut submitted = false;
        ui.horizontal(|ui| {
            let field = widgets::text_field(&mut self.search, "Search models…")
                .desired_width((ui.available_width() - 196.0).max(140.0));
            let field = ui.add(field);
            if std::mem::take(&mut self.opening) {
                field.request_focus();
            }
            submitted = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if widgets::action_button(ui, "Reload", ButtonVariant::Secondary)
                .on_hover_text("Reload current model and scan folder")
                .clicked()
            {
                characters::refresh(cx.state, cx.renderer);
            }
            if widgets::action_button(ui, "Upload PNG…", ButtonVariant::Secondary)
                .on_hover_text("You can also drop a PNG onto the window")
                .clicked()
            {
                choose_picture(cx);
            }
        });
        submitted
    }

    fn models(&mut self, ui: &mut egui::Ui, cx: &Context, submitted: bool) -> Option<String> {
        let models = &cx.status.models;
        self.thumbnails.refresh(ui.ctx(), &cx.state.library, models);
        let query = self.search.trim().to_lowercase();
        let found: Vec<&ModelInfo> = models.iter().filter(|m| matches(m, &query)).collect();
        if found.is_empty() {
            let text = if models.is_empty() {
                "No characters found. Upload a PNG to make one.".to_owned()
            } else {
                format!("No character matches “{}”.", self.search.trim())
            };
            widgets::note(ui, &text);
            return None;
        }
        // Enter takes the first match, but not without a search.
        let mut picked = (submitted && !query.is_empty()).then(|| found[0].id.clone());
        let current = &cx.settings.model;
        ui.horizontal_wrapped(|ui| {
            for m in &found {
                let mut card = self.thumbnails.card(ui, &m.id, &m.name, m.id == *current);
                if !m.description.is_empty() {
                    card = card.on_hover_text(&m.description);
                }
                if card.clicked() {
                    picked = Some(m.id.clone());
                }
            }
        });
        let description = models
            .iter()
            .find(|m| m.id == *current)
            .map_or("", |m| &m.description);
        if !description.is_empty() {
            ui.add_space(4.0);
            let text = RichText::new(description).size(12.0);
            ui.label(text.color(theme::TEXT_SECONDARY));
        }
        picked
    }
}

fn matches(m: &ModelInfo, query: &str) -> bool {
    [&m.name, &m.id, &m.description]
        .iter()
        .any(|text| text.to_lowercase().contains(query))
}
