//! Rendering without a window: `hoodtuber validate`, `render` and `bench`.
pub(crate) fn read_pixels(gpu: &AvatarGpuResources) -> anyhow::Result<Vec<u8>> {
    let Gpu { device, queue } = &gpu.gpu;
    let size = gpu.offscreen_tex.width();
    let stride = (size * 4).next_multiple_of(256);
    let buf = device.create_buffer(&BufferDescriptor {
        label: None,
        size: u64::from(stride * size),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        gpu.offscreen_tex.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buf,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        gpu.offscreen_tex.size(),
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buf.slice(..).map_async(MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(Maintain::Wait);
    rx.recv()??;
    let data = buf.slice(..).get_mapped_range();
    let mut rgba = Vec::new();
    for row in data.chunks_exact(stride as usize) {
        for c in row[..size as usize * 4].chunks_exact(4) {
            rgba.extend([c[2], c[1], c[0], c[3]])
        }
    }
    Ok(rgba)
}

use super::{
    animation::{AnimSettings, AnimationEngine, Expression, Pose},
    gpu::Gpu,
    renderer::{AvatarGpuResources, Step},
};
use crate::{
    lighting::Lights,
    settings::{Settings, TypingMode},
};
use anyhow::{ensure, Context, Result};
use eframe::wgpu::*;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{fs, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    #[serde(default = "fps")]
    fps: u32,
    #[serde(default = "one", rename = "outputScale")]
    output_scale: u32,
    steps: Vec<JobStep>,
}
fn fps() -> u32 {
    60
}
fn one() -> u32 {
    1
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct JobStep {
    #[serde(default = "one")]
    frames: u32,
    #[serde(default)]
    every: u32,
    pose: Option<Pose>,
    expression: Option<Expression>,
    action: Option<String>,
    #[serde(default)]
    voice: f32,
    #[serde(default)]
    typing: bool,
    #[serde(default)]
    lights: Lights,
}

pub(crate) fn write_png(path: &Path, rgba: &mut [u8], size: u32) -> Result<Value> {
    ensure!(rgba.len() == size as usize * size as usize * 4, "Invalid frame size");
    let mut visible = 0;
    let mut bounds = [size, size, 0, 0];
    for (i, c) in rgba.chunks_exact_mut(4).enumerate() {
        let a = c[3] as u32;
        if a == 0 {
            continue;
        }
        visible += 1;
        let (x, y) = (i as u32 % size, i as u32 / size);
        bounds = [
            bounds[0].min(x),
            bounds[1].min(y),
            bounds[2].max(x),
            bounds[3].max(y),
        ];
        // The live target uses premultiplied BGRA. PNG stores straight alpha.
        for value in &mut c[..3] {
            *value = (((*value as u32) * 255 + a / 2) / a).min(255) as u8;
        }
    }
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(fs::File::create(path)?),
        size,
        size,
    );
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    writer.finish()?;
    Ok(json!({"path":path,"visiblePixels":visible,"bounds":(visible>0).then_some(bounds)}))
}

/// GPU submission and completion time per frame of an automatically animated
/// scene, excluding UI, OBS, Syphon and readback. Median of five batches.
fn benchmark(gpu: &mut AvatarGpuResources) -> f64 {
    let mut animation = AnimationEngine::default();
    let cfg = AnimSettings::from(&Settings::default());
    let lights = [0.6; 19];
    let mut times = [0.; 5];
    for (batch, time) in std::iter::once(&mut 0.).chain(&mut times).enumerate() {
        let start = std::time::Instant::now();
        for _ in 0..240 {
            let p = animation.step(1. / 60., &cfg, false, 0.);
            let u = gpu.scene.advance(p, &lights, Step { dt: 1. / 60., running: true, auto_arms: true });
            gpu.render_and_publish(&u);
        }
        gpu.gpu.device.poll(Maintain::Wait);
        // The first batch warms up pipelines and clocks.
        if batch > 0 {
            *time = start.elapsed().as_secs_f64() * 1000. / 240.;
        }
    }
    times.sort_by(f64::total_cmp);
    times[2]
}

/// Bytes of art, rim and mask textures the package keeps on the GPU.
fn texture_bytes(dir: &Path, m: &super::package::Manifest) -> Result<u64> {
    let pixels = |name: &str| -> Result<u64> {
        let bytes = fs::read(super::package::asset(dir, name)?)?;
        let (w, h) = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()?
            .info()
            .size();
        Ok(u64::from(w) * u64::from(h))
    };
    // Layers share textures made from the same file: art and masks keep four
    // channels, clips and silhouettes one.
    let mut wide = std::collections::BTreeSet::new();
    let mut narrow = std::collections::BTreeSet::new();
    for l in &m.layers {
        wide.insert(&l.image);
        wide.extend(&l.mask);
        narrow.insert(("rim", l.rim.as_ref().unwrap_or(&l.image)));
        narrow.extend(l.clip.as_ref().map(|clip| ("clip", clip)));
    }
    let mut total = 0;
    for name in wide {
        total += pixels(name)? * 4;
    }
    for (_, name) in narrow {
        total += pixels(name)?;
    }
    Ok(total)
}

pub fn run(args: &[String]) -> Result<Value> {
    let validate = args[0] == "validate";
    let bench = args[0] == "bench";
    ensure!(
        args.len() == if validate || bench { 2 } else { 4 },
        "Use validate MODEL_DIR, bench MODEL_DIR or render MODEL_DIR JOB.json OUTPUT_DIR"
    );
    let dir = Path::new(&args[1]);
    let (gpu, adapter) = Gpu::headless()?;
    let mut gpu = AvatarGpuResources::new(gpu, dir, None)?;
    let m = gpu.scene.manifest.clone();
    let mut report = json!({"ok":true,"name":m.name,"gpu":adapter,"layers":m.layers.iter().map(|l|&l.id).collect::<Vec<_>>(),"actions":m.actions,"expressions":m.expressions,"ambient":m.ambient,"keyboard":m.keyboard});
    if validate {
        return Ok(report);
    }
    if bench {
        report["msPerFrame"] = json!(benchmark(&mut gpu));
        report["textureBytes"] = texture_bytes(dir, &m)?.into();
        report["drawCalls"] = m.layers.len().into();
        return Ok(report);
    }
    let job: Job = if args[2] == "-" {
        serde_json::from_reader(std::io::stdin().lock())?
    } else {
        serde_json::from_slice(&fs::read(&args[2])?)?
    };
    ensure!(
        (20..=120).contains(&job.fps) && !job.steps.is_empty(),
        "Use 20–120 fps and at least one step"
    );
    gpu.set_output_scale(job.output_scale)?;
    let size = gpu.offscreen_tex.width();
    report["outputSize"] = size.into();
    let out = Path::new(&args[3]);
    fs::create_dir_all(out)?;
    let mut animation = AnimationEngine::default();
    let mut cfg = AnimSettings::from(&Settings::default());
    cfg.accepts_typing = m.keyboard;
    cfg.typing = TypingMode::Keys;
    cfg.mic_active = true;
    let dt = 1. / job.fps as f32;
    let mut results = vec![];
    let mut frame = 0u64;
    for step in job.steps {
        ensure!(
            (1..=36000).contains(&step.frames)
                && step
                    .lights
                    .iter()
                    .chain([&step.voice])
                    .all(|x| (0.0..=1.).contains(x)),
            "Invalid frame count, voice or lighting"
        );
        if let Some(expr) = step.expression {
            ensure!(
                m.expressions.contains(&expr) && step.pose.is_none(),
                "Unavailable expression or conflicting pose"
            );
            animation.set_expression(expr);
        }
        if let Some(name) = step.action {
            let i = m.find_action(&name).context("Unknown action")?;
            if let Some(a) = m.actions[i].action {
                ensure!(
                    step.pose.is_none(),
                    "Use automatic pose for standard actions"
                );
                animation.trigger(a)
            } else {
                gpu.scene.trigger(i)
            }
        }
        for tick in 1..=step.frames {
            frame += 1;
            let p = step
                .pose
                .unwrap_or_else(|| animation.step(dt, &cfg, step.typing, step.voice));
            let u = gpu.scene.advance(p, &step.lights, Step { dt, running: true, auto_arms: true });
            if tick != step.frames && (step.every == 0 || tick % step.every != 0) {
                continue;
            }
            gpu.render_and_publish(&u);
            let mut pixels = read_pixels(&gpu)?;
            let mut item = write_png(&out.join(format!("frame-{frame:06}.png")), &mut pixels, size)?;
            item["frame"] = frame.into();
            item["pose"] = json!(p);
            for n in &m.nodes {
                item["nodes"][&n.id] = gpu.scene.graph.value(gpu.scene.graph.index(&n.id)?).into();
            }
            results.push(item);
        }
    }
    report["frames"] = Value::Array(results);
    Ok(report)
}
