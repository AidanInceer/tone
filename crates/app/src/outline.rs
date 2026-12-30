//! The outline of a brush stroke: one clean line around all its dabs.
use std::collections::HashMap;

/// A dab: x and y in units of the height of the photo, and its radius.
pub type Dab = [f32; 3];
/// The distance to a stroke. It is negative inside. Dabs that follow each other are joined.
fn distance(p: [f32; 2], v: &[Dab]) -> f32 {
    let one = |a: &Dab| (p[0] - a[0]).hypot(p[1] - a[1]) - a[2];
    let mut best = f32::MAX;
    for w in v.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let long = d[0] * d[0] + d[1] * d[1];
        if long.sqrt() > (a[2] + b[2]) * 1.5 {
            best = best.min(one(&a)).min(one(&b));
            continue;
        }
        let t = if long > 0.0 {
            (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let c = [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + (b[2] - a[2]) * t];
        best = best.min(one(&c));
    }
    v.first().map_or(best, |a| best.min(one(a)))
}
/// True if a point is in the stroke.
pub fn holds(p: [f32; 2], v: &[Dab]) -> bool {
    distance(p, v) <= 0.0
}
/// The closed lines around a stroke. A stroke that makes a ring has two.
pub fn outline(v: &[Dab]) -> Vec<Vec<[f32; 2]>> {
    let Some(small) = v.iter().map(|d| d[2]).reduce(f32::min) else {
        return vec![];
    };
    let side = |k: usize, s: f32| {
        let e = v.iter().map(|d| d[k] + s * d[2]);
        if s < 0.0 {
            e.fold(f32::MAX, f32::min)
        } else {
            e.fold(f32::MIN, f32::max)
        }
    };
    let (x0, x1, y0, y1) = (side(0, -1.0), side(0, 1.0), side(1, -1.0), side(1, 1.0));
    // Fine enough for a round end, and never so fine that a long stroke takes long.
    let cell = (small / 5.0).max((x1 - x0).max(y1 - y0) / 150.0).max(1e-5);
    let (nx, ny) = (
        ((x1 - x0) / cell).ceil() as usize + 3,
        ((y1 - y0) / cell).ceil() as usize + 3,
    );
    let at = |i: usize, j: usize| [x0 + (i as f32 - 1.0) * cell, y0 + (j as f32 - 1.0) * cell];
    let grid: Vec<f32> = (0..nx * ny)
        .map(|n| distance(at(n % nx, n / nx), v))
        .collect();
    let g = |i: usize, j: usize| grid[j * nx + i];
    // Marching squares. Each cell joins the points where its sides cross the edge of the stroke. A side has
    // a number of its own, so that the pieces of neighbouring cells find each other.
    let across = |i: usize, j: usize| (j * nx + i) * 2;
    let down = |i: usize, j: usize| (j * nx + i) * 2 + 1;
    let mut points: HashMap<usize, [f32; 2]> = HashMap::new();
    let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let c = [g(i, j), g(i + 1, j), g(i + 1, j + 1), g(i, j + 1)];
            let sides = [
                (across(i, j), 0, 1, at(i, j), at(i + 1, j)),
                (down(i + 1, j), 1, 2, at(i + 1, j), at(i + 1, j + 1)),
                (across(i, j + 1), 2, 3, at(i + 1, j + 1), at(i, j + 1)),
                (down(i, j), 3, 0, at(i, j + 1), at(i, j)),
            ];
            let mut hit: Vec<usize> = vec![];
            for (id, a, b, p, q) in sides {
                if (c[a] < 0.0) != (c[b] < 0.0) {
                    let t = c[a] / (c[a] - c[b]);
                    let m = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
                    points.insert(id, m);
                    hit.push(id);
                }
            }
            for w in hit.chunks_exact(2) {
                next.entry(w[0]).or_default().push(w[1]);
                next.entry(w[1]).or_default().push(w[0]);
            }
        }
    }
    let mut out = vec![];
    let mut starts: Vec<usize> = next.keys().copied().collect();
    starts.sort_unstable();
    for s in starts {
        let mut line = vec![];
        let mut now = s;
        while let Some(to) = next.get_mut(&now).and_then(Vec::pop) {
            if let Some(back) = next.get_mut(&to) {
                back.retain(|b| *b != now);
            }
            line.push(points[&now]);
            now = to;
        }
        if line.len() > 2 {
            line.push(line[0]);
            out.push(line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_line_around_a_stroke() {
        // Thirty dabs in a row become one line, at the right distance everywhere.
        let v: Vec<Dab> = (0..30)
            .map(|i| [0.2 + i as f32 * 0.01, 0.5, 0.03])
            .collect();
        let o = outline(&v);
        assert_eq!(o.len(), 1);
        assert!(o[0].len() > 30);
        for p in &o[0] {
            assert!(distance(*p, &v).abs() < 0.0015, "{p:?}");
        }
        // Two places far apart are two lines, and a single dab is a circle.
        assert_eq!(outline(&[[0.2, 0.2, 0.05], [0.8, 0.8, 0.05]]).len(), 2);
        assert_eq!(outline(&[[0.2, 0.2, 0.05]]).len(), 1);
        assert!(outline(&[]).is_empty());
        assert!(holds([0.3, 0.52], &v) && !holds([0.3, 0.54], &v));
        // A ring has a line outside and one inside.
        let ring: Vec<Dab> = (0..=40)
            .map(|i| {
                let a = i as f32 / 40.0 * std::f32::consts::TAU;
                [0.5 + 0.2 * a.cos(), 0.5 + 0.2 * a.sin(), 0.03]
            })
            .collect();
        assert_eq!(outline(&ring).len(), 2);
    }
}
