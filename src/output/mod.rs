#[cfg(target_os = "macos")]
pub mod syphon;
#[cfg(target_os = "windows")]
pub mod spout;

use anyhow::Result;
use eframe::wgpu;

/// Cross-platform GPU texture output to OBS (Syphon on macOS, Spout2 on Windows).
#[allow(dead_code)]
pub trait AvatarOutput: Send {
    fn name(&self) -> &'static str;
    fn start(&mut self) -> Result<()>;
    fn publish(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Result<()>;
    fn stop(&mut self);
}
