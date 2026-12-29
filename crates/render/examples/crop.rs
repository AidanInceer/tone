//! Draws part of a photo at 100 %: this app on the left, the camera JPEG on the right.
//! crop <out.png> <raw> <x> <y> <size> with x and y from 0 to 1.
use image::{RgbImage, RgbaImage, imageops};
use photo_core::{EditState, params::Rect};
use photo_decode::*;
use photo_render::*;
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let p = std::path::Path::new(&a[2]);
    let (x, y, n): (f32, f32, u32) = (a[3].parse()?, a[4].parse()?, a[5].parse()?);
    let r = Renderer::headless()?;
    let img = load(p, Quality::Full)?;
    let (w, h) = (img.width as f32, img.height as f32);
    let g = r.upload(&img, w.max(h) as u32);
    let area = Rect {
        x: x - n as f32 / w / 2.0,
        y: y - n as f32 / h / 2.0,
        w: n as f32 / w,
        h: n as f32 / h,
    };
    let b = r.render_to_bytes(
        &g,
        &EditState::default(),
        &View {
            area,
            ..Default::default()
        },
        (n, n),
        false,
    )?;
    let mut out = RgbImage::new(n * 2 + 8, n);
    let mine = image::DynamicImage::from(RgbaImage::from_raw(n, n, b).unwrap()).into_rgb8();
    imageops::overlay(&mut out, &mine, 0, 0);
    let j = thumbnail_full(p)?.into_rgb8();
    let k = j.width() as f32 / w;
    let c = imageops::crop_imm(
        &j,
        (area.x * w * k) as u32,
        (area.y * h * k) as u32,
        (n as f32 * k) as u32,
        (n as f32 * k) as u32,
    )
    .to_image();
    imageops::overlay(
        &mut out,
        &imageops::resize(&c, n, n, imageops::FilterType::Triangle),
        n as i64 + 8,
        0,
    );
    println!("camera JPEG {}x{}", j.width(), j.height());
    out.save(&a[1])?;
    Ok(())
}
