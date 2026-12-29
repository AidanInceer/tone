//! Writes edited photos to new files at full quality.
use anyhow::{Context, Result};
use image::{
    ExtendedColorType, ImageEncoder,
    codecs::{jpeg::JpegEncoder, png::PngEncoder, tiff::TiffEncoder, webp::WebPEncoder},
};
use photo_core::EditState;
use photo_decode::{Metadata, Quality};
use photo_render::{Renderer, View};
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
/// Exports one photo and returns the new file. It never overwrites a file.
pub fn export(
    r: &Renderer,
    source: &Path,
    edit: &EditState,
    set: &Settings,
    stem: &str,
) -> Result<PathBuf> {
    let meta = photo_decode::metadata(source)?;
    let mut img = photo_decode::load(source, Quality::Full)?;
    let gone = edit.effective().removals;
    let half = || photo_decode::load(source, Quality::Half);
    photo_fill::remove_all(&mut img, source, &gone, Some(&half))?;
    let long = img.width.max(img.height) as u32;
    let gpu = r.upload(&img, long);
    drop(img);
    let full = r.output_size(&gpu, edit, false, None);
    let size = match set.long_edge {
        Some(l) if l < full.0.max(full.1) => r.output_size(&gpu, edit, false, Some(l)),
        _ => full,
    };
    let precise = set.format == Format::Tiff16;
    let px = r.render_to_bytes(&gpu, edit, &View::default(), size, precise)?;
    drop(gpu);
    std::fs::create_dir_all(&set.folder)
        .with_context(|| format!("Cannot create {}", set.folder.display()))?;
    let (path, file) = unused(
        &set.folder
            .join(format!("{stem}.{}", set.format.extension())),
    )?;
    if let Err(e) = write(file, &px, size, set, &meta) {
        let _ = std::fs::remove_file(&path);
        return Err(e.context(format!("Cannot write {}", path.display())));
    }
    Ok(path)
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
            let mut e = JpegEncoder::new_with_quality(&mut f, set.quality);
            if set.camera_data
                && let Ok(x) = exif_block(meta)
            {
                e.set_exif_metadata(x)?;
            }
            e.write_image(&rgb(), w, h, ExtendedColorType::Rgb8)?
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
            long_edge: None,
            folder: d.path().join("out"),
            template: "{name}".into(),
            camera_data: true,
        };
        let p = export(&r, &src, &EditState::default(), &set, "s").unwrap();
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
                .ends_with("s (2).png")
        );
        let mut e = EditState::default().with(Param::Exposure, 0.5);
        e.crop.w = 0.5;
        e.turns = 1;
        set.long_edge = Some(100);
        for f in Format::ALL {
            set.format = f;
            let p = export(&r, &src, &e, &set, "c").unwrap();
            assert_eq!(
                image::open(&p).unwrap().to_rgb8().dimensions(),
                (33, 100),
                "{f:?}"
            );
        }
    }
}
