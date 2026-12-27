use super::AvatarOutput;
use anyhow::Result;
use eframe::wgpu;

/// Windows Spout2 GPU texture sender placeholder.
#[allow(dead_code)]
pub struct SpoutOutput {
    pub sender_name: String,
    active: bool,
}

impl SpoutOutput {
    #[allow(dead_code)]
    pub fn new(sender_name: impl Into<String>) -> Self {
        Self {
            sender_name: sender_name.into(),
            active: false,
        }
    }
}

impl AvatarOutput for SpoutOutput {
    fn name(&self) -> &'static str {
        "Spout2 (Windows)"
    }
    fn start(&mut self) -> Result<()> {
        self.active = true;
        Ok(())
    }
    fn publish(
        &mut self,
        _device: &wgpu::Device,
        _queue: &wgpu::Queue,
        _texture: &wgpu::Texture,
    ) -> Result<()> {
        // Next step: share DX12 texture handle via Spout2 SDK.
        Ok(())
    }
    fn stop(&mut self) {
        self.active = false;
    }
}
