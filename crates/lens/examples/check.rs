//! Compares the colour fringes in photos with the lens profile.
//! cargo run --release -p photo-lens --example check -- <raw files>
use photo_core::{EditState, lens::poly};
use photo_lens::{Shot, fit, measure};
fn main() {
    println!("scale of red and blue at the corner, in 1/10000, and distortion in %");
    for f in std::env::args().skip(1) {
        let p = std::path::PathBuf::from(&f);
        let m = photo_decode::metadata(&p).expect("metadata");
        let shot = Shot {
            camera: m.camera,
            lens: m.lens,
            focal: m.focal,
            aperture: m.aperture,
        };
        let img = photo_decode::load(&p, photo_decode::Quality::Half).expect("photo");
        let src = img.width as f32 / img.height as f32;
        let mut e = EditState::default();
        let seen = measure(&img, &e.lens_map(src));
        e.lens = fit(&shot, None);
        e.lens_ca = true;
        let left = measure(&img, &e.lens_map(src));
        // With the measured values in the sliders, almost nothing may be left.
        let mut own = EditState::default();
        if let Some(s) = seen {
            own.set(
                photo_core::Param::FringeRed,
                s[0] / photo_core::lens::FRINGE * 100.0,
            );
            own.set(
                photo_core::Param::FringeBlue,
                s[1] / photo_core::lens::FRINGE * 100.0,
            );
        }
        let fixed = measure(&img, &own.lens_map(src));
        let k = |v: f32| (v * 1e4).round() as i32;
        let of = e.lens.as_ref().map(|l| {
            (
                k(poly(&l.red, 0.8) - 1.0),
                k(poly(&l.blue, 0.8) - 1.0),
                (poly(&l.distortion, 1.0) - poly(&l.distortion, 0.0)) * 100.0,
            )
        });
        println!(
            "{} {} {:?}mm: measured {:?}, profile {of:.1?}, left {:?}, after measuring {:?}",
            p.file_stem().unwrap().to_string_lossy(),
            shot.lens,
            shot.focal.unwrap_or(0.0),
            seen.map(|s| s.map(k)),
            left.map(|s| s.map(k)),
            fixed.map(|s| s.map(k))
        );
    }
}
