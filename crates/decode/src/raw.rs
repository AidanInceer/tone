//! RAW decoding with `rawler`, plus our own demosaic, which writes straight to half floats.
use crate::{LinearImage, Metadata, Quality, srgb_to_linear};
use anyhow::{Context, Result, anyhow, bail};
use half::{f16, slice::HalfFloatSliceExt};
use image::{DynamicImage, ImageFormat, metadata::Orientation};
use rawler::{
    RawImage, RawImageData,
    decoders::RawDecodeParams,
    imgop::{
        develop::{Intermediate, ProcessingStep, RawDevelop},
        sensor::SensorType,
        xyz::Illuminant,
    },
    rawimage::RawPhotometricInterpretation,
    rawsource::RawSource,
};
use rayon::prelude::*;
use std::{io::Read, path::Path};

/// The sensor values of a photo, up to 1 and without white balance. Noise can go below 0. There is
/// one plane each for red,
/// the two greens and blue. All planes have half the width and height of the photo.
pub struct Mosaic {
    pub width: usize,
    pub height: usize,
    pub planes: [Vec<f32>; 4],
}
/// Turns sensor values into camera colours at twice the width and height, row by row.
pub type Denoise<'a> = &'a dyn Fn(&Mosaic) -> Result<Vec<[f16; 3]>>;

/// Loads a photo at full size and lets `f` remove the noise before any other step.
/// It returns `None` for sensors that are not RGB Bayer.
pub fn load_denoised(path: &Path, f: Denoise) -> Result<Option<LinearImage>> {
    let jpeg = small_preview(path);
    let Some(mut img) = develop_with(path, Quality::Full, Some(f))? else {
        return Ok(None);
    };
    img.base_curve = Some(jpeg.map_or_else(default_curve, |p| match_curve(&img, &p)));
    Ok(Some(img))
}
pub fn load(path: &Path, quality: Quality) -> Result<LinearImage> {
    // The camera's JPEG gives the tone curve. Read it while the RAW data is unpacked.
    let (img, jpeg) = rayon::join(|| develop(path, quality), || small_preview(path));
    let mut img = img?;
    img.base_curve = Some(jpeg.map_or_else(default_curve, |p| match_curve(&img, &p)));
    Ok(img)
}
fn small_preview(path: &Path) -> Option<image::RgbImage> {
    Some(preview(path).ok()?.thumbnail(900, 900).into_rgb8())
}
fn develop(path: &Path, quality: Quality) -> Result<LinearImage> {
    Ok(develop_with(path, quality, None)?.expect("only a filter can refuse a sensor"))
}
fn develop_with(
    path: &Path,
    quality: Quality,
    filter: Option<Denoise>,
) -> Result<Option<LinearImage>> {
    let src = RawSource::new(path)?;
    let dec = rawler::get_decoder(&src).map_err(|e| anyhow!("{e}"))?;
    let raw = dec
        .raw_image(&src, &RawDecodeParams::default(), false)
        .map_err(|e| anyhow!("{e}"))?;
    let exif_orientation = dec
        .raw_metadata(&src, &RawDecodeParams::default())
        .ok()
        .and_then(|m| m.exif.orientation)
        .unwrap_or(1);
    let m = camera_to_srgb(&raw);
    let (w, h, px) = match (&raw.photometric, &raw.data) {
        (RawPhotometricInterpretation::Cfa(c), RawImageData::Integer(data))
            if c.sensor == SensorType::Bayer && c.cfa.is_rgb() && raw.cpp == 1 =>
        {
            let area = raw.crop_area.or(raw.active_area);
            let (x0, y0, w, h) = area.map_or((0, 0, raw.width, raw.height), |a| {
                (a.p.x, a.p.y, a.d.w, a.d.h)
            });
            let mut colour = [[0usize; 2]; 2];
            for (y, r) in colour.iter_mut().enumerate() {
                for (x, c2) in r.iter_mut().enumerate() {
                    *c2 = c.cfa.color_at(y, x).min(2);
                }
            }
            let black = raw.blacklevel.as_bayer_array();
            let white = raw.whitelevel.as_bayer_array()[0];
            let wb = white_balance(&raw);
            let mut b = Bayer {
                data,
                stride: raw.width,
                rows: raw.height,
                x0,
                y0,
                w,
                h,
                colour,
                black: [[black[0], black[1]], [black[2], black[3]]],
                gain: [[0.0; 2]; 2],
                matrix: m,
            };
            for y in 0..2 {
                for x in 0..2 {
                    b.gain[y][x] = wb[colour[y][x]] / (white - b.black[y][x]);
                }
            }
            match (filter, quality) {
                (Some(f), _) => b.denoised(f, wb)?,
                (None, Quality::Half) => b.half(),
                (None, Quality::Full) => b.full(),
            }
        }
        _ if filter.is_some() => return Ok(None),
        _ => fallback(&raw, quality)?,
    };
    drop(raw);
    let mut img = LinearImage {
        width: w,
        height: h,
        pixels: px,
        base_curve: None,
    };
    upright(&mut img, exif_orientation);
    Ok(Some(img))
}

