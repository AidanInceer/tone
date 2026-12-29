//! Finds how much a photo leans, from the long straight lines in it.
//! First it collects line segments: connected edge pixels that run in the same direction. Then it looks for
//! the turn that makes most of the long ones level or upright.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Straight {
    /// Turn of the photo in degrees, as the Angle slider.
    pub angle: f32,
    /// Correction of falling lines, as the Vertical slider.
    pub vertical: f32,
}
/// A straight line in the photo. Lengths and places are in units of the height, y up, 0 in the middle.
struct Segment {
    x: f32,
    length: f32,
    /// Degrees that the photo must turn to make this line level or upright.
    turn: f32,
    upright: bool,
}
/// Lines that lean more than this were not meant to be level.
const MOST: f32 = 12.0;
/// Lines shorter than this part of the height say little.
const SHORT: f32 = 0.035;

fn segments(rgba: &[u8], w: usize, h: usize) -> Vec<Segment> {
    let g: Vec<f32> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| 0.3 * p[0] as f32 + 0.6 * p[1] as f32 + 0.1 * p[2] as f32)
        .collect();
    let at = |x: usize, y: usize| g[y * w + x];
    let mut size = vec![0.0f32; w * h];
    let mut dir = vec![0.0f32; w * h];
    // Skip the border: the edge of the photo itself is always straight.
    let edge = 6;
    for y in edge..h.saturating_sub(edge) {
        for x in edge..w.saturating_sub(edge) {
            let gx = (at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1))
                - (at(x - 1, y - 1) + 2.0 * at(x - 1, y) + at(x - 1, y + 1));
            let gy = (at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1))
                - (at(x - 1, y - 1) + 2.0 * at(x, y - 1) + at(x + 1, y - 1));
            size[y * w + x] = gx.hypot(gy);
            dir[y * w + x] = gy.atan2(gx);
        }
    }
    // Clear edges in this photo. A dark photo has weaker ones.
    let mut all: Vec<f32> = size
        .iter()
        .copied()
        .step_by(7)
        .filter(|s| *s > 0.0)
        .collect();
    if all.is_empty() {
        return vec![];
    }
    all.sort_by(f32::total_cmp);
    let limit = all[all.len() * 80 / 100].clamp(24.0, 110.0);
    let mut used: Vec<bool> = size.iter().map(|s| *s < limit).collect();
    let mut order: Vec<u32> = (0..(w * h) as u32).filter(|i| !used[*i as usize]).collect();
    order.sort_unstable_by(|a, b| size[*b as usize].total_cmp(&size[*a as usize]));
    let gap = |a: f32, b: f32| {
        let d = (a - b).abs() % std::f32::consts::TAU;
        d.min(std::f32::consts::TAU - d)
    };
    let mut out = vec![];
    let mut region = vec![];
    for start in order {
        if used[start as usize] {
            continue;
        }
        region.clear();
        region.push(start);
        used[start as usize] = true;
        let (mut sx, mut sy) = (dir[start as usize].cos(), dir[start as usize].sin());
        let mut i = 0;
        while i < region.len() {
            let c = region[i] as usize;
            i += 1;
            let mean = sy.atan2(sx);
            for (dx, dy) in [
                (-1i32, -1i32),
                (0, -1),
                (1, -1),
                (-1, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ] {
                let n = (c as i32 + dy * w as i32 + dx) as usize;
                if n < used.len() && !used[n] && gap(dir[n], mean) < 0.40 {
                    used[n] = true;
                    region.push(n as u32);
                    sx += dir[n].cos();
                    sy += dir[n].sin();
                }
            }
        }
        if region.len() < 24 {
            continue;
        }
        // The best line through the region.
        let n: f32 = region.iter().map(|i| size[*i as usize]).sum();
        let point = |i: u32| {
            (
                (i as usize % w) as f32,
                (i as usize / w) as f32,
                size[i as usize] / n,
            )
        };
        let (mx, my) = region.iter().fold((0.0, 0.0), |m, i| {
            let (x, y, k) = point(*i);
            (m.0 + x * k, m.1 + y * k)
        });
        let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
        for i in &region {
            let (x, y, k) = point(*i);
            let (x, y) = (x - mx, y - my);
            xx += x * x * k;
            xy += x * y * k;
            yy += y * y * k;
        }
        let a = 0.5 * (2.0 * xy).atan2(xx - yy);
        let (s, c) = a.sin_cos();
        let (mut lo, mut hi, mut wide) = (0.0f32, 0.0f32, 0.0f32);
        for i in &region {
            let (x, y, k) = point(*i);
            let (x, y) = (x - mx, y - my);
            let along = c * x + s * y;
            (lo, hi) = (lo.min(along), hi.max(along));
            wide += (c * y - s * x).powi(2) * k;
        }
        let long = hi - lo;
        // Straight things are long and thin. A curve or a patch of texture is not.
        if long < SHORT * h as f32 || wide.sqrt() > 1.6 + long * 0.004 {
            continue;
        }
        // On the screen y goes down, so the sign of the angle changes.
        let lean = -a.to_degrees();
        let lean = if lean > 90.0 {
            lean - 180.0
        } else if lean <= -90.0 {
            lean + 180.0
        } else {
            lean
        };
        let upright = lean.abs() > 45.0;
        let turn = if upright {
            lean.signum() * 90.0 - lean
        } else {
            -lean
        };
        if turn.abs() < MOST + 14.0 {
            out.push(Segment {
                x: (mx + 0.5 - w as f32 / 2.0) / h as f32,
                length: (long / h as f32).min(0.8),
                turn,
                upright,
            });
        }
    }
    out
}
/// `rgba` is the photo without rotation and perspective. With `upright`, falling lines are corrected too.
/// Returns `None` if the photo has no clear straight lines.
pub fn straighten(rgba: &[u8], w: usize, h: usize, upright: bool) -> Option<Straight> {
    let mut all = segments(rgba, w, h);
    all.sort_by(|a, b| b.length.total_cmp(&a.length));
    all.truncate(500);
    // Uprights that fall to the middle turn by an amount that grows with x. `fall` is that amount.
    // It is always looked for, so that a building seen from below does not count as leaning.
    let fit = |angle: f32, fall: f32| -> (f32, f32, f32) {
        let mut sum = [0.0f32; 2];
        for s in &all {
            let turn = if s.upright {
                s.turn + (fall * s.x).to_degrees()
            } else {
                s.turn
            };
            let d = (turn - angle) / 0.45;
            if d.abs() < 3.0 {
                sum[usize::from(s.upright)] += s.length * (-0.5 * d * d).exp();
            }
        }
        // Small turns are far more common than large ones.
        let usual = (-0.5 * (angle / 6.0).powi(2) - 0.5 * (fall / 0.30).powi(2)).exp();
        ((sum[0] + sum[1]) * usual, sum[0], sum[1])
    };
    let mut best = ((0.0, 0.0, 0.0), 0.0f32, 0.0f32);
    for i in -(MOST as i32 * 5)..=(MOST as i32 * 5) {
        for k in -20..=20 {
            let (angle, fall) = (i as f32 / 5.0, k as f32 * 0.03);
            let f = fit(angle, fall);
            if f.0 > best.0.0 {
                best = (f, angle, fall);
            }
        }
    }
    let (_, a0, f0) = best;
    for i in -6..=6 {
        for k in -4..=4 {
            let (angle, fall) = (a0 + i as f32 * 0.05, f0 + k as f32 * 0.008);
            let f = fit(angle, fall);
            if f.0 > best.0.0 {
                best = (f, angle, fall);
            }
        }
    }
    let ((_, level, up), angle, fall) = best;
    // How much of all lines agrees. Grass and branches point everywhere.
    let total: f32 = all
        .iter()
        .filter(|s| s.turn.abs() < MOST)
        .map(|s| s.length)
        .sum();
    let agree = (level + up) / total.max(1e-3);
    // A large turn needs more proof than a small one.
    let need = 0.45 + angle.abs() * 0.1;
    if level + up < need || agree < 0.26 || angle.abs() > MOST - 1.0 {
        return None;
    }
    // Falling lines need several uprights on both sides to be sure.
    let near =
        |s: &&Segment| s.upright && ((s.turn + (fall * s.x).to_degrees()) - angle).abs() < 1.0;
    let side = |left: bool| -> f32 {
        let on = all.iter().filter(near).filter(|s| (s.x < 0.0) == left);
        on.map(|s| s.length).sum()
    };
    let sure = up > 0.8 && side(true) > 0.25 && side(false) > 0.25;
    let vertical = if upright && sure && fall.abs() > 0.02 {
        (fall / 0.6 * 100.0).round().clamp(-100.0, 100.0)
    } else {
        0.0
    };
    Some(Straight {
        angle: (angle * 10.0).round() / 10.0,
        vertical,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Buildings with windows, turned and tilted by known amounts.
    fn town(angle: f32, vertical: f32) -> Vec<u8> {
        let (w, h) = (900usize, 600usize);
        let (s, c) = angle.to_radians().sin_cos();
        let k = vertical / 100.0 * 0.6;
        let shade = |x: f32, y: f32| {
            let cell = |v: f32, n: f32| ((v * n).rem_euclid(1.0) - 0.5).abs() < 0.24;
            let house = (x * 2.3).floor() as i32 % 2 == 0;
            let top = if house { 0.22 } else { 0.05 };
            if y > top {
                225
            } else if cell(x, 5.0) && cell(y, 4.0) {
                40
            } else {
                140
            }
        };
        let mut out = vec![];
        for i in 0..w * h {
            // Nine samples for each pixel, so that edges are soft as in a photo.
            let mut sum = 0;
            for q in 0..9 {
                let (dx, dy) = ((q % 3) as f32 / 3.0, (q / 3) as f32 / 3.0);
                let x = ((i % w) as f32 + dx) / h as f32 - 0.75;
                let y = 0.5 - ((i / w) as f32 + dy) / h as f32;
                let y1 = y / (1.0 - k * y);
                let x1 = x * (1.0 + k * y1);
                sum += shade(c * x1 - s * y1, s * x1 + c * y1) as u32;
            }
            let v = (sum / 9) as u8;
            out.extend([v, v, v, 255]);
        }
        out
    }
    #[test]
    fn finds_known_angles() {
        for a in [-7.3, -1.2, 0.0, 0.8, 5.5] {
            let r = straighten(&town(a, 0.0), 900, 600, false).unwrap();
            assert!((r.angle - a).abs() < 0.25, "{a}: {r:?}");
        }
    }
    #[test]
    fn finds_falling_lines() {
        for (a, v) in [(0.0, 30.0), (2.0, -24.0), (-3.0, 40.0)] {
            let r = straighten(&town(a, v), 900, 600, true).unwrap();
            assert!(
                (r.angle - a).abs() < 0.4 && (r.vertical - v).abs() < 7.0,
                "{a} {v}: {r:?}"
            );
        }
    }
    #[test]
    fn says_nothing_without_lines() {
        let noise: Vec<u8> = (0..900 * 600u32)
            .flat_map(|i| {
                let mut h = i.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
                h = (h ^ (h >> 16)).wrapping_mul(0x85eb_ca6b);
                let v = ((h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35) >> 24) as u8;
                [v, v, v, 255]
            })
            .collect();
        assert_eq!(straighten(&noise, 900, 600, false), None);
        assert_eq!(straighten(&vec![128; 900 * 600 * 4], 900, 600, true), None);
    }
}
