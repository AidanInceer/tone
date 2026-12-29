//! Lens corrections as numbers. Radii are 1 at the corner of the photo. The shader uses the same formulas.
use crate::{EditState, Param};
use serde::{Deserialize, Serialize};

/// The correction for one lens at one focal length and aperture. The edit keeps these numbers, so a
/// later change of the lens list does not change photos that are done.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LensFit {
    pub name: String,
    /// The user chose this lens from the list.
    #[serde(default)]
    pub chosen: bool,
    /// Where to read the photo: radius times c0 + c1 r + c2 r² + c3 r³ + c4 r⁴.
    pub distortion: [f32; 5],
    /// The same for the red and blue channels, relative to green: c0 + c1 r + c2 r².
    pub red: [f32; 3],
    pub blue: [f32; 3],
    /// Brightness that is left: 1 + k1 r² + k2 r⁴ + k3 r⁶.
    pub vignette: [f32; 3],
}
impl LensFit {
    pub fn has_fringe(&self) -> bool {
        self.red != [1.0, 0.0, 0.0] || self.blue != [1.0, 0.0, 0.0]
    }
}
/// What the pipeline applies: the profile, its strength and the sliders together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensMap {
    pub distortion: [f32; 5],
    pub red: [f32; 3],
    pub blue: [f32; 3],
    pub vignette: [f32; 3],
}
impl LensMap {
    pub const NONE: Self = Self {
        distortion: [1.0, 0.0, 0.0, 0.0, 0.0],
        red: [1.0, 0.0, 0.0],
        blue: [1.0, 0.0, 0.0],
        vignette: [0.0; 3],
    };
}
/// How much the ends of the red and blue sliders scale a channel.
pub const FRINGE: f32 = 0.002;

pub fn poly(c: &[f32], r: f32) -> f32 {
    c.iter().rev().fold(0.0, |s, k| s * r + k)
}
impl EditState {
    /// `src` is width / height of the photo.
    pub fn lens_map(&self, src: f32) -> LensMap {
        let mut m = LensMap::NONE;
        if let Some(l) = self.lens.as_ref().filter(|_| self.lens_profile) {
            let k = self.get(Param::ProfileDistortion) / 100.0;
            let mut c = l.distortion.map(|c| c * k);
            c[0] += 1.0 - k;
            // Enlarge just enough that the straightened photo has no empty corners.
            let side = src.min(1.0) / (src * src + 1.0).sqrt();
            let mut z = 1.0f32;
            for _ in 0..12 {
                z = (0..=8)
                    .map(|i| poly(&c, (side + (1.0 - side) * i as f32 / 8.0) / z))
                    .fold(0.0, f32::max);
            }
            let mut p = 1.0 / z;
            for v in &mut c {
                *v *= p;
                p /= z;
            }
            m.distortion = c;
            m.vignette = l
                .vignette
                .map(|v| v * self.get(Param::ProfileVignette) / 100.0);
        }
        if let Some(l) = self.lens.as_ref().filter(|_| self.lens_ca) {
            (m.red, m.blue) = (l.red, l.blue);
        }
        for (c, p) in [
            (&mut m.red, Param::FringeRed),
            (&mut m.blue, Param::FringeBlue),
        ] {
            let k = 1.0 + self.get(p) / 100.0 * FRINGE;
            c.iter_mut().for_each(|v| *v *= k);
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{geometry::*, params::Rect};
    fn barrel(k: f32) -> EditState {
        let mut e = EditState::default();
        e.lens_profile = true;
        e.lens = Some(LensFit {
            name: "Test".into(),
            chosen: false,
            distortion: [1.0 - k, 0.0, k, 0.0, 0.0],
            red: [1.0; 3],
            blue: [1.0; 3],
            vignette: [0.0; 3],
        });
        e
    }
    #[test]
    fn a_profile_leaves_no_empty_edges_and_wastes_little() {
        for k in [-0.06, -0.01, 0.0, 0.02, 0.08] {
            for src in [1.5, 0.6667, 1.0] {
                let e = barrel(k);
                let mut edge = 1.0f32;
                for i in 0..=40 {
                    let t = i as f32 / 40.0;
                    for uv in [[t, 0.0], [t, 1.0], [0.0, t], [1.0, t]] {
                        let q = to_source(&e, src, Rect::FULL, uv);
                        for v in q {
                            assert!((-0.0006..=1.0006).contains(&v), "{k} {src} {uv:?} {q:?}");
                            edge = edge.min(v.min(1.0 - v).abs());
                        }
                    }
                }
                assert!(edge < 0.002, "{k} {src}: {edge}");
            }
        }
    }
    #[test]
    fn positions_go_back_and_forth_with_a_profile() {
        let e = barrel(0.05).with(Param::Angle, 4.0);
        for uv in [[0.1, 0.2], [0.8, 0.7], [0.5, 0.05]] {
            let q = to_source(&e, 1.5, Rect::FULL, uv);
            let b = from_source(&e, 1.5, Rect::FULL, q);
            assert!((b[0] - uv[0]).abs() < 1e-3 && (b[1] - uv[1]).abs() < 1e-3);
        }
    }
}