struct Bayer<'a> {
    data: &'a [u16],
    stride: usize,
    rows: usize,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    colour: [[usize; 2]; 2],
    black: [[f32; 2]; 2],
    gain: [[f32; 2]; 2],
    matrix: [[f32; 3]; 3],
}
impl Bayer<'_> {
    #[inline(always)]
    fn at(&self, x: usize, y: usize) -> f32 {
        let (i, j) = (y & 1, x & 1);
        ((self.data[y * self.stride + x] as f32 - self.black[i][j]) * self.gain[i][j]).min(1.0)
    }
    #[inline(always)]
    fn out(&self, c: [f32; 3]) -> [f16; 4] {
        let m = &self.matrix;
        let f = |r: usize| f16::from_f32(m[r][0] * c[0] + m[r][1] * c[1] + m[r][2] * c[2]);
        [f(0), f(1), f(2), f16::ONE]
    }
    fn denoised(&self, f: Denoise, wb: [f32; 3]) -> Result<(usize, usize, Vec<[f16; 4]>)> {
        // The first red pixel of the photo. All planes start there.
        let red = (0..4).find(|i| self.colour[(self.y0 + i / 2) & 1][(self.x0 + i % 2) & 1] == 0);
        let (rx, ry) = red.map_or((0, 0), |i| (i % 2, i / 2));
        let (w, h) = (self.w / 2, self.h / 2);
        let plane = |dx: usize, dy: usize| -> Vec<f32> {
            let read = |i: usize| {
                let x =
                    (self.x0 + rx + i % w * 2 + dx).min(self.stride - 2 + (self.x0 + rx + dx) % 2);
                let y =
                    (self.y0 + ry + i / w * 2 + dy).min(self.rows - 2 + (self.y0 + ry + dy) % 2);
                let c = self.colour[y & 1][x & 1];
                self.at(x, y) / wb[c]
            };
            (0..w * h).into_par_iter().map(read).collect()
        };
        let m = Mosaic {
            width: w,
            height: h,
            planes: [plane(0, 0), plane(1, 0), plane(0, 1), plane(1, 1)],
        };
        let out = f(&m)?;
        anyhow::ensure!(out.len() == w * h * 4, "The filter gave an unexpected size");
        let px = (0..self.w * self.h).into_par_iter().map(|i| {
            let x = (i % self.w).saturating_sub(rx).min(w * 2 - 1);
            let y = (i / self.w).saturating_sub(ry).min(h * 2 - 1);
            let c = out[y * w * 2 + x];
            self.out(std::array::from_fn(|k| {
                (c[k].to_f32() * wb[k]).clamp(0.0, 1.0)
            }))
        });
        Ok((self.w, self.h, px.collect()))
    }
    /// One row of values with black taken off and white balance, from the column `from` on.
    fn values(&self, y: usize, from: usize, out: &mut [f32]) {
        let row = &self.data[y * self.stride..][..self.stride];
        let of = |x: usize| (self.black[y & 1][x & 1], self.gain[y & 1][x & 1]);
        let (a, b) = (of(from), of(from + 1));
        let one = |v: u16, k: (f32, f32)| ((v as f32 - k.0) * k.1).min(1.0);
        let n = out.len();
        let row = &row[from..from + n];
        // Two at a time, because neighbours have their own black and gain. The compiler does many at once.
        let (o, r) = (out.as_chunks_mut::<2>(), row.as_chunks::<2>());
        for (o, r) in o.0.iter_mut().zip(r.0) {
            *o = [one(r[0], a), one(r[1], b)];
        }
        if let (Some(o), Some(r)) = (o.1.first_mut(), r.1.first()) {
            *o = one(*r, a);
        }
    }
    /// Camera colours to the working space, as half floats for a full row.
    fn finish(&self, c: &[[f32; 3]], wide: &mut [[f32; 4]], out: &mut [[f16; 4]]) {
        let m = &self.matrix;
        for (w, c) in wide.iter_mut().zip(c) {
            let f = |r: usize| m[r][0] * c[0] + m[r][1] * c[1] + m[r][2] * c[2];
            *w = [f(0), f(1), f(2), 1.0];
        }
        out.as_flattened_mut()
            .convert_from_f32_slice(wide.as_flattened());
    }
    /// One pixel from each 2 x 2 block. No interpolation, so it is fast and clean.
    fn half(&self) -> (usize, usize, Vec<[f16; 4]>) {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut px = vec![[f16::ZERO; 4]; w * h];
        px.par_chunks_mut(w * BAND)
            .enumerate()
            .for_each(|(band, rows)| {
                let mut v = [vec![0f32; w * 2], vec![0f32; w * 2]];
                let (mut c, mut wide) = (vec![[0f32; 3]; w], vec![[0f32; 4]; w]);
                for (n, out) in rows.chunks_exact_mut(w).enumerate() {
                    let sy = self.y0 + (band * BAND + n) * 2;
                    self.values(sy, self.x0, &mut v[0]);
                    self.values(sy + 1, self.x0, &mut v[1]);
                    let kind = |d: usize| self.colour[(sy + d / 2) & 1][(self.x0 + d % 2) & 1];
                    let kinds: [usize; 4] = std::array::from_fn(kind);
                    let (a, b) = (v[0].as_chunks::<2>().0, v[1].as_chunks::<2>().0);
                    for ((c, a), b) in c.iter_mut().zip(a).zip(b) {
                        *c = [0.0; 3];
                        for (k, v) in kinds.into_iter().zip([a[0], a[1], b[0], b[1]]) {
                            c[k] += v * if k == 1 { 0.5 } else { 1.0 };
                        }
                    }
                    self.finish(&c, &mut wide, out);
                }
            });
        (w, h, px)
    }
    /// Demosaic after Malvar, He and Cutler: linear, five by five, sharp and cheap.
    fn full(&self) -> (usize, usize, Vec<[f16; 4]>) {
        let mut px = vec![[f16::ZERO; 4]; self.w * self.h];
        let mirror = |v: isize, n: usize| -> usize {
            let n = n as isize;
            let v = if v < 0 {
                -v
            } else if v >= n {
                2 * n - 2 - v
            } else {
                v
            };
            v as usize
        };
        let w = self.w;
        px.par_chunks_mut(w * BAND)
            .enumerate()
            .for_each(|(band, rows)| {
                // Rows of values with two more on each side. Each one is made once and used five times.
                let make = |y: isize| {
                    let sy = mirror(self.y0 as isize + y, self.rows);
                    let mut v = vec![0f32; w + 4];
                    let from = self.x0 as isize - 2;
                    if from >= 0 && from as usize + w + 4 <= self.stride {
                        self.values(sy, from as usize, &mut v);
                    } else {
                        for (i, v) in v.iter_mut().enumerate() {
                            *v = self.at(mirror(from + i as isize, self.stride), sy);
                        }
                    }
                    v
                };
                let first = (band * BAND) as isize;
                let mut five: std::collections::VecDeque<Vec<f32>> =
                    (first - 2..first + 2).map(make).collect();
                let (mut c, mut wide) = (vec![[0f32; 3]; w], vec![[0f32; 4]; w]);
                for (n, out) in rows.chunks_exact_mut(w).enumerate() {
                    let y = first as usize + n;
                    five.push_back(make(y as isize + 2));
                    let sy = self.y0 + y;
                    let r: [&[f32]; 5] = std::array::from_fn(|i| &five[i][..w + 4]);
                    for side in 0..2 {
                        let k = self.colour[sy & 1][(self.x0 + side) & 1];
                        let next = self.colour[sy & 1][(self.x0 + side + 1) & 1];
                        for x in (side..w).step_by(2) {
                            let g: [&[f32; 5]; 5] =
                                std::array::from_fn(|i| r[i][x..].first_chunk().unwrap());
                            c[x] = colours(g, k, next);
                        }
                    }
                    self.finish(&c, &mut wide, out);
                    five.pop_front();
                }
            });
        (self.w, self.h, px)
    }
}
/// Rows that one processor core does at a time.
const BAND: usize = 32;
/// The three colours of the pixel in the middle. It has the colour `k` itself, and the pixels next to
/// it in the row have the colour `next`.
#[inline(always)]
fn colours(g: [&[f32; 5]; 5], k: usize, next: usize) -> [f32; 3] {
    let c = g[2][2];
    let h2 = g[2][0] + g[2][4];
    let v2 = g[0][2] + g[4][2];
    let diag = g[1][1] + g[1][3] + g[3][1] + g[3][3];
    let mut o = [0.0f32; 3];
    o[k] = c;
    if k == 1 {
        let along_row = (5.0 * c + 4.0 * (g[2][1] + g[2][3]) - diag - h2 + 0.5 * v2) / 8.0;
        let along_col = (5.0 * c + 4.0 * (g[1][2] + g[3][2]) - diag - v2 + 0.5 * h2) / 8.0;
        o[next] = along_row;
        o[2 - next] = along_col;
    } else {
        let cross1 = g[2][1] + g[2][3] + g[1][2] + g[3][2];
        o[1] = (4.0 * c + 2.0 * cross1 - h2 - v2) / 8.0;
        o[2 - k] = (6.0 * c + 2.0 * diag - 1.5 * (h2 + v2)) / 8.0;
    }
    o.map(|v| v.clamp(0.0, 1.0))
}

