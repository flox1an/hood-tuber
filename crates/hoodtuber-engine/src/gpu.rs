//! The graphics device, shared by the window, the renderer and the command line.
use crate::image::Image;
use anyhow::{ensure, Context, Result};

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

    /// Read a premultiplied, single-sample render target without GPU row padding.
    /// The texture must belong to this device and allow COPY_SRC.
    pub fn read_image(&self, texture: &wgpu::Texture) -> Result<Image> {
        use wgpu::TextureFormat::{Bgra8Unorm, Rgba8Unorm};
        ensure!(
            matches!(texture.format(), Bgra8Unorm | Rgba8Unorm)
                && texture.dimension() == wgpu::TextureDimension::D2
                && texture.depth_or_array_layers() == 1
                && texture.sample_count() == 1
                && texture.usage().contains(wgpu::TextureUsages::COPY_SRC),
            "Expected a readable BGRA8 or RGBA8 render target"
        );
        let width = texture.width();
        let height = texture.height();
        let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("avatar_readback"),
            size: u64::from(stride) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    bytes_per_row: Some(stride),
                    ..Default::default()
                },
            },
            texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()??;
        let data = buffer.slice(..).get_mapped_range();
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        let bgra = texture.format() == Bgra8Unorm;
        for row in data.chunks_exact(stride as usize) {
            let row = &row[..width as usize * 4];
            if bgra {
                for &[b, g, r, a] in row.as_chunks::<4>().0 {
                    rgba.extend([r, g, b, a]);
                }
            } else {
                rgba.extend_from_slice(row);
            }
        }
        Ok(Image {
            width,
            height,
            rgba,
        })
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
