//! Reads photo files. RAW libraries stay behind this module so they can be replaced.
mod cloud;
mod files;
mod raw;
use anyhow::{Context, Result, anyhow};
pub use cloud::{is_online_only, is_removable, shell_thumbnail};
pub use files::{copy_new, move_new};
use half::f16;
use image::{
    DynamicImage, ImageDecoder, ImageReader, RgbImage, imageops::FilterType, metadata::Orientation,
};
pub use raw::full_jpeg as thumbnail_full;
use rayon::prelude::*;
use std::path::Path;

pub const RAW_EXTENSIONS: &[&str] = &[
    "cr3", "cr2", "crw", "nef", "nrw", "arw", "srf", "sr2", "raf", "dng", "orf", "rw2", "pef",
    "srw", "erf", "iiq", "3fr", "mrw", "x3f",
];
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "tif", "tiff", "webp"];
fn extension(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
pub fn is_raw(p: &Path) -> bool {
    RAW_EXTENSIONS.contains(&extension(p).as_str())
}
pub fn is_supported(p: &Path) -> bool {
    is_raw(p) || IMAGE_EXTENSIONS.contains(&extension(p).as_str())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    /** Half size. Used for editing at screen size. */
    Half,
    Full,
}

/// Upright, linear sRGB pixels. 1.0 is sensor white. Values can go below 0 for very saturated colour.
pub struct LinearImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[f16; 4]>,
    /// Curve from linear light (indexed by its square root) to linear display light. It makes a RAW
    /// file start close to the camera's own JPEG. `None` for files that are already finished images.
    pub base_curve: Option<Vec<f32>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Metadata {
    /** Upright size. */
    pub width: u32,
    pub height: u32,
    pub camera: String,
    pub lens: String,
    pub taken: Option<String>,
    pub iso: Option<u32>,
    pub aperture: Option<f32>,
    pub shutter: Option<(u32, u32)>,
    pub focal: Option<f32>,
}

pub use raw::{Denoise, Mosaic, load_denoised};
pub fn load(path: &Path, quality: Quality) -> Result<LinearImage> {
    if is_raw(path) {
        return raw::load(path, quality)
            .with_context(|| format!("Cannot decode {}", path.display()));
    }
    let img = open_upright(path)?;
    let max = if quality == Quality::Half {
        3600
    } else {
        u32::MAX
    };
    let img = if img.width().max(img.height()) > max {
        img.resize(max, max, FilterType::Triangle)
    } else {
        img
    };
    let (width, height) = (img.width() as usize, img.height() as usize);
    let pixels = if matches!(
        img.color().bits_per_pixel() / img.color().channel_count() as u16,
        8
    ) {
        let lut: Vec<f16> = (0..256)
            .map(|i| f16::from_f32(srgb_to_linear(i as f32 / 255.0)))
            .collect();
        img.into_rgb8()
            .as_raw()
            .par_chunks_exact(3)
            .map(|p| {
                [
                    lut[p[0] as usize],
                    lut[p[1] as usize],
                    lut[p[2] as usize],
                    f16::ONE,
                ]
            })
            .collect()
    } else {
        img.into_rgb16()
            .as_raw()
            .par_chunks_exact(3)
            .map(|p| {
                let f = |v: u16| f16::from_f32(srgb_to_linear(v as f32 / 65535.0));
                [f(p[0]), f(p[1]), f(p[2]), f16::ONE]
            })
            .collect()
    };
    Ok(LinearImage {
        width,
        height,
        pixels,
        base_curve: None,
    })
}

/// A small upright picture for the library, without decoding RAW data.
pub fn thumbnail(path: &Path, long_edge: u32) -> Result<RgbImage> {
    let img = if is_raw(path) {
        raw::preview(path)?
    } else {
        open_upright(path)?
    };
    Ok(img.thumbnail(long_edge, long_edge).into_rgb8())
}

pub fn metadata(path: &Path) -> Result<Metadata> {
    if is_raw(path) {
        return raw::metadata(path);
    }
    let dec = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let (w, h) = dec.dimensions();
    let mut m = Metadata {
        width: w,
        height: h,
        ..Default::default()
    };
    let file = std::fs::File::open(path)?;
    if let Ok(x) = exif::Reader::new().read_from_container(&mut std::io::BufReader::new(file)) {
        use exif::{In, Tag, Value};
        let text = |t| {
            x.get_field(t, In::PRIMARY).and_then(|f| match &f.value {
                Value::Ascii(v) => v
                    .first()
                    .map(|b| String::from_utf8_lossy(b).trim().to_string()),
                _ => None,
            })
        };
        let ratio = |t| {
            x.get_field(t, In::PRIMARY).and_then(|f| match &f.value {
                Value::Rational(v) => v.first().copied(),
                _ => None,
            })
        };
        m.camera = text(Tag::Model).unwrap_or_default();
        m.lens = text(Tag::LensModel).unwrap_or_default();
        m.taken = text(Tag::DateTimeOriginal).and_then(|t| iso_date(&t));
        m.iso = x
            .get_field(Tag::PhotographicSensitivity, In::PRIMARY)
            .and_then(|f| f.value.get_uint(0));
        m.aperture = ratio(Tag::FNumber).map(|r| r.to_f32());
        m.focal = ratio(Tag::FocalLength).map(|r| r.to_f32());
        m.shutter = ratio(Tag::ExposureTime).map(|r| (r.num, r.denom));
        if x.get_field(Tag::Orientation, In::PRIMARY)
            .and_then(|f| f.value.get_uint(0))
            .is_some_and(|o| o >= 5)
        {
            (m.width, m.height) = (h, w);
        }
    }
    Ok(m)
}

fn open_upright(path: &Path) -> Result<DynamicImage> {
    let mut dec = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()
        .with_context(|| format!("Cannot open {}", path.display()))?;
    let o = dec.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(dec)
        .map_err(|e| anyhow!("Cannot decode {}: {e}", path.display()))?;
    img.apply_orientation(o);
    Ok(img)
}
/// EXIF "2026:10:04 12:30:00" to "2026-10-04 12:30:00".
pub(crate) fn iso_date(s: &str) -> Option<String> {
    let s = s.trim_end_matches('\0').trim();
    if s.len() < 19 || !s.is_ascii() || s.starts_with("0000") {
        return None;
    }
    Some(format!(
        "{}-{}-{} {}",
        &s[0..4],
        &s[5..7],
        &s[8..10],
        &s[11..19]
    ))
}
pub fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(
            super::iso_date("2026:10:04 12:30:00").as_deref(),
            Some("2026-10-04 12:30:00")
        );
        assert_eq!(super::iso_date("0000:00:00 00:00:00"), None);
    }
}
