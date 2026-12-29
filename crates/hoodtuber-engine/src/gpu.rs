//! The graphics device, shared by the window, the renderer and the command line.
use anyhow::{Context, Result};
use wgpu;

#[derive(Clone)]
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

/// Which graphics interface to use. Spout can only share textures of Direct3D 12,
/// so Vulkan must not win on Windows. `WGPU_BACKEND` overrides the choice.
pub fn instance_descriptor() -> wgpu::InstanceDescriptor {
    let backends = if cfg!(target_os = "windows") {
        wgpu::Backends::DX12
    } else {
        wgpu::Backends::PRIMARY | wgpu::Backends::GL
    };
    wgpu::InstanceDescriptor {
        backends: wgpu::Backends::from_env().unwrap_or(backends),
        ..wgpu::InstanceDescriptor::from_env_or_default()
    }
}

/// What the avatar shaders ask of a device. Every device is created from this.
pub fn device_descriptor(adapter: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    wgpu::DeviceDescriptor {
        label: Some("hoodtuber"),
        required_features: wgpu::Features::PUSH_CONSTANTS,
        required_limits: wgpu::Limits {
            max_push_constant_size: 256,
            ..wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits())
        },
        memory_hints: Default::default(),
    }
}

impl Gpu {
    /// A device without a window, and the name of its adapter.
    pub fn headless() -> Result<(Self, String)> {
        let instance = wgpu::Instance::new(&instance_descriptor());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .context("No GPU adapter")?;
        let request = adapter.request_device(&device_descriptor(&adapter), None);
        let (device, queue) = pollster::block_on(request)?;
        Ok((Self { device, queue }, adapter.get_info().name))
    }

    /// Uploads a picture with one or four channels.
    pub fn texture(
        &self,
        [width, height]: [u32; 2],
        channels: u32,
        data: &[u8],
    ) -> wgpu::TextureView {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("avatar_texture"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: if channels == 1 {
                wgpu::TextureFormat::R8Unorm
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            },
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            texture.as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * channels),
                rows_per_image: Some(height),
            },
            size,
        );
        texture.create_view(&Default::default())
    }
}
