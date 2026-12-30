//! Writes edited photos to new files at full quality.
use anyhow::{Context, Result};
use image::{
    ExtendedColorType, ImageEncoder,
    codecs::{jpeg::JpegEncoder, png::PngEncoder, tiff::TiffEncoder, webp::WebPEncoder},
};
use photo_core::EditState;
use photo_decode::{Metadata, Quality};
use photo_render::{Renderer, View};
use rayon::prelude::*;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Jpeg,
    Png,
    Tiff16,
    WebP,
}
impl Format {
    pub const ALL: [Format; 4] = [Self::Jpeg, Self::Png, Self::Tiff16, Self::WebP];
    pub fn label(self) -> &'static str {
        ["JPEG", "PNG", "TIFF 16-bit", "WebP lossless"][self as usize]
    }
    pub fn extension(self) -> &'static str {
        ["jpg", "png", "tif", "webp"][self as usize]
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub format: Format,
    pub quality: u8,
    /** Largest size of a JPEG in megabytes. Then the export finds the quality by itself. */
    pub limit: Option<f32>,
    /** Long edge in pixels. `None` keeps full size. */
    pub long_edge: Option<u32>,
    pub folder: PathBuf,
    /** Can hold {name}, {date} and {project}. {trip} is the old name of {project}. */
    pub template: String,
    /** Write camera data to JPEG files. Location is never written. */
    pub camera_data: bool,
}

