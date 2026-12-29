//! Removes painted objects by filling the area with matching texture from the same photo.
//! No AI model and no network: it is a patch search (PatchMatch with multi-scale voting).
//!
//! `solve` finds where each pixel should come from, on the half-size photo. `apply` then copies
//! real pixels at any size, so the preview and the full-size export show the same result.
use half::f16;
use photo_ai::Task;
use photo_core::{EditState, Param, params::Removal};
use photo_decode::{LinearImage, Quality};
use rayon::prelude::*;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// Takes objects out of a photo. For a full-size photo, `half` loads the half-size one, so that both
/// sizes get the same fill. Plans are kept in memory, so the second size and later edits are quick.
pub fn remove_all(
    img: &mut LinearImage,
    path: &Path,
    list: &[Removal],
    half: Option<&dyn Fn() -> anyhow::Result<LinearImage>>,
) -> anyhow::Result<()> {
    static KNOWN: Mutex<Vec<(u64, Option<Arc<Content>>)>> = Mutex::new(vec![]);
    let keys: Vec<u64> = (1..=list.len()).map(|n| key(path, &list[..n])).collect();
    let find = |k: u64| {
        KNOWN
            .lock()
            .unwrap()
            .iter()
            .find(|v| v.0 == k)
            .map(|v| v.1.clone())
    };
    if let (Some(half), true) = (half, keys.iter().any(|k| find(*k).is_none())) {
        let mut small = half()?;
        remove_all(&mut small, path, list, None)?;
    }
    for (r, k) in list.iter().zip(keys) {
        let plan = find(k).unwrap_or_else(|| {
            let f = plan(img, r).map(Arc::new);
            let mut g = KNOWN.lock().unwrap();
            // One photo can have 40. Each plan can take a few MB.
            if g.len() > 80 {
                g.drain(..40);
            }
            g.push((k, f.clone()));
            f
        });
        match plan.as_deref() {
            Some(Content::Texture(f)) => apply(img, f),
            Some(Content::New(p)) => p.apply(img),
            None => {}
        }
    }
    Ok(())
}
enum Content {
    Texture(Fill),
    New(photo_ai::Patch),
}
fn plan(img: &LinearImage, r: &Removal) -> Option<Content> {
    if r.ai
        && let Ok(p) = photo_ai::model().and_then(|m| m.patch(img, &r.dabs, 2.5))
    {
        return Some(Content::New(p));
    }
    // Without the model, an area still gets filled.
    solve(img, &r.dabs, r.seed, r.source).map(Content::Texture)
}
/// The edits that change the photo itself, before all adjustments: AI noise reduction and removed objects.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Base {
    pub gone: Vec<Removal>,
    /// Strength of the AI noise reduction, 0 to 1.
    pub noise: f32,
}
impl Base {
    pub fn of(e: &EditState) -> Self {
        let e = e.effective();
        Self {
            noise: e.get(Param::AiNoise) / 100.0,
            gone: e.removals,
        }
    }
    /// One number for these edits. 0 if there are none.
    pub fn signature(&self) -> u64 {
        let model = if self.noise > 0.0 {
            models(&[Task::RawNoise, Task::PhotoNoise])
        } else {
            0
        };
        model
            ^ signature(&self.gone)
            ^ ((self.noise * 100.0).round() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
    }
    /// `load` gives the photo at half or full size. The result has all edits of this base.
    /// If the noise reduction fails, the second value says why, and the photo keeps its noise.
    pub fn load(
        &self,
        path: &Path,
        quality: Quality,
    ) -> anyhow::Result<(LinearImage, Option<anyhow::Error>)> {
        let failed = std::cell::Cell::new(None);
        let get = |q| {
            let mut img = decoded(path, q, *self != Self::default())?;
            if let Err(e) = photo_ai::reduce_noise(path, &mut img, self.noise) {
                failed.set(Some(e));
            }
            anyhow::Ok(img)
        };
        let mut img = get(quality)?;
        // Content for removed objects comes from the photo as it looks now.
        let name = if self.noise > 0.0 {
            path.join("clean")
        } else {
            path.into()
        };
        let half = || get(Quality::Half);
        let half: Option<&dyn Fn() -> _> = if quality == Quality::Full {
            Some(&half)
        } else {
            None
        };
        remove_all(&mut img, &name, &self.gone, half)?;
        Ok((img, failed.take()))
    }
}
/// The last photo without edits, at half size.
static PLAIN: Mutex<Option<(PathBuf, LinearImage)>> = Mutex::new(None);
/// Reads a photo. With `keep`, the half size stays in memory, because its edits often change again.
fn decoded(path: &Path, q: Quality, keep: bool) -> anyhow::Result<LinearImage> {
    if q != Quality::Half || !keep {
        return photo_decode::load(path, q);
    }
    let copy = |i: &LinearImage| {
        let mut pixels = vec![[f16::ZERO; 4]; i.pixels.len()];
        let parts = pixels
            .par_chunks_mut(1 << 16)
            .zip(i.pixels.par_chunks(1 << 16));
        parts.for_each(|(a, b)| a.copy_from_slice(b));
        LinearImage {
            width: i.width,
            height: i.height,
            pixels,
            base_curve: i.base_curve.clone(),
        }
    };
    if let Some((p, i)) = &*PLAIN.lock().unwrap_or_else(|e| e.into_inner())
        && p == path
    {
        return Ok(copy(i));
    }
    let img = photo_decode::load(path, q)?;
    *PLAIN.lock().unwrap_or_else(|e| e.into_inner()) = Some((path.into(), copy(&img)));
    Ok(img)
}
/// Gives back the memory of the last photo.
pub fn release() {
    if let Ok(mut p) = PLAIN.try_lock() {
        p.take();
    }
}
/// One number for a list of removals. 0 for an empty list.
pub fn signature(list: &[Removal]) -> u64 {
    if list.is_empty() {
        0
    } else {
        key(Path::new(""), list)
    }
}
/// One number for the models that do these jobs, so that another model gives a new picture.
fn models(tasks: &[Task]) -> u64 {
    let mut h = DefaultHasher::new();
    for t in tasks {
        photo_ai::models::chosen(*t).map(|m| m.id).hash(&mut h);
    }
    h.finish()
}
fn key(path: &Path, list: &[Removal]) -> u64 {
    let mut h = DefaultHasher::new();
    path.hash(&mut h);
    if list.iter().any(|r| r.ai) {
        models(&[Task::Remove]).hash(&mut h);
    }
    for r in list {
        (r.seed, r.ai).hash(&mut h);
        r.source.map(|s| s.map(f32::to_bits)).hash(&mut h);
        r.dabs.iter().for_each(|d| d.map(f32::to_bits).hash(&mut h));
        r.dabs.len().hash(&mut h);
    }
    h.finish() | 1
}

type Rgb = [f32; 3];
const R: i32 = 3; // Patches are 7 x 7 pixels.
const MAX_HOLE: usize = 45_000;
const MAX_AREA: usize = 1_400_000;

/// Where the pixels of one removed area come from.
#[derive(Clone, Debug)]
pub struct Fill {
    /// Size of the whole photo on the grid of this fill.
    grid: [f32; 2],
    at: [i32; 2],
    w: usize,
    h: usize,
    /// 1 inside the area, fading to 0 just outside it.
    alpha: Vec<f32>,
    /// Source minus target, in grid pixels.
    offset: Vec<[i16; 2]>,
    /// Slow colour change that makes the copied texture fit its new place.
    tone: Vec<Rgb>,
}

/// Plans the removal. `dabs` are x, y and radius: 0..1 of the width, height and height.
/// Returns `None` if the area is empty, or if too little of the photo is left to copy from.
/// Each `seed` gives a different picture. With `source` (x and y, 0..1), it only copies from around that place.
pub fn solve(
    img: &LinearImage,
    dabs: &[[f32; 3]],
    seed: u32,
    source: Option<[f32; 2]>,
) -> Option<Fill> {
    let (iw, ih) = (img.width, img.height);
    if dabs.is_empty() || iw < 32 || ih < 32 {
        return None;
    }
    let mut f = 1;
    loop {
        let (gw, gh) = (iw / f, ih / f);
        let (at, w, h) = region(dabs, source, gw, gh);
        let hole = raster(dabs, gw, gh, at, w, h);
        let n = hole.iter().filter(|v| **v).count();
        if n == 0 {
            return None;
        }
        if (n > MAX_HOLE || w * h > MAX_AREA) && f < 12 {
            f += 1;
            continue;
        }
        let px = shrink(img, f, at, w, h);
        let only = source.map(|s| {
            let (gw, gh) = (gw as f32, gh as f32);
            [
                s[0] * gw - at[0] as f32,
                s[1] * gh - at[1] as f32,
                reach(dabs, gw, gh),
            ]
        });
        return synthesise(px, hole, w, h, seed, only).map(|(alpha, offset, tone)| Fill {
            grid: [gw as f32, gh as f32],
            at: at.map(|v| v as i32),
            w,
            h,
            alpha,
            offset,
            tone,
        });
    }
}
/// The painted area with enough of its surroundings to copy from.
fn region(
    dabs: &[[f32; 3]],
    source: Option<[f32; 2]>,
    gw: usize,
    gh: usize,
) -> ([usize; 2], usize, usize) {
    let (gwf, ghf) = (gw as f32, gh as f32);
    let (mut a, mut b) = ([f32::MAX; 2], [f32::MIN; 2]);
    for [x, y, r] in dabs {
        for (k, v) in [x * gwf, y * ghf].into_iter().enumerate() {
            a[k] = a[k].min(v - r * ghf);
            b[k] = b[k].max(v + r * ghf);
        }
    }
    let m = ((b[0] - a[0]).min(b[1] - a[1]) * 1.6 + (b[0] - a[0]).max(b[1] - a[1]) * 0.35)
        .max(ghf * 0.06);
    let m = if let Some(s) = source {
        let r = reach(dabs, gwf, ghf);
        for (k, v) in [s[0] * gwf, s[1] * ghf].into_iter().enumerate() {
            a[k] = a[k].min(v - r);
            b[k] = b[k].max(v + r);
        }
        ghf * 0.02
    } else {
        m
    };
    let lo = [a[0] - m, a[1] - m].map(|v| v.max(0.0) as usize);
    let hi = [(b[0] + m).min(gwf) as usize, (b[1] + m).min(ghf) as usize];
    let lo = [lo[0].min(gw - 16), lo[1].min(gh - 16)];
    (
        lo,
        hi[0].max(lo[0] + 16) - lo[0],
        hi[1].max(lo[1] + 16) - lo[1],
    )
}
/// How far around the chosen source to look: more than half the size of the painted area.
fn reach(dabs: &[[f32; 3]], gw: f32, gh: f32) -> f32 {
    let size = |v: &dyn Fn(&[f32; 3]) -> (f32, f32)| {
        let hi = dabs
            .iter()
            .map(|d| v(d).0 + v(d).1)
            .fold(f32::MIN, f32::max);
        hi - dabs
            .iter()
            .map(|d| v(d).0 - v(d).1)
            .fold(f32::MAX, f32::min)
    };
    let (w, h) = (
        size(&|d| (d[0] * gw, d[2] * gh)),
        size(&|d| (d[1] * gh, d[2] * gh)),
    );
    (w.min(h) * 0.8).max(w.max(h) * 0.35).max(gh * 0.02)
}
fn raster(
    dabs: &[[f32; 3]],
    gw: usize,
    gh: usize,
    at: [usize; 2],
    w: usize,
    h: usize,
) -> Vec<bool> {
    let mut m = vec![false; w * h];
    for [x, y, r] in dabs {
        let (cx, cy) = (x * gw as f32 - at[0] as f32, y * gh as f32 - at[1] as f32);
        let r = r * gh as f32 + 1.0;
        for j in (cy - r).max(0.0) as usize..((cy + r + 1.0).max(0.0) as usize).min(h) {
            for i in (cx - r).max(0.0) as usize..((cx + r + 1.0).max(0.0) as usize).min(w) {
                if (i as f32 + 0.5 - cx).hypot(j as f32 + 0.5 - cy) <= r {
                    m[j * w + i] = true;
                }
            }
        }
    }
    m
}
/// Averages f x f pixels. Values are square roots of light, which is close to how the eye sees them.
fn shrink(img: &LinearImage, f: usize, at: [usize; 2], w: usize, h: usize) -> Vec<Rgb> {
    let mut out = vec![[0.0; 3]; w * h];
    out.par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, o) in row.iter_mut().enumerate() {
                let mut s = [0.0; 3];
                for j in 0..f {
                    for i in 0..f {
                        let p = img.pixels[((at[1] + y) * f + j) * img.width + (at[0] + x) * f + i];
                        for c in 0..3 {
                            s[c] += p[c].to_f32();
                        }
                    }
                }
                *o = s.map(|v| (v / (f * f) as f32).max(0.0).sqrt());
            }
        });
    out
}

