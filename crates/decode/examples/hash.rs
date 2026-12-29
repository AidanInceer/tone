//! One number for the pixels of each photo, to see if a change of the decoder keeps them the same. hash <raw files>
use photo_decode::*;
use std::hash::{DefaultHasher, Hash, Hasher};
fn main() {
    for f in std::env::args().skip(1) {
        let p = std::path::Path::new(&f);
        let one = |q| {
            let i = load(p, q).unwrap();
            let mut h = DefaultHasher::new();
            i.pixels
                .iter()
                .for_each(|p| p.map(|v| v.to_bits()).hash(&mut h));
            format!("{:x}", h.finish())
        };
        println!(
            "{} {} {}",
            p.file_name().unwrap().display(),
            one(Quality::Half),
            one(Quality::Full)
        );
    }
}
