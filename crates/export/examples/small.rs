//! Compares what the screen shows from the two sizes that a photo can have in graphics memory.
//! cargo run --release -p photo-export --example small -- <photos>
use photo_core::{EditState, Param};
use photo_decode::{Quality, load};
use photo_render::{Renderer, View, small_is_enough};
fn main() -> anyhow::Result<()> {
    let r = Renderer::headless()?;
    let plain = EditState::default();
    let light = plain
        .clone()
        .clone()
        .with(Param::Exposure, 0.4)
        .with(Param::Clarity, 30.0);
    let all = light
        .clone()
        .clone()
        .with(Param::Sharpen, 60.0)
        .with(Param::Texture, 30.0)
        .with(Param::ColourNoise, 40.0)
        .with(Param::Dehaze, 20.0)
        .with(Param::Contrast, 25.0);
    for f in std::env::args().skip(1) {
        let img = load(f.as_ref(), Quality::Half)?;
        let long = 2 * img.width.max(img.height) as u32;
        let a = r.upload(&img, long);
        let b = r.smaller(&a);
        let c = r.upload_small(&img, long);
        let e = plain.clone();
        let shot = |g| r.render_to_bytes(g, &e, &View::default(), (900, 600), false);
        let far = |x: &[u8], y: &[u8]| x.iter().zip(y).map(|(a, b)| a.abs_diff(*b)).max();
        println!(
            "between the two small copies: {:?}",
            far(&shot(&b)?, &shot(&c)?)
        );
        for level in [1.8f32, 1.2, 1.0, 0.95, 0.9, 0.8] {
            for (name, e) in [("plain", &plain), ("light", &light), ("all", &all)] {
                let out = (img.width.max(img.height) as f32 / level.exp2()) as u32;
                let size = r.output_size(&a, e, false, Some(out));
                let px = |g| r.render_to_bytes(g, e, &View::default(), size, false);
                let (x, y) = (px(&a)?, px(&b)?);
                let mut d: Vec<u8> = x.iter().zip(&y).map(|(a, b)| a.abs_diff(*b)).collect();
                let mean = d.iter().map(|v| *v as f64).sum::<f64>() / d.len() as f64;
                d.sort_unstable();
                println!(
                    "level {level}, {name}, enough {}: mean {mean:.4}, 99.9% below {}, largest {} of 255",
                    small_is_enough(e, 0.5 / level.exp2()),
                    d[d.len() - d.len() / 1000],
                    d[d.len() - 1]
                );
            }
        }
    }
    Ok(())
}
