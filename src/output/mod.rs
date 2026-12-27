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

/// No-op output used when only previewing or streaming via the legacy HTTP Browser Source.
#[allow(dead_code)]
pub struct NullOutput;

impl AvatarOutput for NullOutput {
    fn name(&self) -> &'static str {
        "HTTP Browser Source (legacy)"
    }
    fn start(&mut self) -> Result<()> {
        Ok(())
    }
    fn publish(&mut self, _device: &wgpu::Device, _queue: &wgpu::Queue, _texture: &wgpu::Texture) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self) {}
}
