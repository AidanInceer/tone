//! Compares noise reduction: none, Tone's own, and the models.
//! noise <models folder> <graphics card or cpu> <out.png> <raw> <x> <y> <width in pixels>
use image::{DynamicImage, RgbImage, RgbaImage, imageops};
use photo_ai::Denoiser;
use photo_core::{EditState, Param, params::Rect};
use photo_decode::*;
use photo_render::*;
use std::{path::Path, time::Instant};

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let dir = Path::new(&a[1]);
    let gpu: Option<i32> = a[2].parse().ok();
    let raw = Path::new(&a[4]);
    let (x, y, side): (f32, f32, f32) = (a[5].parse()?, a[6].parse()?, a[7].parse()?);
    let run =
        |name: &str, tile| Denoiser::load(&dir.join("onnxruntime.dll"), &dir.join(name), tile, gpu);
    let plain = load(raw, Quality::Full)?;
    let r = Renderer::headless()?;
    let n = 640u32;
    let shot = |i: &LinearImage, own: bool| -> anyhow::Result<RgbImage> {
        let g = r.upload(i, i.width.max(i.height) as u32);
        let area = Rect {
            x,
            y,
            w: side / i.width as f32,
            h: side / i.height as f32,
        };
        let view = View {
            area,
            ..Default::default()
        };
        let mut e = EditState::default();
        if own {
            e.set(Param::Noise, 45.0);
            e.set(Param::ColourNoise, 50.0);
        }
        let b = r.render_to_bytes(&g, &e, &view, (n, n), false)?;
        Ok(DynamicImage::from(RgbaImage::from_raw(n, n, b).unwrap()).into_rgb8())
    };
    let mut all = vec![shot(&plain, false)?, shot(&plain, true)?];
    for name in ["rawdenoise-nind", "rawdenoise-okeinla"] {
        let t = Instant::now();
        let d = run(&format!("{name}/model_bayer.onnx"), 512)?;
        let start = t.elapsed();
        let t = Instant::now();
        let mut img = load_denoised(raw, &|m| d.mosaic(m))?.unwrap();
        println!("  {name}: start {start:.1?}, photo {:.1?}", t.elapsed());
        // The same tone curve for all, so that only the noise differs.
        img.base_curve = plain.base_curve.clone();
        all.push(shot(&img, false)?);
    }
    let mut v: Vec<f32> = plain
        .pixels
        .iter()
        .step_by(997)
        .map(|p| p[1].to_f32())
        .collect();
    v.sort_by(f32::total_cmp);
    let level = (0.85 / v[v.len() * 98 / 100].max(0.02)).clamp(1.0, 8.0);
    let d = run("denoise-nafnet/model.onnx", 768)?;
    let t = Instant::now();
    let mut img = plain;
    d.picture(&mut img, level)?;
    println!("  denoise-nafnet: photo {:.1?}", t.elapsed());
    all.push(shot(&img, false)?);
    let mut out = RgbImage::new(n * 5 + 32, n);
    for (i, s) in all.iter().enumerate() {
        imageops::overlay(&mut out, s, (i as u32 * (n + 8)) as i64, 0);
    }
    out.save(&a[3])?;
    Ok(())
}
