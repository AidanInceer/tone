//! Shows a removal: before, with the normal fill, and with the model.
//! compare <out.png> <raw> <x> <y> <width> <dabs> [context]. See the `remove` example of photo-fill.
use image::{RgbImage, RgbaImage, imageops};
use photo_core::{EditState, params::Rect};
use photo_decode::*;
use photo_render::*;
use std::{path::Path, time::Instant};

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let v: Vec<f32> = a[3..6].iter().map(|s| s.parse().unwrap()).collect();
    let img = load(Path::new(&a[2]), Quality::Half)?;
    let asp = img.width as f32 / img.height as f32;
    let mut dabs = vec![];
    for d in a[6].split(';') {
        let n: Vec<f32> = d.split(',').map(|s| s.parse().unwrap()).collect();
        if n.len() == 3 {
            dabs.push([n[0], n[1], n[2]]);
        } else {
            let k = (((n[2] - n[0]) * asp).hypot(n[3] - n[1]) / (n[4] * 0.3)).ceil();
            let at = |t: f32| [n[0] + (n[2] - n[0]) * t, n[1] + (n[3] - n[1]) * t, n[4]];
            dabs.extend((0..=k as usize).map(|i| at(i as f32 / k)));
        }
    }
    let r = Renderer::headless()?;
    let n = 760u32;
    let area = Rect {
        x: v[0],
        y: v[1],
        w: v[2],
        h: v[2] * asp,
    };
    let view = View {
        area,
        ..Default::default()
    };
    let shot = |i: &LinearImage| -> anyhow::Result<RgbImage> {
        let g = r.upload(i, i.width.max(i.height) as u32);
        let b = r.render_to_bytes(&g, &EditState::default(), &view, (n, n), false)?;
        Ok(image::DynamicImage::from(RgbaImage::from_raw(n, n, b).unwrap()).into_rgb8())
    };
    let copy = || LinearImage {
        width: img.width,
        height: img.height,
        pixels: img.pixels.clone(),
        base_curve: img.base_curve.clone(),
    };
    let mut fill = copy();
    let t = Instant::now();
    if let Some(f) = photo_fill::solve(&img, &dabs, 0, None) {
        photo_fill::apply(&mut fill, &f);
    }
    let t1 = t.elapsed();
    let t = Instant::now();
    let m = photo_ai::model()?;
    let t2 = t.elapsed();
    let t = Instant::now();
    let mut ai = copy();
    m.patch(&img, &dabs, a.get(7).map_or(2.5, |c| c.parse().unwrap()))?
        .apply(&mut ai);
    println!(
        "fill {t1:.0?}, model start {t2:.0?}, model {:.0?}",
        t.elapsed()
    );
    let mut out = RgbImage::new(n * 3 + 16, n);
    for (i, p) in [&img, &fill, &ai].into_iter().enumerate() {
        imageops::overlay(&mut out, &shot(p)?, i as i64 * (n as i64 + 8), 0);
    }
    out.save(&a[1])?;
    Ok(())
}
