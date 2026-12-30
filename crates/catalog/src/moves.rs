//! Moves and copies photos between folders on disk, together with all that Tone knows about them.
use crate::{links::start_of, *};
use std::{collections::HashSet, io::ErrorKind, sync::Mutex};

/// Only one part of the app at a time may move files, or compare the library with the disk.
/// Otherwise a photo that is on its way would look as if it was deleted.
pub(crate) static DISK: Mutex<()> = Mutex::new(());
pub(crate) fn disk() -> std::sync::MutexGuard<'static, ()> {
    DISK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where one photo must go: the full name of the file, and the project.
#[derive(Clone, Debug, PartialEq)]
pub struct Goal {
    pub id: i64,
    pub to: PathBuf,
    pub trip: String,
}
#[derive(Clone, Debug, Default)]
pub struct MoveReport {
    /// Where each moved photo is now.
    pub done: Vec<Goal>,
    /// Where each moved photo was, for undo.
    pub before: Vec<Goal>,
    /// New photos that a copy made.
    pub copies: Vec<i64>,
    /// Photos that were in that folder already.
    pub same: usize,
    /// File name and reason.
    pub failed: Vec<(String, String)>,
}
/// Files that other photo apps keep next to a photo, such as "IMG_1.xmp" or "IMG_1.CR3.dop".
const SIDE: [&str; 4] = ["xmp", "acr", "pp3", "dop"];
fn with(p: &Path, stem: &str, ext: &str) -> PathBuf {
    p.with_file_name(format!("{stem}.{ext}"))
}
fn stem(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into()
}
/// The files that belong to a photo. Each has its extension, and true if that follows the full file name.
fn companions(photo: &Path) -> Vec<(PathBuf, String, bool)> {
    let mut out = vec![];
    for e in SIDE {
        for (whole, base) in [(false, stem(photo)), (true, file_name(photo))] {
            let upper = e.to_uppercase();
            let names = [e, &upper].map(|e| (with(photo, &base, e), e.to_string()));
            if let Some((f, e)) = names.into_iter().find(|f| f.0.is_file()) {
                out.push((f, e, whole));
            }
        }
    }
    // Beside a RAW file with the same name, "IMG_1.xmp" belongs to the RAW file and not to the JPEG.
    if out.iter().any(|c| !c.2) && !photo_decode::is_raw(photo) {
        let own = stem(photo).to_lowercase();
        let raw = std::fs::read_dir(photo.parent().unwrap_or(Path::new(".")))
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| f.path())
            .any(|f| photo_decode::is_raw(&f) && stem(&f).to_lowercase() == own);
        if raw {
            out.retain(|c| c.2);
        }
    }
    out
}
/// Moves one file. On another drive it copies the file, and removes the old one after that.
fn send(from: &Path, to: &Path, copy: bool) -> std::io::Result<()> {
    if copy {
        return photo_decode::copy_new(from, to);
    }
    match photo_decode::move_new(from, to) {
        Err(e) if e.kind() == ErrorKind::CrossesDevices => {
            photo_decode::copy_new(from, to)?;
            std::fs::remove_file(from).inspect_err(|_| {
                let _ = std::fs::remove_file(to);
            })
        }
        r => r,
    }
}