/// Sensors that are not RGB Bayer (X-Trans, four-colour, linear DNG) use the library's own path.
fn fallback(raw: &RawImage, quality: Quality) -> Result<(usize, usize, Vec<[f16; 4]>)> {
    use ProcessingStep::*;
    let img = RawDevelop::new_with(&[
        Rescale,
        Demosaic,
        FujiRotate,
        CropActiveArea,
        WhiteBalance,
        Calibrate,
        CropDefault,
    ])
    .develop_intermediate(raw)
    .map_err(|e| anyhow!("{e}"))?;
    let d = img.dim();
    let conv = |r: f32, g: f32, b: f32| {
        [
            f16::from_f32(r),
            f16::from_f32(g),
            f16::from_f32(b),
            f16::ONE,
        ]
    };
    let px: Vec<_> = match img {
        Intermediate::Monochrome(p) => p.data.par_iter().map(|v| conv(*v, *v, *v)).collect(),
        Intermediate::ThreeColor(p) => p.data.par_iter().map(|c| conv(c[0], c[1], c[2])).collect(),
        Intermediate::FourColor(_) => bail!("This sensor type is not supported yet"),
    };
    if quality == Quality::Full {
        return Ok((d.w, d.h, px));
    }
    let (w, h) = (d.w / 2, d.h / 2);
    let half = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % w * 2, i / w * 2);
            let q = [
                px[y * d.w + x],
                px[y * d.w + x + 1],
                px[(y + 1) * d.w + x],
                px[(y + 1) * d.w + x + 1],
            ];
            let f = |c: usize| q.iter().map(|p| p[c].to_f32()).sum::<f32>() / 4.0;
            conv(f(0), f(1), f(2))
        })
        .collect();
    Ok((w, h, half))
}

