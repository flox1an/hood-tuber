//! Uses the real window without a screen: finds labels, clicks them, and with
//! `UI_DIR` saves what it looks like.
use super::*;
use crate::{
    data::DataDir,
    library::Library,
    settings::{AudioSource, Settings},
    state::{AppState, Status},
};
use egui::{pos2, vec2, Event, PointerButton, Pos2, Rect, Shape};
use std::{fs, path::Path, time::Instant};

struct Window {
    app: App,
    ctx: egui::Context,
    size: egui::Vec2,
    events: Vec<Event>,
    texts: Vec<(String, Pos2)>,
    painter: Option<(Gpu, egui_wgpu::Renderer)>,
    shown: Option<egui::FullOutput>,
    _runtime: tokio::runtime::Runtime,
}

fn texts(shape: &Shape, clip: Rect, found: &mut Vec<(String, Pos2)>) {
    match shape {
        Shape::Vec(all) => all.iter().for_each(|s| texts(s, clip, found)),
        Shape::Text(t) => {
            let rect = t.visual_bounding_rect();
            if clip.contains(rect.center()) {
                found.push((t.galley.text().to_owned(), rect.center()));
            }
        }
        _ => {}
    }
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Window {
    fn open(name: &str, gpu: Option<Gpu>, change: impl FnOnce(&mut Settings)) -> Self {
        let root = std::env::temp_dir().join(format!("hoodtuber-ui-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("character");
        let library = Library::new(DataDir::new(&root), Some(shipped));
        library.seed().unwrap();
        let models = library.scan().unwrap();
        let mut settings = Settings {
            model: "mina-layered".into(),
            onboarded: true,
            ..Default::default()
        };
        change(&mut settings);
        let status = Status {
            message: "OBS disconnected".into(),
            models,
            ..Default::default()
        };
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let services = {
            let _enter = runtime.enter();
            Services::start(AppState::new(library, settings, status))
        };
        let (renderer, view) =
            Renderer::spawn(&services.state, services.voice.clone(), gpu.clone());
        let mut painter = gpu.map(|gpu| {
            let painter = egui_wgpu::Renderer::new(&gpu.device, FORMAT, None, 1, false);
            (gpu, painter)
        });
        let preview = painter.as_mut().zip(view).map(|((gpu, painter), view)| {
            painter.register_native_texture(&gpu.device, &view, wgpu::FilterMode::Linear)
        });
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        Self {
            app: App::new(services, renderer, preview),
            ctx,
            size: vec2(1120., 720.),
            events: vec![],
            texts: vec![],
            painter,
            shown: None,
            _runtime: runtime,
        }
    }

    fn frame(&mut self) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events: std::mem::take(&mut self.events),
            focused: true,
            ..Default::default()
        };
        let app = &mut self.app;
        let output = self.ctx.run(input, |ctx| app.draw(ctx));
        self.texts.clear();
        for s in &output.shapes {
            texts(&s.shape, s.clip_rect, &mut self.texts);
        }
        if let Some((gpu, painter)) = &mut self.painter {
            for (id, delta) in &output.textures_delta.set {
                painter.update_texture(&gpu.device, &gpu.queue, *id, delta);
            }
        }
        self.shown = Some(output);
    }
    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame();
        }
    }
    fn shows(&self, text: &str) -> bool {
        self.texts.iter().any(|(t, _)| t.contains(text))
    }
    fn wait(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "waiting for {what}"
            );
            std::thread::sleep(Duration::from_millis(20));
            self.frame();
        }
    }
    fn click(&mut self, text: &str) {
        let at = self.texts.iter().find(|(t, _)| t == text);
        let at = at
            .unwrap_or_else(|| panic!("no {text} in {:?}", self.texts))
            .1;
        self.events.push(Event::PointerMoved(at));
        self.frame();
        for pressed in [true, false] {
            self.events.push(Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.frame();
        }
        self.events.push(Event::PointerMoved(pos2(1., 1.)));
        self.settle();
    }
    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        });
        self.settle();
    }
    fn settings(&self) -> Arc<Settings> {
        self.app.services.state.settings.get()
    }

    /// Saves the last frame if somebody asked for pictures.
    fn picture(&mut self, name: &str) {
        let Some(dir) = std::env::var_os("UI_DIR") else {
            return;
        };
        // Pictures of the library arrive a little later.
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(20));
            self.frame();
        }
        let (Some((gpu, painter)), Some(shown)) = (&mut self.painter, self.shown.take()) else {
            return;
        };
        const SCALE: f32 = 2.;
        let size = [(self.size.x * SCALE) as u32, (self.size.y * SCALE) as u32];
        let extent = wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        };
        let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: size,
            pixels_per_point: SCALE,
        };
        let jobs = self.ctx.tessellate(shown.shapes, SCALE);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        painter.update_buffers(&gpu.device, &gpu.queue, &mut encoder, &jobs, &screen);
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            painter.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        let row = (size[0] * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(row),
            rows_per_image: None,
        };
        let copy = wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout,
        };
        encoder.copy_texture_to_buffer(target.as_image_copy(), copy, extent);
        gpu.queue.submit([encoder.finish()]);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.unwrap());
        gpu.device.poll(wgpu::Maintain::Wait);
        let data = buffer.slice(..).get_mapped_range();
        let pixels: Vec<u8> = data
            .chunks(row as usize)
            .flat_map(|line| &line[..size[0] as usize * 4])
            .copied()
            .collect();
        let file = fs::File::create(Path::new(&dir).join(format!("{name}.png"))).unwrap();
        let mut png = png::Encoder::new(file, size[0], size[1]);
        png.set_color(png::ColorType::Rgba);
        png.write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
        self.settle();
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.app.renderer.stop();
        let state = &self.app.services.state;
        state.flush();
        if let Some(root) = state.data.settings().parent() {
            let _ = fs::remove_dir_all(root);
        }
    }
}

