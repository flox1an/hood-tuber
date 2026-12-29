use super::{
    animation::Pose,
    gpu::Gpu,
    graph::Graph,
    image::{decode, rim_field, Image},
    layer::{self, Placement, Transform},
    package::{self, Manifest},
};
/// Six colors (RGB) followed by ambient light strength.
pub type Lights = [f32; 19];

/// Optional sink that shares the rendered GPU texture with another program (e.g. Syphon/Spout2).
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

use anyhow::{ensure, Context, Result};
use bytemuck::{Pod, Zeroable};
use std::{
    collections::{hash_map::Entry, HashMap},
    fs,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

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
    pub fn from_state(pose: Pose, rig: &RigParams, lights: &Lights) -> Self {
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

type Texture = (wgpu::TextureView, [u32; 2]);

/// What the layers of a package share. Many layers use the same shader, mask or
/// silhouette; each file is decoded, uploaded or compiled once.
struct Assets<'a> {
    gpu: &'a Gpu,
    dir: &'a Path,
    textures: HashMap<(String, Pixels), Texture>,
    /// By the source that was compiled.
    pipelines: HashMap<String, wgpu::RenderPipeline>,
    /// Art and its silhouette are asked for one after the other.
    last: Option<(String, Image)>,
}

/// What a texture keeps of its picture.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Pixels {
    Rgba,
    Red,
    /// Distance to the nearest transparent pixel.
    Rim,
}

impl<'a> Assets<'a> {
    fn new(gpu: &'a Gpu, dir: &'a Path) -> Self {
        Self {
            gpu,
            dir,
            textures: HashMap::new(),
            pipelines: HashMap::new(),
            last: None,
        }
    }
    fn texture(&mut self, name: &str, pixels: Pixels) -> Result<Texture> {
        let key = (name.to_owned(), pixels);
        if let Some(found) = self.textures.get(&key) {
            return Ok(found.clone());
        }
        if self.last.as_ref().is_none_or(|(n, _)| n != name) {
            let image = decode(&fs::read(package::asset(self.dir, name)?)?)?;
            self.last = Some((name.to_owned(), image));
        }
        let image = &self.last.as_ref().expect("just decoded").1;
        let size = [image.width, image.height];
        let view = match pixels {
            Pixels::Rgba => self.gpu.texture(size, 4, &image.rgba),
            Pixels::Red => {
                let red: Vec<u8> = image.rgba.iter().copied().step_by(4).collect();
                self.gpu.texture(size, 1, &red)
            }
            Pixels::Rim => self.gpu.texture(size, 1, &rim_field(image)),
        };
        self.textures.insert(key, (view.clone(), size));
        Ok((view, size))
    }
    /// The texture of an optional map; without a file it has no effect.
    fn map(&mut self, name: Option<&str>, pixels: Pixels) -> Result<wgpu::TextureView> {
        Ok(match name {
            Some(name) => self.texture(name, pixels)?.0,
            None => self.gpu.texture(
                [1, 1],
                if pixels == Pixels::Rgba { 4 } else { 1 },
                &[255; 4],
            ),
        })
    }
    fn pipeline(
        &mut self,
        l: &package::Layer,
        placed: bool,
        layouts: &[&wgpu::BindGroupLayout],
    ) -> Result<wgpu::RenderPipeline> {
        let shader = &l.shader;
        let mut src = if shader.as_str() == "sprite" {
            include_str!("shaders/sprite.wgsl").to_owned()
        } else {
            fs::read_to_string(package::asset(self.dir, shader)?)?.replace("\r\n", "\n")
        };
        if placed {
            let signature = "@fragment\nfn fs_main(in: VsOut) -> @location(0) vec4<f32>";
            ensure!(
                src.contains(signature),
                "{shader} needs the standard fragment signature"
            );
            src = src.replace(signature, "fn shade_layer(in: VsOut) -> vec4<f32>");
            src.push_str(include_str!("shaders/layer.wgsl"));
            src = specialize(&src, l);
        }
        let entry = match self.pipelines.entry(src) {
            Entry::Occupied(found) => return Ok(found.get().clone()),
            Entry::Vacant(entry) => entry,
        };
        let device = &self.gpu.device;
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline = compile_shader(device, layouts, entry.key(), shader);
        if let Some(error) = pollster::block_on(device.pop_error_scope()) {
            anyhow::bail!("{error}");
        }
        Ok(entry.insert(pipeline).clone())
    }
}

