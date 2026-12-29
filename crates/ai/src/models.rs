//! The models that Tone knows, and how their files get into the right place.
//! Tone does not download anything: the user gets a file with the browser and adds it here.
//! Other models are add-ons: a zip with `model.json` and an ONNX file. There is no code in them.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

/// A job in Tone that a model can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Task {
    /// Noise in RAW photos.
    RawNoise,
    /// Noise in JPEG and other finished pictures.
    PhotoNoise,
    /// New content for removed objects.
    Remove,
}
impl Task {
    pub const ALL: [Task; 3] = [Self::RawNoise, Self::PhotoNoise, Self::Remove];
    pub fn label(self) -> &'static str {
        [
            "Noise in RAW photos",
            "Noise in JPEG photos",
            "Remove objects",
        ][self as usize]
    }
    /// The name in the settings of the library.
    pub fn key(self) -> &'static str {
        ["model.raw-noise", "model.photo-noise", "model.remove"][self as usize]
    }
}
/// What a model reads and writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Input {
    /// Sensor values as red, green, green, blue at half size. Out: camera colours at full size.
    Bayer,
    /// A finished picture, 3 colours from 0 to 1, in and out.
    Picture,
    /// Bytes of a picture and a mask at 512 pixels, as MI-GAN.
    PictureAndMask,
}
/// One download. Only the exact file that was tested counts as tested.
pub struct Item {
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    pub megabytes: u32,
    pub licence: &'static str,
    /** The page about it. */
    pub page: &'static str,
    /** The file itself. */
    pub url: &'static str,
    /** 1 to 3, from tests on noisy photos. */
    pub quality: u8,
    pub speed: u8,
    pub tasks: &'static [Task],
    input: Input,
    tile: usize,
    sha256: &'static str,
    /** The file to take out of the download, or nothing if the download is the file. */
    inside: &'static str,
    /** Its place in the `models` folder. */
    place: &'static str,
}
pub const ENGINE: Item = Item {
    id: "engine",
    name: "AI engine",
    what: "ONNX Runtime by Microsoft. It runs all models.",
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
    id: "",
    name: "",
    what: "",
    megabytes: 0,
    licence: "",
    page: "",
    url: "",
    quality: 0,
    speed: 0,
    tasks: &[],
    input: Input::Picture,
    tile: 512,
    sha256: "",
    inside: "",
    place: "",
};
/// The recommended models. The first one for a job is the best.
pub const ITEMS: [Item; 4] = [
    Item {
        id: "okeinla",
        name: "Okeinla",
        what: "The cleanest colour and the most detail.",
        megabytes: 109,
        licence: "GPL-3.0",
        page: "https://github.com/AyedaOk/okeinla",
        url: "https://github.com/darktable-org/darktable-ai/releases/download/release-5.8.0/rawdenoise-okeinla.dtmodel",
        quality: 3,
        speed: 2,
        tasks: &[Task::RawNoise],
        input: Input::Bayer,
        sha256: "57ff0cd566b0e4e9bd820c0772727388a9af85dcb4cc10c7597cf4600d3d23c8",
        inside: "rawdenoise-okeinla/model_bayer.onnx",
        place: "okeinla.onnx",
        ..NOTHING
    },
    Item {
        id: "rawnind",
        name: "RawNIND",
        what: "Three times as fast, and a little softer.",
        megabytes: 58,
        licence: "GPL-3.0",
        page: "https://github.com/trougnouf/rawnind_jddc",
        url: "https://github.com/darktable-org/darktable-ai/releases/download/release-5.8.0/rawdenoise-nind.dtmodel",
        quality: 2,
        speed: 3,
        tasks: &[Task::RawNoise],
        input: Input::Bayer,
        sha256: "53161dc2ecde1e89228b9a3d58b89141862d0654843cadb46690127fadd357e7",
        inside: "rawdenoise-nind/model_bayer.onnx",
        place: "rawnind.onnx",
        ..NOTHING
    },
    Item {
        id: "nafnet",
        name: "NAFNet",
        what: "Works on every file type. Smooth, with less fine detail.",
        megabytes: 108,
        licence: "MIT",
        page: "https://github.com/megvii-research/NAFNet",
        url: "https://github.com/darktable-org/darktable-ai/releases/download/release-5.8.0/denoise-nafnet.dtmodel",
        quality: 2,
        speed: 1,
        tasks: &[Task::PhotoNoise, Task::RawNoise],
        input: Input::Picture,
        tile: 768,
        sha256: "a418e4971d79a6be09b0423a664b4f6b4ceb601538ed75c8164a65d58b20eac6",
        inside: "denoise-nafnet/model.onnx",
        place: "nafnet.onnx",
        ..NOTHING
    },
    Item {
        id: "migan",
        name: "MI-GAN",
        what: "Makes new content where an object was.",
        megabytes: 30,
        licence: "MIT",
        page: "https://huggingface.co/andraniksargsyan/migan",
        url: "https://huggingface.co/andraniksargsyan/migan/resolve/main/migan.onnx",
        quality: 2,
        speed: 3,
        tasks: &[Task::Remove],
        input: Input::PictureAndMask,
        sha256: "593eba0b7e04730f1b61c0a3cbca68d97d8d6a7ff5c6a44a7b9d7fcd880fc5ae",
        place: "migan.onnx",
        ..NOTHING
    },
];
/// `model.json` of an add-on.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AddOn {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub tasks: Vec<Task>,
    pub input: Input,
    /// The ONNX file, next to `model.json`.
    pub file: String,
    /// Width and height that the model works on.
    #[serde(default = "usual_tile")]
    pub tile: usize,
    #[serde(default)]
    pub licence: String,
    #[serde(default)]
    pub page: String,
}
fn usual_tile() -> usize {
    512
}
/// A model as the user sees it: a recommended one, or an add-on.
#[derive(Clone, Debug)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub what: String,
    pub licence: String,
    pub page: String,
    pub megabytes: u32,
    pub tasks: Vec<Task>,
    pub input: Input,
    pub tile: usize,
    /** 0 if nobody tested it with Tone. */
    pub quality: u8,
    pub speed: u8,
    /** The file, or nothing if it is not on this computer. */
    pub file: Option<PathBuf>,
    /** Where to get it. */
    pub url: Option<&'static str>,
}
impl Model {
    pub fn tested(&self) -> bool {
        self.quality > 0
    }
}
static DATA: OnceLock<PathBuf> = OnceLock::new();
struct Known {
    engine: Option<PathBuf>,
    models: Vec<Model>,
}
/// What is on this computer. `None` until the first look, and after a change.
static FOUND: Mutex<Option<Known>> = Mutex::new(None);
/// The user's choice for each job, by id.
static CHOICE: Mutex<[Option<String>; 3]> = Mutex::new([None, None, None]);