#[test]
fn every_view_opens_and_changes_settings() {
    let mut w = Window::open("plain", None, |s| s.audio_source = AudioSource::Obs);
    w.settle();
    assert!(w.shows("No character is loaded"));
    w.click("Setup");
    w.click("Audio");
    assert!(w.shows("Opening threshold (dB)"));
    w.click("No input");
    assert!(!w.shows("Opening threshold (dB)"));
    assert_eq!(w.settings().audio_source, AudioSource::Off);
    w.click("Light");
    assert!(w.shows("Connect to OBS to load its scenes"));
    w.click("Connect to OBS…");
    assert!(w.shows("WebSocket Port"));
    w.click("App");
    w.click("30 FPS");
    assert_eq!(w.settings().target_fps, 30);
    w.click("Pause");
    assert!(!w.settings().running);
    w.key(Key::Num1, Modifiers::COMMAND);
    assert!(w.shows("BACKGROUND"));
    w.click("Green");
    assert_eq!(w.settings().preview_bg, crate::settings::Backdrop::Green);
    w.click("Focus");
    assert!(!w.shows("BACKGROUND"));
    assert!(!w.app.services.state.preferences.get().live_panel);
}

#[test]
fn the_port_is_checked_before_connecting() {
    let mut w = Window::open("port", None, |_| {});
    w.app.go(Go::Setup(setup::Tab::Obs));
    w.settle();
    w.click("4455");
    w.events.push(Event::Text("99".into()));
    w.settle();
    assert!(w.shows("Enter a number from 1 to 65535"));
    w.click("Connect to OBS");
    assert!(!w.settings().enabled);
    assert_eq!(w.settings().obs_port, 4455);
}

