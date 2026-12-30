//! Object removal with a small model that runs on this PC. Nothing is sent anywhere.
//! Model: MI-GAN 512 (MIT, Picsart AI Research). It runs on ONNX Runtime (MIT, Microsoft).
use anyhow::{Context, Result, anyhow};
use half::f16;
use ort::{session::Session, value::Tensor};
use photo_decode::LinearImage;
use rayon::prelude::*;
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
};

pub mod models;
mod noise;
pub use models::{Task, available};
pub use noise::{Denoiser, reduce_noise, release as release_noise, rest, state, warm};

/// The model works on pictures of this size.
const N: usize = 512;
pub struct Model(Mutex<Session>);

fn encode(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}
/// Dabs are x, y (0 to 1) and radius (part of the height).
fn inside(img: &LinearImage, dabs: &[[f32; 3]], x: f32, y: f32) -> f32 {
    let (w, h) = (img.width as f32, img.height as f32);
    let d = dabs
        .iter()
        .map(|d| (x - d[0] * w).hypot(y - d[1] * h) - d[2] * h);
    d.fold(f32::MAX, f32::min)
}

static RUNTIME: Mutex<Option<ort::environment::Environment>> = Mutex::new(None);

/// What runs the models: the graphics card or the processor. Nothing until the first use.
pub fn device() -> Option<&'static str> {
    match DEVICE.load(Ordering::Relaxed) {
        1 => Some("the processor"),
        2 => Some("your graphics card"),
        _ => None,
    }
}
static DEVICE: AtomicU8 = AtomicU8::new(0);

