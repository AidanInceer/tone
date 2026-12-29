//! Renders samples next to the camera JPEG, and times each step.
use image::{RgbImage, RgbaImage, imageops};
use photo_core::*;
use photo_decode::*;
use photo_render::*;
use std::time::Instant;
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let r = Renderer::headless()?;
    let mut sheet = RgbImage::new(1500, 380 * (a.len() as u32 - 2));
    let looks = [
        EditState::default(),
        EditState::default()
            .with(Param::Exposure, 0.4)
            .with(Param::Highlights, -60.0)
            .with(Param::Shadows, 45.0)
            .with(Param::Clarity, 25.0)
            .with(Param::Vibrance, 25.0)
            .with(Param::Vignette, -35.0),
        {
            let mut e = EditState::default()
                .with(Param::Contrast, 30.0)
                .with(Param::GreyBlue, -50.0)
                .with(Param::Grain, 30.0);
            e.monochrome = true;
            e
        },
    ];
    for (n, f) in a[2..].iter().enumerate() {
        let p = std::path::Path::new(f);
        let img = load(p, Quality::Half)?;
        let m = metadata(p)?;
        let t = Instant::now();
        let g = r.upload(&img, m.width.max(m.height));
        r.device.poll(wgpu::PollType::wait_indefinitely())?;
        let up = t.elapsed();
        let mut put =
            |i: i64, im: &RgbImage| imageops::overlay(&mut sheet, im, i * 375, n as i64 * 380);
        put(0, &thumbnail(p, 370)?);
        for (i, e) in looks.iter().enumerate() {
            let s = r.output_size(&g, e, false, Some(370));
            let b = r.render_to_bytes(&g, e, &View::default(), s, false)?;
            put(
                i as i64 + 1,
                &image::DynamicImage::from(RgbaImage::from_raw(s.0, s.1, b).unwrap()).into_rgb8(),
            );
        }
        let t4 = r.target(
            (3840, 2160),
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::empty(),
        );
        let tv = t4.create_view(&Default::default());
        let t = Instant::now();
        for i in 0..50 {
            r.render(
                &g,
                &looks[1].clone().with(Param::Exposure, i as f32 * 0.01),
                &View::default(),
                &tv,
                (3840, 2160),
                wgpu::TextureFormat::Rgba8Unorm,
            );
            r.device.poll(wgpu::PollType::wait_indefinitely())?;
        }
        println!(
            "upload {up:.1?}, 4K edit frame {:.2?}, GPU photo {} MB",
            t.elapsed() / 50,
            g.bytes() >> 20
        );
    }
    sheet.save(&a[1])?;
    Ok(())
}
