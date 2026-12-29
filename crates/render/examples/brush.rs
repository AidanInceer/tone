//! Compares a plain brush with one that follows edges, on rough strokes over a subject.
//! brush <out.png> <raw> <x> <y> <width> <edges> <x,y,x,y,radius;...>
use image::{RgbImage, RgbaImage, imageops};
use photo_core::{EditState, params::*};
use photo_decode::*;
use photo_render::*;
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let v: Vec<f32> = a[3..7].iter().map(|s| s.parse().unwrap()).collect();
    let img = load(std::path::Path::new(&a[2]), Quality::Full)?;
    let asp = img.width as f32 / img.height as f32;
    let mut dabs = vec![];
    for d in a[7].split(';') {
        let n: Vec<f32> = d.split(',').map(|s| s.parse().unwrap()).collect();
        let k = (((n[2] - n[0]) * asp).hypot(n[3] - n[1]) / (n[4] * 0.3)).ceil();
        dabs.extend(
            (0..=k as usize)
                .map(|i| i as f32 / k)
                .map(|t| [n[0] + (n[2] - n[0]) * t, n[1] + (n[3] - n[1]) * t, n[4]]),
        );
    }
    let r = Renderer::headless()?;
    let g = r.upload(&img, img.width.max(img.height) as u32);
    let n = 700u32;
    let area = Rect {
        x: v[0],
        y: v[1],
        w: v[2],
        h: v[2] * asp,
    };
    let mut out = RgbImage::new(n * 3 + 16, n);
    for (i, edges) in [0.0, v[3], v[3]].into_iter().enumerate() {
        let mut m = Mask::new(MaskShape::Brush { dabs: dabs.clone() });
        (m.parts[0].edges, m.parts[0].feather) = (edges, 30.0);
        // Third picture: the background without colour, to show the edge in use.
        if i == 2 {
            m.invert = true;
            m.adjust[8] = -100.0;
            m.adjust[0] = -0.7;
        }
        let mut e = EditState::default();
        e.masks.push(m);
        let view = View {
            area,
            mask: (i < 2).then_some(0),
            overlay: 3,
            ..Default::default()
        };
        let t = std::time::Instant::now();
        let b = r.render_to_bytes(&g, &e, &view, (n, n), false)?;
        println!("{} dabs, {:.0?}", dabs.len(), t.elapsed());
        let p = image::DynamicImage::from(RgbaImage::from_raw(n, n, b).unwrap()).into_rgb8();
        imageops::overlay(&mut out, &p, i as i64 * (n as i64 + 8), 0);
    }
    out.save(&a[1])?;
    Ok(())
}
