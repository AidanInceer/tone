//! Folders that the library follows. Their photos stay where they are and show up as a project.
use crate::*;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Mutex,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub folder: PathBuf,
    pub trip: String,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SyncReport {
    pub added: Vec<i64>,
    /// Photos that were found again at a new place in the folder.
    pub moved: usize,
    /// Photos without edits, stars or flags whose files are gone. They left the library.
    pub removed: usize,
    pub failed: Vec<(PathBuf, String)>,
    /// All folders in the linked folder, also empty ones.
    pub folders: Vec<PathBuf>,
}
impl SyncReport {
    pub fn changed(&self) -> bool {
        !self.added.is_empty() || self.moved + self.removed > 0
    }
}
/// The folder as the start of a path, so that "Japan" does not match "Japan 2".
pub(crate) fn start_of(folder: &Path) -> String {
    let s = folder.to_string_lossy();
    if s.ends_with('\\') || s.ends_with('/') {
        s.into()
    } else {
        format!("{s}{}", std::path::MAIN_SEPARATOR)
    }
}

impl Catalog {
    pub fn links(&self) -> Result<Vec<Link>> {
        let mut q = self
            .db
            .prepare("SELECT folder, trip FROM link ORDER BY trip")?;
        let r = q.query_map([], |r| {
            Ok(Link {
                folder: PathBuf::from(r.get::<_, String>(0)?),
                trip: r.get(1)?,
            })
        })?;
        Ok(r.collect::<rusqlite::Result<_>>()?)
    }
    /// Follows a folder. `sync` then fills the trip.
    pub fn add_link(&self, folder: &Path, trip: &str) -> Result<()> {
        anyhow::ensure!(folder.is_dir(), "{} is not a folder", folder.display());
        let folder = &*moves::clean(folder);
        for l in self.links()? {
            let (a, b) = (
                start_of(folder).to_lowercase(),
                start_of(&l.folder).to_lowercase(),
            );
            anyhow::ensure!(
                !a.starts_with(&b) && !b.starts_with(&a),
                "\"{}\" already follows this folder, or a folder inside or around it",
                l.trip
            );
        }
        self.db.execute(
            "INSERT INTO link VALUES(?, ?)",
            params![folder.to_string_lossy(), trip],
        )?;
        // A new link starts with all photos in the folder.
        let f = start_of(folder);
        self.db.execute(
            "DELETE FROM hidden WHERE substr(path, 1, ?1) = ?2",
            params![f.chars().count() as i64, f],
        )?;
        self.leave_out(folder, false)
    }
    /// Follows the folder of a project that Tone made itself. Photos in it that the user took out of the
    /// library before stay out.
    pub fn link_own_folder(&mut self, folder: &Path, trip: &str) -> Result<()> {
        self.add_link(folder, trip)?;
        let t = self.db.transaction()?;
        for f in scan(folder) {
            let sql = "INSERT OR IGNORE INTO hidden SELECT ?1 WHERE NOT EXISTS(SELECT 1 FROM photo WHERE path = ?1)";
            t.execute(sql, [f.to_string_lossy()])?;
        }
        Ok(t.commit()?)
    }
    /// Stops following a folder. The photos stay in the library.
    pub fn unlink(&self, folder: &Path) -> Result<()> {
        let folder = &*moves::clean(folder);
        self.db.execute(
            "DELETE FROM link WHERE folder = ?",
            [folder.to_string_lossy()],
        )?;
        self.leave_out(folder, true)
    }
    /// Brings a trip in line with its folder. It never changes the folder, and it never downloads files.
    pub fn sync(
        &mut self,
        link: &Link,
        stop: &AtomicBool,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<SyncReport> {
        let mut rep = SyncReport::default();
        // An unplugged disk must not empty the trip.
        if !link.folder.is_dir() {
            return Ok(rep);
        }
        let start = start_of(&link.folder);
        let still = moves::disk();
        let (files, folders) = walk(&link.folder);
        rep.folders = folders;
        let mut now: HashSet<PathBuf> = files.into_iter().collect();
        for p in self.hidden()? {
            now.remove(&p);
        }
        let mut known: HashMap<PathBuf, (i64, String, i64, bool, bool)> = HashMap::new();
        {
            let sql = "SELECT id, path, name, size, edited OR history IS NOT NULL OR rating > 0 OR flag <> 0 OR label > 0, missing FROM photo WHERE substr(path, 1, ?1) = ?2";
            let mut q = self.db.prepare(sql)?;
            let n = start.chars().count() as i64;
            let rows = q.query_map(params![n, start], |r| {
                Ok((
                    PathBuf::from(r.get::<_, String>(1)?),
                    (r.get(0)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?),
                ))
            })?;
            for r in rows {
                let (p, v) = r?;
                known.insert(p, v);
            }
        }
        // Files that could not be read are tried again when their size changes, not on each check. An export
        // can still be writing one.
        let long = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
        static BAD: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());
        let bad = BAD.lock().unwrap().clone();
        let mut fresh: Vec<PathBuf> = now
            .iter()
            .filter(|p| !known.contains_key(*p) && bad.get(*p).is_none_or(|n| *n != long(p)))
            .cloned()
            .collect();
        fresh.sort();
        // The same name and size at a new path is a photo that was moved.
        let mut gone: HashMap<(String, i64), Vec<i64>> = HashMap::new();
        for (p, v) in &known {
            if !now.contains(p) {
                gone.entry((v.1.clone(), v.2)).or_default().push(v.0);
            }
        }
        let mut roots: Vec<PathBuf> = self.links()?.into_iter().map(|l| l.folder).collect();
        roots.extend(self.home()?);
        roots.retain(|r| r.is_dir());
        let t = self.db.transaction()?;
        fresh.retain(|p| {
            let size = std::fs::metadata(p).map_or(-1, |m| m.len() as i64);
            let Some(id) = gone.get_mut(&(file_name(p), size)).and_then(Vec::pop) else {
                return true;
            };
            let done = t.execute(
                "UPDATE photo SET path = ?, missing = 0 WHERE id = ?",
                params![p.to_string_lossy(), id],
            );
            rep.moved += usize::from(done.is_ok());
            done.is_err()
        });
        // Or it was in another folder that Tone follows.
        fresh.retain(|p| {
            let size = std::fs::metadata(p).map_or(-1, |m| m.len() as i64);
            let Ok(Some(id)) = elsewhere(&t, p, size, &roots) else {
                return true;
            };
            let done = t.execute(
                "UPDATE photo SET path = ?, trip = (SELECT trip FROM link WHERE folder = ?), missing = 0 WHERE id = ?",
                params![p.to_string_lossy(), link.folder.to_string_lossy(), id],
            );
            rep.moved += usize::from(done.is_ok());
            done.is_err()
        });
        let lost: HashSet<i64> = gone.into_values().flatten().collect();
        for (p, (id, _, _, worked_on, missing)) in &known {
            if lost.contains(id) {
                if *worked_on {
                    t.execute("UPDATE photo SET missing = 1 WHERE id = ?", [id])?;
                } else {
                    t.execute("DELETE FROM photo WHERE id = ?", [id])?;
                    rep.removed += 1;
                }
            } else if *missing && now.contains(p) {
                t.execute("UPDATE photo SET missing = 0 WHERE id = ?", [id])?;
            }
        }
        t.commit()?;
        drop(still);

        let total = fresh.len();
        let mut done = 0;
        for block in fresh.chunks(24) {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            // The user can rename or unlink the project while this runs.
            let Some(trip) = self.trip_of(&link.folder)? else {
                break;
            };
            let ready: Vec<_> = block.par_iter().map(|f| (f, self::read(f))).collect();
            let _still = moves::disk();
            let t = self.db.transaction()?;
            for (f, r) in ready {
                // The folder can have got another name in the meantime. The next check finds the file.
                if !f.exists() {
                    continue;
                }
                match r {
                    Err(e) => {
                        BAD.lock().unwrap().insert(f.clone(), long(f));
                        rep.failed.push((f.clone(), format!("{e:#}")));
                    }
                    Ok(mut p) => {
                        if p.taken.is_empty() {
                            p.taken = DATES.lock().unwrap().remove(f).unwrap_or_default();
                        }
                        if p.taken.is_empty() {
                            p.taken = file_time(&t, f)?;
                        }
                        rep.added.extend(p.insert(&t, &trip)?);
                    }
                }
            }
            t.commit()?;
            done += block.len();
            progress(done, total);
        }
        if let Some(trip) = self.trip_of(&link.folder)? {
            self.downloaded(&trip)?;
            self.pictures(&trip, stop, &mut progress)?;
        }
        Ok(rep)
    }
    /// Asks again for pictures of online-only photos that OneDrive did not supply in time.
    fn pictures(
        &mut self,
        trip: &str,
        stop: &AtomicBool,
        progress: &mut impl FnMut(usize, usize),
    ) -> Result<()> {
        // A file that never gives a picture must not be asked for each minute.
        static TRIES: Mutex<BTreeMap<PathBuf, u8>> = Mutex::new(BTreeMap::new());
        for _ in 0..4 {
            let mut list: Vec<(i64, PathBuf)> = {
                let sql = "SELECT id, path FROM photo WHERE online = 1 AND trip = ? AND id NOT IN (SELECT photo FROM thumb)";
                let mut q = self.db.prepare(sql)?;
                let r = q.query_map([trip], |r| {
                    Ok((r.get(0)?, PathBuf::from(r.get::<_, String>(1)?)))
                })?;
                r.collect::<rusqlite::Result<_>>()?
            };
            let tries = TRIES.lock().unwrap().clone();
            list.retain(|x| tries.get(&x.1).is_none_or(|n| *n < 5));
            let (total, mut done) = (list.len(), 0);
            for block in list.chunks(24) {
                if stop.load(Ordering::Relaxed) {
                    return Ok(());
                }
                let got: Vec<_> = block
                    .par_iter()
                    .map(|(id, f)| (id, f, picture(f)))
                    .collect();
                let t = self.db.transaction()?;
                for (id, f, j) in got {
                    match j {
                        // The photo can have left the library in the meantime.
                        Some(j) => {
                            let sql = "INSERT OR IGNORE INTO thumb SELECT id, ?2 FROM photo WHERE id = ?1";
                            t.execute(sql, params![id, j])?;
                        }
                        None => *TRIES.lock().unwrap().entry(f.clone()).or_default() += 1,
                    }
                }
                t.commit()?;
                done += block.len();
                progress(done, total);
            }
            if total == 0 {
                break;
            }
        }
        Ok(())
    }
    fn trip_of(&self, folder: &Path) -> Result<Option<String>> {
        let sql = "SELECT trip FROM link WHERE folder = ?";
        let f = folder.to_string_lossy();
        Ok(self.db.query_row(sql, [f], |r| r.get(0)).optional()?)
    }
    fn hidden(&self) -> Result<Vec<PathBuf>> {
        let mut q = self.db.prepare("SELECT path FROM hidden")?;
        let r = q.query_map([], |r| r.get::<_, String>(0))?;
        r.map(|p| Ok(PathBuf::from(p?))).collect()
    }
    /// Reads the camera data of photos that were online-only and are now on this PC.
    fn downloaded(&mut self, trip: &str) -> Result<()> {
        let list: Vec<(i64, String)> = {
            let mut q = self
                .db
                .prepare("SELECT id, path FROM photo WHERE online = 1 AND trip = ?")?;
            let r = q.query_map([trip], |r| Ok((r.get(0)?, r.get(1)?)))?;
            r.collect::<rusqlite::Result<_>>()?
        };
        for (id, path) in list {
            let p = Path::new(&path);
            if std::fs::metadata(p).is_ok_and(|m| !photo_decode::is_online_only(&m)) {
                self.refresh(id, p)?;
            }
        }
        Ok(())
    }
    /// Reads a file again and replaces what the library knows about it. Edits stay.
    pub fn refresh(&mut self, id: i64, path: &Path) -> Result<()> {
        let size = std::fs::metadata(path)?.len();
        let r = Read::file(path, size)?;
        let m = &r.meta;
        let t = self.db.transaction()?;
        let sql = "UPDATE photo SET taken = CASE WHEN ?1 = '' THEN taken ELSE ?1 END, width = ?2, height = ?3, camera = ?4, lens = ?5,
            iso = ?6, aperture = ?7, shutter_n = ?8, shutter_d = ?9, focal = ?10, online = 0, missing = 0 WHERE id = ?11";
        t.execute(
            sql,
            params![
                r.taken,
                m.width,
                m.height,
                m.camera,
                m.lens,
                m.iso,
                m.aperture,
                m.shutter.map(|s| s.0),
                m.shutter.map(|s| s.1),
                m.focal,
                id
            ],
        )?;
        t.execute(
            "INSERT OR REPLACE INTO thumb VALUES(?, ?)",
            params![id, r.thumb],
        )?;
        Ok(t.commit()?)
    }
}
/// A photo with this name and size whose own file is gone, although its folder can be reached.
fn elsewhere(db: &Connection, p: &Path, size: i64, roots: &[PathBuf]) -> Result<Option<i64>> {
    let mut q = db.prepare_cached("SELECT id, path FROM photo WHERE name = ? AND size = ?")?;
    let rows = q.query_map(params![file_name(p), size], |r| {
        Ok((r.get(0)?, PathBuf::from(r.get::<_, String>(1)?)))
    })?;
    for r in rows {
        let (id, old): (i64, PathBuf) = r?;
        if !old.exists() && roots.iter().any(|r| old.starts_with(r)) {
            return Ok(Some(id));
        }
    }
    Ok(None)
}
/// Dates of exported files that hold no date themselves.
static DATES: Mutex<BTreeMap<PathBuf, String>> = Mutex::new(BTreeMap::new());
/// Tells the library when an exported photo was taken. Otherwise it would get the date of the export.
pub fn exported(file: &Path, taken: &str) {
    if !taken.is_empty() {
        let f = moves::clean(file);
        DATES.lock().unwrap().insert(f, taken.into());
    }
}
fn read(f: &Path) -> Result<Read> {
    let m = std::fs::metadata(f)?;
    if !photo_decode::is_online_only(&m) {
        return Read::file(f, m.len());
    }
    // Only online: take the picture that OneDrive supplies, and leave the file in the cloud.
    let meta = photo_decode::Metadata {
        width: 0,
        height: 0,
        ..Default::default()
    };
    Ok(Read {
        path: f.into(),
        size: m.len(),
        meta,
        taken: String::new(),
        thumb: picture(f),
        online: true,
    })
}
/// The picture of an online-only file as JPEG.
fn picture(f: &Path) -> Option<Vec<u8>> {
    let i = photo_decode::shell_thumbnail(f, THUMB_EDGE)?;
    let i = image::DynamicImage::from(i).thumbnail(THUMB_EDGE, THUMB_EDGE);
    jpeg(&i.into_rgb8()).ok()
}
/// When the file was last changed. For camera files this is usually when the photo was taken.
fn file_time(db: &Connection, f: &Path) -> Result<String> {
    let s = std::fs::metadata(f)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    let Some(s) = s else { return Ok(String::new()) };
    Ok(db.query_row(
        "SELECT strftime('%Y-%m-%d %H:%M:%S', ?, 'unixepoch', 'localtime')",
        [s.as_secs() as i64],
        |r| r.get(0),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn paint(p: &Path, shade: u8, w: u32) {
        image::RgbImage::from_pixel(w, 40, image::Rgb([shade; 3]))
            .save(p)
            .unwrap();
    }
    #[test]
    fn a_linked_folder_stays_in_step() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("Japan");
        std::fs::create_dir_all(f.join("raw")).unwrap();
        std::fs::create_dir_all(d.path().join("Japan 2")).unwrap();
        paint(&d.path().join("Japan 2/z.jpg"), 1, 50);
        for (n, w) in [("a", 60), ("b", 70), ("c", 80)] {
            paint(&f.join(format!("{n}.jpg")), 99, w);
        }
        let mut c = Catalog::open(&d.path().join("l.db")).unwrap();
        c.add_link(&f, "Japan").unwrap();
        assert!(c.add_link(&f.join("raw"), "Other").is_err());
        c.add_link(&d.path().join("Japan 2"), "Second").unwrap();
        let link = c
            .links()
            .unwrap()
            .into_iter()
            .find(|l| l.trip == "Japan")
            .unwrap();
        let go = AtomicBool::new(false);
        let sync = |c: &mut Catalog| c.sync(&link, &go, |_, _| {}).unwrap();
        assert_eq!(sync(&mut c).added.len(), 3);
        assert!(!sync(&mut c).changed());
        let by = |c: &Catalog, n: &str| c.photos().unwrap().into_iter().find(|p| p.name() == n);
        let (a, b) = (by(&c, "a").unwrap(), by(&c, "b").unwrap());
        assert!(!a.taken.is_empty());
        c.set_rating(&[a.id, b.id], 5).unwrap();
        // a moves, b (rated) and c (not touched) are deleted, d is new.
        std::fs::rename(f.join("a.jpg"), f.join("raw/a.jpg")).unwrap();
        std::fs::remove_file(f.join("b.jpg")).unwrap();
        std::fs::remove_file(f.join("c.jpg")).unwrap();
        paint(&f.join("d.jpg"), 9, 90);
        let r = sync(&mut c);
        assert_eq!((r.added.len(), r.moved, r.removed), (1, 1, 1));
        let a2 = by(&c, "a").unwrap();
        assert_eq!((a2.id, a2.rating, a2.missing), (a.id, 5, false));
        assert!(by(&c, "b").unwrap().missing && by(&c, "c").is_none());
        // A photo that the user removed does not come back.
        let d2 = by(&c, "d").unwrap();
        c.forget(&[d2.id]).unwrap();
        assert!(!sync(&mut c).changed() && by(&c, "d").is_none());
        // The folder disappears, as with an unplugged disk. Nothing changes.
        std::fs::rename(&f, d.path().join("away")).unwrap();
        let before = c.photos().unwrap();
        assert!(!sync(&mut c).changed());
        assert_eq!(c.photos().unwrap(), before);
        c.unlink(&f).unwrap();
        assert_eq!((c.links().unwrap().len(), c.photos().unwrap()), (1, before));
    }
}