/// Channel gains with the smallest at 1, so that a clipped highlight stays white.
fn white_balance(raw: &RawImage) -> [f32; 3] {
    let c = raw.wb_coeffs;
    let c = if c[..3].iter().all(|v| v.is_finite() && *v > 0.0) {
        [c[0], c[1], c[2]]
    } else {
        let n = raw.neutralwb();
        [n[0], n[1], n[2]]
    };
    let m = c.iter().copied().fold(f32::MAX, f32::min);
    c.map(|v| v / m)
}
fn camera_to_srgb(raw: &RawImage) -> [[f32; 3]; 3] {
    const SRGB_TO_XYZ: [[f32; 3]; 3] = [
        [0.4124564, 0.3575761, 0.1804375],
        [0.2126729, 0.7151522, 0.0721750],
        [0.0193339, 0.119_192, 0.9503041],
    ];
    let Some((_, x)) = raw
        .color_matrix_find_first([
            Illuminant::D65,
            Illuminant::Daylight,
            Illuminant::D55,
            Illuminant::D50,
            Illuminant::Flash,
            Illuminant::A,
        ])
        .filter(|(_, m)| m.len() >= 9)
    else {
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    };
    let mut m = [[0.0f32; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            for k in 0..3 {
                m[i][j] += x[i * 3 + k] * SRGB_TO_XYZ[k][j];
            }
        }
        let s: f32 = m[i].iter().sum();
        m[i] = m[i].map(|v| v / s);
    }
    invert(m)
}
fn invert(m: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let c = |r: usize, k: usize| {
        let (a, b, d, e) = ((r + 1) % 3, (r + 2) % 3, (k + 1) % 3, (k + 2) % 3);
        m[a][d] * m[b][e] - m[a][e] * m[b][d]
    };
    let det = m[0][0] * c(0, 0) + m[0][1] * c(0, 1) + m[0][2] * c(0, 2);
    std::array::from_fn(|i| std::array::from_fn(|j| c(j, i) / det))
}

