//! The models that Tone knows, and how their files get into the right place.
//! Tone does not download anything: the user gets a file with the browser and adds it here.
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// ONNX Runtime. It runs all models.
    Engine,
    Remove,
    Noise,
}
/// One download. Only the exact file that was tested is accepted.
pub struct Item {
    pub kind: Kind,
    pub name: &'static str,
    pub what: &'static str,
    pub megabytes: u32,
    pub licence: &'static str,
    /** The page about it. */
    pub page: &'static str,
    /** The file itself. */
    pub url: &'static str,
    sha256: &'static str,
    /** The file to take out of the download, or nothing if the download is the file. */
    inside: &'static str,
    /** Its place in the `models` folder. */
    place: &'static str,
}
const ENGINE: Item = Item {
    kind: Kind::Engine,
    name: "AI engine",
    what: "ONNX Runtime by Microsoft. The models below need it.",
    licence: "MIT",
    page: "https://onnxruntime.ai",
    ..ENGINE_FILE
};
#[cfg(windows)]
const ENGINE_FILE: Item = Item {
    megabytes: 18,
    url: "https://github.com/microsoft/onnxruntime/releases/download/v1.22.1/Microsoft.ML.OnnxRuntime.DirectML.1.22.1.nupkg",
    sha256: "9fe1d91a697fb8a68abd29fdc2a88dea8f864ee74e758a055ce63c9e023c6908",
    inside: "runtimes/win-x64/native/onnxruntime.dll",
    place: "runtime/onnxruntime.dll",
    ..NOTHING
};
#[cfg(target_os = "macos")]
const ENGINE_FILE: Item = Item {
    megabytes: 43,
    url: "https://github.com/microsoft/onnxruntime/releases/download/v1.23.2/onnxruntime-osx-universal2-1.23.2.tgz",
    sha256: "49ae8e3a66ccb18d98ad3fe7f5906b6d7887df8a5edd40f49eb2b14e20885809",
    inside: "lib/libonnxruntime.1.23.2.dylib",
    place: "runtime/libonnxruntime.dylib",
    ..NOTHING
};
#[cfg(not(any(windows, target_os = "macos")))]
const ENGINE_FILE: Item = Item {
    megabytes: 8,
    url: "https://github.com/microsoft/onnxruntime/releases/download/v1.23.2/onnxruntime-linux-x64-1.23.2.tgz",
    sha256: "1fa4dcaef22f6f7d5cd81b28c2800414350c10116f5fdd46a2160082551c5f9b",
    inside: "lib/libonnxruntime.so.1.23.2",
    place: "runtime/libonnxruntime.so",
    ..NOTHING
};
const NOTHING: Item = Item {
    kind: Kind::Engine,
    name: "",
    what: "",
    megabytes: 0,
    licence: "",
    page: "",
    url: "",
    sha256: "",
    inside: "",
    place: "",
};
pub const ITEMS: [Item; 3] = [
    ENGINE,
    Item {
        kind: Kind::Noise,
        name: "Okeinla",
        what: "Noise reduction for RAW photos, in Detail.",
        megabytes: 109,
        licence: "GPL-3.0",
        page: "https://github.com/AyedaOk/okeinla",
        url: "https://github.com/darktable-org/darktable-ai/releases/download/release-5.8.0/rawdenoise-okeinla.dtmodel",
        sha256: "57ff0cd566b0e4e9bd820c0772727388a9af85dcb4cc10c7597cf4600d3d23c8",
        inside: "rawdenoise-okeinla/model_bayer.onnx",
        place: "okeinla.onnx",
    },
    Item {
        kind: Kind::Remove,
        name: "MI-GAN",
        what: "Removes objects, in Heal.",
        megabytes: 30,
        licence: "MIT",
        page: "https://huggingface.co/andraniksargsyan/migan",
        url: "https://huggingface.co/andraniksargsyan/migan/resolve/main/migan.onnx",
        sha256: "593eba0b7e04730f1b61c0a3cbca68d97d8d6a7ff5c6a44a7b9d7fcd880fc5ae",
        inside: "",
        place: "migan.onnx",
    },
];
static DATA: OnceLock<PathBuf> = OnceLock::new();
/// Where each item is. `None` until the first look, and after a change.
static FOUND: Mutex<Option<[Option<PathBuf>; 3]>> = Mutex::new(None);

