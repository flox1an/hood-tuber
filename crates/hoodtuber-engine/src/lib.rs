//! Reusable GPU VTuber character renderer and streaming audio lip-sync engine.
//!
//! Shaders (`sprite.wgsl` and `layer.wgsl`) are compiled into the crate, so
//! downstream apps only need a character folder (containing `character.json`
//! and its assets) and a `wgpu` device (or [`AvatarPlayer::headless`]).

pub use wgpu;

pub mod animation;
pub mod audio;
pub mod channels;
pub mod gpu;
pub mod graph;
pub mod image;
mod layer;
pub mod package;
pub mod player;
pub mod renderer;
mod spring;

pub use animation::{AnimSettings, AnimationEngine, Expression, LiveAction, Pose, Priority};
pub use audio::{Analyzer, Gate, HYSTERESIS_DB};
pub use channels::{Channel, ChannelSetting, Channels, TypingMode};
pub use gpu::{device_descriptor, instance_descriptor, Gpu};
pub use player::AvatarPlayer;
pub use renderer::{
    AvatarGpuResources, AvatarOutput, AvatarUniforms, Bindings, Lights, RigParams, Scene, Step,
    OUTPUT_SIZE,
};
