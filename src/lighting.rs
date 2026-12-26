use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::io::Cursor;
pub fn num(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or_default()
}
fn align(a: u64, low: u64, high: u64) -> f64 {
    if a & low != 0 {
        0.
    } else if a & high != 0 {
        1.
    } else {
        0.5
    }
}
struct Plane {
    left: f64,
    top: f64,
    sx: f64,
    sy: f64,
    w: f64,
    h: f64,
}
fn plane(t: &Value) -> Option<Plane> {
    let n = |k| num(t, k);
    let (w, h) = (n("sourceWidth"), n("sourceHeight"));
    let (l, u) = (n("cropLeft"), n("cropTop"));
    let (cw, ch) = (w - l - n("cropRight"), h - u - n("cropBottom"));
    let (mut sx, mut sy) = (n("scaleX"), n("scaleY"));
    if n("rotation") % 360. != 0. || cw <= 0. || ch <= 0. || sx <= 0. || sy <= 0. {
        return None;
    }
    let (mut bw, mut bh) = (cw * sx, ch * sy);
    let kind = t["boundsType"].as_str()?;
    if kind != "OBS_BOUNDS_NONE" {
        bw = n("boundsWidth");
        bh = n("boundsHeight");
        let (x, y) = (bw / (cw * sx), bh / (ch * sy));
        if x <= 0. || y <= 0. {
            return None;
        }
        let f = match kind {
            "OBS_BOUNDS_SCALE_INNER" => x.min(y),
            "OBS_BOUNDS_SCALE_OUTER" => x.max(y),
            "OBS_BOUNDS_SCALE_TO_WIDTH" => x,
            "OBS_BOUNDS_SCALE_TO_HEIGHT" => y,
            "OBS_BOUNDS_MAX_ONLY" => x.min(y).min(1.),
            "OBS_BOUNDS_STRETCH" => {
                sx *= x;
                sy *= y;
                1.
            }
            _ => return None,
        };
        sx *= f;
        sy *= f;
    }
    let (a, b) = (n("alignment") as u64, n("boundsAlignment") as u64);
    Some(Plane {
        left: n("positionX") - bw * align(a, 1, 2) + (bw - cw * sx) * align(b, 1, 2) - l * sx,
        top: n("positionY") - bh * align(a, 4, 8) + (bh - ch * sy) * align(b, 4, 8) - u * sy,
        sx,
        sy,
        w,
        h,
    })
}
pub fn geometry(bg: &Value, avatar: &Value) -> Option<Value> {
    let (a, b) = (plane(avatar)?, plane(bg)?);
    let side = a.w.min(a.h);
    let x = (a.left + (a.w - side) * 0.5 * a.sx - b.left) / (b.sx * b.w);
    let y = (a.top + (a.h - side) * 0.5 * a.sy - b.top) / (b.sy * b.h);
    let (w, h) = (side * a.sx / (b.w * b.sx), side * a.sy / (b.h * b.sy));
    (x < 1. && y < 1. && x + w > 0. && y + h > 0.).then(|| json!({"x":x,"y":y,"w":w,"h":h}))
}
// Match the six patches of the 112x112 editor, sampling in linear light.
pub fn sample(bytes: &[u8], s: &Value, geo: &Value) -> Result<Value> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    ensure!(
        reader.info().width <= 2048 && reader.info().height <= 2048,
        "invalid dimensions"
    );
    let mut buf = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut buf)?;
    let (w, h) = (info.width as f64, info.height as f64);
    let channels = info.color_type.samples();
    let side = w.min(h) * num(s, "size") / 100.;
    let b = &geo["box"];
    let (x, y, sw, sh) = if s["follow"] == true && b.is_object() {
        (
            w * num(b, "x"),
            h * num(b, "y"),
            w * num(b, "w"),
            h * num(b, "h"),
        )
    } else {
        (
            (w - side) * num(s, "posX") / 100.,
            (h - side) * num(s, "posY") / 100.,
            side,
            side,
        )
    };
    let mut out = Vec::with_capacity(19);
    for (cx, cy) in [(27, 17), (13, 50), (18, 83), (84, 17), (98, 50), (93, 83)] {
        let mut rgb = [0f64; 3];
        for row in cy - 10..=cy + 10 {
            for col in cx - 9..=cx + 9 {
                let ix = (x + sw * (col as f64 + 0.5) / 112.).clamp(0., w - 1.) as usize;
                let iy = (y + sh * (row as f64 + 0.5) / 112.).clamp(0., h - 1.) as usize;
                let pixel = &buf[(iy * info.width as usize + ix) * channels..];
                let alpha = if channels == 2 || channels == 4 {
                    pixel[channels - 1] as f64 / 255.
                } else {
                    1.
                };
                for (i, c) in rgb.iter_mut().enumerate() {
                    *c += (pixel[if channels < 3 { 0 } else { i }] as f64 * alpha / 255.).powf(2.2)
                }
            }
        }
        out.extend(rgb.map(|c| (c / 399.).powf(1. / 2.2)));
    }
    out.push(num(s, "intensity") / 100.);
    Ok(json!(out))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scaled() {
        let bg = json!({"sourceWidth":2940,"sourceHeight":1912,"positionX":-137,"positionY":-121,"scaleX":1,"scaleY":1,"alignment":5,"boundsType":"OBS_BOUNDS_SCALE_INNER","boundsWidth":2203,"boundsHeight":1236});
        let a = json!({"sourceWidth":1120,"sourceHeight":1120,"positionX":121,"positionY":540,"scaleX":0.51875,"scaleY":0.51875,"alignment":5,"boundsType":"OBS_BOUNDS_NONE"});
        let b = geometry(&bg, &a).unwrap();
        assert!((num(&b, "y") - 661. / 1236.).abs() < 1e-6);
        assert!(geometry(&bg, &Value::Null).is_none());
    }
    #[test]
    fn palette() {
        let mut data = vec![];
        {
            let mut enc = png::Encoder::new(&mut data, 2, 1);
            enc.set_color(png::ColorType::Rgb);
            enc.write_header()
                .unwrap()
                .write_image_data(&[255, 0, 0, 0, 0, 255])
                .unwrap();
        }
        let p = sample(&data, &crate::config::defaults(), &Value::Null).unwrap();
        assert_eq!(p[11], 1.);
        assert_eq!(p[18], 0.9);
    }
}
