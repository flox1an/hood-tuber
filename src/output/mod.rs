//! How the finished picture reaches OBS. A new way needs one type that
//! implements [`AvatarOutput`] and a line in [`create`].
#[cfg(target_os = "macos")]
mod syphon;
#[cfg(target_os = "windows")]
mod spout;

use crate::engine::gpu::Gpu;
use anyhow::Result;
use eframe::wgpu;

/// Name under which other programs see the picture.
#[cfg(any(target_os = "macos", target_os = "windows"))]
const SENDER: &str = "HoodTuber";

/// Shares a GPU texture with other programs. Used only from the render thread.
pub trait AvatarOutput: Send {
    /// Announces the output. A failure is not final: `publish` tries again.
    fn start(&mut self, gpu: &Gpu) -> Result<()>;
    fn publish(&mut self, gpu: &Gpu, texture: &wgpu::Texture) -> Result<()>;
    /// Whether somebody receives the picture, as far as the platform can tell.
    fn has_clients(&self) -> bool;
    /// Identifies this output to OBS, empty if there is no such id.
    fn id(&self) -> &str {
        ""
    }
}

/// The output of this platform. Linux captures a window instead.
pub fn create() -> Option<Box<dyn AvatarOutput>> {
    #[cfg(target_os = "macos")]
    return Some(Box::new(syphon::SyphonOutput::new(SENDER)));
    #[cfg(target_os = "windows")]
    return Some(Box::new(spout::SpoutOutput::new(SENDER)));
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    None
}
