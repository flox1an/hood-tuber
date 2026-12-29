//! The render loop: requests in, one frame out.
use super::{ActiveModel, Command, Exchange, LiveState, Picture, Reply};
use crate::{
    engine::{
        animation::{AnimSettings, AnimationEngine, Expression, LiveAction},
        offline::read_pixels,
        renderer::{AvatarGpuResources, Scene, Step, OUTPUT_SIZE},
    },
    lighting::Lights,
    services::{lipsync::Gate, voice::Voice},
    settings::{AudioSource, Channel, Settings},
    state::{Controls, Shared},
};
use std::{
    sync::{atomic::Ordering, mpsc, Arc},
    thread,
    time::{Duration, Instant},
};
use tokio::sync::watch;

/// How often an idle renderer looks whether somebody watches again.
const IDLE: Duration = Duration::from_millis(200);
/// A shortcut is a key press too; it must not start typing.
const SHORTCUT: Duration = Duration::from_millis(400);

struct Live {
    state: Shared,
    voice: Arc<Voice>,
    exchange: Arc<Exchange>,
    gpu: AvatarGpuResources,
    model: String,

    settings: Arc<Settings>,
    settings_changes: watch::Receiver<Arc<Settings>>,
    controls_changes: watch::Receiver<Arc<Controls>>,

    animation: AnimationEngine,
    config: AnimSettings,
    gate: Gate,
    /// What the avatar shows; follows the measured light softly so that
    /// changing scenes do not flicker.
    lights: Lights,
    shortcut_at: Option<Instant>,
    snapshots: Vec<Reply<Picture>>,
    clock: Clock,
    output_error: String,
}

pub fn spawn(
    state: Shared,
    voice: Arc<Voice>,
    exchange: Arc<Exchange>,
    gpu: AvatarGpuResources,
    model: String,
    commands: mpsc::Receiver<Command>,
    scenes: mpsc::Receiver<(String, Scene)>,
) {
    let id = gpu.output_id().to_owned();
    state.status.update(|s| s.output_id = id);
    let settings = state.settings.get();
    let mut settings_changes = state.settings.subscribe();
    settings_changes.mark_changed();
    let mut live = Live {
        config: settings.anim_settings(),
        settings,
        settings_changes,
        controls_changes: state.controls.subscribe(),
        voice,
        exchange,
        gpu,
        model,
        animation: AnimationEngine::default(),
        gate: Gate::default(),
        lights: [0.; 19],
        shortcut_at: None,
        snapshots: vec![],
        clock: Clock::new(),
        output_error: String::new(),
        state,
    };
    live.activate();
    let started = thread::Builder::new()
        .name("avatar-render".into())
        .spawn(move || live.run(&commands, &scenes));
    if let Err(error) = started {
        eprintln!("No render thread: {error}");
    }
}

impl Live {
    fn run(
        &mut self,
        commands: &mpsc::Receiver<Command>,
        scenes: &mpsc::Receiver<(String, Scene)>,
    ) {
        while !self.exchange.stop.load(Ordering::Relaxed) {
            // Settings first: a request that follows a change relies on it.
            self.follow_settings();
            if let Ok((id, scene)) = scenes.try_recv() {
                self.gpu.scene = scene;
                self.model = id;
                self.activate();
                self.drop_unavailable();
            }
            while let Ok(command) = commands.try_recv() {
                self.handle(command);
            }
            if self.controls_changes.has_changed().unwrap_or(false) {
                self.apply_controls();
            }
            self.publish_state();
            if self.is_watched() {
                self.frame();
                self.clock.wait(self.settings.target_fps);
            } else {
                self.exchange.fps_x10.store(0, Ordering::Relaxed);
                if let Ok(command) = commands.recv_timeout(IDLE) {
                    self.follow_settings();
                    self.handle(command);
                }
                self.clock.restart();
            }
        }
    }

