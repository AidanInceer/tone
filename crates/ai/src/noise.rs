//! Noise reduction with a model. The photo goes through it in tiles that overlap.
use crate::{
    FASTEST,
    models::{self, Input, Model, noise_in},
    start,
};
use anyhow::{Result, anyhow};
use half::f16;
use ort::{session::Session, value::Tensor};
use photo_decode::{LinearImage, Mosaic};
use rayon::prelude::*;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::sync_channel,
    },
    thread,
    time::{Duration, Instant},
};

/// Neighbouring tiles share at least twice this many pixels, because a model sees less near its edge.
const EDGE: usize = 40;
/// Tiles start this far outside the photo.
const OUT: usize = 16;
/// Neighbouring tiles blend over this distance on both sides of their border.
const BLEND: usize = 16;
/// Where one tile lies along one side of the photo.
#[derive(Clone, Copy, Debug)]
struct Span {
    /** The first pixel. It can be outside the photo. */
    start: isize,
    /** The borders to the tiles before and after it. */
    from: f32,
    to: f32,
}
impl Span {
    /// How much the tile counts at a place: 1 inside its borders, with a slope across them.
    fn weight(&self, at: f32, blend: f32) -> f32 {
        let a = (at - self.from) / (2.0 * blend) + 0.5;
        let b = (self.to - at) / (2.0 * blend) + 0.5;
        a.clamp(0.0, 1.0) * b.clamp(0.0, 1.0)
    }
}
/// The fewest tiles that cover `len` pixels, spread evenly.
fn spans(len: usize, tile: usize) -> Vec<Span> {
    let all = len + 2 * OUT;
    let n = if all <= tile {
        1
    } else {
        (all - 2 * EDGE).div_ceil(tile - 2 * EDGE)
    };
    let start = |i: usize| -> isize {
        let free = all.saturating_sub(tile);
        (free * i / (n - 1).max(1)) as isize - OUT as isize
    };
    // The border lies in the middle of what two tiles share.
    let border = |i: usize| (start(i) as f32 + start(i - 1) as f32 + tile as f32) / 2.0;
    (0..n)
        .map(|i| Span {
            start: start(i),
            from: if i == 0 { -1e9 } else { border(i) },
            to: if i + 1 == n { 1e9 } else { border(i + 1) },
        })
        .collect()
}
pub struct Denoiser {
    session: Mutex<Session>,
    /** Width and height of a tile. The model file fixes it. */
    tile: usize,
}
/// Joins the tiles. It keeps only the rows that can still change, so that memory stays small.
struct Blend {
    /** Size of the picture. */
    w: usize,
    h: usize,
    /** Size of a tile. */
    n: usize,
    scale: usize,
    /** The rows from `top` on: the sum of all tiles at a place, and of their weights. */
    rows: Vec<[f32; 4]>,
    top: usize,
    out: Vec<[f16; 3]>,
}
impl Blend {
    fn new(w: usize, h: usize, n: usize, scale: usize) -> Self {
        Self {
            w,
            h,
            n,
            scale,
            rows: vec![[0.0; 4]; w * n],
            top: 0,
            out: Vec::with_capacity(w * h),
        }
    }
    /// Adds a tile. Tiles come line by line.
    fn add(&mut self, x: Span, y: Span, v: &[f32], gain: f32) {
        let k = self.scale;
        let (x0, y0) = (x.start * k as isize, y.start * k as isize);
        // All rows above this line of tiles are final.
        self.move_to(y0.max(0) as usize);
        let (n, w, top) = (self.n, self.w, self.top);
        let weight = |s: Span, at: usize| s.weight((at as f32 + 0.5) / k as f32, BLEND as f32);
        let (first, last) = (x0.max(0) as usize, ((x0 + n as isize) as usize).min(w));
        let across: Vec<f32> = (first..last).map(|i| weight(x, i)).collect();
        self.rows
            .par_chunks_mut(w)
            .enumerate()
            .for_each(|(r, row)| {
                let ty = ((top + r) as isize - y0) as usize;
                let wy = weight(y, top + r);
                if ty >= n || wy == 0.0 {
                    return;
                }
                let skip = (first as isize - x0) as usize;
                let line = |c: usize| &v[c * n * n + ty * n + skip..][..last - first];
                let (a, b, c) = (line(0), line(1), line(2));
                for (i, o) in row[first..last].iter_mut().enumerate() {
                    let k = wy * across[i];
                    let g = k * gain;
                    o[0] += a[i] * g;
                    o[1] += b[i] * g;
                    o[2] += c[i] * g;
                    o[3] += k;
                }
            });
    }
    /// Writes the rows above `y`, and makes room below.
    fn move_to(&mut self, y: usize) {
        let gone = (y - self.top).min(self.n) * self.w;
        if gone == 0 {
            return;
        }
        let end = |o: &[f32; 4]| [o[0], o[1], o[2]].map(|v| f16::from_f32(v / o[3].max(1e-6)));
        self.out.par_extend(self.rows[..gone].par_iter().map(end));
        self.rows.copy_within(gone.., 0);
        let keep = self.rows.len() - gone;
        self.rows[keep..].fill([0.0; 4]);
        self.top = y;
    }
    fn finish(mut self) -> Vec<[f16; 3]> {
        self.move_to(self.h);
        self.out
    }
}
/// Position `i` in a row of `n`, mirrored at both ends.
fn mirror(i: isize, n: usize) -> usize {
    let n = n as isize;
    let m = (i.rem_euclid(2 * n - 2).min(2 * n - 2)) as usize;
    if m < n as usize {
        m
    } else {
        2 * n as usize - 2 - m
    }
}
impl Denoiser {
    /// `gpu` is the number of the graphics card, or `None` for the processor.
    pub fn load(runtime: &Path, model: &Path, tile: usize, gpu: Option<i32>) -> Result<Self> {
        let session = start(runtime, model, gpu)?;
        Ok(Self {
            session: Mutex::new(session),
            tile,
        })
    }
    /// Runs all tiles and blends them. `planes` hold the input, and the result has three colours at
    /// `scale` times the size. With `match_level`, each tile gets the brightness of its input.
    /// While the model works on one tile, other threads prepare the next one and blend the last one.
    fn run(
        &self,
        planes: &[Vec<f32>],
        w: usize,
        h: usize,
        scale: usize,
        match_level: bool,
    ) -> Result<Vec<[f16; 3]>> {
        let t = self.tile;
        let e = |e: ort::Error| anyhow!("{e}");
        let mut s = self
            .session
            .lock()
            .map_err(|_| anyhow!("The model stopped"))?;
        let (across, down) = (spans(w, t), spans(h, t));
        let tiles: Vec<(Span, Span)> = down
            .iter()
            .flat_map(|y| across.iter().map(|x| (*x, *y)))
            .collect();
        let (ready, next) = sync_channel::<(Vec<f32>, f64)>(1);
        let (done, blend) = sync_channel::<(usize, Vec<f32>, f32)>(1);
        let tiles = &tiles;
        thread::scope(|scope| {
            scope.spawn(move || {
                for (sx, sy0) in tiles {
                    let mut data = vec![0f32; planes.len() * t * t];
                    let sum = data
                        .par_chunks_mut(t)
                        .enumerate()
                        .map(|(r, row)| {
                            let (p, y) = (&planes[r / t], r % t);
                            let sy = mirror(sy0.start + y as isize, h) * w;
                            let mut sum = 0.0;
                            for (x, v) in row.iter_mut().enumerate() {
                                let q = p[sy + mirror(sx.start + x as isize, w)];
                                sum += q as f64;
                                *v = q.clamp(0.0, 1.0);
                            }
                            sum
                        })
                        .sum();
                    // The other side is gone after an error.
                    if ready.send((data, sum)).is_err() {
                        return;
                    }
                }
            });
            let blended = scope.spawn(move || {
                let mut b = Blend::new(w * scale, h * scale, t * scale, scale);
                for (n, v, gain) in blend {
                    let (x, y) = tiles[n];
                    b.add(x, y, &v, gain);
                }
                b.finish()
            });
            let n = t * scale;
            let mut work = || -> Result<()> {
                for (at, (data, sum)) in next.iter().enumerate() {
                    let input =
                        Tensor::from_array(([1usize, planes.len(), t, t], data)).map_err(e)?;
                    let res = s.run(ort::inputs![input]).map_err(e)?;
                    let (_, v) = res[0].try_extract_tensor::<f32>().map_err(e)?;
                    anyhow::ensure!(v.len() == 3 * n * n, "The model gave an unexpected size");
                    let mut gain = 1.0;
                    if match_level {
                        let mean = |c: usize| {
                            let p = v[c * n * n..(c + 1) * n * n].par_iter();
                            p.map(|v| *v as f64).sum::<f64>() / (n * n) as f64
                        };
                        // The input has two greens for each red and blue.
                        let after = (mean(0) + 2.0 * mean(1) + mean(2)) / 4.0;
                        let before = sum / (4 * t * t) as f64;
                        if after.abs() > 1e-9 {
                            gain = (before / after) as f32;
                        }
                        anyhow::ensure!(gain.is_finite(), "The model gave an empty picture");
                    }
                    done.send((at, v.to_vec(), gain))?;
                }
                Ok(())
            };
            let r = work();
            // Both threads end when their channels close.
            drop((next, done));
            let out = blended
                .join()
                .map_err(|_| anyhow!("The tiles could not be joined"))?;
            r.map(|_| out)
        })
    }
    /// For models that read the sensor values. They also make the full-colour picture.
    pub fn mosaic(&self, m: &Mosaic) -> Result<Vec<[f16; 3]>> {
        let mut out = self.run(&m.planes, m.width, m.height, 2, true)?;
        // Noise around black can shift a colour a little. The average of each colour must stay.
        let mean = |p: &[f32]| p.par_iter().map(|v| *v as f64).sum::<f64>() / p.len() as f64;
        let p = m.planes.each_ref().map(|p| mean(p));
        let before = [p[0], (p[1] + p[2]) / 2.0, p[3]];
        let sums = out
            .par_chunks(1 << 16)
            .map(|v| {
                v.iter().fold([0f64; 3], |s, p| {
                    std::array::from_fn(|c| s[c] + p[c].to_f32() as f64)
                })
            })
            .reduce(|| [0.0; 3], |a, b| std::array::from_fn(|c| a[c] + b[c]));
        let k: [f32; 3] = std::array::from_fn(|c| {
            let after = sums[c] / out.len() as f64;
            ((before[c] / after.max(1e-9)) as f32).clamp(0.8, 1.25)
        });
        out.par_iter_mut()
            .for_each(|p| *p = std::array::from_fn(|c| f16::from_f32(p[c].to_f32() * k[c])));
        Ok(out)
    }
    /// For models that read a finished picture. `level` makes a dark photo brighter for the model.
    pub fn picture(&self, img: &mut LinearImage, level: f32) -> Result<()> {
        let planes: Vec<Vec<f32>> = (0..3)
            .map(|c| {
                img.pixels
                    .par_iter()
                    .map(|p| crate::encode(p[c].to_f32() * level))
                    .collect()
            })
            .collect();
        let out = self.run(&planes, img.width, img.height, 1, false)?;
        img.pixels.par_iter_mut().zip(out).for_each(|(p, o)| {
            for c in 0..3 {
                // Highlights above the range of the model stay as they are.
                let v = p[c].to_f32() * level;
                if v < 1.0 {
                    p[c] = f16::from_f32(
                        photo_decode::srgb_to_linear(o[c].to_f32().clamp(0.0, 1.0)) / level,
                    );
                }
            }
        });
        Ok(())
    }
}
/// The model, and the last clean photo, so that a new strength needs no new run.
#[derive(Default)]
struct Kept {
    /** The model with its id. */
    model: Option<(String, Denoiser)>,
    /** The path and the model that made it. */
    photo: Option<(PathBuf, String, Arc<LinearImage>)>,
    used: Option<Instant>,
}
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
/// Gives back the memory of the noise model and of the last photo.
pub fn release() {
    // While the model works, there is nothing to give back yet.
    if let Ok(mut k) = KEPT.try_lock() {
        k.take();
    }
}
/// Lets go of the model some seconds after its last use, because it needs much memory on the graphics
/// card. The clean photo stays. Returns how long until it is time to call this again.
pub fn rest() -> Option<Duration> {
    const KEEP: Duration = Duration::from_secs(8);
    let mut k = KEPT.try_lock().ok()?;
    let k = k.as_mut()?;
    k.model.as_ref()?;
    let since = k.used.map_or(KEEP, |u| u.elapsed());
    if since < KEEP {
        return Some(KEEP - since);
    }
    k.model = None;
    None
}
/// For tests of memory: if the model and a clean photo are in memory, and since when the model was not used.
pub fn state() -> String {
    let Ok(k) = KEPT.try_lock() else {
        return "works".into();
    };
    k.as_ref().map_or("nothing".into(), |k| {
        let (m, p) = (k.model.is_some(), k.photo.is_some());
        format!(
            "model {m}, photo {p}, used {:.0?} ago",
            k.used.map(|u| u.elapsed())
        )
    })
}
/// Starts the model for this photo in the background, so that it is ready when the user lets go of the slider.
pub fn warm(path: &Path) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    let path = path.to_path_buf();
    thread::spawn(move || {
        if let Ok(mut g) = KEPT.try_lock() {
            let kept = g.get_or_insert_default();
            let _ = ready(kept, &path);
        }
        BUSY.store(false, Ordering::Relaxed);
    });
}
/// Starts the right model if it does not run yet.
fn ready(kept: &mut Kept, path: &Path) -> Result<Model> {
    let need = "AI noise reduction needs its model. Add it in Settings, AI models";
    let m = models::chosen(noise_in(path)).ok_or_else(|| anyhow!(need))?;
    let (runtime, file) = (models::engine(), m.file.clone());
    let (runtime, file) = runtime.zip(file).ok_or_else(|| anyhow!(need))?;
    let same = |p: &(PathBuf, String, Arc<LinearImage>)| p.0 == path && p.1 == m.id;
    kept.used = Some(Instant::now());
    if kept.photo.as_ref().is_some_and(same) || kept.model.as_ref().is_some_and(|k| k.0 == m.id) {
        return Ok(m);
    }
    kept.model = None;
    let load = |gpu| Denoiser::load(&runtime, &file, m.tile, gpu);
    // Without a fitting graphics card, the processor does it.
    let fast = if cfg!(windows) {
        load(Some(FASTEST)).ok()
    } else {
        None
    };
    let d = fast.map_or_else(|| load(None), Ok);
    let d = d.map_err(|e| anyhow!("The model {} does not start: {e:#}", m.name))?;
    kept.model = Some((m.id.clone(), d));
    Ok(m)
}
fn clean(path: &Path) -> Result<Option<Arc<LinearImage>>> {
    // One photo at a time: more would need too much memory.
    let mut g = KEPT.lock().unwrap_or_else(|e| {
        KEPT.clear_poison();
        e.into_inner()
    });
    let kept = g.get_or_insert_default();
    let m = ready(kept, path)?;
    if let Some((p, id, i)) = &kept.photo
        && p == path
        && *id == m.id
    {
        return Ok(Some(i.clone()));
    }
    kept.photo = None;
    let mut out = run(path, &m, &kept.model.as_ref().unwrap().1);
    if out.is_err() && cfg!(windows) {
        // For example, too little memory on the graphics card.
        kept.model = None;
        let (Some(runtime), Some(file)) = (models::engine(), &m.file) else {
            anyhow::bail!("The model {} is gone", m.name);
        };
        let d = Denoiser::load(&runtime, file, m.tile, None)?;
        kept.model = Some((m.id.clone(), d));
        out = run(path, &m, &kept.model.as_ref().unwrap().1);
    }
    let Some(i) = out.map_err(|e| anyhow!("The model {} failed: {e:#}", m.name))? else {
        return Ok(None);
    };
    let i = Arc::new(i);
    kept.photo = Some((path.into(), m.id, i.clone()));
    kept.used = Some(Instant::now());
    Ok(Some(i))
}
fn run(path: &Path, m: &Model, d: &Denoiser) -> Result<Option<LinearImage>> {
    if m.input == Input::Bayer {
        return photo_decode::load_denoised(path, &|x| d.mosaic(x));
    }
    let mut img = photo_decode::load(path, photo_decode::Quality::Full)?;
    let mut level = 1.0;
    if photo_decode::is_raw(path) {
        // RAW photos can be dark. The models know pictures with normal light.
        let mut v: Vec<f32> = img
            .pixels
            .iter()
            .step_by(997)
            .map(|p| p[1].to_f32())
            .collect();
        v.sort_by(f32::total_cmp);
        level = (0.85 / v[(v.len() - 1) * 98 / 100].max(0.02)).clamp(1.0, 8.0);
    }
    d.picture(&mut img, level)?;
    Ok(Some(img))
}
/// Mixes the photo with its clean copy. `strength` is 0 to 1, and `img` has the full or half size.
/// Photos from sensors that the model does not know stay as they are.
pub fn reduce_noise(path: &Path, img: &mut LinearImage, strength: f32) -> Result<()> {
    if strength <= 0.0 {
        return Ok(());
    }
    let Some(c) = clean(path)? else {
        return Ok(());
    };
    let (w, f) = (img.width, if img.width * 3 < c.width * 2 { 2 } else { 1 });
    let k = strength.min(1.0);
    img.pixels.par_iter_mut().enumerate().for_each(|(i, p)| {
        let (x, y) = ((i % w * f).min(c.width - f), (i / w * f).min(c.height - f));
        let mut s = [0f32; 3];
        for j in 0..f * f {
            let q = c.pixels[(y + j / f) * c.width + x + j % f];
            (0..3).for_each(|n| s[n] += q[n].to_f32());
        }
        for n in 0..3 {
            let new = s[n] / (f * f) as f32;
            p[n] = f16::from_f32(p[n].to_f32() * (1.0 - k) + new * k);
        }
    });
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tiles_cover_every_size() {
        for len in [1, 200, 480, 481, 1000, 2320, 3480, 4640, 6960] {
            for tile in [192, 512, 768] {
                let s = spans(len, tile);
                assert!(s[0].start <= 0 && s[s.len() - 1].start + tile as isize >= len as isize);
                for p in s.windows(2) {
                    let share = p[0].start + tile as isize - p[1].start;
                    assert!(share >= 2 * EDGE as isize - 1, "{len} {tile}: {share}");
                }
                for x in 0..len {
                    let at = x as f32 + 0.5;
                    let sum: f32 = s.iter().map(|s| s.weight(at, BLEND as f32)).sum();
                    assert!((sum - 1.0).abs() < 1e-3, "{len} {tile} {x}: {sum}");
                }
            }
        }
    }
    #[test]
    fn tiles_join_without_a_trace() {
        // A picture of 700 x 610 pixels in tiles of 256, as the model would give them back.
        let (w, h, t) = (700usize, 610usize, 256usize);
        let f = |c: usize, x: usize, y: usize| (c * 7 + x * 3 + y * 5) as f32 % 97.0 / 97.0;
        let mut b = Blend::new(w, h, t, 1);
        for y in spans(h, t) {
            for x in spans(w, t) {
                let v: Vec<f32> = (0..3 * t * t)
                    .map(|i| {
                        let at = |s: Span, i: usize, n: usize| mirror(s.start + i as isize, n);
                        f(i / (t * t), at(x, i % t, w), at(y, i / t % t, h))
                    })
                    .collect();
                b.add(x, y, &v, 1.0);
            }
        }
        let out = b.finish();
        assert_eq!(out.len(), w * h);
        for (i, p) in out.iter().enumerate() {
            for (c, v) in p.iter().enumerate() {
                let d = (v.to_f32() - f(c, i % w, i / w)).abs();
                assert!(d < 1e-3, "{d} at {} {}", i % w, i / w);
            }
        }
    }
    #[test]
    fn mirrors_at_both_ends() {
        let v: Vec<usize> = (-3..8).map(|i| super::mirror(i, 5)).collect();
        assert_eq!(v, [3, 2, 1, 0, 1, 2, 3, 4, 3, 2, 1]);
    }
}
