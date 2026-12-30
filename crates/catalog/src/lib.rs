//! The library file: photos, ratings, edit history, thumbnails and presets, in one SQLite database.
//! Original photos are read and copied, never changed.
mod home;
mod links;
mod moves;
mod projects;
mod sidecar;
pub use home::{Role, role};
pub use links::{Link, SyncReport, exported};
pub use moves::{Goal, MoveReport};
pub use projects::Project;

use anyhow::{Context, Result};
use photo_core::{EditState, History};
use rayon::prelude::*;
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub const THUMB_EDGE: u32 = 512;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Photo {
    pub id: i64,
    pub path: PathBuf,
    pub trip: String,
    pub taken: String,
    pub width: u32,
    pub height: u32,
    pub camera: String,
    pub lens: String,
    pub iso: Option<u32>,
    pub aperture: Option<f32>,
    pub shutter: Option<(u32, u32)>,
    pub focal: Option<f32>,
    pub rating: u8,
    /** 1 pick, -1 reject. */
    pub flag: i8,
    pub edited: bool,
    /** The file is only in the cloud. Opening the photo downloads it. */
    pub online: bool,
    /** The file is gone from its folder. */
    pub missing: bool,
    /** Colour label: 0 none, 1 red, 2 yellow, 3 green, 4 blue, 5 purple. */
    pub label: u8,
}
impl Photo {
    pub fn name(&self) -> String {
        self.path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into()
    }
    pub fn ext(&self) -> String {
        self.path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_uppercase()
    }
    /// "2026-10-04", or empty if the file has no date.
    pub fn day(&self) -> &str {
        self.taken.get(..10).unwrap_or("")
    }
    pub fn aspect(&self) -> f32 {
        if self.height == 0 {
            1.5
        } else {
            self.width as f32 / self.height as f32
        }
    }
}
#[derive(Clone, Debug)]
pub enum Placement {
    /** Leave the files where they are. */
    InPlace,
    /** Copy to the folder of the project in this folder. */
    CopyTo(PathBuf),
    /// Copies into exactly this folder.
    Into(PathBuf),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportReport {
    pub added: Vec<i64>,
    pub duplicates: usize,
    pub failed: Vec<(PathBuf, String)>,
}

pub struct Catalog {
    db: Connection,
}
impl Catalog {
    pub fn open(file: &Path) -> Result<Self> {
        if let Some(d) = file.parent() {
            std::fs::create_dir_all(d)?;
        }
        Self::setup(
            Connection::open(file)
                .with_context(|| format!("Cannot open the library {}", file.display()))?,
        )
    }
    fn setup(db: Connection) -> Result<Self> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        let v: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        anyhow::ensure!(
            v <= 1,
            "This library was made by a newer version of the app"
        );
        if v < 1 {
            db.execute_batch("BEGIN;
            CREATE TABLE photo(id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, size INTEGER NOT NULL, name TEXT NOT NULL, trip TEXT NOT NULL, taken TEXT NOT NULL, width INTEGER, height INTEGER, camera TEXT, lens TEXT, iso INTEGER, aperture REAL, shutter_n INTEGER, shutter_d INTEGER, focal REAL, rating INTEGER NOT NULL DEFAULT 0, flag INTEGER NOT NULL DEFAULT 0, edited INTEGER NOT NULL DEFAULT 0, history TEXT);
            CREATE INDEX photo_taken ON photo(taken); CREATE INDEX photo_same ON photo(name, size);
            CREATE TABLE thumb(photo INTEGER PRIMARY KEY REFERENCES photo(id) ON DELETE CASCADE, jpeg BLOB NOT NULL);
            CREATE TABLE preset(name TEXT PRIMARY KEY, edit TEXT NOT NULL);
            CREATE TABLE setting(key TEXT PRIMARY KEY, value TEXT NOT NULL);
            PRAGMA user_version = 1; COMMIT;")?;
        }
        // Added later. Older versions of the app ignore these, so the version number stays the same.
        for column in ["online", "missing", "label"] {
            let has = "SELECT EXISTS(SELECT 1 FROM pragma_table_info('photo') WHERE name = ?)";
            if !db.query_row(has, [column], |r| r.get::<_, bool>(0))? {
                let add =
                    format!("ALTER TABLE photo ADD COLUMN {column} INTEGER NOT NULL DEFAULT 0");
                // Another part of the app may add it at the same moment.
                if let Err(e) = db.execute(&add, [])
                    && !e.to_string().contains("duplicate column")
                {
                    return Err(e.into());
                }
            }
        }
        db.execute(
            "CREATE TABLE IF NOT EXISTS link(folder TEXT PRIMARY KEY, trip TEXT NOT NULL)",
            [],
        )?;
        db.execute(
            "CREATE TABLE IF NOT EXISTS project(name TEXT PRIMARY KEY, mark TEXT NOT NULL, colour INTEGER NOT NULL, place INTEGER NOT NULL)",
            [],
        )?;
        // Files in linked folders that the user took out of the library.
        db.execute(
            "CREATE TABLE IF NOT EXISTS hidden(path TEXT PRIMARY KEY)",
            [],
        )?;
        // Icons that the user chose for folders on disk.
        db.execute(
            "CREATE TABLE IF NOT EXISTS folder_mark(path TEXT PRIMARY KEY, mark TEXT NOT NULL, colour INTEGER NOT NULL)",
            [],
        )?;
        Self::prepare_edit_files(&db)?;
        Ok(Self { db })
    }
    /// Copies the library to the `backups` folder the first time that a new build opens it.
    /// Keeps the 10 newest copies.
    pub fn backup_before(&self, build: &str, file: &Path) -> Result<Option<PathBuf>> {
        let photos: i64 = self
            .db
            .query_row("SELECT count(*) FROM photo", [], |r| r.get(0))?;
        if self.setting("build")?.as_deref() == Some(build) {
            return Ok(None);
        }
        let made = if photos > 0 {
            Some(self.backup(file)?)
        } else {
            None
        };
        self.set_setting("build", build)?;
        Ok(made)
    }
    /// Copies the library to the `backups` folder now.
    pub fn backup(&self, file: &Path) -> Result<PathBuf> {
        let dir = file.parent().unwrap_or(Path::new(".")).join("backups");
        std::fs::create_dir_all(&dir)?;
        let time: String = self.db.query_row(
            "SELECT strftime('%Y-%m-%d %H%M%f', 'now', 'localtime')",
            [],
            |r| r.get(0),
        )?;
        let time = time.replace('.', "");
        let to = (0..100)
            .map(|n| dir.join(format!("library {time}{n:02}.db")))
            .find(|p| !p.exists())
            .context("Too many backups at once")?;
        self.db.execute("VACUUM INTO ?", [to.to_string_lossy()])?;
        let mut all: Vec<PathBuf> = std::fs::read_dir(&dir)?
            .flatten()
            .map(|f| f.path())
            .filter(|p| file_name(p).starts_with("library ") && file_name(p).ends_with(".db"))
            .collect();
        all.sort();
        for old in all.iter().rev().skip(10) {
            let _ = std::fs::remove_file(old);
        }
        Ok(to)
    }
    pub fn photos(&self) -> Result<Vec<Photo>> {
        let mut q = self.db.prepare("SELECT id, path, trip, taken, width, height, camera, lens, iso, aperture, shutter_n, shutter_d, focal, rating, flag, edited, online, missing, label FROM photo ORDER BY taken, name")?;
        let r = q.query_map([], |r| {
            Ok(Photo {
                id: r.get(0)?,
                path: PathBuf::from(r.get::<_, String>(1)?),
                trip: r.get(2)?,
                taken: r.get(3)?,
                width: r.get(4)?,
                height: r.get(5)?,
                camera: r.get(6)?,
                lens: r.get(7)?,
                iso: r.get(8)?,
                aperture: r.get(9)?,
                shutter: r.get::<_, Option<u32>>(10)?.zip(r.get(11)?),
                focal: r.get(12)?,
                rating: r.get(13)?,
                flag: r.get(14)?,
                edited: r.get(15)?,
                online: r.get(16)?,
                missing: r.get(17)?,
                label: r.get(18)?,
            })
        })?;
        Ok(r.collect::<rusqlite::Result<_>>()?)
    }
    pub fn thumb(&self, id: i64) -> Result<Option<Vec<u8>>> {
        Ok(self
            .db
            .query_row("SELECT jpeg FROM thumb WHERE photo = ?", [id], |r| r.get(0))
            .optional()?)
    }
    pub fn history(&self, id: i64) -> Result<History> {
        let j: Option<String> =
            self.db
                .query_row("SELECT history FROM photo WHERE id = ?", [id], |r| r.get(0))?;
        j.map_or(Ok(History::default()), |j| {
            serde_json::from_str(&j).context("This photo's edit history is damaged")
        })
    }
    /// Saves several histories as one step: either all are saved or none.
    pub fn save_histories<'a>(
        &mut self,
        items: impl IntoIterator<Item = (i64, &'a History)>,
    ) -> Result<()> {
        let t = self.db.transaction()?;
        {
            let mut q = t.prepare("UPDATE photo SET history = ?, edited = ? WHERE id = ?")?;
            for (id, h) in items {
                q.execute(params![serde_json::to_string(h)?, h.is_edited(), id])?;
            }
        }
        Ok(t.commit()?)
    }
    pub fn set_rating(&mut self, ids: &[i64], rating: u8) -> Result<()> {
        self.each(
            "UPDATE photo SET rating = ? WHERE id = ?",
            ids,
            rating as i64,
        )
    }
    pub fn set_flag(&mut self, ids: &[i64], flag: i8) -> Result<()> {
        self.each("UPDATE photo SET flag = ? WHERE id = ?", ids, flag as i64)
    }
    pub fn set_label(&mut self, ids: &[i64], label: u8) -> Result<()> {
        self.each("UPDATE photo SET label = ? WHERE id = ?", ids, label as i64)
    }
    fn each(&mut self, sql: &str, ids: &[i64], v: i64) -> Result<()> {
        let t = self.db.transaction()?;
        for id in ids {
            t.execute(sql, [v, *id])?;
        }
        Ok(t.commit()?)
    }
    /// Takes photos out of the library. The files stay on disk.
    pub fn forget(&mut self, ids: &[i64]) -> Result<()> {
        let folders: Vec<String> = self
            .links()?
            .iter()
            .map(|l| links::start_of(&l.folder))
            .collect();
        let t = self.db.transaction()?;
        for id in ids {
            for f in &folders {
                // Without this, the next check of the linked folder would bring the photo back.
                let sql = "INSERT OR IGNORE INTO hidden SELECT path FROM photo WHERE id = ?1 AND substr(path, 1, ?2) = ?3";
                t.execute(sql, params![id, f.chars().count() as i64, f])?;
            }
            t.execute("DELETE FROM photo WHERE id = ?", [id])?;
        }
        Ok(t.commit()?)
    }

