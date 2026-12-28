use crate::engine::animation::Pose;
#[cfg(target_os = "macos")]
use crate::output::{syphon::SyphonOutput, AvatarOutput};
#[cfg(target_os = "windows")]
use crate::output::{spout::SpoutOutput, AvatarOutput};
use anyhow::{ensure, Result};
use bytemuck::{Pod, Zeroable};
use eframe::wgpu;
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
    /// Neutral landmarks stand in for a missing face: some shaders divide by
    /// the widths even though nothing is drawn.
    pub fn new(m: &Manifest) -> Self {
        let face = m.face.as_ref();
        Self {
            skin: parse_hex(face.map_or("#ffd0ad", |f| &f.skin)),
            left: face.map_or([490.0, 462.0], |f| f.eyes.left),
            right: face.map_or([764.0, 462.0], |f| f.eyes.right),
            mouth: face.map_or([627.0, 620.0], |f| f.mouth.at),
            neck: m.neck,
            eye_width: face.map_or(70.0, |f| f.eyes.width),
            mouth_width: face.map_or(60.0, |f| f.mouth.width),
            curve: face.map_or(0.0, |f| f.mouth.curve),
            facial: if face.is_some() { 1.0 } else { 0.0 },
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
    pub secondary: [[f32; 4]; 2],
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
            secondary: [[0.; 4]; 2],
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
    ensure!(
        w > 0 && h > 0 && w <= 4096 && h <= 4096,
        "invalid image size"
    );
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

use super::{
    graph::Graph,
    layer::{Placement, Transform},
    package::{self, Manifest},
};
use anyhow::Context;
use std::{fs, path::Path, sync::Arc};

struct GpuLayer {
    pipeline: wgpu::RenderPipeline,
    art: wgpu::BindGroup,
    placement: Option<Placement>,
    bounds: Option<[f32; 4]>,
}
pub struct Scene {
    pub manifest: Arc<Manifest>,
    pub graph: Graph,
    pub rig: RigParams,
    layers: Vec<GpuLayer>,
    order: Vec<usize>,
}
impl Scene {
    pub fn trigger(&mut self, i: usize) {
        self.graph.trigger(&self.manifest, i)
    }
    pub fn apply(&mut self, u: &mut AvatarUniforms, p: Pose, dt: f32, running: bool, auto: bool) {
        self.graph.apply(&self.manifest, u, p, dt, running, auto)
    }
    pub fn load(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        dir: &Path,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
    ) -> Result<Self> {
        let manifest = Arc::new(package::read(dir)?);
        let rig = RigParams::new(&manifest);
        let graph = Graph::compile(&manifest)?;
        let extra = Placement::layout(device);
        let mut layers = vec![];
        let mut rims = std::collections::HashMap::new();
        let mut order: Vec<_> = (0..manifest.layers.len()).collect();
        order.sort_by_key(|&i| manifest.layers[i].z);
        for l in &manifest.layers {
            let rim = match &l.rim {
                Some(name) => {
                    if !rims.contains_key(name) {
                        let png = fs::read(package::asset(dir, name)?)?;
                        let (w, h, _, field) = decode_avatar_png(&png)?;
                        rims.insert(name.clone(), (w, h, field));
                    }
                    rims.get(name)
                }
                None => None,
            };
            let art = AvatarGpuResources::build_bind_group(
                device,
                queue,
                layout,
                sampler,
                &fs::read(package::asset(dir, &l.image)?)?,
                rim,
            )
            .with_context(|| l.id.clone())?;
            let mut src = if l.shader == "sprite" {
                include_str!("../shaders/sprite.wgsl").to_owned()
            } else {
                fs::read_to_string(package::asset(dir, &l.shader)?)?.replace("\r\n", "\n")
            };
            let mut layouts = vec![layout];
            let placement = if Placement::needed(l) {
                let parent = manifest
                    .layers
                    .iter()
                    .position(|x| Some(&x.id) == l.parent.as_ref());
                let placement = Placement::new(device, queue, &extra, dir, l, parent, &graph)?;
                layouts.push(&extra);
                let signature = "@fragment\nfn fs_main(in: VsOut) -> @location(0) vec4<f32>";
                ensure!(
                    src.contains(signature),
                    "{} needs the standard fragment signature",
                    l.shader
                );
                src = src.replace(signature, "fn shade_layer(in: VsOut) -> vec4<f32>");
                src.push_str(include_str!("../shaders/layer.wgsl"));
                Some(placement)
            } else {
                None
            };
            device.push_error_scope(wgpu::ErrorFilter::Validation);
            let pipeline = compile_shader(device, &layouts, &src, &l.shader);
            if let Some(error) = pollster::block_on(device.pop_error_scope()) {
                anyhow::bail!("{}: {}", l.id, error);
            }
            layers.push(GpuLayer {
                pipeline,
                art,
                placement,
                bounds: l.bounds,
            });
        }
        Ok(Self {
            manifest,
            rig,
            graph,
            layers,
            order,
        })
    }
}

pub const OUTPUT_SIZE: u32 = 1120;

/// GPU resources for single-pass rendering into the shared offscreen texture.
/// The same rendered texture is both published to Syphon AND displayed directly in egui.
pub struct AvatarGpuResources {
    pub scene: Scene,
    pub offscreen_tex: wgpu::Texture,
    pub offscreen_view: wgpu::TextureView,
    pub preview_view: wgpu::TextureView,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub sampler: wgpu::Sampler,
    #[cfg(target_os = "macos")]
    pub syphon: SyphonOutput,
    #[cfg(target_os = "windows")]
    pub spout: SpoutOutput,
    publish: bool,
}

impl AvatarGpuResources {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, dir: &Path) -> Result<Self> {
        Self::create(device, queue, dir, !cfg!(test))
    }
    pub(super) fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        dir: &Path,
        publish: bool,
    ) -> Result<Self> {
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("avatar_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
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
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let (offscreen_tex, offscreen_view, preview_view) = Self::target(device, OUTPUT_SIZE);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("avatar_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let scene = Scene::load(device, queue, dir, &bind_group_layout, &sampler)?;
        #[cfg(target_os = "macos")]
        let mut syphon = SyphonOutput::new("HoodTuber");
        #[cfg(target_os = "macos")]
        if publish {
            let _ = syphon.init(device);
        }
        #[cfg(target_os = "windows")]
        let mut spout = SpoutOutput::new("HoodTuber");
        #[cfg(target_os = "windows")]
        if publish {
            let _ = spout.init(device);
        }

        Ok(Self {
            publish,
            scene,
            offscreen_tex,
            offscreen_view,
            preview_view,
            bind_group_layout,
            sampler,

            #[cfg(target_os = "macos")]
            syphon,
            #[cfg(target_os = "windows")]
            spout,
        })
    }

    fn target(device: &wgpu::Device, size: u32) -> (wgpu::Texture, wgpu::TextureView, wgpu::TextureView) {
        let offscreen_format = wgpu::TextureFormat::Bgra8Unorm;
        let offscreen_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("avatar_syphon_target"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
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

        (offscreen_tex, offscreen_view, preview_view)
    }

    /// Keep the scene, simulation and Syphon server alive when the output changes.
    pub fn set_output_scale(&mut self, device: &wgpu::Device, scale: u32) -> Result<()> {
        ensure!((1..=3).contains(&scale), "outputScale must be 1, 2 or 3");
        let size = OUTPUT_SIZE * scale;
        ensure!(size <= device.limits().max_texture_dimension_2d, "Output exceeds GPU limits");
        if self.offscreen_tex.width() != size {
            (self.offscreen_tex, self.offscreen_view, self.preview_view) = Self::target(device, size);
        }
        Ok(())
    }

    pub fn has_syphon_clients(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.syphon.has_clients()
        }
        #[cfg(target_os = "windows")]
        {
            self.spout.has_clients()
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            false
        }
    }

    /// Renders the avatar ONCE via zero-allocation push constants and publishes to Syphon.
    pub fn render_and_publish(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        uniforms: &AvatarUniforms,
    ) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("avatar_syphon_encoder"),
        });
        let mut world = [Transform::ID; 24];
        for (i, gpu) in self.scene.layers.iter_mut().enumerate() {
            if let Some(place) = &mut gpu.placement {
                world[i] = place.update(
                    queue,
                    &world[..i],
                    &self.scene.manifest.layers[i],
                    &self.scene.graph,
                );
            }
        }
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
            for &i in &self.scene.order {
                let layer = &self.scene.layers[i];
                rpass.set_pipeline(&layer.pipeline);
                rpass.set_bind_group(0, &layer.art, &[]);
                if let Some(placement) = &layer.placement {
                    rpass.set_bind_group(1, &placement.group, &[]);
                }
                rpass.set_push_constants(
                    wgpu::ShaderStages::FRAGMENT,
                    0,
                    bytemuck::bytes_of(uniforms),
                );
                let size = self.offscreen_tex.width() as f32;
                let [x, y, right, bottom] = layer.bounds.unwrap_or([0., 0., 1., 1.])
                    .map(|v| (v * size).round() as u32);
                rpass.set_scissor_rect(x, y, right - x, bottom - y);
                rpass.draw(0..3, 0..1);
            }
        }
        queue.submit(std::iter::once(encoder.finish()));
        #[cfg(target_os = "macos")]
        {
            if self.publish {
                let _ = self.syphon.publish(device, queue, &self.offscreen_tex);
            }
        }
        #[cfg(target_os = "windows")]
        {
            if self.publish {
                let _ = self.spout.publish(device, queue, &self.offscreen_tex);
            }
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
        dir: &Path,
    ) -> Result<()> {
        self.scene = Scene::load(device, queue, dir, &self.bind_group_layout, &self.sampler)?;
        Ok(())
    }
    fn build_bind_group(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        png_bytes: &[u8],
        shared_rim: Option<&(u32, u32, Vec<u8>)>,
    ) -> Result<wgpu::BindGroup> {
        let (w, h, rgba, rim) = decode_avatar_png(png_bytes)?;
        let rim = match shared_rim {
            Some((rw, rh, field)) => {
                ensure!((*rw, *rh) == (w, h), "Rim image size differs from the layer");
                field.as_slice()
            }
            None => rim.as_slice(),
        };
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
            rim,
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
                    resource: wgpu::BindingResource::TextureView(&art_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&rim_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        }))
    }
}

fn compile_shader(
    device: &wgpu::Device,
    layouts: &[&wgpu::BindGroupLayout],
    src: &str,
    label: &str,
) -> wgpu::RenderPipeline {
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("avatar_pipeline_layout"),
        bind_group_layouts: layouts,
        push_constant_ranges: &[wgpu::PushConstantRange {
            stages: wgpu::ShaderStages::FRAGMENT,
            range: 0..std::mem::size_of::<AvatarUniforms>() as u32,
        }],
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

    make_pipeline(label, src, wgpu::TextureFormat::Bgra8Unorm)
}
