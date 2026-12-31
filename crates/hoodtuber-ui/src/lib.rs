//! The window. Views read a [`context::Context`] and change things through the
//! services; no view holds a copy of the state.
mod context;
mod crop;
mod guide;
mod header;
mod live;
mod picker;
mod preview;
mod setup;
mod studio;
mod theme;
mod thumbnails;
mod toasts;
#[cfg(test)]
mod view_test;
mod widgets;

use context::{Context, Go, Screen};
use eframe::{
    egui::{self, Key, Margin, Modifiers, RichText},
    egui_wgpu, wgpu,
};
use hoodtuber_engine::gpu::{device_descriptor, instance_descriptor, Gpu};
use hoodtuber_runtime::{characters, render::Renderer, Services};
use std::{sync::Arc, time::Duration};

/// The preview runs at 30 pictures a second; OBS gets every frame.
const FRAME: Duration = Duration::from_millis(33);

/// Draws the window again after [`FRAME`]. egui wakes up earlier by the time it expects
/// a frame to take; without adding that, the window ran at more than 50 pictures a second.
fn animate(ctx: &egui::Context) {
    let early = Duration::from_secs_f32(ctx.input(|i| i.predicted_dt));
    ctx.request_repaint_after(FRAME + early);
}

struct App {
    services: Services,
    renderer: Renderer,
    preview: Option<egui::TextureId>,
    panels: Panels,
    picker: picker::ModelPicker,
    crop: crop::CropEditor,
    toasts: toasts::Toasts,
    capture_window: bool,
}

/// Local state for the mutually exclusive main views, separate from runtime handles.
struct Panels {
    screen: Screen,
    guide: Option<guide::Guide>,
    setup: setup::Setup,
    studio: studio::Studio,
    hotkeys_taken: usize,
}

impl App {
    /// The part of the start that needs the window: graphics and system-wide shortcuts.
    fn start(cc: &eframe::CreationContext<'_>, services: Services) -> Self {
        theme::apply_theme(&cc.egui_ctx);
        let gpu = cc.wgpu_render_state.as_ref().map(|w| Gpu {
            device: w.device.clone(),
            queue: w.queue.clone(),
        });
        let (renderer, view) = Renderer::spawn(&services.state, services.voice.clone(), gpu);
        let preview = cc.wgpu_render_state.as_ref().zip(view).map(|(w, view)| {
            let mut textures = w.renderer.write();
            textures.register_native_texture(&w.device, &view, wgpu::FilterMode::Linear)
        });
        let window = cc.egui_ctx.clone();
        let mut app = Self::new(services, renderer, preview);
        app.panels.hotkeys_taken = app
            .services
            .attach_controls(&app.renderer, move || window.request_repaint());
        app
    }

    fn new(services: Services, renderer: Renderer, preview: Option<egui::TextureId>) -> Self {
        let settings = services.state.settings.get();
        let first_start = !settings.onboarded && !settings.enabled;
        Self {
            services,
            renderer,
            preview,
            panels: Panels {
                hotkeys_taken: 0,
                screen: Screen::Live,
                guide: first_start.then(Default::default),
                setup: Default::default(),
                studio: Default::default(),
            },
            picker: Default::default(),
            crop: Default::default(),
            toasts: Default::default(),
            capture_window: false,
        }
    }

    fn draw(&mut self, ctx: &egui::Context) {
        let cx = Context::new(
            &self.services,
            &self.renderer,
            self.preview,
            self.capture_window,
        );

        // The guide belongs to no screen; choosing one leaves it.
        let screen = self.panels.guide.is_none().then_some(self.panels.screen);
        egui::TopBottomPanel::top("header")
            .frame(theme::panel(theme::SIDEBAR_BG, Margin::symmetric(16, 10)))
            .show(ctx, |ui| {
                header::draw(ui, &cx, screen, self.picker.is_open())
            });
        self.panels.draw(ctx, &cx);

        self.crop.draw(ctx, &cx);
        self.picker.draw(ctx, &cx);
        if self.capture_window {
            self.capture_window = preview::capture_window(ctx, &cx);
        }
        drop_pictures(ctx, &cx);
        self.toasts.draw(ctx, cx.state.take_notices());
        shortcuts(ctx, &cx);
        for request in cx.into_requests() {
            self.go(request);
        }
    }

