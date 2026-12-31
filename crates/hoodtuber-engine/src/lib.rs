//! Reusable GPU VTuber character renderer and streaming audio lip-sync engine.
//!
//! Shaders (`sprite.wgsl` and `layer.wgsl`) are compiled into the crate, so
//! downstream apps only need a character folder (containing `character.json`
//! and its assets) and a `wgpu` device (or [`AvatarPlayer::headless`]).

pub use wgpu;

pub use hoodtuber_rig::{animation, audio, channels, graph, package};
pub mod gpu;
pub mod image;
mod layer;
pub mod player;
pub mod renderer;

pub use gpu::{device_descriptor, instance_descriptor, Gpu};
pub use hoodtuber_rig::{
    Analyzer, AnimSettings, AnimationEngine, Channel, ChannelSetting, Channels, Expression, Gate,
    LiveAction, Pose, Priority, TypingMode, HYSTERESIS_DB,
};
pub use player::AvatarPlayer;
pub use renderer::{
    AvatarGpuResources, AvatarOutput, AvatarUniforms, Bindings, Lights, RigParams, Scene, Step,
    OUTPUT_SIZE,
};
