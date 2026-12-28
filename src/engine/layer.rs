use super::{graph::Graph, package::Layer};
use anyhow::Result;
use eframe::wgpu::*;

// A complex multiplier (uniform scale + rotation) and a translation.
#[derive(Clone, Copy, Debug)]
pub struct Transform([f32; 4]);
impl Transform {
    pub const ID: Self = Self([1., 0., 0., 0.]);
    fn around([x, y]: [f32; 2], shift: [f32; 2], degrees: f32, scale: f32) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        let (a, b) = (scale * c, scale * s);
        Self([
            a,
            b,
            x + shift[0] - a * x + b * y,
            y + shift[1] - b * x - a * y,
        ])
    }
    fn compose(self, local: Self) -> Self {
        let [a, b, x, y] = self.0;
        let [c, d, u, v] = local.0;
        Self([
            a * c - b * d,
            b * c + a * d,
            x + a * u - b * v,
            y + b * u + a * v,
        ])
    }
    fn inverse(self) -> [f32; 4] {
        let [a, b, x, y] = self.0;
        let k = 1. / (a * a + b * b).max(1e-20);
        [a * k, -b * k, (-a * x - b * y) * k, (b * x - a * y) * k]
    }
}
/// Bindings of the placement of a layer: transform, weight map and clip.
pub fn layout(device: &Device) -> BindGroupLayout {
    let entry = |binding| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty: if binding == 0 {
            BindingType::Buffer {
                ty: BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            }
        } else {
            BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: true },
                view_dimension: TextureViewDimension::D2,
                multisampled: false,
            }
        },
        count: None,
    };
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: None,
        entries: &[entry(0), entry(1), entry(2)],
    })
}

pub struct Placement {
    pub group: BindGroup,
    buffer: Buffer,
    parent: Option<usize>,
    inputs: Vec<usize>,
    signals: Vec<usize>,
    base: Transform,
    last: [[f32; 4]; 5],
}
impl Placement {
    pub fn needed(l: &Layer) -> bool {
        l.parent.is_some()
            || l.scale != 1.
            || l.rotation != 0.
            || l.offset != [0.; 2]
            || l.opacity != 1.
            || l.mask.is_some()
            || l.clip.is_some()
            || !l.deformers.is_empty()
            || l.params != [0.; 4]
            || !l.signals.is_empty()
    }
    pub fn new(
        device: &Device,
        layout: &BindGroupLayout,
        [mask, clip]: [&TextureView; 2],
        l: &Layer,
        parent: Option<usize>,
        graph: &Graph,
    ) -> Result<Self> {
        let inputs = l
            .deformers
            .iter()
            .map(|d| graph.index(&d.input))
            .collect::<Result<_>>()?;
        let signals = l
            .signals
            .iter()
            .map(|name| graph.index(name))
            .collect::<Result<_>>()?;
        let buffer = device.create_buffer(&BufferDescriptor {
            label: None,
            size: 80,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(mask),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::TextureView(clip),
                },
            ],
        });
        Ok(Self {
            group,
            buffer,
            parent,
            inputs,
            signals,
            base: Transform::around(l.pivot, l.offset, l.rotation, l.scale),
            last: [[0.; 4]; 5],
        })
    }
    pub fn update(
        &mut self,
        queue: &Queue,
        parents: &[Transform],
        l: &Layer,
        graph: &Graph,
    ) -> Transform {
        let rest = self
            .parent
            .map_or(Transform::ID, |i| parents[i])
            .compose(self.base);
        let (mut shift, mut angle, mut scale) = ([0.; 2], 0., 1.);
        for (d, &i) in l.deformers.iter().zip(&self.inputs) {
            let x = graph.value(i);
            shift[0] += x * d.shift[0];
            shift[1] += x * d.shift[1];
            angle += x * d.degrees;
            scale += x * d.scale;
        }
        let world = rest.compose(Transform::around(
            l.pivot,
            shift,
            angle,
            scale.clamp(0.01, 10.),
        ));
        let mut signals = [0.; 4];
        for (slot, &i) in signals.iter_mut().zip(&self.signals) {
            *slot = graph.value(i);
        }
        let data = [
            rest.inverse(),
            world.inverse(),
            [l.opacity, 0., 0., 0.],
            l.params,
            signals,
        ];
        if data != self.last {
            queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&data));
            self.last = data;
        }
        world
    }
}
