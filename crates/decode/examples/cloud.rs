//! Shows what the library can learn about a file without downloading it.
fn main() {
    for f in std::env::args().skip(1) {
        let p = std::path::Path::new(&f);
        let online = || photo_decode::is_online_only(&std::fs::metadata(p).unwrap());
        let before = online();
        let t = std::time::Instant::now();
        let i = photo_decode::shell_thumbnail(p, 512);
        let took = t.elapsed();
        println!(
            "{f}: online before {before}, picture {:?} in {took:.0?}, online after {}",
            i.as_ref().map(|i| i.dimensions()),
            online()
        );
        if let Some(i) = i {
            i.save(format!(
                "target/check/cloud-{}.png",
                p.file_stem().unwrap().to_string_lossy()
            ))
            .unwrap();
        }
    }
}
