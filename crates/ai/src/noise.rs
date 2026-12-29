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
    sync::{Arc, Mutex},
};

/// Each tile reads this many extra pixels on all sides.
const EDGE: usize = 64;
/// Neighbouring tiles blend over this distance on both sides of their border.
const BLEND: usize = 24;
pub struct Denoiser {
    session: Mutex<Session>,
    /** Width and height of a tile. The model file fixes it. */
    tile: usize,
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
    fn run(
        &self,
        planes: &[Vec<f32>],
        w: usize,
        h: usize,
        scale: usize,
        match_level: bool,
    ) -> Result<Vec<[f32; 3]>> {
        let t = self.tile;
        let step = t - 2 * EDGE;
        // The sum of all tiles at a place, and of their weights.
        let mut out = vec![[0f32; 4]; w * h * scale * scale];
        let e = |e: ort::Error| anyhow!("{e}");
        let mut s = self
            .session
            .lock()
            .map_err(|_| anyhow!("The model stopped"))?;
        let n = t * scale;
        // Full weight in the middle, and a slope where the next tile takes over.
        let (from, slope) = ((EDGE - BLEND) * scale, (2 * BLEND * scale) as f32);
        let weight = |i: usize| -> f32 {
            let d = i.min(n - 1 - i) as f32 - from as f32 + 0.5;
            (d / slope).clamp(0.0, 1.0)
        };
        for y0 in (0..h).step_by(step) {
            for x0 in (0..w).step_by(step) {
                let mut data = vec![0f32; planes.len() * t * t];
                let mut sums = vec![0f64; planes.len() * t];
                data.par_chunks_mut(t)
                    .zip(&mut sums)
                    .enumerate()
                    .for_each(|(r, (row, sum))| {
                        let (p, y) = (&planes[r / t], r % t);
                        let sy = mirror((y0 + y) as isize - EDGE as isize, h) * w;
                        for (x, v) in row.iter_mut().enumerate() {
                            let q = p[sy + mirror((x0 + x) as isize - EDGE as isize, w)];
                            *sum += q as f64;
                            *v = q.clamp(0.0, 1.0);
                        }
                    });
                let input = Tensor::from_array(([1usize, planes.len(), t, t], data)).map_err(e)?;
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
                    let before = sums.iter().sum::<f64>() / (4 * t * t) as f64;
                    if after.abs() > 1e-9 {
                        gain = (before / after) as f32;
                    }
                    anyhow::ensure!(gain.is_finite(), "The model gave an empty picture");
                }
                // The place of the tile in the result. It can start before the first pixel.
                let (ox, oy) = (
                    (x0 * scale) as isize - (EDGE * scale) as isize,
                    (y0 * scale) as isize - (EDGE * scale) as isize,
                );
                out.par_chunks_mut(w * scale)
                    .enumerate()
                    .skip(oy.max(0) as usize)
                    .take((oy + n as isize - oy.max(0)) as usize)
                    .for_each(|(y, row)| {
                        let ty = (y as isize - oy) as usize;
                        let wy = weight(ty);
                        if wy == 0.0 {
                            return;
                        }
                        let first = ox.max(0) as usize;
                        let last = ((ox + n as isize) as usize).min(w * scale);
                        for (x, o) in row[first..last].iter_mut().enumerate() {
                            let tx = ((first + x) as isize - ox) as usize;
                            let k = wy * weight(tx);
                            for c in 0..3 {
                                o[c] += v[c * n * n + ty * n + tx] * gain * k;
                            }
                            o[3] += k;
                        }
                    });
            }
        }
        Ok(out
            .into_par_iter()
            .map(|o| [o[0], o[1], o[2]].map(|v| v / o[3].max(1e-6)))
            .collect())
    }
    /// For models that read the sensor values. They also make the full-colour picture.
    pub fn mosaic(&self, m: &Mosaic) -> Result<Vec<[f32; 3]>> {
        let mut out = self.run(&m.planes, m.width, m.height, 2, true)?;
        // Noise around black can shift a colour a little. The average of each colour must stay.
        let mean = |p: &[f32]| p.par_iter().map(|v| *v as f64).sum::<f64>() / p.len() as f64;
        let p = m.planes.each_ref().map(|p| mean(p));
        let before = [p[0], (p[1] + p[2]) / 2.0, p[3]];
        let k: [f32; 3] = std::array::from_fn(|c| {
            let after = out.par_iter().map(|p| p[c] as f64).sum::<f64>() / out.len() as f64;
            ((before[c] / after.max(1e-9)) as f32).clamp(0.8, 1.25)
        });
        out.par_iter_mut()
            .for_each(|p| *p = std::array::from_fn(|c| p[c] * k[c]));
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
                    p[c] =
                        f16::from_f32(photo_decode::srgb_to_linear(o[c].clamp(0.0, 1.0)) / level);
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
}
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
/// Gives back the memory of the noise model and of the last photo.
pub fn release() {
    // While the model works, there is nothing to give back yet.
    if let Ok(mut k) = KEPT.try_lock() {
        k.take();
    }
}
fn clean(path: &Path) -> Result<Option<Arc<LinearImage>>> {
    // One photo at a time: more would need too much memory.
    let mut g = KEPT.lock().unwrap_or_else(|e| {
        KEPT.clear_poison();
        e.into_inner()
    });
    let kept = g.get_or_insert_default();
    let need = "AI noise reduction needs its model. Add it in Settings, AI models";
    let m = models::chosen(noise_in(path)).ok_or_else(|| anyhow!(need))?;
    let (runtime, file) = (models::engine(), m.file.clone());
    let (runtime, file) = runtime.zip(file).ok_or_else(|| anyhow!(need))?;
    if let Some((p, id, i)) = &kept.photo
        && p == path
        && *id == m.id
    {
        return Ok(Some(i.clone()));
    }
    kept.photo = None;
    let load = |gpu| Denoiser::load(&runtime, &file, m.tile, gpu);
    if kept.model.as_ref().is_none_or(|k| k.0 != m.id) {
        kept.model = None;
        // Without a fitting graphics card, the processor does it.
        let fast = if cfg!(windows) {
            load(Some(FASTEST)).ok()
        } else {
            None
        };
        let d = fast.map_or_else(|| load(None), Ok);
        let d = d.map_err(|e| anyhow!("The model {} does not start: {e:#}", m.name))?;
        kept.model = Some((m.id.clone(), d));
    }
    let mut out = run(path, &m, &kept.model.as_ref().unwrap().1);
    if out.is_err() && cfg!(windows) {
        // For example, too little memory on the graphics card.
        kept.model = None;
        kept.model = Some((m.id.clone(), load(None)?));
        out = run(path, &m, &kept.model.as_ref().unwrap().1);
    }
    let Some(i) = out.map_err(|e| anyhow!("The model {} failed: {e:#}", m.name))? else {
        return Ok(None);
    };
    let i = Arc::new(i);
    kept.photo = Some((path.into(), m.id, i.clone()));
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
    #[test]
    fn mirrors_at_both_ends() {
        let v: Vec<usize> = (-3..8).map(|i| super::mirror(i, 5)).collect();
        assert_eq!(v, [3, 2, 1, 0, 1, 2, 3, 4, 3, 2, 1]);
    }
}
