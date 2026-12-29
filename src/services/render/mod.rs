//! The renderer that feeds the preview and OBS. It runs on a thread of its own,
//! so that the stream keeps its pace whatever the window does.
mod live;
mod loader;
mod watch;

pub use watch::PackageWatch;

use crate::{
    engine::{animation::Expression, gpu::Gpu, package::Manifest, renderer::AvatarGpuResources},
    output,
    services::voice::Voice,
    state::Shared,
};
use anyhow::{anyhow, Context, Result};
use eframe::wgpu;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};

/// How long a command line request keeps the renderer going although nobody looks.
const AWAKE: Duration = Duration::from_secs(10);
const ANSWER: Duration = Duration::from_secs(10);

type Reply<T> = mpsc::Sender<Result<T, String>>;
/// RGBA pixels and the length of a side.
pub type Picture = (Vec<u8>, u32);

enum Command {
    SetExpression(Expression),
    /// Index into the active package's actions.
    Action(usize),
    /// Action label or expression name; answers what happened.
    Play(String, Reply<&'static str>),
    /// Answers with the pixels of the next rendered frame.
    Snapshot(Reply<Picture>),
}

/// The character on screen.
pub struct ActiveModel {
    pub id: String,
    pub manifest: Arc<Manifest>,
}

/// What the avatar is doing. Shortcuts change it without the window.
#[derive(Clone, Copy)]
pub struct LiveState {
    pub expression: Expression,
    /// Actions that are switched on, one bit per action.
    switched_on: u32,
}
impl LiveState {
    pub fn is_on(&self, action: usize) -> bool {
        self.switched_on & (1 << action) != 0
    }
}

struct Exchange {
    /// A new target for the preview, after the output size changed.
    preview: Mutex<Option<wgpu::TextureView>>,
    active: Mutex<Option<Arc<ActiveModel>>>,
    live: Mutex<LiveState>,
    awake_until: Mutex<Option<Instant>>,
    visible: AtomicBool,
    clients: AtomicBool,
    fps_x10: AtomicU32,
    stop: AtomicBool,
}

/// Handle to the render thread.
#[derive(Clone)]
pub struct Renderer {
    commands: mpsc::Sender<Command>,
    reload: mpsc::Sender<()>,
    exchange: Arc<Exchange>,
}

impl Renderer {
    /// Loads the wanted character, or any other one if that is broken, and starts
    /// rendering. Also returns the texture for the preview.
    pub fn spawn(
        state: &Shared,
        voice: Arc<Voice>,
        gpu: Option<Gpu>,
    ) -> (Self, Option<wgpu::TextureView>) {
        let (commands, rx_commands) = mpsc::channel();
        let (reload, rx_reload) = mpsc::channel();
        let exchange = Arc::new(Exchange {
            preview: Mutex::default(),
            active: Mutex::default(),
            live: Mutex::new(LiveState {
                expression: Expression::Neutral,
                switched_on: 0,
            }),
            awake_until: Mutex::default(),
            visible: AtomicBool::new(true),
            clients: AtomicBool::new(false),
            fps_x10: AtomicU32::new(600),
            stop: AtomicBool::new(false),
        });
        let preview = gpu
            .and_then(|gpu| first_scene(state, gpu))
            .map(|(gpu, id)| {
                let view = gpu.preview_view.clone();
                let scenes =
                    loader::spawn(state.clone(), exchange.clone(), &gpu, id.clone(), rx_reload);
                live::spawn(
                    state.clone(),
                    voice,
                    exchange.clone(),
                    gpu,
                    id,
                    rx_commands,
                    scenes,
                );
                view
            });
        let this = Self {
            commands,
            reload,
            exchange,
        };
        (this, preview)
    }

    fn send(&self, command: Command) -> Result<()> {
        self.commands
            .send(command)
            .map_err(|_| anyhow!("No renderer is running; restart HoodTuber"))
    }
    fn ask<T>(&self, command: impl FnOnce(Reply<T>) -> Command) -> Result<T> {
        self.keep_awake();
        let (reply, answer) = mpsc::channel();
        self.send(command(reply))?;
        answer
            .recv_timeout(ANSWER)
            .context("The renderer did not answer")?
            .map_err(|e| anyhow!(e))
    }
    /// Starts an action by its place in the package.
    pub fn action(&self, index: usize) {
        let _ = self.send(Command::Action(index));
    }
    pub fn set_expression(&self, expression: Expression) {
        let _ = self.send(Command::SetExpression(expression));
    }
    /// Starts an action or expression by name and waits for the outcome.
    pub fn play(&self, name: &str) -> Result<&'static str> {
        self.ask(|reply| Command::Play(name.to_owned(), reply))
    }
    pub fn snapshot(&self) -> Result<Picture> {
        self.ask(Command::Snapshot)
    }
    /// Reads the character again even if its files look unchanged.
    pub fn reload(&self) {
        let _ = self.reload.send(());
    }

    pub fn active(&self) -> Option<Arc<ActiveModel>> {
        self.exchange.active.lock().unwrap().clone()
    }
    pub fn live(&self) -> LiveState {
        *self.exchange.live.lock().unwrap()
    }
    pub fn fps(&self) -> f32 {
        self.exchange.fps_x10.load(Ordering::Relaxed) as f32 / 10.
    }
    /// Whether OBS or another program receives the picture.
    pub fn is_streaming(&self) -> bool {
        self.exchange.clients.load(Ordering::Relaxed)
    }
    pub fn take_new_preview(&self) -> Option<wgpu::TextureView> {
        self.exchange.preview.lock().unwrap().take()
    }
    /// Without a visible window the renderer works only for a stream.
    pub fn set_visible(&self, visible: bool) {
        self.exchange.visible.store(visible, Ordering::Relaxed);
    }
    pub fn keep_awake(&self) {
        *self.exchange.awake_until.lock().unwrap() = Some(Instant::now() + AWAKE);
    }
    pub fn stop(&self) {
        self.exchange.stop.store(true, Ordering::Relaxed);
    }
}

/// A broken character must not take rendering down: falls back to any other one.
fn first_scene(state: &Shared, gpu: Gpu) -> Option<(AvatarGpuResources, String)> {
    let wanted = state.settings.get().model.clone();
    let models = state.status.get();
    let others = models
        .models
        .iter()
        .map(|m| &m.id)
        .filter(|id| **id != wanted);
    let mut failure = String::new();
    for id in std::iter::once(&wanted).chain(others) {
        let loaded = state
            .library
            .folder(id)
            .and_then(|dir| AvatarGpuResources::new(gpu.clone(), &dir, output::create()));
        match loaded {
            Ok(resources) => {
                if !failure.is_empty() {
                    state.notify(format!("Showing {id} instead. {failure}"));
                }
                return Some((resources, id.clone()));
            }
            Err(error) if failure.is_empty() => failure = format!("{id} · {error:#}"),
            Err(_) => {}
        }
    }
    state
        .status
        .update(|s| s.render_error = format!("No character could be loaded. {failure}"));
    None
}