pub fn file_stem(template: &str, name: &str, taken: &str, trip: &str) -> String {
    let date = taken.get(..10).unwrap_or("no-date");
    let s = template
        .replace("{date}", date)
        .replace("{project}", trip)
        .replace("{trip}", trip)
        .replace("{name}", name);
    let s: String = s
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_end_matches('.').to_string();
    if s.is_empty() { name.into() } else { s }
}
/// What an export wrote.
#[derive(Clone, Debug, PartialEq)]
pub struct Exported {
    pub path: PathBuf,
    /// The new size in pixels, if the photo had to get smaller to stay below the limit.
    pub shrunk: Option<(u32, u32)>,
}
/// Below this quality a JPEG looks poor. Fewer pixels look better then.
const POOR: u8 = 60;
/// The JPEG with the best quality that is not larger than `most` bytes. If even a poor one is larger, the
/// answer is how large a good one is.
fn fit(
    px: &[u8],
    size: (u32, u32),
    most: usize,
    exif: &Option<Vec<u8>>,
) -> Result<std::result::Result<Vec<u8>, usize>> {
    let at = |q: u8| -> Result<Vec<u8>> {
        let mut v = vec![];
        jpeg(&mut v, px, size, q, exif.clone())?;
        Ok(v)
    };
    let (mut low, mut high) = (POOR, 101);
    let mut best = at(low)?;
    if best.len() > most {
        return Ok(Err(at(85)?.len()));
    }
    // Most photos end near 90, so start there.
    let mut q = 90;
    while high - low > 1 {
        let v = at(q)?;
        if v.len() <= most {
            (low, best) = (q, v);
        } else {
            high = q;
        }
        q = low + (high - low) / 2;
    }
    Ok(Ok(best))
}
/// Exports one photo. It never overwrites a file.
pub fn export(
    r: &Renderer,
    source: &Path,
    edit: &EditState,
    set: &Settings,
    stem: &str,
) -> Result<Exported> {
    let meta = photo_decode::metadata(source)?;
    let (img, failed) = photo_fill::Base::of(edit).load(source, Quality::Full)?;
    if let Some(e) = failed {
        // A noisy file without a word would be a bad surprise.
        return Err(e);
    }
    let long = img.width.max(img.height) as u32;
    let gpu = r.upload(&img, long);
    drop(img);
    let full = r.output_size(&gpu, edit, false, None);
    let size = match set.long_edge {
        Some(l) if l < full.0.max(full.1) => r.output_size(&gpu, edit, false, Some(l)),
        _ => full,
    };
    let precise = set.format == Format::Tiff16;
    let mut px = r.render_to_bytes(&gpu, edit, &View::default(), size, precise)?;
    let mut ready = None;
    let mut shrunk = None;
    if let (Some(mb), Format::Jpeg) = (set.limit, set.format) {
        // A megabyte is a million bytes here. Where it means a little more, the file fits as well.
        let most = (mb * 1e6) as usize;
        let exif = set.camera_data.then(|| exif_block(&meta).ok()).flatten();
        let mut now = size;
        for _ in 0..8 {
            match fit(&px, now, most, &exif)? {
                Ok(v) => {
                    ready = Some(v);
                    break;
                }
                Err(good) => {
                    let k = (most as f32 / good as f32).sqrt().min(0.95) * 0.98;
                    let long = ((now.0.max(now.1) as f32 * k) as u32).max(16);
                    now = r.output_size(&gpu, edit, false, Some(long));
                    px = r.render_to_bytes(&gpu, edit, &View::default(), now, false)?;
                    shrunk = Some(now);
                }
            }
        }
        anyhow::ensure!(ready.is_some(), "This photo cannot be as small as {mb} MB");
    }
    drop(gpu);
    std::fs::create_dir_all(&set.folder)
        .with_context(|| format!("Cannot create {}", set.folder.display()))?;
    let (path, file) = unused(
        &set.folder
            .join(format!("{stem}.{}", set.format.extension())),
    )?;
    let done = match ready {
        Some(v) => (&file)
            .write_all(&v)
            .and_then(|_| file.sync_all())
            .map_err(Into::into),
        None => write(file, &px, size, set, &meta),
    };
    if let Err(e) = done {
        let _ = std::fs::remove_file(&path);
        return Err(e.context(format!("Cannot write {}", path.display())));
    }
    Ok(Exported { path, shrunk })
}
fn write(file: File, px: &[u8], (w, h): (u32, u32), set: &Settings, meta: &Metadata) -> Result<()> {
    let mut f = BufWriter::with_capacity(1 << 20, file);
    let rgb = || {
        px.as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect::<Vec<u8>>()
    };
    match set.format {
        Format::Jpeg => {
            let exif = set.camera_data.then(|| exif_block(meta).ok()).flatten();
            jpeg(&mut f, px, (w, h), set.quality, exif)?
        }
        Format::Png => {
            PngEncoder::new(&mut f).write_image(&rgb(), w, h, ExtendedColorType::Rgb8)?
        }
        Format::WebP => {
            WebPEncoder::new_lossless(&mut f).write_image(&rgb(), w, h, ExtendedColorType::Rgb8)?
        }
        Format::Tiff16 => {
            let b: Vec<u8> = px
                .as_chunks::<8>()
                .0
                .iter()
                .flat_map(|p| {
                    [0, 2, 4].map(|i| {
                        (half::f16::from_le_bytes([p[i], p[i + 1]])
                            .to_f32()
                            .clamp(0.0, 1.0)
                            * 65535.0)
                            .round() as u16
                    })
                })
                .flat_map(u16::to_ne_bytes)
                .collect();
            TiffEncoder::new(&mut f).write_image(&b, w, h, ExtendedColorType::Rgb16)?
        }
    }
    f.flush()?;
    Ok(f.into_inner().map_err(|e| e.into_error())?.sync_all()?)
}
/// Writes a JPEG from pixels with four bytes each. All processor cores work on it: each one writes some
/// rows as a small JPEG, and the parts are joined with the restart marks that the format has for this.
pub fn jpeg(
    out: &mut impl Write,
    px: &[u8],
    (w, h): (u32, u32),
    quality: u8,
    exif: Option<Vec<u8>>,
) -> Result<()> {
    // Blocks of 8 x 8 pixels. The format counts them with 16 bits between two marks.
    anyhow::ensure!(
        w.max(h) < 65536,
        "A JPEG can have 65535 pixels on a side at most"
    );
    let across = w.div_ceil(8);
    let most = (65535 / across).max(1);
    let down = h.div_ceil(8).div_ceil(48).clamp(1, most);
    let rows = down * 8;
    let part = |(n, p): (usize, &[u8])| -> Result<Vec<u8>> {
        let rgb: Vec<u8> = p
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        let mut v = Vec::with_capacity(rgb.len() / 6);
        let mut e = JpegEncoder::new_with_quality(&mut v, quality);
        if let Some(x) = exif.as_ref().filter(|_| n == 0) {
            e.set_exif_metadata(x.clone())?;
        }
        e.write_image(&rgb, w, (p.len() / 4) as u32 / w, ExtendedColorType::Rgb8)?;
        Ok(v)
    };
    let parts: Vec<Vec<u8>> = px
        .par_chunks((w * rows * 4) as usize)
        .enumerate()
        .map(part)
        .collect::<Result<_>>()?;
    for (n, p) in parts.iter().enumerate() {
        let (size, scan) = marks(p).context("A part of the JPEG is broken")?;
        let picture = &p[scan..p.len() - 2];
        if n == 0 {
            // The first part has the header. It gets the full height, and the distance between two marks.
            let start = p[..scan].windows(2).rposition(|m| m == [0xff, 0xda]);
            let start = start.context("A part of the JPEG is broken")?;
            let mut head = p[..start].to_vec();
            head[size + 5..size + 7].copy_from_slice(&(h as u16).to_be_bytes());
            out.write_all(&head)?;
            out.write_all(&[0xff, 0xdd, 0, 4])?;
            out.write_all(&((across * down) as u16).to_be_bytes())?;
            out.write_all(&p[start..scan])?;
        } else {
            out.write_all(&[0xff, 0xd0 + (n as u8 - 1) % 8])?;
        }
        out.write_all(picture)?;
    }
    Ok(out.write_all(&[0xff, 0xd9])?)
}
/// Where the size and the picture itself start in a JPEG.
fn marks(p: &[u8]) -> Option<(usize, usize)> {
    let (mut at, mut size) = (2, None);
    loop {
        let (mark, len) = (
            *p.get(at + 1)?,
            u16::from_be_bytes([*p.get(at + 2)?, *p.get(at + 3)?]),
        );
        if mark == 0xc0 {
            size = Some(at);
        }
        at += 2 + len as usize;
        if mark == 0xda {
            return Some((size?, at));
        }
    }
}
fn exif_block(m: &Metadata) -> Result<Vec<u8>> {
    use exif::{Field, In, Rational, Tag, Value};
    let ascii = |s: &str| Value::Ascii(vec![s.bytes().filter(u8::is_ascii).collect()]);
    let ten = |v: f32| {
        Value::Rational(vec![Rational {
            num: (v * 10.0).round() as u32,
            denom: 10,
        }])
    };
    let mut v = vec![];
    let mut add = |tag, value| {
        v.push(Field {
            tag,
            ifd_num: In::PRIMARY,
            value,
        })
    };
    if !m.camera.is_empty() {
        add(Tag::Model, ascii(&m.camera));
        add(Tag::Make, ascii(m.camera.split(' ').next().unwrap_or("")));
    }
    if !m.lens.is_empty() {
        add(Tag::LensModel, ascii(&m.lens));
    }
    if let Some(t) = &m.taken {
        add(Tag::DateTimeOriginal, ascii(&t.replacen('-', ":", 2)));
    }
    if let Some(i) = m.iso {
        add(
            Tag::PhotographicSensitivity,
            Value::Short(vec![i.min(65535) as u16]),
        );
    }
    if let Some(a) = m.aperture {
        add(Tag::FNumber, ten(a));
    }
    if let Some(a) = m.focal {
        add(Tag::FocalLength, ten(a));
    }
    if let Some((n, d)) = m.shutter {
        add(
            Tag::ExposureTime,
            Value::Rational(vec![Rational { num: n, denom: d }]),
        );
    }
    add(Tag::Orientation, Value::Short(vec![1]));
    let mut w = exif::experimental::Writer::new();
    for f in &v {
        w.push_field(f);
    }
    let mut c = std::io::Cursor::new(vec![]);
    w.write(&mut c, true)?;
    Ok(c.into_inner())
}
/// Reserves a name that is not in use, so that two exports cannot take the same one.
fn unused(path: &Path) -> Result<(PathBuf, File)> {
    let stem = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    for n in 1..100_000 {
        let p = if n == 1 {
            path.to_path_buf()
        } else {
            path.with_file_name(format!("{stem} ({n}).{ext}"))
        };
        match File::create_new(&p) {
            Ok(f) => return Ok((p, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e).with_context(|| format!("Cannot create {}", p.display())),
        }
    }
    anyhow::bail!("Too many files are named {}", path.display())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_jpeg_in_parts_is_the_same_picture() {
        for (w, h) in [(1500u32, 1001u32), (33, 7), (8, 700), (9000, 90)] {
            let px: Vec<u8> = (0..w * h)
                .flat_map(|i| {
                    let (x, y) = (i % w, i / w);
                    [
                        (x * 255 / w) as u8,
                        (y * 255 / h) as u8,
                        ((x / 9 + y / 7) % 2 * 200) as u8,
                        255,
                    ]
                })
                .collect();
            let mut v = vec![];
            jpeg(&mut v, &px, (w, h), 90, None).unwrap();
            let rgb: Vec<u8> = px
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            let mut whole = vec![];
            JpegEncoder::new_with_quality(&mut whole, 90)
                .write_image(&rgb, w, h, ExtendedColorType::Rgb8)
                .unwrap();
            let open = |v: &[u8]| image::load_from_memory(v).unwrap().into_rgb8();
            assert_eq!(open(&v).dimensions(), (w, h));
            assert!(open(&v) == open(&whole), "{w} x {h}");
        }
    }
    use photo_core::Param;
    #[test]
    fn names() {
        assert_eq!(
            file_stem("{date}_{name}", "a", "2026-10-04 11:00:00", "T"),
            "2026-10-04_a"
        );
        assert_eq!(file_stem("{trip}/{name}", "a", "", "T"), "T-a");
        assert_eq!(file_stem("{project} {name}", "a", "", "T"), "T a");
    }
    #[test]
    fn a_limit_gives_the_best_file_below_it() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("s.png");
        // Fine noise, which is hard to make small.
        let mut n = 1u32;
        let im = image::RgbImage::from_fn(1200, 800, |x, _| {
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            image::Rgb([(n >> 24) as u8 / 3 + (x / 8) as u8, (n >> 16) as u8 / 3, 90])
        });
        im.save(&src).unwrap();
        let r = Renderer::headless().unwrap();
        let mut set = Settings {
            format: Format::Jpeg,
            quality: 10,
            limit: None,
            long_edge: None,
            folder: d.path().join("out"),
            template: "{name}".into(),
            camera_data: true,
        };
        let mut size = |mb: Option<f32>| {
            set.limit = mb;
            let o = export(&r, &src, &EditState::default(), &set, "s").unwrap();
            let wide = image::image_dimensions(&o.path).unwrap().0;
            assert_eq!(o.shrunk.map_or(1200, |s| s.0), wide);
            (std::fs::metadata(&o.path).unwrap().len(), wide)
        };
        // The pixels stay, and the file is just below the limit.
        let (n, wide) = size(Some(0.5));
        assert!(n <= 500_000 && n > 440_000 && wide == 1200, "{n} {wide}");
        // Much too small for all pixels: fewer of them, and still below the limit.
        let (n, wide) = size(Some(0.05));
        assert!(n <= 50_000 && n > 35_000 && wide < 900, "{n} {wide}");
        // A high limit gives the best quality that there is.
        assert_eq!(size(Some(50.0)).1, 1200);
    }
    /// An unedited 8-bit photo must come out unchanged, and crops must have the right size.
    #[test]
    fn exports_every_format() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("s.png");
        let im = image::RgbImage::from_fn(300, 200, |x, y| {
            image::Rgb([(x * 255 / 299) as u8, (y * 255 / 199) as u8, 90])
        });
        im.save(&src).unwrap();
        let r = Renderer::headless().unwrap();
        let mut set = Settings {
            format: Format::Png,
            quality: 92,
            limit: None,
            long_edge: None,
            folder: d.path().join("out"),
            template: "{name}".into(),
            camera_data: true,
        };
        let p = export(&r, &src, &EditState::default(), &set, "s")
            .unwrap()
            .path;
        let o = image::open(&p).unwrap().into_rgb8();
        assert_eq!(o.dimensions(), (300, 200));
        let worst = o
            .iter()
            .zip(im.iter())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(worst <= 2, "worst difference {worst}");
        assert!(
            export(&r, &src, &EditState::default(), &set, "s")
                .unwrap()
                .path
                .ends_with("s (2).png")
        );
        let mut e = EditState::default().with(Param::Exposure, 0.5);
        e.crop.w = 0.5;
        e.turns = 1;
        set.long_edge = Some(100);
        for f in Format::ALL {
            set.format = f;
            let p = export(&r, &src, &e, &set, "c").unwrap().path;
            assert_eq!(
                image::open(&p).unwrap().to_rgb8().dimensions(),
                (33, 100),
                "{f:?}"
            );
        }
    }
}
