//! Shows what "Straighten" and "Upright" do: before, straight, upright.
//! cargo run --release -p photo-lens --example straight -- <out.png> <raw files>
use photo_core::{EditState, Param};
use photo_render::*;
use std::path::Path;
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = Renderer::headless()?;
    let (cw, ch) = (330u32, 230u32);
    let mut rows = vec![];
    for f in &a[1..] {
        let p = Path::new(f);
        let img = photo_decode::load(p, photo_decode::Quality::Half)?;
        let g = r.upload(&img, img.width.max(img.height) as u32);
        let mut plain = EditState::default();
        plain.lens = photo_lens::fit(
            &photo_decode::metadata(p).map(|m| photo_lens::Shot {
                camera: m.camera,
                lens: m.lens,
                focal: m.focal,
                aperture: m.aperture,
            })?,
            None,
        );
        plain.lens_profile = true;
        let size = r.output_size(&g, &plain, true, Some(1100));
        let view = View {
            uncropped: true,
            ..Default::default()
        };
        let b = r.render_to_bytes(&g, &plain, &view, size, false)?;
        let t = std::time::Instant::now();
        let find = |u| photo_lens::straighten(&b, size.0 as usize, size.1 as usize, u);
        let (s, u) = (find(false), find(true));
        println!(
            "{} {s:?} {u:?} {:.0?}",
            p.file_stem().unwrap().display(),
            t.elapsed()
        );
        if s.is_none() && u.is_none() {
            continue;
        }
        let mut row = image::RgbImage::new(cw * 3, ch);
        for (i, x) in [None, s, u].into_iter().enumerate() {
            let mut e = plain.clone();
            if let Some(x) = x {
                e.set(Param::Angle, x.angle);
                e.set(Param::Vertical, x.vertical);
                e.fill_frame = x.vertical != 0.0;
            }
            let k = r.output_size(
                &g,
                &e,
                false,
                Some(if size.0 > size.1 { cw - 10 } else { ch - 10 }),
            );
            let b = r.render_to_bytes(&g, &e, &View::default(), k, false)?;
            let i2 = image::DynamicImage::from(image::RgbaImage::from_raw(k.0, k.1, b).unwrap())
                .into_rgb8();
            image::imageops::overlay(&mut row, &i2, (i as u32 * cw) as i64, 0);
        }
        rows.push(row);
    }
    let n = rows.len().div_ceil(2) as u32;
    let mut out = image::RgbImage::new(cw * 6 + 30, ch * n);
    for (i, r) in rows.iter().enumerate() {
        image::imageops::overlay(
            &mut out,
            r,
            (i as u32 % 2 * (cw * 3 + 30)) as i64,
            (i as u32 / 2 * ch) as i64,
        );
    }
    out.save(&a[0])?;
    Ok(())
}