/// Writes what never changes for this layer into its shader. Packages use one shader
/// for all parts and branch on `params`; this way the compiler drops the code of the
/// other parts, and a layer without mask or clip reads no texture for them.
fn specialize(src: &str, l: &package::Layer) -> String {
    let [x, y, z, w] = l.params;
    // Not a `const`: those are checked while compiling, so that a division by a
    // parameter that is zero would be an error, even in a branch never taken.
    src.replace("placement.params", "hoodtuber_layer_params")
        + &format!(
            "\nvar<private> hoodtuber_layer_params: vec4<f32> = vec4<f32>({x:?}, {y:?}, {z:?}, {w:?});\
             \nconst hoodtuber_has_mask = {};\nconst hoodtuber_has_clip = {};\n",
            l.mask.is_some(),
            l.clip.is_some()
        )
}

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
    /// Moves the package's springs, pulses and actions one frame ahead and returns
    /// what the shaders need. The window and the offline renderer both use this.
    pub fn advance(&mut self, pose: Pose, lights: &Lights, step: Step) -> AvatarUniforms {
        let dark = [0.; 19];
        let lights = if self.manifest.ambient { lights } else { &dark };
        let mut uniforms = AvatarUniforms::from_state(pose, &self.rig, lights);
        self.graph.apply(
            &self.manifest,
            &mut uniforms,
            pose,
            step.dt,
            step.running,
            step.auto_arms,
        );
        uniforms
    }
    pub fn load(gpu: &Gpu, dir: &Path, bindings: &Bindings) -> Result<Self> {
        let manifest = Arc::new(package::read(dir)?);
        let graph = Graph::compile(&manifest)?;
        let mut assets = Assets::new(gpu, dir);
        let mut layers = vec![];
        for l in &manifest.layers {
            let built = GpuLayer::build(&mut assets, bindings, &manifest, l, &graph);
            layers.push(built.with_context(|| l.id.clone())?);
        }
        let mut order: Vec<_> = (0..layers.len()).collect();
        order.sort_by_key(|&i| manifest.layers[i].z);
        Ok(Self {
            rig: RigParams::new(&manifest),
            manifest,
            graph,
            layers,
            order,
        })
    }
}

impl GpuLayer {
    fn build(
        assets: &mut Assets,
        bindings: &Bindings,
        manifest: &Manifest,
        l: &package::Layer,
        graph: &Graph,
    ) -> Result<Self> {
        let device = &assets.gpu.device;
        let (art, size) = assets.texture(&l.image, Pixels::Rgba)?;
        let (rim, rim_size) = assets.texture(l.rim.as_ref().unwrap_or(&l.image), Pixels::Rim)?;
        ensure!(rim_size == size, "Rim image size differs from the layer");
        let art = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("avatar_bg"),
            layout: &bindings.art,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&art),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&rim),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&bindings.sampler),
                },
            ],
        });
        let placement = if Placement::needed(l) {
            // The weight map keeps RGB so a shader can read three channels.
            let mask = assets.map(l.mask.as_deref(), Pixels::Rgba)?;
            let clip = assets.map(l.clip.as_deref(), Pixels::Red)?;
            let parent = manifest
                .layers
                .iter()
                .position(|x| Some(&x.id) == l.parent.as_ref());
            Some(Placement::new(
                device,
                &bindings.placement,
                [&mask, &clip],
                l,
                parent,
                graph,
            )?)
        } else {
            None
        };
        let layouts = [&bindings.art, &bindings.placement];
        let placed = placement.is_some();
        let pipeline = assets.pipeline(l, placed, &layouts[..1 + usize::from(placed)])?;
        Ok(Self {
            pipeline,
            art,
            placement,
            bounds: l.bounds,
        })
    }
}

/// Bind group layouts and sampler, the same for every package.
#[derive(Clone)]
pub struct Bindings {
    art: wgpu::BindGroupLayout,
    placement: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl Bindings {
    fn new(device: &wgpu::Device) -> Self {
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        Self {
            art: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("avatar_bgl"),
                entries: &[
                    texture(0),
                    texture(1),
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            }),
            placement: layer::layout(device),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("avatar_sampler"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::FilterMode::Nearest,
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                ..Default::default()
            }),
        }
    }
}

/// How one frame moves the package.
#[derive(Clone, Copy)]
pub struct Step {
    pub dt: f32,
    pub running: bool,
    pub auto_arms: bool,
}

pub const OUTPUT_SIZE: u32 = 1120;

/// How long to wait before an output that failed is tried again.
const OUTPUT_RETRY: Duration = Duration::from_secs(2);

/// GPU resources for single-pass rendering into the shared offscreen texture.
/// The same rendered texture is both published to OBS AND displayed directly in egui.
pub struct AvatarGpuResources {
    pub gpu: Gpu,
    pub scene: Scene,
    pub offscreen_tex: wgpu::Texture,
    offscreen_view: wgpu::TextureView,
    pub preview_view: wgpu::TextureView,
    clear_color: wgpu::Color,
    bindings: Bindings,
    output: Option<Box<dyn AvatarOutput>>,
    output_error: String,
    output_failed: Option<Instant>,
}