/// EXIF orientation 1 to 8, applied to the pixels.
fn upright(img: &mut LinearImage, o: u16) {
    if !(2..=8).contains(&o) {
        return;
    }
    let (w, h) = (img.width, img.height);
    let (nw, nh) = if o >= 5 { (h, w) } else { (w, h) };
    let src = &img.pixels;
    let mut out = vec![[f16::ZERO; 4]; nw * nh];
    // Small squares, because each row of the result reads a column of the source.
    const SQUARE: usize = 32;
    out.par_chunks_mut(nw * SQUARE)
        .enumerate()
        .for_each(|(band, rows)| {
            for x0 in (0..nw).step_by(SQUARE) {
                for (n, row) in rows.chunks_exact_mut(nw).enumerate() {
                    let y = band * SQUARE + n;
                    // Where the first pixel comes from, and the step to the next one.
                    let from = |x: usize| {
                        let (sx, sy) = match o {
                            2 => (w - 1 - x, y),
                            3 => (w - 1 - x, h - 1 - y),
                            4 => (x, h - 1 - y),
                            5 => (y, x),
                            6 => (y, h - 1 - x),
                            7 => (w - 1 - y, h - 1 - x),
                            _ => (w - 1 - y, x),
                        };
                        sy * w + sx
                    };
                    let end = (x0 + SQUARE).min(nw);
                    let first = from(x0);
                    let step = if end - x0 > 1 {
                        from(x0 + 1) as isize - first as isize
                    } else {
                        0
                    };
                    let mut at = first as isize;
                    for p in &mut row[x0..end] {
                        *p = src[at as usize];
                        at += step;
                    }
                }
            }
        });
    (img.width, img.height, img.pixels) = (nw, nh, out);
}