/// The fastest graphics card.
pub const FASTEST: i32 = -1;
/// Starts a model on the graphics card with this number, or on the processor.
fn start(runtime: &Path, model: &Path, gpu: Option<i32>) -> Result<Session> {
    let e = |e: ort::Error| anyhow!("{e}");
    // The runtime can start only once in a program. The model can come and go.
    let mut g = RUNTIME.lock().unwrap();
    if g.is_none() {
        let env = ort::init_from(runtime).map_err(|e| anyhow!("{e}"))?;
        // It can report its use to Windows. Tone keeps everything on this PC.
        *g = Some(env.with_telemetry(false).build().map_err(e)?);
    }
    let env = g.as_ref().unwrap();
    let mut b = Session::builder(env).map_err(e)?;
    if let Some(n) = gpu {
        let card = match n {
            // The system knows which card is the fast one.
            FASTEST => ort::ep::DirectML::default().with_performance_preference(
                ort::ep::directml::PerformancePreference::HighPerformance,
            ),
            n => ort::ep::DirectML::default().with_device_id(n),
        };
        b = b
            .with_execution_providers([card.build().error_on_failure()])
            .map_err(|e| anyhow!("{e}"))?;
    }
    let s = b.commit_from_file(model).map_err(e)?;
    DEVICE.store(1 + u8::from(gpu.is_some()), Ordering::Relaxed);
    Ok(s)
}
impl Model {
    /// `runtime` is onnxruntime.dll and `model` is migan.onnx.
    pub fn load(runtime: &Path, model: &Path) -> Result<Self> {
        Ok(Self(Mutex::new(start(runtime, model, None)?)))
    }
    /// Makes new content for the painted area. The model sees `context` times the size of the area.
    pub fn patch(&self, img: &LinearImage, dabs: &[[f32; 3]], context: f32) -> Result<Patch> {
        let (w, h) = (img.width as f32, img.height as f32);
        let (mut a, mut b) = ([f32::MAX; 2], [f32::MIN; 2]);
        for d in dabs {
            let (c, r) = ([d[0] * w, d[1] * h], d[2] * h);
            for i in 0..2 {
                a[i] = a[i].min(c[i] - r);
                b[i] = b[i].max(c[i] + r);
            }
        }
        anyhow::ensure!(!dabs.is_empty(), "Nothing is painted");
        let long = (b[0] - a[0]).max(b[1] - a[1]) * context;
        let side = long.max(N as f32);
        let size = [side.min(w).floor(), side.min(h).floor()];
        let at = |i: usize, max: f32| {
            ((a[i] + b[i] - size[i]) / 2.0)
                .clamp(0.0, max - size[i])
                .floor()
        };
        let from = [at(0, w), at(1, h)];
        let k = size[0].max(size[1]) / N as f32;
        // The model needs sizes that are a multiple of 8.
        let n = size.map(|s| (((s / k / 8.0).round() as usize) * 8).clamp(64, N));
        let k = [size[0] / n[0] as f32, size[1] / n[1] as f32];
        let level = brightness(img, from, size);
        // Smaller picture of the area, and 1 where the photo is good.
        let small: Vec<([f32; 3], f32)> = (0..n[0] * n[1])
            .into_par_iter()
            .map(|i| {
                let (x, y) = ((i % n[0]) as f32, (i / n[0]) as f32);
                let (fx, fy) = (from[0] + x * k[0], from[1] + y * k[1]);
                let m = k[0].max(k[1]).ceil() as usize;
                let mut s = [0.0; 3];
                for j in 0..m * m {
                    let px = (fx + ((j % m) as f32 + 0.5) * k[0] / m as f32) as usize;
                    let py = (fy + ((j / m) as f32 + 0.5) * k[1] / m as f32) as usize;
                    let p = img.pixels[py.min(img.height - 1) * img.width + px.min(img.width - 1)];
                    (0..3).for_each(|c| s[c] += p[c].to_f32());
                }
                let good = inside(img, dabs, fx + k[0] / 2.0, fy + k[1] / 2.0) > k[0].max(k[1]);
                (
                    s.map(|v| encode(v / (m * m) as f32 * level)),
                    f32::from(good),
                )
            })
            .collect();
        // The model file takes bytes: the picture, and a mask that is 255 where the photo is good.
        let all = n[0] * n[1];
        let mut picture = vec![0u8; 3 * all];
        for (i, (p, good)) in small.iter().enumerate() {
            (0..3).for_each(|c| picture[c * all + i] = (p[c] * good * 255.0).round() as u8);
        }
        let mask: Vec<u8> = small.iter().map(|s| (s.1 * 255.0) as u8).collect();
        let e = |e: ort::Error| anyhow!("{e}");
        let picture = Tensor::from_array(([1usize, 3, n[1], n[0]], picture)).map_err(e)?;
        let mask = Tensor::from_array(([1usize, 1, n[1], n[0]], mask)).map_err(e)?;
        let mut s = self.0.lock().map_err(|_| anyhow!("The model stopped"))?;
        let out = s.run(ort::inputs![picture, mask]).map_err(e)?;
        let (shape, v) = out[0].try_extract_tensor::<u8>().map_err(e)?;
        anyhow::ensure!(
            v.len() == 3 * all,
            "The model gave an unexpected result: {shape}"
        );
        let px = |i: usize| {
            std::array::from_fn(|c| {
                photo_decode::srgb_to_linear(v[c * all + i] as f32 / 255.0) / level
            })
        };
        Ok(Patch {
            from: [from[0] / w, from[1] / h],
            size: [size[0] / w, size[1] / h],
            n,
            pixels: (0..all).map(px).collect(),
            dabs: dabs.to_vec(),
        })
    }
}
/// New content for one area. It fits the photo at any size.
#[derive(Clone, Debug)]
pub struct Patch {
    from: [f32; 2],
    size: [f32; 2],
    n: [usize; 2],
    pixels: Vec<[f32; 3]>,
    dabs: Vec<[f32; 3]>,
}
impl Patch {
    pub fn apply(&self, img: &mut LinearImage) {
        let (w, h) = (img.width, img.height);
        let (fw, fh) = (w as f32, h as f32);
        let k = [
            self.size[0] * fw / self.n[0] as f32,
            self.size[1] * fh / self.n[1] as f32,
        ];
        let soft = k[0].max(k[1]).max(1.0) * 1.2;
        let (x0, y0) = (self.from[0] * fw, self.from[1] * fh);
        let read = |x: f32, y: f32| -> [f32; 3] {
            let (x, y) = (
                x.clamp(0.0, self.n[0] as f32 - 1.0),
                y.clamp(0.0, self.n[1] as f32 - 1.0),
            );
            let (i, j, u, t) = (x as usize, y as usize, x.fract(), y.fract());
            let p = |i: usize, j: usize| {
                self.pixels[j.min(self.n[1] - 1) * self.n[0] + i.min(self.n[0] - 1)]
            };
            let (a, b, c, d) = (p(i, j), p(i + 1, j), p(i, j + 1), p(i + 1, j + 1));
            std::array::from_fn(|q| {
                (a[q] * (1.0 - u) + b[q] * u) * (1.0 - t) + (c[q] * (1.0 - u) + d[q] * u) * t
            })
        };
        let shape = LinearImage {
            width: w,
            height: h,
            pixels: vec![],
            base_curve: None,
        };
        img.pixels
            .par_chunks_mut(w)
            .enumerate()
            .for_each(|(y, row)| {
                let py = y as f32 + 0.5;
                // Only dabs near this row matter.
                let near: Vec<[f32; 3]> = self
                    .dabs
                    .iter()
                    .copied()
                    .filter(|d| (py - d[1] * fh).abs() < d[2] * fh + soft)
                    .collect();
                if near.is_empty() {
                    return;
                }
                let ends = near.iter().fold((f32::MAX, f32::MIN), |e, d| {
                    let r = d[2] * fh + soft;
                    (e.0.min(d[0] * fw - r), e.1.max(d[0] * fw + r))
                });
                for x in ends.0.max(0.0) as usize..(ends.1.max(0.0) as usize + 1).min(w) {
                    let px = x as f32 + 0.5;
                    let m = (1.0 - inside(&shape, &near, px, py) / soft).clamp(0.0, 1.0);
                    if m > 0.0 {
                        let new = read((px - x0) / k[0] - 0.5, (py - y0) / k[1] - 0.5);
                        for c in 0..3 {
                            row[x][c] = f16::from_f32(row[x][c].to_f32() * (1.0 - m) + new[c] * m);
                        }
                    }
                }
            });
    }
}
/// Dark RAW data is lifted to a normal brightness, as in the photos that the model learned from.
fn brightness(img: &LinearImage, from: [f32; 2], size: [f32; 2]) -> f32 {
    let mut v: Vec<f32> = (0..4096)
        .map(|i| {
            let x = (from[0] + (i % 64) as f32 / 64.0 * size[0]) as usize;
            let y = (from[1] + (i / 64) as f32 / 64.0 * size[1]) as usize;
            let p = img.pixels[y * img.width + x];
            (0..3).map(|c| p[c].to_f32()).fold(0.0, f32::max)
        })
        .collect();
    v.sort_by(f32::total_cmp);
    (0.85 / v[4096 * 95 / 100].max(0.02)).clamp(0.5, 8.0)
}
/// The removal model, started at the first use.
pub fn model() -> Result<Arc<Model>> {
    let mut m = MODEL.lock().unwrap();
    if m.is_none() {
        *m = models::engine()
            .zip(models::chosen(Task::Remove).and_then(|m| m.file))
            .and_then(|(r, f)| Model::load(&r, &f).ok().map(Arc::new));
    }
    m.clone().context("The object removal model did not start")
}
static MODEL: Mutex<Option<Arc<Model>>> = Mutex::new(None);
/// Gives back the memory of the models. The next use starts them again.
pub fn release() {
    MODEL.lock().unwrap().take();
    noise::release();
}