    fn follow_settings(&mut self) {
        if !self.settings_changes.has_changed().unwrap_or(false) {
            return;
        }
        let next = self.settings_changes.borrow_and_update().clone();
        if next.audio_source != self.settings.audio_source {
            self.gate.close();
        }
        self.config = next.anim_settings();
        self.settings = next;
        let scale = self.settings.output_scale;
        if self.gpu.offscreen_tex.width() == OUTPUT_SIZE * scale {
            return;
        }
        match self.gpu.set_output_scale(scale) {
            Ok(()) => {
                *self.exchange.preview.lock().unwrap() = Some(self.gpu.preview_view.clone());
            }
            Err(error) => {
                let actual = self.gpu.offscreen_tex.width() / OUTPUT_SIZE;
                self.state.fail(&error);
                self.state.configure(|s| s.output_scale = actual);
            }
        }
    }

    /// Announces the scene that is on screen from now on.
    fn activate(&mut self) {
        self.apply_controls();
        let manifest = self.gpu.scene.manifest.clone();
        let capabilities = manifest.capabilities();
        *self.exchange.active.lock().unwrap() = Some(Arc::new(ActiveModel {
            id: self.model.clone(),
            manifest,
        }));
        self.state.status.update(|s| {
            s.active_model = Some(self.model.clone());
            s.capabilities = capabilities;
            s.render_error.clear();
        });
    }

    /// Gives the scene the slider values saved for this character.
    fn apply_controls(&mut self) {
        let saved = self.controls_changes.borrow_and_update().clone();
        let saved = saved.get(&self.model);
        let scene = &mut self.gpu.scene;
        let manifest = scene.manifest.clone();
        for c in &manifest.controls {
            let value = saved
                .and_then(|s| s.get(&c.id))
                .copied()
                .unwrap_or(c.default);
            scene.graph.set_control(&manifest, &c.id, value);
        }
    }

    /// Ends what the new character has no button for.
    fn drop_unavailable(&mut self) {
        let manifest = &self.gpu.scene.manifest;
        for action in [LiveAction::LookAtCamera, LiveAction::BurstTyping] {
            let offered = manifest.actions.iter().any(|a| a.action == Some(action));
            if !offered && self.animation.switched_on(action) == Some(true) {
                self.animation.trigger(action);
            }
        }
        if !manifest.expressions.contains(&self.animation.expression()) {
            self.animation.set_expression(Expression::Neutral);
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::SetExpression(e) => self.set_expression(e),
            Command::Action(i) => self.action(i),
            Command::Play(name, reply) => {
                let _ = reply.send(self.play(&name));
            }
            Command::Snapshot(reply) => self.snapshots.push(reply),
        }
    }

    fn set_expression(&mut self, e: Expression) {
        self.shortcut_at = Some(Instant::now());
        if self.gpu.scene.manifest.expressions.contains(&e) {
            self.animation.set_expression(e);
        }
    }

    fn action(&mut self, i: usize) {
        self.shortcut_at = Some(Instant::now());
        match self.gpu.scene.manifest.actions.get(i).map(|a| a.action) {
            Some(Some(builtin)) => self.animation.trigger(builtin),
            Some(None) => self.gpu.scene.trigger(i),
            None => {}
        }
    }

