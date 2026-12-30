//! The histogram: how many pixels have each brightness, as smooth curves.
use crate::theme::Palette;
use eframe::egui::*;

const N: usize = 256;
/// Width of the smoothing, in steps of brightness. A small picture has few pixels for each step, and
/// strong edits leave gaps between the steps. Both would show as spikes.
const SOFT: f32 = 3.0;

pub struct Hist {
    /// Height for each brightness, from 0 to 1, for red, green and blue.
    rows: Vec<[f32; 3]>,
    /// The same for pure black and pure white. They are not smoothed, so clipping stays clear to see.
    ends: [[f32; 3]; 2],
    /// Height for all three colours together.
    sum: Vec<f32>,
}
/// Smooths a curve. At its ends it goes on as in a mirror, so that it does not fall to zero there.
fn soften(v: &[f32]) -> Vec<f32> {
    let reach = (SOFT * 3.0) as isize;
    let k: Vec<f32> = (-reach..=reach)
        .map(|d| (-0.5 * (d as f32 / SOFT).powi(2)).exp())
        .collect();
    let all: f32 = k.iter().sum();
    let n = v.len() as isize;
    let mirror = |i: isize| {
        if i < 0 {
            -i - 1
        } else if i >= n {
            2 * n - 1 - i
        } else {
            i
        }
    };
    (0..n)
        .map(|i| {
            let part = |(j, k): (usize, &f32)| v[mirror(i + j as isize - reach) as usize] * k;
            k.iter().enumerate().map(part).sum::<f32>() / all
        })
        .collect()
}
impl Hist {
    /// From pixels with red, green, blue and alpha.
    pub fn of(b: &[u8]) -> Self {
        let mut h = [[0f32; N]; 3];
        for p in b.as_chunks::<4>().0.iter().filter(|p| p[3] > 0) {
            for c in 0..3 {
                h[c][p[c] as usize] += 1.0;
            }
        }
        let inner = [0, 1, 2].map(|c| soften(&h[c][1..N - 1]));
        let top = inner.iter().flatten().fold(1.0, |a: f32, b| a.max(*b));
        // Small amounts stay visible next to one high peak.
        let height = |v: f32| (v / top).clamp(0.0, 1.0).powf(0.7);
        let rows: Vec<[f32; 3]> = (0..N - 2)
            .map(|i| [0, 1, 2].map(|c| height(inner[c][i])))
            .collect();
        let whole: Vec<f32> = (0..N - 2)
            .map(|i| (0..3).map(|c| inner[c][i]).sum())
            .collect();
        let most = whole.iter().fold(1.0, |a: f32, b| a.max(*b));
        Self {
            rows,
            ends: [0, N - 1].map(|i| [0, 1, 2].map(|c| height(h[c][i]))),
            sum: whole.iter().map(|v| (v / most).powf(0.6)).collect(),
        }
    }
    /// All three colours. Where two of them overlap, the colours mix, and all three give grey.
    pub fn draw(&self, q: &Painter, r: Rect, dark: bool) {
        let mix = |on: [bool; 3]| {
            if on == [true; 3] {
                return Color32::from_gray(150);
            }
            let f = |c: usize| match (dark, on[c]) {
                (true, true) => [190u8, 160, 200][c],
                (true, false) => 45,
                (false, true) => 235,
                (false, false) => [120u8, 130, 110][c],
            };
            Color32::from_rgb(f(0), f(1), f(2))
        };
        let high = r.height() - 4.0;
        let y = |v: f32| r.bottom() - v * high;
        let x = |i: usize| r.left() + i as f32 * r.width() / (self.rows.len() - 1) as f32;
        let mut m = Mesh::default();
        let mut quad = |x: [f32; 2], top: [f32; 2], low: [f32; 2], c: Color32| {
            let n = m.vertices.len() as u32;
            for (i, h) in [(0, top[0]), (1, top[1]), (1, low[1]), (0, low[0])] {
                m.colored_vertex(pos2(x[i], h), c);
            }
            m.add_triangle(n, n + 1, n + 2);
            m.add_triangle(n, n + 2, n + 3);
        };
        let mut column = |xs: [f32; 2], a: &[f32; 3], b: &[f32; 3]| {
            let mut order = [0, 1, 2];
            order.sort_by(|i, j| (a[*j] + b[*j]).total_cmp(&(a[*i] + b[*i])));
            let mut on = [false; 3];
            for k in 0..3 {
                on[order[k]] = true;
                let top = [y(a[order[k]]), y(b[order[k]])];
                let low = match order.get(k + 1) {
                    Some(n) => [y(a[*n]), y(b[*n])],
                    None => [r.bottom(); 2],
                };
                quad(xs, top, low, mix(on));
            }
        };
        for (i, w) in self.rows.windows(2).enumerate() {
            column([x(i), x(i + 1)], &w[0], &w[1]);
        }
        q.add(m);
        // A thin line on each curve, which also makes its edge smooth.
        for c in 0..3 {
            let mut on = [false; 3];
            on[c] = true;
            let line = (0..self.rows.len()).map(|i| pos2(x(i), y(self.rows[i][c])));
            let ink = mix(on).gamma_multiply(0.9);
            q.add(Shape::line(line.collect(), Stroke::new(1.2, ink)));
        }
        // Clipped pixels: a narrow bar at the edge.
        let mut m = Mesh::default();
        for (e, x) in self.ends.iter().zip([r.left(), r.right() - 2.5]) {
            let mut order = [0, 1, 2];
            order.sort_by(|i, j| e[*j].total_cmp(&e[*i]));
            let mut on = [false; 3];
            for c in order {
                on[c] = true;
                let b = Rect::from_min_max(pos2(x, y(e[c])), pos2(x + 2.5, r.bottom()));
                m.add_colored_rect(b, mix(on));
            }
        }
        q.add(m);
    }
    /// One quiet shape for the background of the tone curve.
    pub fn draw_sum(&self, q: &Painter, r: Rect, p: &Palette) {
        let ink = p.ink.gamma_multiply(0.07);
        let at = |i: usize| {
            pos2(
                r.left() + i as f32 * r.width() / (self.sum.len() - 1) as f32,
                r.bottom() - self.sum[i] * r.height() * 0.75,
            )
        };
        let mut m = Mesh::default();
        for i in 0..self.sum.len() {
            m.colored_vertex(at(i), ink);
            m.colored_vertex(pos2(at(i).x, r.bottom()), ink);
            if i > 0 {
                let n = 2 * i as u32;
                m.add_triangle(n - 2, n - 1, n);
                m.add_triangle(n - 1, n, n + 1);
            }
        }
        q.add(m);
        let line = (0..self.sum.len()).map(at).collect();
        q.add(Shape::line(
            line,
            Stroke::new(1.0, p.ink.gamma_multiply(0.10)),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curves_are_smooth_and_clipping_stays_sharp() {
        // Only each fourth brightness is there, as after a strong edit. A tenth is pure white.
        let mut b = vec![];
        for i in 0..40_000u32 {
            let v = if i % 10 == 0 {
                255
            } else {
                (40 + (i / 7 % 40) * 4) as u8
            };
            b.extend([v, v, v, 255]);
        }
        let h = Hist::of(&b);
        let red: Vec<f32> = h.rows.iter().map(|r| r[0]).collect();
        let middle = &red[70..160];
        let (low, high) = middle
            .iter()
            .fold((1.0f32, 0.0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
        assert!(high - low < 0.08, "{low} to {high}");
        assert!(red.windows(2).all(|w| (w[0] - w[1]).abs() < 0.2));
        assert_eq!((h.ends[1][0], h.ends[0][0]), (1.0, 0.0));
        // The white pixels do not leak into the curve.
        assert!(red[250] < 0.01);
    }
}
