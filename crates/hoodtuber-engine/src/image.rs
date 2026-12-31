//! Pictures as the shaders need them.
use anyhow::{ensure, Result};
use std::{
    fs::File,
    io::{BufWriter, Cursor},
    path::Path,
};

pub const MAX_SIDE: u32 = 4096;

/// Premultiplied RGBA, eight bits per channel.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Coverage of a saved frame. Bounds are inclusive and absent for an empty image.
pub struct Coverage {
    pub visible_pixels: usize,
    pub bounds: Option<[u32; 4]>,
}

impl Image {
    /// Consume the premultiplied buffer so straight alpha cannot be applied twice.
    pub fn save_png(self, path: &Path) -> Result<Coverage> {
        let Self {
            width,
            height,
            mut rgba,
        } = self;
        ensure!(
            width != 0
                && height != 0
                && (width as usize)
                    .checked_mul(height as usize)
                    .and_then(|n| n.checked_mul(4))
                    == Some(rgba.len()),
            "Invalid frame size"
        );
        let mut visible_pixels = 0;
        let mut bounds = [width, height, 0, 0];
        for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let alpha = u32::from(pixel[3]);
            if alpha == 0 {
                continue;
            }
            visible_pixels += 1;
            let x = (i % width as usize) as u32;
            let y = (i / width as usize) as u32;
            bounds[0] = bounds[0].min(x);
            bounds[1] = bounds[1].min(y);
            bounds[2] = bounds[2].max(x);
            bounds[3] = bounds[3].max(y);
            if alpha != 255 {
                for value in &mut pixel[..3] {
                    *value = ((u32::from(*value) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
        let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&rgba)?;
        writer.finish()?;
        Ok(Coverage {
            visible_pixels,
            bounds: (visible_pixels > 0).then_some(bounds),
        })
    }
}

pub fn decode(png: &[u8]) -> Result<Image> {
    let mut decoder = png::Decoder::new(Cursor::new(png));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let (width, height) = reader.info().size();
    ensure!(
        (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height),
        "invalid image size"
    );
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut buf)?;
    let channels = info.color_type.samples();
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for p in buf[..info.buffer_size()].chunks_exact(channels) {
        let [r, g, b, a] = match *p {
            [r, g, b, a] => [r, g, b, a],
            [r, g, b] => [r, g, b, 255],
            [v, a] => [v, v, v, a],
            _ => [p[0], p[0], p[0], 255],
        };
        let scale = a as f32 / 255.0;
        let premultiply = |c: u8| (c as f32 * scale).round() as u8;
        rgba.extend([premultiply(r), premultiply(g), premultiply(b), a]);
    }
    Ok(Image {
        width,
        height,
        rgba,
    })
}

/// Distance of every pixel to the nearest transparent one, for the rim light.
/// A two-pass chamfer transform: 3 per straight step, 4 per diagonal one.
pub fn rim_field(image: &Image) -> Vec<u8> {
    let w = image.width as usize;
    let count = w * image.height as usize;
    let mut rim = vec![0u8; count];
    let nearest = |rim: &[u8], straight: [usize; 2], diagonal: [usize; 2], start: u16| {
        let [a, b] = straight.map(|i| rim[i] as u16 + 3);
        let [c, d] = diagonal.map(|i| rim[i] as u16 + 4);
        start.min(a).min(b).min(c).min(d) as u8
    };
    for i in 0..count {
        let x = i % w;
        if x > 0 && x + 1 < w && i >= w && image.rgba[i * 4 + 3] > 100 {
            rim[i] = nearest(&rim, [i - 1, i - w], [i - w - 1, i - w + 1], 255);
        }
    }
    for i in (0..count.saturating_sub(w + 2)).rev() {
        if rim[i] != 0 {
            rim[i] = nearest(&rim, [i + 1, i + w], [i + w - 1, i + w + 1], rim[i] as u16);
        }
    }
    rim
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_export_unpremultiplies_and_ignores_transparent_margins() {
        let file = std::env::temp_dir().join(format!("hoodtuber-alpha-{}.png", std::process::id()));
        let mut image = Image {
            width: 3,
            height: 2,
            rgba: vec![0; 24],
        };
        image.rgba[16..20].copy_from_slice(&[128, 64, 0, 128]);
        let coverage = image.save_png(&file).unwrap();
        let data = std::fs::read(&file).unwrap();
        std::fs::remove_file(file).unwrap();

        assert_eq!(coverage.visible_pixels, 1);
        assert_eq!(coverage.bounds, Some([1, 1, 1, 1]));
        let mut reader = png::Decoder::new(Cursor::new(data)).read_info().unwrap();
        let mut pixels = [0; 24];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(&pixels[16..20], &[255, 128, 0, 128]);
    }
}
