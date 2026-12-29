use photo_decode::*;
use std::time::Instant;
fn main() {
    for f in std::env::args().skip(1) {
        let p = std::path::Path::new(&f);
        let t = Instant::now();
        let m = metadata(p).unwrap();
        let a = t.elapsed();
        let t = Instant::now();
        let th = thumbnail(p, 420).unwrap();
        let b = t.elapsed();
        let t = Instant::now();
        let h = load(p, Quality::Half).unwrap();
        let c = t.elapsed();
        let t = Instant::now();
        let i = load(p, Quality::Full).unwrap();
        let d = t.elapsed();
        println!(
            "{} meta {:.0?} thumb {}x{} {:.0?} half {}x{} {:.0?} full {}x{} {:.0?}\n  {:?}",
            p.file_name().unwrap().display(),
            a,
            th.width(),
            th.height(),
            b,
            h.width,
            h.height,
            c,
            i.width,
            i.height,
            d,
            m
        );
    }
}