/// Sets the folder for models: `models` in the folder of the library.
pub fn keep_in(data: &Path) {
    let _ = DATA.set(data.join("models"));
}
pub fn folder() -> Option<&'static Path> {
    DATA.get().map(PathBuf::as_path)
}
fn look() -> Known {
    let exe = std::env::current_exe().unwrap_or_default();
    // The user's folder first, then a `models` folder next to the app or above it.
    let near = exe.ancestors().skip(1).take(9).map(|d| d.join("models"));
    let all: Vec<PathBuf> = folder().map(Into::into).into_iter().chain(near).collect();
    let find = |i: &Item| all.iter().map(|d| d.join(i.place)).find(|f| f.is_file());
    let mut models: Vec<Model> = ITEMS
        .iter()
        .map(|i| Model {
            id: i.id.into(),
            name: i.name.into(),
            what: i.what.into(),
            licence: i.licence.into(),
            page: i.page.into(),
            megabytes: i.megabytes,
            tasks: i.tasks.to_vec(),
            input: i.input,
            tile: i.tile,
            quality: i.quality,
            speed: i.speed,
            file: find(i),
            url: Some(i.url),
        })
        .collect();
    for d in folder()
        .into_iter()
        .flat_map(|f| std::fs::read_dir(f).into_iter().flatten())
    {
        let Ok(d) = d else { continue };
        let Some(a) = read_add_on(&d.path()) else {
            continue;
        };
        let file = d.path().join(&a.file);
        models.push(Model {
            id: format!("addon:{}", d.file_name().to_string_lossy()),
            megabytes: file
                .metadata()
                .map_or(0, |m| m.len().div_ceil(1_000_000) as u32),
            file: Some(file).filter(|f| f.is_file()),
            name: a.name,
            what: a.description,
            licence: a.licence,
            page: a.page,
            tasks: a.tasks,
            input: a.input,
            tile: a.tile,
            quality: 0,
            speed: 0,
            url: None,
        });
    }
    let engine = find(&ENGINE);
    Known { engine, models }
}
fn known<T>(f: impl FnOnce(&Known) -> T) -> T {
    let mut g = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(look))
}
/// Looks at the folders again at the next question.
pub fn refresh() {
    *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
pub fn engine() -> Option<PathBuf> {
    known(|k| k.engine.clone())
}
/// All models: the recommended ones, then the add-ons.
pub fn all() -> Vec<Model> {
    known(|k| k.models.clone())
}
/// Chooses the model for a job.
pub fn choose(task: Task, id: Option<String>) {
    CHOICE.lock().unwrap_or_else(|e| e.into_inner())[task as usize] = id;
    crate::release();
}
/// The model that does this job: the user's choice, or the best tested one that is here.
pub fn chosen(task: Task) -> Option<Model> {
    let choice = CHOICE.lock().unwrap_or_else(|e| e.into_inner())[task as usize].clone();
    known(|k| {
        let fits = |m: &&Model| m.file.is_some() && m.tasks.contains(&task);
        let mine = k
            .models
            .iter()
            .filter(fits)
            .find(|m| Some(&m.id) == choice.as_ref());
        mine.or_else(|| k.models.iter().filter(fits).find(|m| m.tested()))
            .cloned()
    })
}
/// True if this job can run: a model and the engine are both here.
pub fn available(task: Task) -> bool {
    engine().is_some() && chosen(task).is_some()
}
/// The job for noise in this file.
pub fn noise_in(path: &Path) -> Task {
    if photo_decode::is_raw(path) {
        Task::RawNoise
    } else {
        Task::PhotoNoise
    }
}
fn check(a: &AddOn) -> Result<()> {
    let plain = |f: &str| {
        !f.is_empty()
            && f.ends_with(".onnx")
            && !f.contains(['/', '\\', ':'])
            && !f.starts_with('.')
    };
    if a.name.trim().is_empty() || a.name.chars().count() > 40 {
        bail!("The name in model.json must have 1 to 40 letters");
    }
    if a.tasks.is_empty() {
        bail!("model.json does not name a task");
    }
    if !plain(&a.file) {
        bail!("\"file\" in model.json must be an .onnx file next to it");
    }
    if !(192..=2048).contains(&a.tile) || a.tile % 16 != 0 {
        bail!("\"tile\" in model.json must be 192 to 2048, in steps of 16");
    }
    for t in &a.tasks {
        let fits = match t {
            Task::RawNoise => a.input != Input::PictureAndMask,
            Task::PhotoNoise => a.input == Input::Picture,
            Task::Remove => a.input == Input::PictureAndMask,
        };
        if !fits {
            bail!("The input in model.json does not fit \"{}\"", t.label());
        }
    }
    Ok(())
}
fn read_add_on(folder: &Path) -> Option<AddOn> {
    let t = std::fs::read_to_string(folder.join("model.json")).ok()?;
    let a: AddOn = serde_json::from_str(&t).ok()?;
    check(&a).is_ok().then_some(a)
}
/// Puts a downloaded file in its place: a recommended model, the engine, an add-on or a darktable model.
/// It returns the id and the name.
pub fn add(download: &Path) -> Result<(String, String)> {
    let to = folder().context("There is no folder for models")?;
    let all: Vec<&Item> = ITEMS.iter().chain([&ENGINE]).collect();
    let r = add_to(download, to, &all);
    refresh();
    r
}
fn add_to(download: &Path, to: &Path, items: &[&Item]) -> Result<(String, String)> {
    let name = download.file_name().unwrap_or_default().to_string_lossy();
    let mut f = File::open(download).with_context(|| format!("Cannot open {name}"))?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    let sum: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    f.rewind()?;
    if let Some(item) = items.iter().find(|i| i.sha256 == sum) {
        put(&to.join(item.place), |out| {
            if item.inside.is_empty() {
                Ok(std::io::copy(&mut f, out)?)
            } else {
                unpack(f, item.inside, out)
            }
        })?;
        return Ok((item.id.into(), item.name.into()));
    }
    // A half download of a known file is not an add-on either.
    let expected = |i: &&&Item| i.url.ends_with(&*name) && !i.url.is_empty();
    if let Some(i) = items.iter().find(expected) {
        bail!(
            "{name} is not the {} file that was tested. The download may not be complete",
            i.name
        );
    }
    let mut z = zip::ZipArchive::new(f).map_err(|_| {
        anyhow::anyhow!("{name} is not a model for Tone. An add-on is a zip with model.json in it")
    })?;
    let (a, inside) = describe(&mut z).with_context(|| format!("Cannot add {name}"))?;
    check(&a)?;
    let id: String = a
        .name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let d = to.join(&id);
    let mut e = z
        .by_name(&inside)
        .map_err(|_| anyhow::anyhow!("{name} does not hold {inside}"))?;
    put(&d.join(&a.file), |out| Ok(std::io::copy(&mut e, out)?))?;
    std::fs::write(d.join("model.json"), serde_json::to_string_pretty(&a)?)?;
    Ok((format!("addon:{id}"), a.name))
}
/// Reads `model.json` of an add-on, or `config.json` of a darktable model. The second value is the path of the ONNX file.
fn describe<R: Read + Seek>(z: &mut zip::ZipArchive<R>) -> Result<(AddOn, String)> {
    let names: Vec<String> = z.file_names().map(Into::into).collect();
    let at = |n: &str| {
        names
            .iter()
            .find(|f| *f == n || f.ends_with(&format!("/{n}")))
            .cloned()
    };
    let mut text = |n: &str| -> Result<String> {
        let mut t = String::new();
        // A description is small. Anything else is not one.
        z.by_name(n)?.take(100_000).read_to_string(&mut t)?;
        Ok(t)
    };
    let next_to = |n: &str, f: &str| {
        n.rsplit_once('/')
            .map_or(f.to_string(), |d| format!("{}/{f}", d.0))
    };
    if let Some(n) = at("model.json") {
        let a: AddOn = serde_json::from_str(&text(&n)?).context("model.json has a mistake")?;
        let f = next_to(&n, &a.file);
        return Ok((a, f));
    }
    let n = at("config.json").context("There is no model.json in it")?;
    let c: serde_json::Value =
        serde_json::from_str(&text(&n)?).context("config.json has a mistake")?;
    let s = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    let (tasks, input, file) = match c["task"].as_str() {
        Some("rawdenoise") => (vec![Task::RawNoise], Input::Bayer, "model_bayer.onnx"),
        Some("denoise") => (
            vec![Task::PhotoNoise, Task::RawNoise],
            Input::Picture,
            "model.onnx",
        ),
        t => bail!(
            "Tone has no tool yet for this kind of model ({})",
            t.unwrap_or("unknown")
        ),
    };
    let tile = c["attributes"]["input_sizes"][0].as_u64().unwrap_or(512) as usize;
    let name: String = s(&c["name"]).chars().take(40).collect();
    let a = AddOn {
        name,
        description: s(&c["description"]),
        tasks,
        input,
        file: file.into(),
        tile,
        licence: s(&c["model_card"]["license"]),
        page: s(&c["model_card"]["source"]),
    };
    Ok((a, next_to(&n, file)))
}
/// Writes a file next to its place first, so that a stop in the middle leaves nothing broken.
fn put(place: &Path, write: impl FnOnce(&mut File) -> Result<u64>) -> Result<()> {
    std::fs::create_dir_all(place.parent().context("no folder")?)?;
    let new = place.with_extension("new");
    let mut out = File::create(&new)?;
    let copied = write(&mut out);
    drop(out);
    let done = copied.and_then(|_| {
        std::fs::rename(&new, place)
            .context("The file is in use. Close Tone, start it again and add the file first")
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}
/// Takes a model off this computer. Only files in the user's own `models` folder can go.
pub fn remove(id: &str) -> Result<()> {
    let to = folder().context("There is no folder for models")?;
    if let Some(d) = id.strip_prefix("addon:") {
        let m = all()
            .into_iter()
            .find(|m| m.id == id)
            .context("This add-on is gone")?;
        if let Some(f) = m.file {
            std::fs::remove_file(f)?;
        }
        std::fs::remove_file(to.join(d).join("model.json"))?;
        let _ = std::fs::remove_dir(to.join(d));
    } else {
        let i = ITEMS.iter().find(|i| i.id == id).context("unknown model")?;
        std::fs::remove_file(to.join(i.place))
            .context("This model is not in the models folder of your library, so Tone leaves it")?;
    }
    refresh();
    Ok(())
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
    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for (n, b) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap().into_inner()
    }
    fn folder(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tone-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn adds_known_files_and_unpacks_them() {
        let d = folder("models");
        let sum = |b: &[u8]| -> &'static str {
            let h = Sha256::digest(b);
            let s: String = h.iter().map(|b| format!("{b:02x}")).collect();
            s.leak()
        };
        let zip = zip_of(&[("a/model.onnx", b"model")]);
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
            url: "https://x/half",
            ..NOTHING
        };
        let items = [
            item(&zip, "a/model.onnx", "model.onnx"),
            item(&tgz, "lib/engine.so", "runtime/engine.so"),
            item(b"plain", "", "plain.onnx"),
        ];
        let items: Vec<&Item> = items.iter().collect();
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
        std::fs::write(d.join("half"), &zip[..20]).unwrap();
        let e = add_to(&d.join("half"), &d.join("models"), &items).unwrap_err();
        assert!(e.to_string().contains("not be complete"), "{e}");
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn adds_add_ons_and_refuses_bad_ones() {
        let d = folder("addons");
        let to = d.join("models");
        let add = |json: &str, files: &[(&str, &[u8])]| {
            let mut all: Vec<(&str, &[u8])> = vec![("x/model.json", json.as_bytes())];
            all.extend(files);
            std::fs::write(d.join("a.zip"), zip_of(&all)).unwrap();
            add_to(&d.join("a.zip"), &to, &[])
        };
        let good = r#"{"name":"My Model","tasks":["photo-noise"],"input":"picture","file":"m.onnx","tile":256}"#;
        let (id, name) = add(good, &[("x/m.onnx", b"net")]).unwrap();
        assert_eq!((id.as_str(), name.as_str()), ("addon:my-model", "My Model"));
        assert_eq!(std::fs::read(to.join("my-model/m.onnx")).unwrap(), b"net");
        assert_eq!(read_add_on(&to.join("my-model")).unwrap().tile, 256);
        let bad = [
            // A path that leaves the folder, a wrong input, a wrong size, no file.
            good.replace("m.onnx", "../m.onnx"),
            good.replace("picture", "bayer"),
            good.replace("256", "100"),
            good.replace("m.onnx", "other.onnx"),
            good.replace("photo-noise", "make-coffee"),
        ];
        for b in bad {
            assert!(add(&b, &[("x/m.onnx", b"net")]).is_err(), "{b}");
        }
        // A model from darktable.
        let c = r#"{"name":"denoise x","task":"denoise","attributes":{"input_sizes":[768]},"model_card":{"license":"MIT"}}"#;
        std::fs::write(
            d.join("x.dtmodel"),
            zip_of(&[("x/config.json", c.as_bytes()), ("x/model.onnx", b"dt")]),
        )
        .unwrap();
        add_to(&d.join("x.dtmodel"), &to, &[]).unwrap();
        let a = read_add_on(&to.join("denoise-x")).unwrap();
        assert_eq!(
            (a.tile, a.input, a.licence.as_str()),
            (768, Input::Picture, "MIT")
        );
        std::fs::remove_dir_all(&d).unwrap();
    }
}