    pub fn presets(&self) -> Result<Vec<(String, EditState)>> {
        let mut q = self
            .db
            .prepare("SELECT name, edit FROM preset ORDER BY name")?;
        let r = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        r.map(|r| {
            let (n, j) = r?;
            Ok((n, serde_json::from_str(&j)?))
        })
        .collect()
    }
    pub fn save_preset(&self, name: &str, e: &EditState) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO preset VALUES(?, ?)",
            params![name, serde_json::to_string(e)?],
        )?;
        Ok(())
    }
    pub fn remove_preset(&self, name: &str) -> Result<()> {
        self.db
            .execute("DELETE FROM preset WHERE name = ?", [name])?;
        Ok(())
    }
    /// A time in seconds since 1970 as local date and time.
    pub fn local_time(&self, at: u64) -> String {
        let sql = "SELECT strftime('%d-%m-%Y %H:%M', ?, 'unixepoch', 'localtime')";
        self.db
            .query_row(sql, [at as i64], |r| r.get(0))
            .unwrap_or_default()
    }
    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row("SELECT value FROM setting WHERE key = ?", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.db
            .execute("INSERT OR REPLACE INTO setting VALUES(?, ?)", [key, value])?;
        Ok(())
    }

    /// Adds files to the library. `progress` gets (done, total). Set `stop` to end early; finished photos stay.
    pub fn import(
        &mut self,
        files: &[PathBuf],
        trip: &str,
        place: &Placement,
        stop: &AtomicBool,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<ImportReport> {
        let mut rep = ImportReport::default();
        let mut dir = None;
        let total = files.len();
        progress(0, total);
        for (n, block) in files.chunks(32).enumerate() {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let mut fresh = vec![];
            for f in block {
                match std::fs::metadata(f) {
                    Err(e) => rep.failed.push((f.clone(), e.to_string())),
                    Ok(m) => {
                        let same: bool = self.db.query_row("SELECT EXISTS(SELECT 1 FROM photo WHERE path = ?1 OR (name = ?2 AND size = ?3))", params![f.to_string_lossy(), file_name(f), m.len() as i64], |r| r.get(0))?;
                        if same {
                            rep.duplicates += 1
                        } else {
                            fresh.push((f, m.len()))
                        }
                    }
                }
            }
            if dir.is_none() && !fresh.is_empty() {
                dir = match place {
                    Placement::InPlace => None,
                    Placement::CopyTo(root) => Some(self.make_import_folder(root, trip)?),
                    Placement::Into(dir) => Some(dir.clone()),
                };
            }
            let ready: Vec<_> = fresh
                .par_iter()
                .map(|(f, size)| {
                    let read = || -> Result<_> {
                        let mut p = Read::file(f, *size)?;
                        if let Some(dir) = &dir {
                            p.path = copy_in(f, *size, dir)?;
                        }
                        Ok(p)
                    };
                    (*f, read())
                })
                .collect();
            let t = self.db.transaction()?;
            for (f, r) in ready {
                match r {
                    Err(e) => rep.failed.push((f.clone(), format!("{e:#}"))),
                    Ok(p) => match p.insert(&t, trip)? {
                        Some(id) => rep.added.push(id),
                        None => rep.duplicates += 1,
                    },
                }
            }
            t.commit()?;
            progress(((n + 1) * 32).min(total), total);
        }
        Ok(rep)
    }
}
/// What the library stores about a new file.
struct Read {
    path: PathBuf,
    size: u64,
    meta: photo_decode::Metadata,
    taken: String,
    thumb: Option<Vec<u8>>,
    online: bool,
}
impl Read {
    fn file(f: &Path, size: u64) -> Result<Self> {
        let meta = photo_decode::metadata(f)?;
        let taken = meta.taken.clone().unwrap_or_default();
        let thumb = Some(jpeg(&photo_decode::thumbnail(f, THUMB_EDGE)?)?);
        Ok(Self {
            path: f.into(),
            size,
            meta,
            taken,
            thumb,
            online: false,
        })
    }
    /// Returns the new id, or `None` if the library already has this path.
    fn insert(&self, t: &Connection, trip: &str) -> Result<Option<i64>> {
        let m = &self.meta;
        let sql = "INSERT OR IGNORE INTO photo(path, size, name, trip, taken, width, height, camera, lens, iso, aperture,
            shutter_n, shutter_d, focal, online) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)";
        let (a, b) = (m.shutter.map(|s| s.0), m.shutter.map(|s| s.1));
        let path = self.path.to_string_lossy();
        let n = t.execute(
            sql,
            params![
                path,
                self.size as i64,
                file_name(&self.path),
                trip,
                self.taken,
                m.width,
                m.height,
                m.camera,
                m.lens,
                m.iso,
                m.aperture,
                a,
                b,
                m.focal,
                self.online
            ],
        )?;
        if n == 0 {
            return Ok(None);
        }
        let id = t.last_insert_rowid();
        if let Some(j) = &self.thumb {
            t.execute("INSERT INTO thumb VALUES(?, ?)", params![id, j])?;
        }
        Ok(Some(id))
    }
}
fn jpeg(i: &image::RgbImage) -> Result<Vec<u8>> {
    let mut v = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, 88).encode_image(i)?;
    Ok(v)
}
fn file_name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into()
}
/// All supported photos in a folder and its subfolders, sorted by path.
pub fn scan(folder: &Path) -> Vec<PathBuf> {
    walk(folder).0
}
/// The photos and the folders in a folder, at any depth. Both are sorted.
pub fn walk(folder: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut out, mut dirs, mut todo) = (vec![], vec![], vec![folder.to_path_buf()]);
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                if !home::skipped(&e.path()) {
                    todo.push(e.path());
                    dirs.push(e.path());
                }
            } else if photo_decode::is_supported(&e.path()) {
                out.push(e.path())
            }
        }
    }
    out.sort();
    dirs.sort();
    (out, dirs)
}
/// Makes text safe as one Windows folder or file name.
pub fn safe_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let t = t.trim().trim_end_matches('.').trim();
    if t.is_empty() {
        return "Unsorted".into();
    }
    let stem = t.split('.').next().unwrap().to_uppercase();
    let dev = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if dev { format!("_{t}") } else { t.into() }
}
/// Reserves a file name that is not in use: "a.jpg", then "a (2).jpg" and so on. It never overwrites.
pub fn unused(path: &Path) -> std::io::Result<(PathBuf, std::fs::File)> {
    let (stem, ext) = (
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
        path.extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default(),
    );
    for n in 1..100_000 {
        let p = if n == 1 {
            path.to_path_buf()
        } else {
            path.with_file_name(format!("{stem} ({n}){ext}"))
        };
        match std::fs::File::create_new(&p) {
            Ok(f) => return Ok((p, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("Too many files with this name"))
}
fn copy_in(f: &Path, size: u64, dir: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("Cannot create {}", dir.display()))?;
    let (to, mut out) = unused(&dir.join(file_name(f)))?;
    let r = std::fs::File::open(f)
        .and_then(|mut i| std::io::copy(&mut i, &mut out))
        .and_then(|n| {
            if n == size {
                out.sync_all()
            } else {
                Err(std::io::Error::other("The copy is incomplete"))
            }
        });
    drop(out);
    if let Err(e) = r {
        let _ = std::fs::remove_file(&to);
        return Err(e).with_context(|| format!("Cannot copy to {}", to.display()));
    }
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use photo_core::Param;
    fn picture(p: &Path, shade: u8) {
        image::RgbImage::from_pixel(60, 40, image::Rgb([shade; 3]))
            .save(p)
            .unwrap();
    }
    #[test]
    fn import_copies_skips_duplicates_and_keeps_originals() {
        let d = tempfile::tempdir().unwrap();
        let (from, lib) = (d.path().join("card"), d.path().join("lib"));
        std::fs::create_dir_all(from.join("sub")).unwrap();
        picture(&from.join("a.jpg"), 10);
        picture(&from.join("sub/b.jpg"), 200);
        std::fs::write(from.join("bad.jpg"), b"no").unwrap();
        std::fs::write(from.join("x.txt"), b"no").unwrap();
        let files = scan(&from);
        assert_eq!(files.len(), 3);
        let mut c = Catalog::open(&d.path().join("l.db")).unwrap();
        let stop = AtomicBool::new(false);
        let r = c
            .import(
                &files,
                "Trip: 1",
                &Placement::CopyTo(lib.clone()),
                &stop,
                |_, _| {},
            )
            .unwrap();
        assert_eq!((r.added.len(), r.duplicates, r.failed.len()), (2, 0, 1));
        let r2 = c
            .import(
                &files,
                "Trip: 1",
                &Placement::CopyTo(lib.clone()),
                &stop,
                |_, _| {},
            )
            .unwrap();
        assert_eq!((r2.added.len(), r2.duplicates), (0, 2));
        assert!(lib.join("Trip- 1/Raw/a.jpg").exists() && from.join("a.jpg").exists());
        let p = c.photos().unwrap();
        assert_eq!((p.len(), p[0].width), (2, 60));
        assert!(c.thumb(p[0].id).unwrap().is_some());
        c.forget(&r.added).unwrap();
        assert!(c.photos().unwrap().is_empty() && c.thumb(p[0].id).unwrap().is_none());
        assert!(lib.join("Trip- 1/Raw/a.jpg").exists());
    }
    #[test]
    fn history_survives_reopen() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.png");
        std::fs::create_dir_all(d.path()).unwrap();
        image::RgbImage::new(6, 4)
            .save_with_format(d.path().join("a.jpg"), image::ImageFormat::Jpeg)
            .unwrap();
        let _ = f;
        let db = d.path().join("l.db");
        let id = {
            let mut c = Catalog::open(&db).unwrap();
            let id = c
                .import(
                    &[d.path().join("a.jpg")],
                    "T",
                    &Placement::InPlace,
                    &AtomicBool::new(false),
                    |_, _| {},
                )
                .unwrap()
                .added[0];
            let mut h = c.history(id).unwrap();
            h.commit("x", h.current().clone().with(Param::Exposure, 1.0), Some(7));
            c.save_histories([(id, &h)]).unwrap();
            c.set_rating(&[id], 4).unwrap();
            c.set_flag(&[id], -1).unwrap();
            id
        };
        let c = Catalog::open(&db).unwrap();
        assert_eq!(c.history(id).unwrap().current().get(Param::Exposure), 1.0);
        let p = &c.photos().unwrap()[0];
        assert_eq!((p.rating, p.flag, p.edited), (4, -1, true));
    }
    #[test]
    fn a_new_build_makes_one_backup_with_all_edits() {
        let d = tempfile::tempdir().unwrap();
        let (pic, db) = (d.path().join("a.jpg"), d.path().join("l.db"));
        picture(&pic, 90);
        let mut c = Catalog::open(&db).unwrap();
        assert_eq!(c.backup_before("1", &db).unwrap(), None);
        let go = AtomicBool::new(false);
        let id = c
            .import(&[pic], "T", &Placement::InPlace, &go, |_, _| {})
            .unwrap()
            .added[0];
        let mut h = c.history(id).unwrap();
        h.commit("x", h.current().clone().with(Param::Exposure, 1.0), None);
        c.save_histories([(id, &h)]).unwrap();
        assert_eq!(c.backup_before("1", &db).unwrap(), None);
        let copy = c.backup_before("2", &db).unwrap().unwrap();
        assert_eq!(c.backup_before("2", &db).unwrap(), None);
        assert_eq!(Catalog::open(&copy).unwrap().history(id).unwrap(), h);
        for n in 3..16 {
            c.backup_before(&n.to_string(), &db).unwrap();
        }
        let n = std::fs::read_dir(d.path().join("backups"))
            .unwrap()
            .flatten();
        assert_eq!(
            n.filter(|f| f.file_name().to_string_lossy().ends_with(".db"))
                .count(),
            10
        );
    }
    #[test]
    fn names() {
        assert_eq!(safe_name("a/b:c. "), "a-b-c");
        assert_eq!(safe_name("con"), "_con");
        assert_eq!(safe_name(" .. "), "Unsorted");
    }
}