    fn play(&mut self, name: &str) -> Result<&'static str, String> {
        let manifest = self.gpu.scene.manifest.clone();
        if let Some(i) = manifest.find_action(name) {
            if !self.config.running {
                return Err("Animation is paused".into());
            }
            self.action(i);
            return Ok(if manifest.actions[i].is_switch() {
                "toggled; play it again to switch back"
            } else {
                "started"
            });
        }
        let expression = manifest
            .expressions
            .iter()
            .find(|e| e.label().eq_ignore_ascii_case(name));
        match expression {
            Some(e) => {
                self.set_expression(*e);
                Ok("stays until another expression, e.g. Neutral")
            }
            None => Err(format!("This model has no action or expression {name}")),
        }
    }

    fn publish_state(&self) {
        let scene = &self.gpu.scene;
        // Read back from the scene, so a new or reloaded model starts with all off.
        let mut switched_on = scene.graph.toggled();
        for (i, a) in scene.manifest.actions.iter().enumerate() {
            let on = a.action.and_then(|a| self.animation.switched_on(a));
            switched_on |= u32::from(on == Some(true)) << i;
        }
        *self.exchange.live.lock().unwrap() = LiveState {
            expression: self.animation.expression(),
            switched_on,
        };
    }

    fn is_watched(&self) -> bool {
        let streaming = self.gpu.has_clients();
        self.exchange.clients.store(streaming, Ordering::Relaxed);
        let awake = *self.exchange.awake_until.lock().unwrap();
        streaming
            || self.exchange.visible.load(Ordering::Relaxed)
            || awake.is_some_and(|until| Instant::now() < until)
    }

    /// The level that opens the mouth, and whether something is listening at all.
    fn mouth(&mut self) -> (f32, bool) {
        if self.settings.audio_source != AudioSource::Mic {
            return (self.state.signals.mouth(), self.config.mic_active);
        }
        if !self.voice.listening() {
            return (self.gate.close(), false);
        }
        (
            self.gate.mouth(self.voice.db(), self.settings.gate as f32),
            true,
        )
    }

    fn frame(&mut self) {
        let dt = self.clock.tick();
        self.exchange
            .fps_x10
            .store((self.clock.fps * 10.).round() as u32, Ordering::Relaxed);

        let (mouth, mic_active) = self.mouth();
        let config = AnimSettings {
            mic_active,
            accepts_typing: self.gpu.scene.manifest.keyboard,
            ..self.config
        };
        let shortcut = self.shortcut_at.is_some_and(|at| at.elapsed() <= SHORTCUT);
        let typing = self.state.signals.typing() && !shortcut;
        let mut pose = self.animation.step(dt, &config, typing, mouth);
        if self.settings.audio_source != AudioSource::Off
            && self.settings.mouth_shapes
            && self.voice.listening()
            && mouth > 0.
            && pose.mouth > 0.
        {
            pose.form = self.voice.form() * (pose.mouth * 4.).min(1.);
        }

        // Seconds in which the shown light covers about two thirds of a change.
        let time = self.settings.light_smooth as f32 / 100.;
        let blend = if time > 0. {
            1. - (-dt / time).exp()
        } else {
            1.
        };
        for (shown, target) in self.lights.iter_mut().zip(self.state.signals.lights()) {
            *shown += (target - *shown) * blend;
        }

        let step = Step {
            dt,
            running: config.running,
            auto_arms: config.auto(Channel::Arms),
        };
        let uniforms = self.gpu.scene.advance(pose, &self.lights, step);
        self.gpu.render_and_publish(&uniforms);
        if self.gpu.output_error() != self.output_error {
            self.output_error = self.gpu.output_error().to_owned();
            let (error, id) = (self.output_error.clone(), self.gpu.output_id().to_owned());
            self.state.status.update(|s| {
                s.output_error = error;
                s.output_id = id;
            });
        }
        // Only now does the picture contain everything requested before it.
        for reply in self.snapshots.drain(..) {
            let size = self.gpu.offscreen_tex.width();
            let pixels = read_pixels(&self.gpu).map(|p| (p, size));
            let _ = reply.send(pixels.map_err(|e| format!("{e:#}")));
        }
    }
}

/// Keeps the frame rate and measures it.
struct Clock {
    last: Instant,
    due: Instant,
    fps: f32,
}

impl Clock {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            last: now,
            due: now,
            fps: 60.,
        }
    }
    fn restart(&mut self) {
        self.last = Instant::now();
        self.due = self.last;
    }
    /// Seconds since the last frame, limited so that a hitch does not throw the springs.
    fn tick(&mut self) -> f32 {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().clamp(0.001, 0.06);
        self.last = now;
        self.fps = self.fps * 0.9 + 0.1 / dt;
        dt
    }
    /// Sleeps until the next frame is due. Measured from the due time of the last
    /// one, so that the inaccuracy of sleeping does not add up.
    fn wait(&mut self, fps: u32) {
        let frame = Duration::from_secs(1) / fps.max(1);
        self.due += frame;
        match self.due.checked_duration_since(Instant::now()) {
            Some(rest) => thread::sleep(rest),
            // Too slow for this rate: do not try to catch up.
            None => self.due = Instant::now(),
        }
    }
}
