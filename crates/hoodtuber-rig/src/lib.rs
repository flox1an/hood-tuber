//! GPU-free VTuber character rig: animation, channels, audio analysis,
//! package format, expression graph and shader uniforms.

pub mod animation;
pub mod audio;
pub mod channels;
pub mod graph;
pub mod package;
mod spring;
pub mod uniforms;

pub use animation::{AnimSettings, AnimationEngine, Expression, LiveAction, Pose, Priority};
pub use audio::{Analyzer, Gate, HYSTERESIS_DB};
pub use channels::{Channel, ChannelSetting, Channels, TypingMode};
pub use uniforms::{AvatarUniforms, Lights, RigParams};
