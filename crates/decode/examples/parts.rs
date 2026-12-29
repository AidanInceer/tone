//! Time of the parts of reading a RAW file. parts <raw>
use rawler::{decoders::RawDecodeParams, rawsource::RawSource};
use std::{path::Path, time::Instant};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = Path::new(&a[1]);
    for _ in 0..4 {
        let mut t = Instant::now();
        let mut lap = |n: &str| {
            print!("{n} {:.0} ms, ", t.elapsed().as_secs_f64() * 1e3);
            t = Instant::now();
        };
        let s = RawSource::new(p).unwrap();
        lap("open");
        let d = rawler::get_decoder(&s).unwrap();
        lap("decoder");
        let r = d.raw_image(&s, &RawDecodeParams::default(), false).unwrap();
        lap("unpack");
        d.raw_metadata(&s, &RawDecodeParams::default()).unwrap();
        lap("metadata");
        drop(r);
        photo_decode::thumbnail(p, 900).unwrap();
        lap("preview jpeg");
        photo_decode::load(p, photo_decode::Quality::Half).unwrap();
        lap("half in all");
        photo_decode::load(p, photo_decode::Quality::Full).unwrap();
        lap("full in all");
        println!();
    }
}
