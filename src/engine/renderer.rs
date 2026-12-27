use crate::engine::animation::Pose;
#[cfg(target_os = "macos")]
use crate::output::{syphon::SyphonOutput, AvatarOutput};
use anyhow::{ensure, Result};
use bytemuck::{Pod, Zeroable};
use eframe::wgpu;
use serde_json::Value;
use std::io::Cursor;

/// Pre-parsed rig parameters (Copy, stack-only — parsed once on model load).
#[derive(Copy, Clone, Debug)]
pub struct RigParams {
    pub skin: [f32; 3],
    pub left: [f32; 2],
    pub right: [f32; 2],
    pub mouth: [f32; 2],
    pub neck: [f32; 2],
    pub eye_width: f32,
    pub mouth_width: f32,
    pub curve: f32,
    pub facial: f32,
}

impl RigParams {
    pub fn from_value(rig: &Value) -> Self {
        let pair = |k: &str, d: [f32; 2]| -> [f32; 2] {
            rig[k]
                .as_array()
                .filter(|a| a.len() == 2)
                .map(|a| {
                    [
                        a[0].as_f64().unwrap_or(d[0] as f64) as f32,
                        a[1].as_f64().unwrap_or(d[1] as f64) as f32,
                    ]
                })
                .unwrap_or(d)
        };
        Self {
            skin: parse_hex(rig["skin"].as_str().unwrap_or("#ffd0ad")),
            left: pair("left", [498.0, 646.0]),
            right: pair("right", [759.0, 646.0]),
            mouth: pair("mouth", [633.0, 783.0]),
            neck: pair("neck", [627.0, 853.0]),
            eye_width: rig["eyeWidth"].as_f64().unwrap_or(85.0) as f32,
            mouth_width: rig["mouthWidth"].as_f64().unwrap_or(67.0) as f32,
            curve: rig["curve"].as_f64().unwrap_or(17.0) as f32,
            facial: if rig["face"].as_bool().unwrap_or(true) {
                1.0
            } else {
                0.0
            },
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct AvatarUniforms {
    pub lights: [[f32; 4]; 6],
    pub skin_lighting: [f32; 4],
    pub motion0: [f32; 4],
    pub motion1: [f32; 4],
    pub taps_eye: [f32; 4],
    pub eyes_lr: [f32; 4],
    pub lip_neck: [f32; 4],
    pub extra: [f32; 4],
}

impl AvatarUniforms {
    pub fn from_state(pose: Pose, rig: &RigParams, lights: &[f32; 19]) -> Self {
        let mut l = [[0.0f32; 4]; 6];
        for (i, slot) in l.iter_mut().enumerate() {
            slot[0] = lights[i * 3];
            slot[1] = lights[i * 3 + 1];
            slot[2] = lights[i * 3 + 2];
        }
        Self {
            lights: l,
            skin_lighting: [rig.skin[0], rig.skin[1], rig.skin[2], lights[18]],
            motion0: [pose.head, pose.nod, pose.eyes, pose.contact],
            motion1: [pose.blink, pose.mouth, pose.hood, rig.facial],
            taps_eye: [pose.taps[0], pose.taps[1], rig.eye_width, rig.mouth_width],
            eyes_lr: [rig.left[0], rig.left[1], rig.right[0], rig.right[1]],
            lip_neck: [rig.mouth[0], rig.mouth[1], rig.neck[0], rig.neck[1]],
            extra: [rig.curve, 0.0, 0.0, 0.0],
        }
    }
}

fn parse_hex(hex: &str) -> [f32; 3] {
    if hex.len() == 7 && hex.starts_with('#') {
        let r = u8::from_str_radix(&hex[1..3], 16).unwrap_or(255) as f32 / 255.0;
        let g = u8::from_str_radix(&hex[3..5], 16).unwrap_or(208) as f32 / 255.0;
        let b = u8::from_str_radix(&hex[5..7], 16).unwrap_or(173) as f32 / 255.0;
        return [r, g, b];
    }
    [1.0, 0.816, 0.678]
}

/// Decodes a PNG into premultiplied RGBA8 plus an R8 distance-to-transparent rim field.
pub fn decode_avatar_png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let (w, h) = reader.info().size();
    ensure!(w > 0 && h > 0 && w <= 4096 && h <= 4096, "invalid image size");
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut buf)?;
    let channels = info.color_type.samples();
    let count = (w as usize) * (h as usize);
    let mut rgba = vec![0u8; count * 4];
    for i in 0..count {
        let s = i * channels;
        let (r, g, b, a) = match channels {
            4 => (buf[s], buf[s + 1], buf[s + 2], buf[s + 3]),
            3 => (buf[s], buf[s + 1], buf[s + 2], 255),
            2 => (buf[s], buf[s], buf[s], buf[s + 1]),
            _ => (buf[s], buf[s], buf[s], 255),
        };
        let af = a as f32 / 255.0;
        rgba[i * 4] = (r as f32 * af).round() as u8;
        rgba[i * 4 + 1] = (g as f32 * af).round() as u8;
        rgba[i * 4 + 2] = (b as f32 * af).round() as u8;
        rgba[i * 4 + 3] = a;
    }

    // Two-pass Chamfer distance transform matching web/studio.js makeRim().
    let wu = w as usize;
    let mut rim = vec![0u8; count];
    for i in 0..count {
        let x = i % wu;
        if x > 0 && x + 1 < wu && i >= wu && rgba[i * 4 + 3] > 100 {
            let mut m = 255u16;
            m = m.min(rim[i - 1] as u16 + 3);
            m = m.min(rim[i - wu] as u16 + 3);
            m = m.min(rim[i - wu - 1] as u16 + 4);
            m = m.min(rim[i - wu + 1] as u16 + 4);
            rim[i] = m as u8;
        }
    }
    for i in (0..count.saturating_sub(wu + 2)).rev() {
        if rim[i] != 0 {
            let mut m = rim[i] as u16;
            m = m.min(rim[i + 1] as u16 + 3);
            m = m.min(rim[i + wu] as u16 + 3);
            m = m.min(rim[i + wu - 1] as u16 + 4);
            m = m.min(rim[i + wu + 1] as u16 + 4);
            rim[i] = m as u8;
        }
    }

    Ok((w, h, rgba, rim))
}

pub const OUTPUT_SIZE: u32 = 1120;

/// GPU resources for single-pass rendering into the shared 1120x1120 offscreen texture.
/// The same rendered texture is both published to Syphon AND displayed directly in egui.
pub struct AvatarGpuResources {
    pub offscreen_hoodie: wgpu::RenderPipeline,
    pub offscreen_portrait: wgpu::RenderPipeline,
    pub offscreen_tex: wgpu::Texture,
    pub offscreen_view: wgpu::TextureView,
    pub preview_view: wgpu::TextureView,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub sampler: wgpu::Sampler,
    pub uniform_buffer: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
    pub hoodie_shader: bool,
    #[cfg(target_os = "macos")]
    pub syphon: SyphonOutput,
}

impl AvatarGpuResources {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        png_bytes: &[u8],
        hoodie: bool,
    ) -> Result<Self> {
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("avatar_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("avatar_pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let make_pipeline = |label: &str, src: &str, format: wgpu::TextureFormat| {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(src.into()),
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let offscreen_format = wgpu::TextureFormat::Bgra8Unorm;
        let offscreen_hoodie = make_pipeline(
            "avatar_hoodie_offscreen",
            include_str!("../shaders/avatar.wgsl"),
            offscreen_format,
        );
        let offscreen_portrait = make_pipeline(
            "avatar_portrait_offscreen",
            include_str!("../shaders/portrait.wgsl"),
            offscreen_format,
        );
        let offscreen_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("avatar_syphon_target"),
            size: wgpu::Extent3d {
                width: OUTPUT_SIZE,
                height: OUTPUT_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: offscreen_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[wgpu::TextureFormat::Bgra8UnormSrgb],
        });
        let offscreen_view = offscreen_tex.create_view(&Default::default());
        let preview_view = offscreen_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("avatar_preview_srgb_view"),
            format: Some(wgpu::TextureFormat::Bgra8UnormSrgb),
            ..Default::default()
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("avatar_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("avatar_uniforms"),
            size: std::mem::size_of::<AvatarUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group =
            Self::build_bind_group(device, queue, &bind_group_layout, &uniform_buffer, &sampler, png_bytes)?;

        #[cfg(target_os = "macos")]
        let mut syphon = SyphonOutput::new("Hoodie Avatar");
        #[cfg(target_os = "macos")]
        let _ = syphon.init(device);

        Ok(Self {
            offscreen_hoodie,
            offscreen_portrait,
            offscreen_tex,
            offscreen_view,
            preview_view,
            bind_group_layout,
            sampler,
            uniform_buffer,
            bind_group,
            hoodie_shader: hoodie,
            #[cfg(target_os = "macos")]
            syphon,
        })
    }

    pub fn has_syphon_clients(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.syphon.has_clients()
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }

    /// Renders the avatar ONCE to the transparent 1120x1120 offscreen texture and publishes it via Syphon.
    pub fn render_and_publish(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("avatar_syphon_encoder"),
        });
        let pipeline = if self.hoodie_shader {
            &self.offscreen_hoodie
        } else {
            &self.offscreen_portrait
        };
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("avatar_offscreen_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.offscreen_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rpass.set_pipeline(pipeline);
            rpass.set_bind_group(0, &self.bind_group, &[]);
            rpass.draw(0..3, 0..1);
        }
        queue.submit(std::iter::once(encoder.finish()));
        #[cfg(target_os = "macos")]
        {
            let _ = self.syphon.publish(device, queue, &self.offscreen_tex);
        }
    }

    #[cfg(target_os = "macos")]
    pub fn syphon_uuid(&self) -> &str {
        &self.syphon.server_uuid
    }

    pub fn reload_model(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        png_bytes: &[u8],
        hoodie: bool,
    ) -> Result<()> {
        self.bind_group = Self::build_bind_group(
            device,
            queue,
            &self.bind_group_layout,
            &self.uniform_buffer,
            &self.sampler,
            png_bytes,
        )?;
        self.hoodie_shader = hoodie;
        Ok(())
    }

    fn build_bind_group(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        uniform_buffer: &wgpu::Buffer,
        sampler: &wgpu::Sampler,
        png_bytes: &[u8],
    ) -> Result<wgpu::BindGroup> {
        let (w, h, rgba, rim) = decode_avatar_png(png_bytes)?;
        let art_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("avatar_art"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &art_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );

        let rim_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("avatar_rim"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &rim_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rim,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );

        let art_view = art_tex.create_view(&Default::default());
        let rim_view = rim_tex.create_view(&Default::default());

        Ok(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("avatar_bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&art_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&rim_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        }))
    }
}
