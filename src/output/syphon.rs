use super::AvatarOutput;
use anyhow::Result;
use eframe::wgpu;

/// macOS Syphon Metal Server placeholder.
/// Ready to wire to Syphon.framework (SyphonMetalServer) via `objc` once
/// the framework binary is bundled in `Hoodie Avatar.app/Contents/Frameworks/`.
#[allow(dead_code)]
pub struct SyphonOutput {
    pub server_name: String,
    active: bool,
}

impl SyphonOutput {
    #[allow(dead_code)]
    pub fn new(server_name: impl Into<String>) -> Self {
        Self {
            server_name: server_name.into(),
            active: false,
        }
    }
}

impl AvatarOutput for SyphonOutput {
    fn name(&self) -> &'static str {
        "Syphon Metal (macOS)"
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
        // Next step: obtain underlying id<MTLTexture> from wgpu::Texture::as_hal::<Metal>()
        // and submit to SyphonMetalServer::publishFrameTexture.
        Ok(())
    }
    fn stop(&mut self) {
        self.active = false;
    }
}