#[test]
fn the_guide_can_be_walked_through_or_skipped() {
    let mut w = Window::open("guide", None, |s| s.onboarded = false);
    w.settle();
    for step in 1..5 {
        assert!(w.shows(&format!("Step {step} of 5")));
        w.click("Next →");
    }
    w.click("Finish & Open Live");
    assert!(w.settings().onboarded && w.shows("BACKGROUND"));
    w.app.go(Go::OpenGuide);
    w.settle();
    w.click("Skip guide");
    assert!(w.shows("BACKGROUND"));
}

#[test]
fn the_picker_searches_and_selects() {
    let mut w = Window::open("picker", None, |_| {});
    w.settle();
    w.click("Mina");
    w.events.push(Event::Text("zzz".into()));
    w.settle();
    assert!(w.shows("No character matches"));
    for _ in 0..3 {
        w.key(Key::Backspace, Modifiers::NONE);
    }
    w.events.push(Event::Text("panda".into()));
    w.settle();
    w.key(Key::Enter, Modifiers::NONE);
    assert_eq!(w.settings().model, "panda");
    assert!(!w.app.picker.is_open());
}

#[test]
#[ignore = "Requires a GPU with push constants"]
fn a_live_character_follows_the_window_and_its_files() {
    let (gpu, _) = Gpu::headless().unwrap();
    let mut w = Window::open("live", Some(gpu), |_| {});
    w.settle();
    w.click("Happy");
    let expression = |w: &Window| w.app.renderer.live().expression.label();
    w.wait("Happy", |w| expression(w) == "Happy");
    w.click("Happy");
    w.wait("Neutral", |w| expression(w) == "Neutral");
    w.click("Dance");
    w.wait("Dance", |w| w.app.renderer.live().is_on(5));

    // A broken file is reported and the picture stays; a repaired one clears the message.
    let state = w.app.services.state.clone();
    let file = state
        .library
        .folder("mina-layered")
        .unwrap()
        .join("character.json");
    let original = fs::read(&file).unwrap();
    fs::write(&file, "{").unwrap();
    w.wait("an error", |w| {
        !w.app.services.state.status.get().render_error.is_empty()
    });
    assert!(w.app.renderer.active().is_some());
    fs::write(&file, original).unwrap();
    w.wait("recovery", |w| {
        w.app.services.state.status.get().render_error.is_empty()
    });
    state.configure(|s| {
        s.model = "panda".into();
        s.output_scale = 2;
    });
    w.wait("Panda", |w| {
        w.app.renderer.active().is_some_and(|a| a.id == "panda")
    });
    // Neither the dance nor its button exist here.
    w.wait("no dance", |w| !w.app.renderer.live().is_on(5));
    assert_eq!(
        w.app.renderer.snapshot().unwrap().1,
        2 * crate::engine::renderer::OUTPUT_SIZE
    );
}

#[test]
#[ignore = "Requires a GPU with push constants"]
fn pictures_of_every_view() {
    let (gpu, _) = Gpu::headless().unwrap();
    let mut w = Window::open("views", Some(gpu), |_| {});
    w.settle();
    w.picture("live");
    w.click("Setup");
    for tab in ["Model", "Audio", "Light", "OBS", "App"] {
        w.click(tab);
        w.picture(&format!("setup-{}", tab.to_lowercase()));
    }
    w.click("Studio");
    assert!(w.shows("HIERARCHY & ASSETS"));
    w.picture("studio");
    w.click("Mina");
    w.picture("picker");
    w.key(Key::Escape, Modifiers::NONE);
    w.app.go(Go::CropEditor);
    w.settle();
    w.picture("crop");
    w.app.crop.open = false;
    w.app.go(Go::OpenGuide);
    w.settle();
    w.picture("guide");
    w.size = vec2(780., 540.);
    w.app.go(Go::Setup(setup::Tab::App));
    w.settle();
    w.picture("small-setup");
    w.app.go(Go::To(Screen::Studio));
    w.settle();
    w.picture("small-studio");
}
