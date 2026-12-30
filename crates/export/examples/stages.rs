//! Time of each step of an export, and of the AI noise reduction. stages <raw file>
use photo_core::*;
use photo_decode::*;
use photo_render::*;
use std::{path::Path, time::Instant};
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let p = Path::new(&a[1]);
    let r = Renderer::headless()?;
    for _ in 0..3 {
        let mut t = Instant::now();
        let mut lap = |n: &str| {
            print!("{n} {:.0} ms, ", t.elapsed().as_secs_f64() * 1e3);
            t = Instant::now();
        };
        drop(load(p, Quality::Half)?);
        lap("half");
        metadata(p)?;
        lap("metadata");
        let img = load(p, Quality::Full)?;
        lap("full");
        let g = r.upload(&img, img.width.max(img.height) as u32);
        lap("upload");
        drop(img);
        lap("free");
        let e = EditState::default().with(Param::Clarity, 20.0);
        let s = r.output_size(&g, &e, false, None);
        let px = r.render_to_bytes(&g, &e, &View::default(), s, false)?;
        lap("render and read");
        let mut out = vec![];
        photo_export::jpeg(&mut out, &px, s, 90, None)?;
        lap("jpeg");
        println!("{:.2} MB", out.len() as f64 / 1e6);
    }
    for k in [0.8, 0.5] {
        let mut img = load(p, Quality::Full)?;
        let t = Instant::now();
        photo_ai::reduce_noise(p, &mut img, k)?;
        println!(
            "noise {k}: {:.0} ms on {:?}",
            t.elapsed().as_secs_f64() * 1e3,
            photo_ai::device()
        );
    }
    for ready in [false, true] {
        photo_ai::release_noise();
        if ready {
            // As when the mouse comes to the slider.
            photo_ai::warm(p);
            std::thread::sleep(std::time::Duration::from_millis(1200));
        }
        let mut img = load(p, Quality::Half)?;
        let t = Instant::now();
        photo_ai::reduce_noise(p, &mut img, 0.8)?;
        println!(
            "noise, model ready {ready}: {:.0} ms",
            t.elapsed().as_secs_f64() * 1e3
        );
    }
    Ok(())
}