impl AvatarGpuResources {
    /// Without an `output` the picture stays in the program.
    pub fn new(gpu: Gpu, dir: &Path, output: Option<Box<dyn AvatarOutput>>) -> Result<Self> {
        let bindings = Bindings::new(&gpu.device);
        let scene = Scene::load(&gpu, dir, &bindings)?;
        let (offscreen_tex, offscreen_view, preview_view) = Self::target(&gpu.device, OUTPUT_SIZE);
        let mut this = Self {
            gpu,
            scene,
            offscreen_tex,
            offscreen_view,
            preview_view,
            clear_color: wgpu::Color::TRANSPARENT,
            bindings,
            output,
            output_error: String::new(),
            output_failed: None,
        };
        let started = this.output.as_mut().map_or(Ok(()), |o| o.start(&this.gpu));
        this.note_output(started);
        Ok(this)
    }
    pub fn bindings(&self) -> &Bindings {
        &self.bindings
    }
    /// Sets the background clear color used by [`Self::render`].
    /// Defaults to [`wgpu::Color::TRANSPARENT`] for premultiplied-alpha compositing.
    pub fn set_clear_color(&mut self, color: wgpu::Color) {
        self.clear_color = color;
    }
    /// Returns the background clear color used by [`Self::render`].
    pub fn clear_color(&self) -> wgpu::Color {
        self.clear_color
    }
    fn note_output(&mut self, result: Result<()>) {
        match result {
            Ok(()) => {
                self.output_error.clear();
                self.output_failed = None;
            }
            Err(error) => {
                self.output_error = format!("{error:#}");
                self.output_failed = Some(Instant::now());
            }
        }
    }
    /// Why OBS cannot receive the picture right now, empty if it can.
    pub fn output_error(&self) -> &str {
        &self.output_error
    }
    /// Identifies this output to OBS, where the platform has such an id.
    pub fn output_id(&self) -> &str {
        self.output.as_ref().map_or("", |o| o.id())
    }
    pub fn has_clients(&self) -> bool {
        self.output.as_ref().is_some_and(|o| o.has_clients())
    }

    fn target(
        device: &wgpu::Device,
        size: u32,
    ) -> (wgpu::Texture, wgpu::TextureView, wgpu::TextureView) {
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
    pub fn set_output_scale(&mut self, scale: u32) -> Result<()> {
        let device = &self.gpu.device;
        ensure!((1..=3).contains(&scale), "outputScale must be 1, 2 or 3");
        let size = OUTPUT_SIZE * scale;
        ensure!(
            size <= device.limits().max_texture_dimension_2d,
            "Output exceeds GPU limits"
        );
        if self.offscreen_tex.width() != size {
            (self.offscreen_tex, self.offscreen_view, self.preview_view) =
                Self::target(device, size);
        }
        Ok(())
    }

    /// Renders the avatar into the offscreen premultiplied-alpha `Bgra8Unorm` texture
    /// (cleared to [`Self::clear_color`], defaulting to [`wgpu::Color::TRANSPARENT`])
    /// without publishing to an output sink.
    pub fn render(&mut self, uniforms: &AvatarUniforms) {
        let Gpu { device, queue } = &self.gpu;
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
                        load: wgpu::LoadOp::Clear(self.clear_color),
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
                let [x, y, right, bottom] = layer
                    .bounds
                    .unwrap_or([0., 0., 1., 1.])
                    .map(|v| (v * size).round() as u32);
                rpass.set_scissor_rect(x, y, right - x, bottom - y);
                rpass.draw(0..3, 0..1);
            }
        }
        queue.submit(std::iter::once(encoder.finish()));
    }

    /// Renders the avatar once via push constants and publishes to the configured output sink.
    pub fn render_and_publish(&mut self, uniforms: &AvatarUniforms) {
        self.render(uniforms);
        // A failed start looks for system libraries; not on every frame.
        let waiting = self
            .output_failed
            .is_some_and(|at| at.elapsed() < OUTPUT_RETRY);
        if let Some(output) = self.output.as_mut().filter(|_| !waiting) {
            let published = output.publish(&self.gpu, &self.offscreen_tex);
            self.note_output(published);
        }
    }

    /// Reads the last rendered offscreen texture back to CPU memory as premultiplied RGBA bytes.
    pub fn read_pixels(&self) -> Result<Vec<u8>> {
        let Gpu { device, queue } = &self.gpu;
        let size = self.offscreen_tex.width();
        let stride = (size * 4).next_multiple_of(256);
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("avatar_readback"),
            size: u64::from(stride * size),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.offscreen_tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            self.offscreen_tex.size(),
        );
        queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::Maintain::Wait);
        rx.recv()??;
        let data = buf.slice(..).get_mapped_range();
        let mut rgba = Vec::with_capacity(size as usize * size as usize * 4);
        for row in data.chunks_exact(stride as usize) {
            for c in row[..size as usize * 4].chunks_exact(4) {
                rgba.extend([c[2], c[1], c[0], c[3]]);
            }
        }
        Ok(rgba)
    }

    /// Replaces the active character scene while keeping the GPU device and target texture alive.
    pub fn reload_model(&mut self, dir: &Path) -> Result<()> {
        self.scene = Scene::load(&self.gpu, dir, &self.bindings)?;
        Ok(())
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

    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(src.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Bgra8Unorm,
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
}
