//! Time to start a noise model, and to run it on one photo. time <runtime> <model> <tile> <raw>
use photo_ai::{Denoiser, FASTEST};
use std::{path::Path, time::Instant};
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
    for _ in 0..3 {
        let t = Instant::now();
        let d = Denoiser::load(
            Path::new(&a[1]),
            Path::new(&a[2]),
            a[3].parse()?,
            Some(FASTEST),
        )?;
        print!("start {:.0} ms", ms(t));
        for _ in 0..3 {
            let t = Instant::now();
            photo_decode::load_denoised(Path::new(&a[4]), &|m| {
                let t = Instant::now();
                let r = d.mosaic(m);
                print!(", model {:.0}", ms(t));
                r
            })?;
            print!(" of {:.0} ms", ms(t));
        }
        println!();
    }
    Ok(())
}