impl Catalog {
    /// Moves or copies photos to other folders. Edits, stars, flags and labels go with them.
    /// A file that is already there is never replaced: the new one gets a number.
    pub fn send_photos(
        &mut self,
        goals: &[Goal],
        copy: bool,
        stop: &AtomicBool,
        mut progress: impl FnMut(usize, usize),
    ) -> MoveReport {
        let mut rep = MoveReport::default();
        let mut made = HashSet::new();
        for (n, g) in goals.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            // Lock for each photo, so that nothing else waits for a long copy of many files.
            let _disk = disk();
            if let Err(e) = self.send_one(g, copy, &mut made, &mut rep) {
                rep.failed.push((file_name(&g.to), format!("{e:#}")));
            }
            progress(n + 1, goals.len());
        }
        rep
    }
    fn send_one(
        &mut self,
        g: &Goal,
        copy: bool,
        made: &mut HashSet<PathBuf>,
        rep: &mut MoveReport,
    ) -> Result<()> {
        let sql = "SELECT path, trip FROM photo WHERE id = ?";
        let row = self.db.query_row(sql, [g.id], |r| {
            Ok((PathBuf::from(r.get::<_, String>(0)?), r.get(1)?))
        });
        let Some((from, trip)): Option<(PathBuf, String)> = row.optional()? else {
            anyhow::bail!("The photo is not in the library any more");
        };
        let dir = clean(g.to.parent().context("This is not a folder")?);
        if from.parent() == Some(&*dir) {
            rep.same += 1;
            return Ok(());
        }
        anyhow::ensure!(from.is_file(), "The file is not in its folder any more");
        if made.insert(dir.clone()) {
            std::fs::create_dir_all(&dir)
                .with_context(|| format!("Cannot create {}", dir.display()))?;
        }
        let side = companions(&from);
        let (base, ext) = (stem(&g.to), g.to.extension().map(|e| e.to_string_lossy()));
        let mut n = 0;
        let to = loop {
            n += 1;
            anyhow::ensure!(n < 10_000, "Too many files with this name");
            let s = if n == 1 {
                base.clone()
            } else {
                format!("{base} ({n})")
            };
            let to = dir.join(ext.as_ref().map_or(s.clone(), |e| format!("{s}.{e}")));
            let sql = "SELECT EXISTS(SELECT 1 FROM photo WHERE path = ?)";
            let known: bool = self
                .db
                .query_row(sql, [to.to_string_lossy()], |r| r.get(0))?;
            // A photo and its companions keep the same name, so all the names must be free.
            let free = |c: &(PathBuf, String, bool)| !beside(&to, c).exists();
            if known || to.exists() || !side.iter().all(free) {
                continue;
            }
            match send(&from, &to, copy) {
                Ok(()) => break to,
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => {
                    let what = if copy { "copy" } else { "move" };
                    return Err(e).with_context(|| format!("Cannot {what} the file"));
                }
            }
        };
        match self.record(g, &to, copy) {
            Err(e) => {
                // The disk and the library must agree, so put the file back.
                let _ = if copy {
                    std::fs::remove_file(&to)
                } else {
                    send(&to, &from, false)
                };
                return Err(e);
            }
            Ok(Some(id)) => rep.copies.push(id),
            Ok(None) => {
                rep.before.push(Goal {
                    id: g.id,
                    to: from,
                    trip,
                });
                rep.done.push(Goal {
                    to: to.clone(),
                    ..g.clone()
                });
            }
        }
        for c in side {
            if let Err(e) = send(&c.0, &beside(&to, &c), copy) {
                let why = format!("The photo is in its new folder, but this file is not: {e}");
                rep.failed.push((file_name(&c.0), why));
            }
        }
        Ok(())
    }
    /// Writes the new place into the library. A copy becomes a photo of its own, and its id comes back.
    fn record(&mut self, g: &Goal, to: &Path, copy: bool) -> Result<Option<i64>> {
        let (path, name) = (to.to_string_lossy(), file_name(to));
        let t = self.db.transaction()?;
        // The user may have taken a photo with this name out of the library before.
        t.execute("DELETE FROM hidden WHERE path = ?", [&path])?;
        if !copy {
            t.execute(
                "UPDATE photo SET path = ?, name = ?, trip = ?, missing = 0 WHERE id = ?",
                params![path, name, g.trip, g.id],
            )?;
            t.commit()?;
            return Ok(None);
        }
        let rest = "size, taken, width, height, camera, lens, iso, aperture, shutter_n, shutter_d, focal, rating, flag, edited, history, label";
        let sql = format!(
            "INSERT INTO photo(path, name, trip, {rest}) SELECT ?1, ?2, ?3, {rest} FROM photo WHERE id = ?4"
        );
        t.execute(&sql, params![path, name, g.trip, g.id])?;
        let id = t.last_insert_rowid();
        t.execute(
            "INSERT INTO thumb SELECT ?1, jpeg FROM thumb WHERE photo = ?2",
            [id, g.id],
        )?;
        t.execute(
            "INSERT INTO edit_due SELECT id, 1 FROM photo WHERE id = ? AND (history IS NOT NULL OR rating > 0 OR flag <> 0 OR label > 0)",
            [id],
        )?;
        t.commit()?;
        Ok(Some(id))
    }
    /// Makes a folder in another folder.
    pub fn create_folder(&self, parent: &Path, name: &str) -> Result<PathBuf> {
        let d = clean(parent).join(folder_name(name)?);
        anyhow::ensure!(
            !d.exists(),
            "There is already a folder called \"{}\" here",
            file_name(&d)
        );
        home::make_dir(&d)?;
        Ok(d)
    }
    /// Gives a folder on disk another name. Its photos keep everything.
    pub fn rename_folder(&mut self, folder: &Path, name: &str) -> Result<PathBuf> {
        let folder = &*clean(folder);
        let to = folder.with_file_name(folder_name(name)?);
        if to == folder {
            return Ok(to);
        }
        let _disk = disk();
        photo_decode::move_new(folder, &to).map_err(|e| {
            if e.kind() == ErrorKind::AlreadyExists {
                anyhow::anyhow!(
                    "There is already a folder called \"{}\" here",
                    file_name(&to)
                )
            } else {
                anyhow::Error::from(e).context("Cannot rename the folder")
            }
        })?;
        if let Err(e) = self.repoint(folder, &to) {
            let _ = photo_decode::move_new(&to, folder);
            return Err(e);
        }
        Ok(to)
    }
    /// Deletes a folder if nothing is in it. Never deletes a file.
    pub fn remove_empty_folder(&mut self, folder: &Path) -> Result<()> {
        std::fs::remove_dir(folder)
            .context("Tone only deletes empty folders, and this one still has files or folders")
    }
    /// The library follows a folder that has a new name or place on disk.
    pub(crate) fn repoint(&mut self, old: &Path, new: &Path) -> Result<()> {
        let (a, b) = (start_of(old), start_of(new));
        let n = a.chars().count() as i64;
        let t = self.db.transaction()?;
        t.execute(
            "UPDATE OR REPLACE folder_mark SET path = ?1 WHERE path = ?2",
            [new.to_string_lossy(), old.to_string_lossy()],
        )?;
        for table in ["photo", "hidden", "folder_mark"] {
            let sql = format!(
                "UPDATE OR REPLACE {table} SET path = ?1 || substr(path, ?2 + 1) WHERE substr(path, 1, ?2) = ?3"
            );
            t.execute(&sql, params![b, n, a])?;
        }
        t.execute(
            "UPDATE link SET folder = ?1 WHERE folder = ?2",
            [new.to_string_lossy(), old.to_string_lossy()],
        )?;
        Ok(t.commit()?)
    }
}
fn beside(photo: &Path, c: &(PathBuf, String, bool)) -> PathBuf {
    let base = if c.2 { file_name(photo) } else { stem(photo) };
    with(photo, &base, &c.1)
}
/// The path with the separators of this system. The library compares paths as text.
pub(crate) fn clean(p: &Path) -> PathBuf {
    p.components().collect()
}
/// Checks a folder name that the user typed.
fn folder_name(name: &str) -> Result<String> {
    let name = name.trim();
    anyhow::ensure!(!name.is_empty(), "Give the folder a name");
    let safe = safe_name(name);
    anyhow::ensure!(
        safe == name,
        "A folder cannot be called \"{name}\". \"{safe}\" is possible."
    );
    Ok(safe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use photo_core::Param;
    const GO: AtomicBool = AtomicBool::new(false);
    fn library(d: &Path) -> (Catalog, PathBuf) {
        let root = d.join("Photos");
        for (n, w) in [
            ("Japan/raw/a.jpg", 50),
            ("Japan/raw/b.jpg", 60),
            ("Japan/people/a.jpg", 70),
            ("Spain/c.jpg", 80),
        ] {
            let f = root.join(n);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            image::RgbImage::new(w, 40).save(f).unwrap();
        }
        let mut c = Catalog::open(&d.join("l.db")).unwrap();
        c.set_home(&root).unwrap();
        step(&mut c);
        (c, root)
    }
    fn step(c: &mut Catalog) -> usize {
        c.follow_home().unwrap();
        let mut n = 0;
        for l in c.links().unwrap() {
            let r = c.sync(&l, &GO, |_, _| {}).unwrap();
            n += usize::from(r.changed());
        }
        c.drop_gone().unwrap();
        n
    }
    fn at(c: &Catalog, root: &Path, n: &str) -> Photo {
        let f = root.join(n);
        let all = c.photos().unwrap();
        all.into_iter()
            .find(|p| p.path == f)
            .unwrap_or_else(|| panic!("{n} is not in the library"))
    }
    fn goal(p: &Photo, dir: &Path, trip: &str) -> Goal {
        Goal {
            id: p.id,
            to: dir.join(p.path.file_name().unwrap()),
            trip: trip.into(),
        }
    }
    #[test]
    fn a_photo_moves_with_its_edits_and_side_files_and_back() {
        let d = tempfile::tempdir().unwrap();
        let (mut c, root) = library(d.path());
        let a = at(&c, &root, "Japan/raw/a.jpg");
        std::fs::write(root.join("Japan/raw/a.xmp"), "x").unwrap();
        std::fs::write(root.join("Japan/raw/a.jpg.dop"), "d").unwrap();
        let mut h = c.history(a.id).unwrap();
        h.commit("x", h.current().clone().with(Param::Exposure, 1.0), None);
        c.save_histories([(a.id, &h)]).unwrap();
        c.set_rating(&[a.id], 4).unwrap();
        // "people" has another a.jpg. It stays, and the new one gets a number.
        let r = c.send_photos(
            &[goal(&a, &root.join("Japan/people"), "Japan")],
            false,
            &GO,
            |_, _| {},
        );
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        let b = at(&c, &root, "Japan/people/a (2).jpg");
        assert_eq!((b.id, b.rating, b.edited), (a.id, 4, true));
        assert_eq!(c.history(b.id).unwrap(), h);
        assert!(root.join("Japan/people/a (2).xmp").exists());
        assert!(root.join("Japan/people/a (2).jpg.dop").exists());
        assert!(!root.join("Japan/raw/a.jpg").exists() && !root.join("Japan/raw/a.xmp").exists());
        assert_eq!(at(&c, &root, "Japan/people/a.jpg").width, 70);
        // The next check finds nothing to change.
        assert_eq!(step(&mut c), 0);
        // Undo gives back the old name too.
        let r = c.send_photos(&r.before, false, &GO, |_, _| {});
        assert_eq!(r.done.len(), 1);
        assert_eq!(at(&c, &root, "Japan/raw/a.jpg").id, a.id);
        assert!(root.join("Japan/raw/a.xmp").exists() && root.join("Japan/raw/a.jpg.dop").exists());
        assert_eq!(step(&mut c), 0);
    }
    #[test]
    fn copies_and_moves_between_projects() {
        let d = tempfile::tempdir().unwrap();
        let (mut c, root) = library(d.path());
        let edits = d.path().join("edits");
        let (a, b) = (
            at(&c, &root, "Japan/raw/a.jpg"),
            at(&c, &root, "Japan/raw/b.jpg"),
        );
        c.set_rating(&[a.id, b.id], 5).unwrap();
        c.write_edit_files(&edits).unwrap();
        let to = root.join("Japan/people");
        let r = c.send_photos(&[goal(&b, &to, "Japan")], true, &GO, |_, _| {});
        assert_eq!((r.copies.len(), r.done.len()), (1, 0));
        let b2 = at(&c, &root, "Japan/people/b.jpg");
        assert!(b2.id != b.id && b2.rating == 5 && c.thumb(b2.id).unwrap().is_some());
        c.write_edit_files(&edits).unwrap();
        // The copy goes to Spain. The edit file of the first photo stays where it is.
        let r = c.send_photos(
            &[goal(&b2, &root.join("Spain"), "Spain")],
            false,
            &GO,
            |_, _| {},
        );
        assert_eq!(r.done.len(), 1);
        assert_eq!(at(&c, &root, "Spain/b.jpg").trip, "Spain");
        c.write_edit_files(&edits).unwrap();
        let size = std::fs::metadata(&b.path).unwrap().len();
        for t in ["Japan", "Spain"] {
            assert!(edits.join(t).join(format!("b.jpg.{size}.json")).exists());
        }
        // The same folder again, and a file that is gone.
        let same = c.send_photos(
            &[goal(&a, &root.join("Japan/raw"), "Japan")],
            false,
            &GO,
            |_, _| {},
        );
        assert_eq!((same.same, same.done.len()), (1, 0));
        std::fs::remove_file(&a.path).unwrap();
        let r = c.send_photos(&[goal(&a, &to, "Japan")], false, &GO, |_, _| {});
        assert_eq!((r.done.len(), r.failed.len()), (0, 1));
    }
    #[test]
    fn a_side_file_stays_with_the_raw_file() {
        let d = tempfile::tempdir().unwrap();
        let p = |n: &str| d.path().join(n);
        for n in ["a.CR3", "a.jpg", "a.xmp", "b.jpg", "b.xmp"] {
            std::fs::write(p(n), "").unwrap();
        }
        assert!(companions(&p("a.jpg")).is_empty());
        assert_eq!(companions(&p("a.CR3"))[0].0, p("a.xmp"));
        assert_eq!(companions(&p("b.jpg")).len(), 1);
    }
    #[test]
    fn folders_get_new_names() {
        let d = tempfile::tempdir().unwrap();
        let (mut c, root) = library(d.path());
        let a = at(&c, &root, "Japan/raw/a.jpg");
        let f = c.create_folder(&root.join("Japan"), "smol jpg").unwrap();
        assert!(f.is_dir() && c.create_folder(&root.join("Japan"), "raw").is_err());
        assert!(c.create_folder(&root.join("Japan"), "a/b").is_err());
        c.set_folder_mark(&a.path.parent().unwrap().to_path_buf(), "star", 3)
            .unwrap();
        c.rename_folder(&root.join("Japan/raw"), "RAW 2026")
            .unwrap();
        let marks = c.folder_marks().unwrap();
        assert_eq!(
            marks[&root.join("Japan").join("RAW 2026")],
            ("star".into(), 3)
        );
        // "RAW 2026" is not a name that Tone knows, and there is no folder for edits.
        assert_eq!(c.add_basics(&root.join("Japan")).unwrap().len(), 2);
        assert!(c.add_basics(&root.join("Japan")).unwrap().is_empty());
        c.remove_empty_folder(&root.join("Japan/Raw")).unwrap();
        assert_eq!(at(&c, &root, "Japan/RAW 2026/a.jpg").id, a.id);
        assert!(
            c.rename_folder(&root.join("Japan/people"), "smol jpg")
                .is_err()
        );
        // Only the letters change their size.
        c.rename_folder(&root.join("Japan/people"), "People")
            .unwrap();
        assert_eq!(step(&mut c), 0);
        assert!(c.remove_empty_folder(&root.join("Japan/People")).is_err());
        c.remove_empty_folder(&f).unwrap();
        assert!(!f.exists());
    }
    #[test]
    fn changes_outside_tone_are_found() {
        let d = tempfile::tempdir().unwrap();
        let (mut c, root) = library(d.path());
        let names = |c: &Catalog| {
            let mut v: Vec<String> = c.links().unwrap().into_iter().map(|l| l.trip).collect();
            v.sort();
            v
        };
        assert_eq!(names(&c), ["Japan", "Spain"]);
        let (a, b, s) = (
            at(&c, &root, "Japan/raw/a.jpg"),
            at(&c, &root, "Japan/raw/b.jpg"),
            at(&c, &root, "Spain/c.jpg"),
        );
        c.set_rating(&[a.id], 3).unwrap();
        // File Explorer moves a rated photo to another project, renames a project and makes a new one.
        std::fs::rename(&a.path, root.join("Spain/a.jpg")).unwrap();
        std::fs::rename(root.join("Japan"), root.join("Japan 2026")).unwrap();
        std::fs::create_dir(root.join("Oslo")).unwrap();
        step(&mut c);
        assert_eq!(names(&c), ["Japan 2026", "Oslo", "Spain"]);
        let moved = at(&c, &root, "Spain/a.jpg");
        assert_eq!((moved.id, moved.rating, &*moved.trip), (a.id, 3, "Spain"));
        let b2 = at(&c, &root, "Japan 2026/raw/b.jpg");
        assert_eq!((b2.id, &*b2.trip), (b.id, "Japan 2026"));
        assert_eq!(c.photos().unwrap().len(), 4);
        // A project that the user takes out does not come back by itself.
        c.remove_project("Oslo").unwrap();
        c.unlink(&root.join("Spain")).unwrap();
        step(&mut c);
        assert_eq!(names(&c), ["Japan 2026"]);
        assert_eq!(at(&c, &root, "Spain/c.jpg").id, s.id);
        // The whole folder disappears, as with an unplugged disk. Nothing changes.
        let before = c.photos().unwrap();
        std::fs::rename(&root, d.path().join("away")).unwrap();
        step(&mut c);
        assert_eq!((c.photos().unwrap(), names(&c).len()), (before, 1));
        std::fs::rename(d.path().join("away"), &root).unwrap();
        // One project folder is deleted. Photos without edits leave the library.
        std::fs::remove_dir_all(root.join("Japan 2026")).unwrap();
        step(&mut c);
        assert!(names(&c).is_empty() && c.photos().unwrap().len() == 2);
        // To choose the folder again brings everything back.
        c.set_home(&root).unwrap();
        step(&mut c);
        assert_eq!(names(&c), ["Oslo", "Spain"]);
    }
    #[test]
    fn earlier_links_become_part_of_the_photos_folder() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Photos");
        for n in ["Japan/raw", "Japan/edits", "Framed"] {
            std::fs::create_dir_all(root.join(n)).unwrap();
        }
        for (n, w) in [("Japan/raw/a.jpg", 50), ("Japan/edits/b.jpg", 60)] {
            image::RgbImage::new(w, 40).save(root.join(n)).unwrap();
        }
        image::RgbImage::new(90, 40)
            .save(d.path().join("own.jpg"))
            .unwrap();
        let mut c = Catalog::open(&d.path().join("l.db")).unwrap();
        c.add_link(&root.join("Japan/raw"), "My Japan").unwrap();
        let own = [d.path().join("own.jpg")];
        c.import(&own, "Framed", &Placement::InPlace, &GO, |_, _| {})
            .unwrap();
        step(&mut c);
        let a = at(&c, &root, "Japan/raw/a.jpg");
        c.set_home(&root).unwrap();
        step(&mut c);
        let v: Vec<(String, PathBuf)> = c
            .links()
            .unwrap()
            .into_iter()
            .map(|l| (l.trip, l.folder))
            .collect();
        assert_eq!(
            v,
            [
                ("Framed 2".into(), root.join("Framed")),
                ("My Japan".into(), root.join("Japan"))
            ]
        );
        assert_eq!(at(&c, &root, "Japan/raw/a.jpg").id, a.id);
        assert_eq!(at(&c, &root, "Japan/edits/b.jpg").trip, "My Japan");
        assert!(c.add_link(&root, "All").is_err());
    }
}