/// The camera's JPEG, upright. For CR3 this reads the 1620 px copy near the start of the file.
pub fn preview(path: &Path) -> Result<DynamicImage> {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cr3"))
        && let Some(i) = cr3_preview(path)
    {
        return Ok(i);
    }
    let src = RawSource::new(path)?;
    let dec = rawler::get_decoder(&src).map_err(|e| anyhow!("{e}"))?;
    let p = RawDecodeParams::default();
    let mut img = [
        dec.preview_image(&src, &p),
        dec.full_image(&src, &p),
        dec.thumbnail_image(&src, &p),
    ]
    .into_iter()
    .find_map(|r| r.ok().flatten())
    .context("No preview in this file")?;
    let o = dec
        .raw_metadata(&src, &p)
        .ok()
        .and_then(|m| m.exif.orientation)
        .unwrap_or(1);
    if let Some(o) = Orientation::from_exif(o as u8) {
        img.apply_orientation(o);
    }
    Ok(img)
}
/// The largest JPEG in the file, upright. Slower than `preview`.
pub fn full_jpeg(path: &Path) -> Result<DynamicImage> {
    let src = RawSource::new(path)?;
    let dec = rawler::get_decoder(&src).map_err(|e| anyhow!("{e}"))?;
    let p = RawDecodeParams::default();
    let found = [dec.preview_image(&src, &p), dec.full_image(&src, &p)];
    let found = found.into_iter().filter_map(|r| r.ok().flatten());
    let mut img = found
        .max_by_key(|i| i.width())
        .context("No JPEG in this file")?;
    let o = dec
        .raw_metadata(&src, &p)
        .ok()
        .and_then(|m| m.exif.orientation)
        .unwrap_or(1);
    if let Some(o) = Orientation::from_exif(o as u8) {
        img.apply_orientation(o);
    }
    Ok(img)
}
fn cr3_preview(path: &Path) -> Option<DynamicImage> {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(2 << 20)
        .read_to_end(&mut head)
        .ok()?;
    let find = |n: &[u8], from: usize| {
        head.get(from..)?
            .windows(n.len())
            .position(|w| w == n)
            .map(|i| i + from)
    };
    let box_at = find(b"PRVW", 0)?;
    let start = find(&[0xff, 0xd8, 0xff], box_at)?;
    if start - box_at > 64 {
        return None;
    }
    let size = u32::from_be_bytes(head.get(start - 4..start)?.try_into().ok()?) as usize;
    let mut img =
        image::load_from_memory_with_format(head.get(start..start + size)?, ImageFormat::Jpeg)
            .ok()?;
    let t = head.get(find(b"CMT1", 0)? + 4..)?;
    let le = t.starts_with(b"II");
    let u16_at = |i: usize| {
        let b: [u8; 2] = t.get(i..i + 2)?.try_into().ok()?;
        Some(if le {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    };
    let u32_at = |i: usize| {
        let b: [u8; 4] = t.get(i..i + 4)?.try_into().ok()?;
        Some(if le {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    };
    let ifd = u32_at(4)? as usize;
    for k in 0..u16_at(ifd)? as usize {
        let e = ifd + 2 + 12 * k;
        if u16_at(e)? == 0x112 {
            if let Some(o) = Orientation::from_exif(u16_at(e + 8)? as u8) {
                img.apply_orientation(o);
            }
            break;
        }
    }
    Some(img)
}

pub fn metadata(path: &Path) -> Result<Metadata> {
    let src = RawSource::new(path)?;
    let dec = rawler::get_decoder(&src).map_err(|e| anyhow!("{e}"))?;
    let p = RawDecodeParams::default();
    let m = dec.raw_metadata(&src, &p).map_err(|e| anyhow!("{e}"))?;
    let r = dec.raw_image(&src, &p, true).map_err(|e| anyhow!("{e}"))?;
    let (w, h) = r
        .crop_area
        .or(r.active_area)
        .map_or((r.width, r.height), |a| (a.d.w, a.d.h));
    let x = m.exif;
    let f = |r: Option<rawler::formats::tiff::Rational>| {
        r.filter(|r| r.d > 0).map(|r| r.n as f32 / r.d as f32)
    };
    let (width, height) = if x.orientation.unwrap_or(1) >= 5 {
        (h, w)
    } else {
        (w, h)
    };
    Ok(Metadata {
        width: width as u32,
        height: height as u32,
        camera: format!("{} {}", m.make, m.model).trim().into(),
        lens: x.lens_model.clone().unwrap_or_default(),
        taken: x
            .date_time_original
            .as_deref()
            .or(x.create_date.as_deref())
            .and_then(crate::iso_date),
        iso: x
            .iso_speed_ratings
            .map(u32::from)
            .filter(|v| *v < 65535)
            .or(x.recommended_exposure_index)
            .or(x.iso_speed),
        aperture: f(x.fnumber),
        shutter: x.exposure_time.map(|r| (r.n, r.d)),
        focal: f(x.focal_length),
    })
}

const N: usize = 256;
fn default_curve() -> Vec<f32> {
    (0..N)
        .map(|i| {
            let x = (i as f32 / (N - 1) as f32).powi(2) * 1.6;
            ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
        })
        .collect()
}
/// Finds the tone curve that gives this RAW the same brightness distribution as the camera JPEG.
fn match_curve(img: &LinearImage, j: &image::RgbImage) -> Vec<f32> {
    let bin = |v: f32| ((v.max(0.0).sqrt() * 1023.0) as usize).min(1023);
    let cdf = |h: Vec<u32>| {
        let t: u32 = h.iter().sum();
        let mut a = 0;
        h.iter()
            .map(|v| {
                a += v;
                a as f32 / t.max(1) as f32
            })
            .collect::<Vec<f32>>()
    };
    let luma = |r: f32, g: f32, b: f32| 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let step = (img.pixels.len() / 400_000).max(1) | 1;
    let (mut a, mut b) = (vec![0u32; 1024], vec![0u32; 1024]);
    for p in img.pixels.iter().step_by(step) {
        a[bin(luma(p[0].to_f32(), p[1].to_f32(), p[2].to_f32()))] += 1;
    }
    let s: Vec<f32> = (0..256).map(|i| srgb_to_linear(i as f32 / 255.0)).collect();
    for p in j.pixels() {
        b[bin(luma(s[p[0] as usize], s[p[1] as usize], s[p[2] as usize]))] += 1;
    }
    let (a, b) = (cdf(a), cdf(b));
    let mut c = vec![0.0f32; N];
    let mut k = 0;
    // Work in square-root space, where both ends of the range have similar weight.
    for (i, c) in c.iter_mut().enumerate() {
        let q = a[(i * 1023 / (N - 1)).min(1023)];
        while k < 1023 && b[k] < q {
            k += 1;
        }
        *c = k as f32 / 1023.0;
    }
    c[0] = 0.0;
    let used = a.iter().position(|v| *v > 0.9995).unwrap_or(1023) * (N - 1) / 1023;
    if used < N - 1 {
        let y = c[used];
        for i in used..N {
            let t = (i - used) as f32 / (N - 1 - used) as f32;
            c[i] = y + (1.0 - y) * (1.0 - (1.0 - t).powi(2));
        }
    }
    for _ in 0..4 {
        let o = c.clone();
        for i in 1..N - 1 {
            let r = 6.min(i).min(N - 1 - i);
            c[i] = o[i - r..=i + r].iter().sum::<f32>() / (2 * r + 1) as f32;
        }
    }
    for i in 1..N {
        c[i] = c[i].max(c[i - 1]);
    }
    c.iter().map(|v| v * v).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn turns_photos_as_the_camera_says() {
        // 1 2 3 / 4 5 6, and what each orientation makes of it.
        let want: [(u16, usize, [u8; 6]); 7] = [
            (2, 3, [3, 2, 1, 6, 5, 4]),
            (3, 3, [6, 5, 4, 3, 2, 1]),
            (4, 3, [4, 5, 6, 1, 2, 3]),
            (5, 2, [1, 4, 2, 5, 3, 6]),
            (6, 2, [4, 1, 5, 2, 6, 3]),
            (7, 2, [6, 3, 5, 2, 4, 1]),
            (8, 2, [3, 6, 2, 5, 1, 4]),
        ];
        for (o, width, v) in want {
            let mut i = LinearImage {
                width: 3,
                height: 2,
                pixels: (1..=6u8).map(|v| [f16::from_f32(v as f32); 4]).collect(),
                base_curve: None,
            };
            upright(&mut i, o);
            let got: Vec<u8> = i.pixels.iter().map(|p| p[0].to_f32() as u8).collect();
            assert_eq!(
                (i.width, got.as_slice()),
                (width, &v[..]),
                "orientation {o}"
            );
        }
    }
    #[test]
    fn inverse() {
        let m = [[1.0, 0.2, 0.0], [0.1, 0.9, 0.3], [0.0, 0.1, 1.1]];
        let i = invert(m);
        for r in 0..3 {
            for c in 0..3 {
                let v: f32 = (0..3).map(|k| m[r][k] * i[k][c]).sum();
                assert!((v - f32::from(r == c)).abs() < 1e-5);
            }
        }
    }
    #[test]
    fn flat_grey_survives_demosaic() {
        let d = vec![1000u16; 64];
        let b = Bayer {
            data: &d,
            stride: 8,
            rows: 8,
            x0: 0,
            y0: 0,
            w: 8,
            h: 8,
            colour: [[0, 1], [1, 2]],
            black: [[0.0; 2]; 2],
            gain: [[0.0005; 2]; 2],
            matrix: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        };
        for p in b.full().2.iter().chain(b.half().2.iter()) {
            for c in 0..3 {
                assert!((p[c].to_f32() - 0.5).abs() < 1e-3, "{p:?}");
            }
        }
    }
}