/// Sets the folder for models: `models` in the folder of the library.
pub fn keep_in(data: &Path) {
    let _ = DATA.set(data.join("models"));
}
pub fn folder() -> Option<&'static Path> {
    DATA.get().map(PathBuf::as_path)
}
/// The file of an item, in the user's folder or in a `models` folder next to the app or above it.
pub fn file(kind: Kind) -> Option<PathBuf> {
    let i = ITEMS.iter().position(|i| i.kind == kind)?;
    let mut g = FOUND.lock().unwrap();
    let all = g.get_or_insert_with(|| {
        let exe = std::env::current_exe().unwrap_or_default();
        let near = exe.ancestors().skip(1).take(9).map(|d| d.join("models"));
        let all: Vec<PathBuf> = folder().map(Into::into).into_iter().chain(near).collect();
        ITEMS
            .each_ref()
            .map(|i| all.iter().map(|d| d.join(i.place)).find(|f| f.is_file()))
    });
    all[i].clone()
}
/// True if this tool can run: its model and the engine are both here.
pub fn available(kind: Kind) -> bool {
    file(kind).is_some() && file(Kind::Engine).is_some()
}
/// Puts a downloaded file in its place. It returns the item, or an error in plain words.
pub fn add(download: &Path) -> Result<&'static Item> {
    let to = folder().context("There is no folder for models")?;
    add_to(download, to, &ITEMS)
}
fn add_to<'a>(download: &Path, to: &Path, items: &'a [Item]) -> Result<&'a Item> {
    let name = download.file_name().unwrap_or_default().to_string_lossy();
    let mut f = File::open(download).with_context(|| format!("Cannot open {name}"))?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    let sum: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let Some(item) = items.iter().find(|i| i.sha256 == sum) else {
        bail!("{name} is not one of the files in this list, or the download is not complete");
    };
    f.rewind()?;
    let place = to.join(item.place);
    std::fs::create_dir_all(place.parent().unwrap_or(to))?;
    let new = place.with_extension("new");
    let mut out = File::create(&new)?;
    let copied = if item.inside.is_empty() {
        std::io::copy(&mut f, &mut out).map_err(Into::into)
    } else {
        unpack(f, item.inside, &mut out)
    };
    drop(out);
    let done = copied.and_then(|_| {
        std::fs::rename(&new, &place)
            .context("The file is in use. Close Tone, start it again and add the file first")
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done?;
    *FOUND.lock().unwrap() = None;
    Ok(item)
}
/// Copies one file out of a zip or a tar.gz.
fn unpack(mut f: File, inside: &str, out: &mut File) -> Result<u64> {
    let mut start = [0; 2];
    f.read_exact(&mut start)?;
    f.rewind()?;
    if start == *b"PK" {
        let mut z = zip::ZipArchive::new(f)?;
        let mut e = z.by_name(inside)?;
        return Ok(std::io::copy(&mut e, out)?);
    }
    let mut t = tar::Archive::new(flate2::read::GzDecoder::new(f));
    for e in t.entries()? {
        let mut e = e?;
        if e.path()?.ends_with(inside) {
            return Ok(std::io::copy(&mut e, out)?);
        }
    }
    bail!("The download does not hold {inside}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn adds_only_known_files_and_unpacks_them() {
        let d = std::env::temp_dir().join(format!("tone-models-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let sum = |b: &[u8]| -> &'static str {
            let h = Sha256::digest(b);
            let s: String = h.iter().map(|b| format!("{b:02x}")).collect();
            s.leak()
        };
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("a/model.onnx", o).unwrap();
        z.write_all(b"model").unwrap();
        let zip = z.finish().unwrap().into_inner();
        let mut t = tar::Builder::new(flate2::write::GzEncoder::new(vec![], Default::default()));
        let mut h = tar::Header::new_gnu();
        h.set_size(6);
        h.set_mode(0o644);
        t.append_data(&mut h, "top/lib/engine.so", &b"engine"[..])
            .unwrap();
        let tgz = t.into_inner().unwrap().finish().unwrap();
        let item = |b: &[u8], inside, place| Item {
            sha256: sum(b),
            inside,
            place,
            ..NOTHING
        };
        let items = [
            item(&zip, "a/model.onnx", "model.onnx"),
            item(&tgz, "lib/engine.so", "runtime/engine.so"),
            item(b"plain", "", "plain.onnx"),
        ];
        let read = |p: &str| std::fs::read(d.join("models").join(p)).unwrap();
        for (n, b) in [
            ("z.dtmodel", &zip[..]),
            ("t.tgz", &tgz),
            ("p.onnx", b"plain"),
        ] {
            std::fs::write(d.join(n), b).unwrap();
            add_to(&d.join(n), &d.join("models"), &items).unwrap();
        }
        assert_eq!(read("model.onnx"), b"model");
        assert_eq!(read("runtime/engine.so"), b"engine");
        assert_eq!(read("plain.onnx"), b"plain");
        // Half a download, or another file.
        std::fs::write(d.join("half"), &zip[..20]).unwrap();
        assert!(add_to(&d.join("half"), &d.join("models"), &items).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
