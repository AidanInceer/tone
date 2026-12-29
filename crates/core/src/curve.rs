//! Tone curves. Produces the lookup table that the shader samples.
use crate::{EditState, Param};
fn bump(v: f32, c: f32) -> f32 {
    (-((v - c) / 0.15).powi(2)).exp() * (7.0 * v * (1.0 - v)).min(1.0)
}
pub fn parametric(e: &EditState, v: f32) -> f32 {
    (v + 0.0022
        * (e.get(Param::CurveShadows) * bump(v, 0.13)
            + e.get(Param::CurveDarks) * bump(v, 0.36)
            + e.get(Param::CurveLights) * bump(v, 0.64)
            + e.get(Param::CurveHighlights) * bump(v, 0.87)))
    .clamp(0.0, 1.0)
}
/// Smooth curve through points that never overshoots between them.
pub struct Spline {
    p: Vec<[f32; 2]>,
    m: Vec<f32>,
}
impl Spline {
    pub fn new(points: &[[f32; 2]]) -> Self {
        let mut p = if points.len() < 2 {
            vec![[0.0, 0.0], [1.0, 1.0]]
        } else {
            points.to_vec()
        };
        p.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let d: Vec<f32> = p
            .windows(2)
            .map(|w| (w[1][1] - w[0][1]) / (w[1][0] - w[0][0]).max(1e-4))
            .collect();
        let n = p.len();
        let m = (0..n)
            .map(|i| {
                if i == 0 {
                    d[0]
                } else if i == n - 1 {
                    d[n - 2]
                } else if d[i - 1] * d[i] <= 0.0 {
                    0.0
                } else {
                    2.0 * d[i - 1] * d[i] / (d[i - 1] + d[i])
                }
            })
            .collect();
        Self { p, m }
    }
    pub fn at(&self, x: f32) -> f32 {
        let (p, m) = (&self.p, &self.m);
        let last = p.len() - 1;
        if x <= p[0][0] {
            return p[0][1];
        }
        if x >= p[last][0] {
            return p[last][1];
        }
        let i = p.iter().rposition(|q| q[0] <= x).unwrap().min(last - 1);
        let h = (p[i + 1][0] - p[i][0]).max(1e-4);
        let t = (x - p[i][0]) / h;
        let (a, b) = (t * t, t * t * t);
        ((2.0 * b - 3.0 * a + 1.0) * p[i][1]
            + (b - 2.0 * a + t) * h * m[i]
            + (3.0 * a - 2.0 * b) * p[i + 1][1]
            + (b - a) * h * m[i + 1])
            .clamp(0.0, 1.0)
    }
}
/// 256 RGBA entries: parametric curve, then the RGB curve, then one curve per channel.
pub fn lut(e: &EditState) -> Vec<[f32; 4]> {
    let s: Vec<Spline> = e.curves.iter().map(|c| Spline::new(c)).collect();
    (0..256)
        .map(|i| {
            let v = s[0].at(parametric(e, i as f32 / 255.0));
            [s[1].at(v), s[2].at(v), s[3].at(v), 1.0]
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_is_identity() {
        for (i, v) in lut(&EditState::default()).iter().enumerate() {
            for c in 0..3 {
                assert!((v[c] - i as f32 / 255.0).abs() < 1e-4);
            }
        }
    }
    #[test]
    fn stays_monotonic() {
        let s = Spline::new(&[[0.0, 0.0], [0.3, 0.6], [0.35, 0.62], [1.0, 1.0]]);
        let v: Vec<f32> = (0..=200).map(|i| s.at(i as f32 / 200.0)).collect();
        assert!(v.windows(2).all(|w| w[1] >= w[0] - 1e-5));
    }
}
