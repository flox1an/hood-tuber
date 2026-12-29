//! High-level facade for embedding a HoodTuber character driven by a TTS audio stream.
//!
//! Works both headless (CPU readback via [`AvatarPlayer::read_rgba`]) and inside any
//! `wgpu`-based native Rust app (`egui`/`eframe`, `iced`, `winit`, etc.) by sharing the
//! [`Gpu`] device and sampling [`AvatarPlayer::texture_view`].

use crate::{
    animation::{AnimSettings, AnimationEngine, Expression, LiveAction, Pose},
    audio::{Analyzer, Gate},
    channels::{Channel, TypingMode},
    gpu::Gpu,
    renderer::{AvatarGpuResources, Lights, Step},
};
use anyhow::Result;
use std::path::Path;

/// Self-contained avatar renderer with streaming audio lip-sync.
pub struct AvatarPlayer {
    resources: AvatarGpuResources,
    animation: AnimationEngine,
    settings: AnimSettings,
    gate: Gate,
    analyzer: Analyzer,
    sample_rate: f32,
    gate_db: f32,
    mouth_shapes: bool,
    lights: Lights,
}

impl AvatarPlayer {
    /// Opens a character folder using an existing `wgpu` device/queue.
    pub fn new(gpu: Gpu, model_dir: &Path, sample_rate_hz: f32) -> Result<Self> {
        let resources = AvatarGpuResources::new(gpu, model_dir, None)?;
        let accepts_typing = resources.scene.manifest.keyboard;
        Ok(Self {
            resources,
            animation: AnimationEngine::default(),
            settings: AnimSettings {
                running: true,
                typing: TypingMode::Off,
                accepts_typing,
                mic_active: true,
                channels: Default::default(),
            },
            gate: Gate::default(),
            analyzer: Analyzer::new(sample_rate_hz),
            sample_rate: sample_rate_hz,
            gate_db: -45.0,
            mouth_shapes: true,
            lights: [0.0; 19],
        })
    }

    /// Creates a headless GPU device and opens a character folder.
    /// Returns the player and the selected GPU adapter name.
    pub fn headless(model_dir: &Path, sample_rate_hz: f32) -> Result<(Self, String)> {
        let (gpu, adapter) = Gpu::headless()?;
        let player = Self::new(gpu, model_dir, sample_rate_hz)?;
        Ok((player, adapter))
    }

    /// Replaces the active character model while keeping the GPU device and texture alive.
    pub fn load_model(&mut self, model_dir: &Path) -> Result<()> {
        self.resources.reload_model(model_dir)?;
        self.settings.accepts_typing = self.resources.scene.manifest.keyboard;
        Ok(())
    }

    /// Changes the output resolution multiplier (`1`, `2`, or `3` times `OUTPUT_SIZE`).
    pub fn set_output_scale(&mut self, scale: u32) -> Result<()> {
        self.resources.set_output_scale(scale)
    }

    /// Updates the sample rate expected by [`Self::push_audio`] and resets the analyzer.
    pub fn set_sample_rate(&mut self, sample_rate_hz: f32) {
        self.sample_rate = sample_rate_hz;
        self.analyzer = Analyzer::new(sample_rate_hz);
        self.gate.close();
    }

    /// Sets the loudness threshold (in dBFS) above which the mouth opens. Default: `-45.0`.
    pub fn set_gate_db(&mut self, threshold_db: f32) {
        self.gate_db = threshold_db;
    }

    /// Enables or disables spectral vowel/lip-shape analysis (`O/U` vs `I/E/S`). Default: `true`.
    pub fn set_mouth_shapes(&mut self, enabled: bool) {
        self.mouth_shapes = enabled;
    }

    /// Sets ambient scene lighting (6 RGB colors + overall strength).
    pub fn set_lights(&mut self, lights: Lights) {
        self.lights = lights;
    }

    /// Sets the background clear color used when rendering frames.
    /// Defaults to [`wgpu::Color::TRANSPARENT`] (alpha `0.0`).
    pub fn set_clear_color(&mut self, color: wgpu::Color) {
        self.resources.set_clear_color(color);
    }

    /// Returns the currently configured background clear color.
    pub fn clear_color(&self) -> wgpu::Color {
        self.resources.clear_color()
    }

    /// Feeds mono `f32` PCM samples (`-1.0..=1.0`) from a TTS stream or audio buffer.
    pub fn push_audio(&mut self, samples: &[f32]) {
        self.analyzer.push_samples(samples);
    }

    /// Closes the mouth and resets audio analysis (e.g. when a TTS utterance ends).
    pub fn reset_audio(&mut self) {
        self.analyzer.reset();
        self.gate.close();
    }

    /// Sets the active facial expression.
    pub fn set_expression(&mut self, expression: Expression) {
        self.animation.set_expression(expression);
    }

    /// Triggers a built-in action (e.g. `LookAtCamera`, `Wink`, `NodYes`).
    pub fn trigger_action(&mut self, action: LiveAction) {
        self.animation.trigger(action);
    }

    /// Triggers a named action defined in the character's `character.json`.
    pub fn trigger_named_action(&mut self, name: &str) -> bool {
        let Some(idx) = self.resources.scene.manifest.find_action(name) else {
            return false;
        };
        if let Some(action) = self.resources.scene.manifest.actions[idx].action {
            self.animation.trigger(action);
        } else {
            self.resources.scene.trigger(idx);
        }
        true
    }

    /// Advances animation, physics and shaders by `dt` seconds and renders into the
    /// offscreen premultiplied-alpha texture (cleared to [`Self::clear_color`],
    /// defaulting to [`wgpu::Color::TRANSPARENT`]).
    pub fn render_frame(&mut self, dt: f32) -> Pose {
        let mouth = self.gate.mouth(self.analyzer.db, self.gate_db);
        let mut pose = self.animation.step(dt, &self.settings, false, mouth);
        if self.mouth_shapes && mouth > 0.0 && pose.mouth > 0.0 {
            pose.form = self.analyzer.form * (pose.mouth * 4.0).min(1.0);
        }
        let step = Step {
            dt,
            running: self.settings.running,
            auto_arms: self.settings.auto(Channel::Arms),
        };
        let uniforms = self.resources.scene.advance(pose, &self.lights, step);
        self.resources.render(&uniforms);
        pose
    }

    /// sRGB texture view (premultiplied alpha) for zero-copy display inside any `wgpu` UI
    /// (`eframe`, `egui`, `iced`, ...). Composite with premultiplied alpha blending to preserve
    /// the transparent background.
    pub fn texture_view(&self) -> &wgpu::TextureView {
        &self.resources.preview_view
    }

    /// Underlying premultiplied-alpha `Bgra8Unorm` offscreen texture.
    pub fn texture(&self) -> &wgpu::Texture {
        &self.resources.offscreen_tex
    }

    /// Output width and height in pixels.
    pub fn size(&self) -> u32 {
        self.resources.offscreen_tex.width()
    }

    /// Configured audio sample rate in Hz.
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Copies the last rendered frame back to CPU memory as premultiplied RGBA bytes (`size * size * 4`).
    pub fn read_rgba(&self) -> Result<Vec<u8>> {
        self.resources.read_pixels()
    }

    /// Access to the underlying GPU resources for advanced usage (e.g. custom `AvatarOutput` sinks).
    pub fn resources(&self) -> &AvatarGpuResources {
        &self.resources
    }

    /// Mutable access to the underlying GPU resources.
    pub fn resources_mut(&mut self) -> &mut AvatarGpuResources {
        &mut self.resources
    }
}
