//! Measures how much larger or smaller the red and blue pictures are than the green one.
use half::f16;
use photo_core::lens::{LensMap, poly};
use photo_decode::LinearImage;
use rayon::prelude::*;

/// Half the length of the line that is compared, in pixels.
const HALF: i32 = 5;
const N: usize = (2 * HALF + 1) as usize;

/// Returns the extra scale for red and for blue, on top of `now`. `None` if the photo has too few clear edges.
pub fn measure(img: &LinearImage, now: &LensMap) -> Option<[f32; 2]> {
    let (w, h) = (img.width as i32, img.height as i32);
    let (cx, cy) = ((w - 1) as f32 / 2.0, (h - 1) as f32 / 2.0);
    let far = cx.hypot(cy);
    let at = |x: f32, y: f32, c: usize| {
        let (x0, y0) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let p = |x: i32, y: i32| {
            let v: [f16; 4] = img.pixels[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
            v[c].to_f32().max(0.0).sqrt()
        };
        let a = p(x0, y0) * (1.0 - fx) + p(x0 + 1, y0) * fx;
        let b = p(x0, y0 + 1) * (1.0 - fx) + p(x0 + 1, y0 + 1) * fx;
        a * (1.0 - fy) + b * fy
    };
    // A line through the point, away from the centre, in one channel. Brightness and contrast are taken out.
    let line = |x: f32, y: f32, d: [f32; 2], c: usize, scale: f32| {
        let v: [f32; N] = std::array::from_fn(|i| {
            let t = i as f32 - HALF as f32;
            let (dx, dy) = (x + d[0] * t - cx, y + d[1] * t - cy);
            at(cx + dx * scale, cy + dy * scale, c)
        });
        let mean = v.iter().sum::<f32>() / N as f32;
        let size = (v.iter().map(|a| (a - mean).powi(2)).sum::<f32>() / N as f32).sqrt();
        let top = v.iter().copied().fold(0.0, f32::max);
        (v.map(|a| (a - mean) / size.max(1e-5)), size, top)
    };
    let step = (((w * h) as f32 / 300_000.0).sqrt() as i32).max(1);
    let one = |c: usize, map: &[f32; 3]| {
        let mut found: Vec<(f32, f32)> = (HALF + 2..h - HALF - 2)
            .into_par_iter()
            .step_by(step as usize)
            .flat_map_iter(|y| {
                (HALF + 2..w - HALF - 2)
                    .step_by(step as usize)
                    .filter_map(move |x| {
                        let (x, y) = (x as f32, y as f32);
                        let (dx, dy) = (x - cx, y - cy);
                        let r = dx.hypot(dy);
                        if r < far * 0.4 {
                            return None;
                        }
                        let d = [dx / r, dy / r];
                        let (g, size, top) = line(x, y, d, 1, 1.0);
                        // Clear edges that are not burnt out.
                        if size < 0.05 || top > 0.93 {
                            return None;
                        }
                        let base = poly(map, r / far);
                        let mut shift = 0.0f32;
                        for _ in 0..4 {
                            let (v, _, top) = line(x, y, d, c, base + shift / r);
                            let same = v.iter().zip(&g).map(|(a, b)| a * b).sum::<f32>() / N as f32;
                            if top > 0.93 || same < 0.90 {
                                return None;
                            }
                            // green = a * other + b * slope + c. Then b / a is the shift that is left.
                            let slope: [f32; N] = std::array::from_fn(|i| {
                                let (p, q) = (i.saturating_sub(1), (i + 1).min(N - 1));
                                (v[q] - v[p]) / (q - p) as f32
                            });
                            let mean = slope.iter().sum::<f32>() / N as f32;
                            let (mut vv, mut vs, mut ss, mut gv, mut gs) =
                                (0.0, 0.0, 0.0, 0.0, 0.0);
                            for i in 0..N {
                                let s = slope[i] - mean;
                                vv += v[i] * v[i];
                                vs += v[i] * s;
                                ss += s * s;
                                gv += g[i] * v[i];
                                gs += g[i] * s;
                            }
                            let det = vv * ss - vs * vs;
                            // A plain ramp looks the same after a shift, so it says nothing.
                            if ss < 0.12 || det < 0.05 * vv * ss {
                                return None;
                            }
                            let (a, b) = ((gv * ss - gs * vs) / det, (gs * vv - gv * vs) / det);
                            shift += (b / a.max(0.3)).clamp(-1.0, 1.0);
                        }
                        (shift.abs() < 6.0).then_some((shift / r, size * r))
                    })
            })
            .collect();
        if found.len() < 60 {
            return None;
        }
        // The middle value, where clear edges near the corners count more.
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let half = found.iter().map(|f| f.1).sum::<f32>() / 2.0;
        let mut sum = 0.0;
        found
            .iter()
            .find(|f| {
                sum += f.1;
                sum >= half
            })
            .map(|f| f.0)
    };
    Some([one(0, &now.red)?, one(2, &now.blue)?])
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A picture of soft tiles where red and blue have another size than green.
    fn tiles(red: f32, blue: f32) -> LinearImage {
        let (w, h) = (1500usize, 1000usize);
        let shade = |x: f32, y: f32| {
            let s = |v: f32| ((v / 37.0).sin() * 9.0).tanh();
            0.3 + 0.2 * s(x * 0.97 + y * 0.26) * s(y * 0.97 - x * 0.26)
        };
        let px = |x: usize, y: usize| {
            let (dx, dy) = (x as f32 - 749.5, y as f32 - 499.5);
            let v = |k: f32, tint: f32| f16::from_f32(shade(dx / k, dy / k) * tint);
            [v(1.0 + red, 0.8), v(1.0, 1.0), v(1.0 + blue, 0.6), f16::ONE]
        };
        LinearImage {
            width: w,
            height: h,
            pixels: (0..w * h).map(|i| px(i % w, i / w)).collect(),
            base_curve: None,
        }
    }
    #[test]
    fn measures_known_fringes() {
        for (r, b) in [(0.0008, -0.0012), (0.0, 0.002), (-0.0015, 0.0004)] {
            let m = measure(&tiles(r, b), &LensMap::NONE).unwrap();
            assert!(
                (m[0] - r).abs() < 1.5e-4 && (m[1] - b).abs() < 1.5e-4,
                "{r} {b}: {m:?}"
            );
        }
        let flat = LinearImage {
            pixels: vec![[f16::from_f32(0.3); 4]; 1_500_000],
            ..tiles(0.0, 0.0)
        };
        assert!(measure(&flat, &LensMap::NONE).is_none());
    }
}
