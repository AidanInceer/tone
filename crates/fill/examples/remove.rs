//! Shows a removal before and after.
//! remove <out.png> <raw> <x> <y> <width> <dabs>, where x, y and width are 0 to 1, and dabs are
//! "x,y,radius" for a dot or "x,y,x,y,radius" for a line, separated by ";".
use image::{RgbImage, RgbaImage, imageops};
use photo_core::{EditState, params::Rect};
use photo_decode::*;
use photo_render::*;
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let v: Vec<f32> = a[3..6].iter().map(|s| s.parse().unwrap()).collect();
    let mut half = load(std::path::Path::new(&a[2]), Quality::Half)?;
    let asp = half.width as f32 / half.height as f32;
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
    let n = 900u32;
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
    let mut before = shot(&half)?;
    let t = Instant::now();
    let f = {
        let source = a.get(8).map(|s| {
            s.split(',')
                .map(|v| v.parse().unwrap())
                .collect::<Vec<f32>>()
        });
        let seed = a.get(7).map_or(0, |s| s.parse().unwrap());
        photo_fill::solve(&half, &dabs, seed, source.map(|s| [s[0], s[1]]))
    };
    let solve = t.elapsed();
    let t = Instant::now();
    if let Some(f) = &f {
        photo_fill::apply(&mut half, f);
    }
    println!(
        "solve {solve:.0?}, apply {:.0?}, found {}",
        t.elapsed(),
        f.is_some()
    );
    let after = shot(&half)?;
    for d in &dabs {
        for k in 0..60 {
            let t = k as f32 / 60.0 * std::f32::consts::TAU;
            let x = (d[0] + t.cos() * d[2] / asp - area.x) / area.w;
            let y = (d[1] + t.sin() * d[2] - area.y) / area.h;
            if (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y) {
                before.put_pixel(
                    (x * n as f32) as u32,
                    (y * n as f32) as u32,
                    image::Rgb([255, 40, 40]),
                );
            }
        }
    }
    let mut out = RgbImage::new(n * 2 + 8, n);
    imageops::overlay(&mut out, &before, 0, 0);
    imageops::overlay(&mut out, &after, n as i64 + 8, 0);
    out.save(&a[1])?;
    Ok(())
}