    fn go(&mut self, request: Go) {
        match request {
            Go::To(screen) => {
                self.panels.screen = screen;
                self.panels.guide = None;
            }
            Go::Setup(tab) => {
                self.panels.setup.tab = tab;
                self.go(Go::To(Screen::Setup));
            }
            Go::OpenGuide => self.panels.guide = Some(Default::default()),
            Go::CloseGuide => self.go(Go::To(Screen::Live)),
            Go::ToggleModels => self.picker.toggle(),
            Go::CropEditor => self.crop.open = true,
            Go::CaptureWindow(open) => self.capture_window = open,
        }
    }
}

impl Panels {
    fn draw(&mut self, ctx: &egui::Context, cx: &Context) {
        if self.guide.is_none() && self.screen == Screen::Studio {
            self.studio.draw(ctx, cx);
            return;
        }
        if self.guide.is_some() || self.screen == Screen::Setup {
            side_panel("setup", 400.0, 360.0).show(ctx, |ui| match &mut self.guide {
                Some(guide) => guide.draw(ui, cx, &mut self.setup.obs),
                None => self.setup.draw(ui, cx),
            });
        } else if cx.state.preferences.get().live_panel {
            side_panel("live", 320.0, 280.0).show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| live::draw(ui, cx, self.hotkeys_taken));
            });
        }
        egui::CentralPanel::default()
            .frame(theme::canvas())
            .show(ctx, |ui| preview::draw(ui, cx));
    }
}

fn side_panel(id: &'static str, width: f32, min: f32) -> egui::SidePanel {
    egui::SidePanel::right(id)
        .resizable(true)
        .default_width(width)
        .min_width(min)
        .frame(theme::side_panel())
}

/// Cmd or Ctrl with 1 to 3 switches between the screens.
fn shortcuts(ctx: &egui::Context, cx: &Context) {
    for (key, screen) in [
        (Key::Num1, Screen::Live),
        (Key::Num2, Screen::Setup),
        (Key::Num3, Screen::Studio),
    ] {
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key)) {
            cx.go(Go::To(screen));
        }
    }
}

/// A PNG dropped onto the window becomes a character.
fn drop_pictures(ctx: &egui::Context, cx: &Context) {
    let (hovering, dropped) =
        ctx.input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.clone()));
    for path in dropped.into_iter().filter_map(|f| f.path) {
        characters::import(cx.state, path);
    }
    if hovering {
        egui::Area::new("drop_hint".into())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                theme::panel(theme::CARD_BG, Margin::symmetric(28, 20))
                    .corner_radius(theme::CARD_RADIUS)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Drop a PNG to add it as a character")
                                .size(15.0)
                                .strong(),
                        );
                    });
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let (Some(id), Some(w)) = (self.preview, frame.wgpu_render_state()) {
            if let Some(view) = self.renderer.take_new_preview() {
                let filter = wgpu::FilterMode::Linear;
                w.renderer
                    .write()
                    .update_egui_texture_from_wgpu_texture(&w.device, &view, filter, id);
            }
        }
        let (minimized, focused) = ctx.input(|i| {
            let window = i.viewport();
            (
                window.minimized.unwrap_or(false),
                window.focused.unwrap_or(true),
            )
        });
        let unfocused_too = self.services.state.preferences.get().animate_unfocused;
        let animating = self.capture_window || (!minimized && (focused || unfocused_too));
        self.renderer.set_visible(animating);
        if minimized && !self.capture_window {
            return;
        }
        self.draw(ctx);
        if animating {
            animate(ctx);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.renderer.stop();
        self.services.state.flush();
    }
}

pub fn run(services: Services) -> anyhow::Result<()> {
    let setup = egui_wgpu::WgpuSetupCreateNew {
        instance_descriptor: instance_descriptor(),
        device_descriptor: Arc::new(device_descriptor),
        ..Default::default()
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("HoodTuber")
            .with_inner_size([1120.0, 720.0])
            .with_min_inner_size([780.0, 540.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(setup),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "HoodTuber",
        options,
        Box::new(move |cc| Ok(Box::new(App::start(cc, services)))),
    )
    .map_err(|e| anyhow::anyhow!("UI error: {e}"))
}