struct Level {
    w: usize,
    h: usize,
    px: Vec<Rgb>,
    hole: Vec<bool>,
}
fn smaller(l: &Level) -> Level {
    let (w, h) = (l.w / 2, l.h / 2);
    let mut n = Level {
        w,
        h,
        px: vec![[0.0; 3]; w * h],
        hole: vec![false; w * h],
    };
    for y in 0..h {
        for x in 0..w {
            let (mut s, mut k) = ([0.0; 3], 0.0);
            for i in [0, 1, l.w, l.w + 1].map(|d| y * 2 * l.w + x * 2 + d) {
                if !l.hole[i] {
                    (0..3).for_each(|c| s[c] += l.px[i][c]);
                    k += 1.0;
                }
            }
            n.hole[y * w + x] = k < 4.0;
            n.px[y * w + x] = s.map(|v| if k > 0.0 { v / k } else { 0.0 });
        }
    }
    n
}
fn grow(m: &[bool], w: usize, h: usize, r: usize) -> Vec<bool> {
    let pass = |m: &[bool], n: usize, step: usize, line: usize, lines: usize, next: usize| {
        let mut o = vec![false; m.len()];
        for l in 0..lines {
            for i in 0..n {
                if m[l * next + i * step] {
                    for j in i.saturating_sub(r)..(i + r + 1).min(n) {
                        o[l * next + j * step] = true;
                    }
                }
            }
        }
        let _ = line;
        o
    };
    let a = pass(m, w, 1, w, h, w);
    pass(&a, h, w, h, w, 1)
}
/// Repeatable random numbers, so that every run gives the same picture.
fn random(mut v: u64) -> u64 {
    v = v.wrapping_add(0x9E37_79B9_7F4A_7C15);
    v = (v ^ (v >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    v ^ (v >> 31)
}

type Plan = (Vec<f32>, Vec<[i16; 2]>, Vec<Rgb>);
fn synthesise(
    px: Vec<Rgb>,
    hole: Vec<bool>,
    w: usize,
    h: usize,
    seed: u32,
    only: Option<[f32; 3]>,
) -> Option<Plan> {
    let seed64 = (seed as u64) << 50;
    let mut levels = vec![Level { w, h, px, hole }];
    // Go down until the area is only a few pixels thick.
    while levels.len() < 8 {
        let l = levels.last().unwrap();
        let inner = {
            let out: Vec<bool> = l.hole.iter().map(|v| !v).collect();
            grow(&out, l.w, l.h, 4)
        };
        if inner.iter().all(|v| *v) || l.w.min(l.h) < 40 {
            break;
        }
        let n = smaller(l);
        levels.push(n);
    }
    let mut map: Vec<[i32; 2]> = vec![];
    let mut above = 0;
    for (depth, l) in levels.iter_mut().enumerate().rev() {
        let (w, h) = (l.w as i32, l.h as i32);
        // Patches may be copied from places where no pixel is painted.
        let near = grow(&l.hole, l.w, l.h, R as usize);
        let ok = |x: i32, y: i32| {
            x >= R && y >= R && x < w - R && y < h - R && !near[(y * w + x) as usize]
        };
        let k = 1.0 / (1 << depth) as f32;
        let ok = |x: i32, y: i32| {
            let chosen =
                |o: [f32; 3]| (x as f32 - o[0] * k).hypot(y as f32 - o[1] * k) <= o[2] * k + 2.0;
            ok(x, y) && only.is_none_or(chosen)
        };
        let good: Vec<[i32; 2]> = (0..w * h)
            .map(|i| [i % w, i / w])
            .filter(|p| ok(p[0], p[1]))
            .collect();
        if good.len() < 30 {
            return None;
        }
        let targets: Vec<usize> = (0..near.len()).filter(|i| near[*i]).collect();
        let pick = |i: usize, salt: u64| {
            good[(random((i as u64) << 20 ^ salt ^ seed64) % good.len() as u64) as usize]
        };
        let mut now = vec![[-1; 2]; near.len()];
        if map.is_empty() {
            spread(l);
            targets.iter().for_each(|i| now[*i] = pick(*i, 1));
        } else {
            for i in &targets {
                let (x, y) = (*i as i32 % w, *i as i32 / w);
                let at = (y / 2).min(map.len() as i32 / above - 1) * above + (x / 2).min(above - 1);
                let m = map[at as usize];
                let q = [m[0] * 2 + (x & 1), m[1] * 2 + (y & 1)];
                now[*i] = if m[0] >= 0 && ok(q[0], q[1]) {
                    q
                } else {
                    pick(*i, 2)
                };
            }
            vote(l, &near, &now, None);
        }
        let rounds = if depth == 0 { 3 } else { 5 };
        let mut cost = vec![0.0; near.len()];
        for round in 0..rounds {
            // Compare patches with the picture so far.
            let found: Vec<f32> = targets
                .par_iter()
                .map(|i| distance(l, *i, now[*i], f32::MAX))
                .collect();
            targets.iter().zip(found).for_each(|(i, c)| cost[*i] = c);
            for step in 0..5u64 {
                let next: Vec<([i32; 2], f32)> = targets
                    .par_iter()
                    .map(|&i| {
                        let (x, y) = (i as i32 % w, i as i32 / w);
                        let (mut best, mut c) = (now[i], cost[i]);
                        // `gain` below 1 asks for a clear win. Above 1 it prefers to continue what a
                        // neighbour copies, which gives large natural pieces, not a repeated pattern.
                        let mut test = |q: [i32; 2], gain: f32| {
                            if q != best && ok(q[0], q[1]) {
                                let d = distance(l, i, q, c * gain);
                                if d < c * gain {
                                    (best, c) = (q, d);
                                }
                            }
                        };
                        let far = [1, 2, 4][step as usize % 3];
                        for (dx, dy) in [(far, 0), (-far, 0), (0, far), (0, -far)] {
                            let (nx, ny) = (x + dx, y + dy);
                            if nx >= 0
                                && ny >= 0
                                && nx < w
                                && ny < h
                                && near[(ny * w + nx) as usize]
                            {
                                let m = now[(ny * w + nx) as usize];
                                test([m[0] - dx, m[1] - dy], if far == 1 { 1.12 } else { 1.0 });
                            }
                        }
                        let (from, mut reach, mut k) = (now[i], w.max(h) / 2, 0u64);
                        while reach >= 1 {
                            let v = random(
                                seed64
                                    ^ (i as u64) << 24
                                    ^ (depth as u64) << 20
                                    ^ (round as u64) << 14
                                    ^ step << 8
                                    ^ k,
                            );
                            let s = 2 * reach as u64 + 1;
                            test(
                                [
                                    from[0] + (v % s) as i32 - reach,
                                    from[1] + ((v >> 32) % s) as i32 - reach,
                                ],
                                0.8,
                            );
                            reach /= 2;
                            k += 1;
                        }
                        (best, c)
                    })
                    .collect();
                for (i, (m, c)) in targets.iter().zip(next) {
                    (now[*i], cost[*i]) = (m, c);
                }
            }
            // Average at first, then let the best patches decide, so that detail stays sharp.
            vote(l, &near, &now, Some((&cost, 1.0 + 2.0 * round as f32)));
        }
        (map, above) = (now, w);
    }
    Some(finish(&levels[0], map))
}
/// First guess for the smallest level: colours spread in from the edge.
fn spread(l: &mut Level) {
    let mut left = l.hole.clone();
    while left.iter().any(|v| *v) {
        let old = left.clone();
        for i in 0..old.len() {
            if !old[i] {
                continue;
            }
            let (x, y) = (i % l.w, i / l.w);
            let (mut s, mut n) = ([0.0; 3], 0.0);
            for (ok, j) in [
                (x > 0, i.wrapping_sub(1)),
                (x + 1 < l.w, i + 1),
                (y > 0, i.wrapping_sub(l.w)),
                (y + 1 < l.h, i + l.w),
            ] {
                if ok && !old[j] {
                    (0..3).for_each(|c| s[c] += l.px[j][c]);
                    n += 1.0;
                }
            }
            if n > 0.0 {
                l.px[i] = s.map(|v| v / n);
                left[i] = false;
            }
        }
        if left == old {
            return;
        }
    }
}
fn distance(l: &Level, i: usize, q: [i32; 2], stop: f32) -> f32 {
    let (w, h) = (l.w as i32, l.h as i32);
    let (x, y) = (i as i32 % w, i as i32 / w);
    let mut d = 0.0;
    for dy in -R..=R {
        if y + dy < 0 || y + dy >= h {
            continue;
        }
        for dx in -R..=R {
            if x + dx < 0 || x + dx >= w {
                continue;
            }
            let a = ((y + dy) * w + x + dx) as usize;
            let (p, s) = (l.px[a], l.px[((q[1] + dy) * w + q[0] + dx) as usize]);
            let v = (p[0] - s[0]).powi(2) + (p[1] - s[1]).powi(2) + (p[2] - s[2]).powi(2);
            // Pixels that are part of the photo count more than pixels that were made up.
            d += if l.hole[a] { v } else { v * 3.0 };
        }
        if d >= stop {
            return d;
        }
    }
    d
}
/// Each painted pixel becomes the average of what all patches around it suggest.
fn vote(l: &mut Level, near: &[bool], map: &[[i32; 2]], cost: Option<(&[f32], f32)>) {
    let (w, h) = (l.w as i32, l.h as i32);
    let scale = cost.map(|(c, _)| {
        let mut v: Vec<f32> = c.iter().zip(near).filter(|v| *v.1).map(|v| *v.0).collect();
        let k = v.len() * 3 / 4;
        *v.select_nth_unstable_by(k, f32::total_cmp).1 + 1e-6
    });
    let list: Vec<usize> = (0..l.hole.len()).filter(|i| l.hole[*i]).collect();
    let new: Vec<Rgb> = list
        .par_iter()
        .map(|&i| {
            let (x, y) = (i as i32 % w, i as i32 / w);
            let (mut s, mut t) = ([0.0; 3], 0.0);
            for dy in -R..=R {
                for dx in -R..=R {
                    let (cx, cy) = (x + dx, y + dy);
                    if cx < 0 || cy < 0 || cx >= w || cy >= h {
                        continue;
                    }
                    let c = (cy * w + cx) as usize;
                    let m = map[c];
                    if m[0] < 0 {
                        continue;
                    }
                    let mut k = (-((dx * dx + dy * dy) as f32) / 9.0).exp();
                    if let (Some((v, sharp)), Some(s)) = (cost, scale) {
                        k *= (-v[c] / s * sharp).exp() + 1e-5;
                    }
                    let p = l.px[((m[1] - dy) * w + m[0] - dx) as usize];
                    (0..3).for_each(|c| s[c] += p[c] * k);
                    t += k;
                }
            }
            if t > 0.0 { s.map(|v| v / t) } else { l.px[i] }
        })
        .collect();
    for (i, p) in list.into_iter().zip(new) {
        l.px[i] = p;
    }
}
fn blur(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut a = v.to_vec();
    for _ in 0..2 {
        for (n, step, lines, next) in [(w, 1, h, w), (h, w, w, 1)] {
            let old = a.clone();
            for l in 0..lines {
                for i in 0..n {
                    let (lo, hi) = (i.saturating_sub(r), (i + r).min(n - 1));
                    let s: f32 = (lo..=hi).map(|j| old[l * next + j * step]).sum();
                    a[l * next + i * step] = s / (hi - lo + 1) as f32;
                }
            }
        }
    }
    a
}
fn finish(l: &Level, map: Vec<[i32; 2]>) -> Plan {
    let (w, h) = (l.w, l.h);
    let ring = grow(&l.hole, w, h, 2);
    let solid: Vec<f32> = ring.iter().map(|v| f32::from(*v)).collect();
    // Fades over about 2 pixels, all of it outside the painted area.
    let soft = blur(&solid, w, h, 1);
    let alpha: Vec<f32> = (0..w * h)
        .map(|i| {
            if l.hole[i] {
                1.0
            } else if ring[i] {
                soft[i]
            } else {
                0.0
            }
        })
        .collect();
    let offset: Vec<[i16; 2]> = (0..w * h)
        .map(|i| {
            if map[i][0] < 0 {
                [0, 0]
            } else {
                [
                    (map[i][0] - (i % w) as i32) as i16,
                    (map[i][1] - (i / w) as i32) as i16,
                ]
            }
        })
        .collect();
    // The voted picture has the right colours, and the copied pixels have the right detail.
    let used: Vec<f32> = alpha.iter().map(|a| f32::from(*a > 0.0)).collect();
    let r = 5;
    let weight = blur(&used, w, h, r);
    let mut tone = vec![[0.0; 3]; w * h];
    for c in 0..3 {
        let d: Vec<f32> = (0..w * h)
            .map(|i| {
                if used[i] > 0.0 && map[i][0] >= 0 {
                    l.px[i][c] - l.px[map[i][1] as usize * w + map[i][0] as usize][c]
                } else {
                    0.0
                }
            })
            .collect();
        let d = blur(&d, w, h, r);
        for i in 0..w * h {
            if used[i] > 0.0 {
                tone[i][c] = (d[i] / weight[i].max(1e-3)).clamp(-0.07, 0.07);
            }
        }
    }
    (alpha, offset, tone)
}

/// Fills the area in a photo of any size.
pub fn apply(img: &mut LinearImage, f: &Fill) {
    let k = [img.width as f32 / f.grid[0], img.height as f32 / f.grid[1]];
    let from = [0, 1].map(|c| ((f.at[c] as f32 * k[c]).floor().max(0.0)) as usize);
    let to = [
        ((f.at[0] as f32 + f.w as f32) * k[0]).ceil() as usize,
        ((f.at[1] as f32 + f.h as f32) * k[1]).ceil() as usize,
    ];
    let to = [to[0].min(img.width), to[1].min(img.height)];
    let (iw, src) = (img.width, &img.pixels);
    let rows: Vec<Vec<(usize, [f16; 4])>> = (from[1]..to[1])
        .into_par_iter()
        .map(|y| {
            let mut out = vec![];
            for x in from[0]..to[0] {
                // Position between the four nearest grid pixels.
                let g = [
                    (x as f32 + 0.5) / k[0] - f.at[0] as f32 - 0.5,
                    (y as f32 + 0.5) / k[1] - f.at[1] as f32 - 0.5,
                ];
                let b = g.map(f32::floor);
                let t = [g[0] - b[0], g[1] - b[1]];
                let (mut a, mut s, mut n) = (0.0, [0.0; 3], 0.0);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let q = [
                        (b[0] as i32 + dx).clamp(0, f.w as i32 - 1),
                        (b[1] as i32 + dy).clamp(0, f.h as i32 - 1),
                    ];
                    let i = q[1] as usize * f.w + q[0] as usize;
                    let m = (if dx == 1 { t[0] } else { 1.0 - t[0] })
                        * (if dy == 1 { t[1] } else { 1.0 - t[1] });
                    a += m * f.alpha[i];
                    let o = f.offset[i];
                    if m == 0.0 || f.alpha[i] == 0.0 || o == [0, 0] {
                        continue;
                    }
                    let sx = (x as i32 + (o[0] as f32 * k[0]).round() as i32)
                        .clamp(0, iw as i32 - 1) as usize;
                    let sy = (y as i32 + (o[1] as f32 * k[1]).round() as i32)
                        .clamp(0, img.height as i32 - 1) as usize;
                    let p = src[sy * iw + sx];
                    for c in 0..3 {
                        s[c] += m * (p[c].to_f32().max(0.0).sqrt() + f.tone[i][c]);
                    }
                    n += m;
                }
                if a <= 0.0 || n <= 0.0 {
                    continue;
                }
                let i = y * iw + x;
                let old = src[i];
                let v = |c: usize| {
                    let new = (s[c] / n).max(0.0);
                    let old = old[c].to_f32().max(0.0).sqrt();
                    f16::from_f32((old + (new - old) * a.min(1.0)).powi(2))
                };
                out.push((i, [v(0), v(1), v(2), f16::ONE]));
            }
            out
        })
        .collect();
    for (i, p) in rows.into_iter().flatten() {
        img.pixels[i] = p;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Diagonal stripes with a dark blob on top. After the fill only stripes must be left.
    fn picture(n: usize, blob: bool) -> LinearImage {
        let pixels = (0..n * n)
            .map(|i| {
                let (x, y) = ((i % n) as f32 / n as f32, (i / n) as f32 / n as f32);
                let v = 0.35 + 0.15 * ((x + y) * 90.0).sin();
                let v = if blob && (x - 0.5).hypot(y - 0.5) < 0.06 {
                    0.01
                } else {
                    v
                };
                [v, v * 0.8, v * 0.5, 1.0].map(f16::from_f32)
            })
            .collect();
        LinearImage {
            width: n,
            height: n,
            pixels,
            base_curve: None,
        }
    }
    fn error(a: &LinearImage, b: &LinearImage) -> f32 {
        let d = |i: usize| (a.pixels[i][0].to_f32() - b.pixels[i][0].to_f32()).abs();
        (0..a.pixels.len()).map(d).fold(0.0, f32::max)
    }
    #[test]
    fn continues_a_pattern_at_both_sizes() {
        let (mut half, mut full) = (picture(300, true), picture(600, true));
        let f = solve(&half, &[[0.5, 0.5, 0.075]], 0, None).unwrap();
        apply(&mut half, &f);
        apply(&mut full, &f);
        assert!(
            error(&half, &picture(300, false)) < 0.12,
            "{}",
            error(&half, &picture(300, false))
        );
        assert!(
            error(&full, &picture(600, false)) < 0.15,
            "{}",
            error(&full, &picture(600, false))
        );
    }
    #[test]
    fn same_result_every_time_and_nothing_changes_outside() {
        let (mut a, mut b) = (picture(200, true), picture(200, true));
        let old = picture(200, true);
        for i in [&mut a, &mut b] {
            let f = solve(i, &[[0.5, 0.5, 0.08]], 3, None).unwrap();
            apply(i, &f);
        }
        assert_eq!(a.pixels, b.pixels);
        assert_eq!(a.pixels[..200 * 60], old.pixels[..200 * 60]);
    }
    #[test]
    fn copies_only_from_the_chosen_place() {
        // Left half light, right half dark. The blob is on the border.
        let mut p = picture(300, false);
        for (i, v) in p.pixels.iter_mut().enumerate() {
            *v = [f16::from_f32(if i % 300 < 150 { 0.6 } else { 0.05 }); 4];
        }
        let f = solve(&p, &[[0.5, 0.5, 0.05]], 0, Some([0.2, 0.5])).unwrap();
        apply(&mut p, &f);
        assert!(p.pixels[150 * 300 + 155][0].to_f32() > 0.3);
    }
    #[test]
    fn both_sizes_get_the_same_fill() {
        let r = Removal {
            dabs: vec![[0.5, 0.5, 0.075]],
            ..Default::default()
        };
        let (mut half, mut full) = (picture(300, true), picture(600, true));
        let load = || Ok(picture(300, true));
        remove_all(&mut full, Path::new("same"), &[r.clone()], Some(&load)).unwrap();
        remove_all(&mut half, Path::new("same"), &[r.clone()], None).unwrap();
        for (x, y) in [(150, 150), (145, 152), (155, 141)] {
            let a = half.pixels[y * 300 + x][0].to_f32();
            let b = full.pixels[y * 2 * 600 + x * 2][0].to_f32();
            assert!((a - b).abs() < 0.06, "{a} {b}");
        }
        assert_ne!(
            signature(&[r.clone()]),
            signature(&[Removal { seed: 1, ..r }])
        );
        assert_eq!(signature(&[]), 0);
    }
    #[test]
    fn refuses_what_it_cannot_do() {
        let p = picture(200, true);
        assert!(solve(&p, &[], 0, None).is_none());
        assert!(solve(&p, &[[0.5, 0.5, 2.0]], 0, None).is_none());
    }
}
