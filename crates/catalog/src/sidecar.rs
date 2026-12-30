//! Edit files: one small text file for each photo with edits, stars, flags or labels. They live in Tone's
//! own storage, never next to the photos. If the library file is lost, or a photo is added again, they
//! bring the edits back.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize)]
struct EditFile {
    /// Version of this layout.
    tone: u32,
    photo: String,
    size: i64,
    folder: String,
    project: String,
    taken: String,
    #[serde(default)]
    rating: u8,
    #[serde(default)]
    flag: i8,
    #[serde(default)]
    label: u8,
    /// All steps and versions, with the time of each step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    history: Option<History>,
}
/// The file name holds what is needed to find a photo again: its name and size.
fn name_for(photo: &str, size: i64) -> String {
    format!("{}.{size}.json", safe_name(photo))
}

impl Catalog {
    /// Sets up the list of photos whose edit file is out of date. The database keeps it by itself, so no
    /// change is missed, also after a crash.
    pub(crate) fn prepare_edit_files(db: &Connection) -> Result<()> {
        let has = "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = 'edit_file')";
        if db.query_row(has, [], |r| r.get::<_, bool>(0))? {
            return Ok(());
        }
        let sql = "BEGIN IMMEDIATE;
            CREATE TABLE IF NOT EXISTS edit_file(photo INTEGER PRIMARY KEY REFERENCES photo(id) ON DELETE CASCADE, path TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS edit_due(photo INTEGER PRIMARY KEY REFERENCES photo(id) ON DELETE CASCADE, n INTEGER NOT NULL);
            CREATE TRIGGER IF NOT EXISTS edit_changed AFTER UPDATE OF history, rating, flag, label, trip, path ON photo BEGIN
                INSERT INTO edit_due VALUES(new.id, 1) ON CONFLICT(photo) DO UPDATE SET n = n + 1; END;
            INSERT OR IGNORE INTO edit_due SELECT id, 1 FROM photo WHERE history IS NOT NULL OR rating > 0 OR flag <> 0 OR label > 0;
            COMMIT;";
        if let Err(e) = db.execute_batch(sql) {
            let _ = db.execute_batch("ROLLBACK");
            // Another part of the app may do this at the same moment.
            if !db.query_row(has, [], |r| r.get::<_, bool>(0))? {
                return Err(e.into());
            }
        }
        Ok(())
    }
    /// Writes the edit files that are out of date. Returns how many it wrote.
    pub fn write_edit_files(&mut self, root: &Path) -> Result<usize> {
        let due: Vec<(i64, i64)> = {
            let mut q = self
                .db
                .prepare("SELECT photo, n FROM edit_due LIMIT 5000")?;
            let r = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            r.collect::<rusqlite::Result<_>>()?
        };
        let mut wrote = 0;
        for (id, n) in due {
            wrote += usize::from(self.write_edit_file(root, id)?);
            // A change that came in the meantime has another number and stays on the list.
            let sql = "DELETE FROM edit_due WHERE photo = ? AND n = ?";
            self.db.execute(sql, [id, n])?;
        }
        Ok(wrote)
    }
    /// Marks every edited photo, for example after the folder of the edit files changed.
    pub fn write_all_edit_files_again(&self) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO edit_due SELECT id, 1 FROM photo WHERE history IS NOT NULL OR rating > 0 OR flag <> 0 OR label > 0; DELETE FROM edit_file;";
        Ok(self.db.execute_batch(sql)?)
    }
    fn write_edit_file(&self, root: &Path, id: i64) -> Result<bool> {
        let sql = "SELECT p.path, p.name, p.size, p.trip, p.taken, p.rating, p.flag, p.label, p.history, e.path
            FROM photo p LEFT JOIN edit_file e ON e.photo = p.id WHERE p.id = ?";
        let row = self.db.query_row(sql, [id], |r| {
            let path = PathBuf::from(r.get::<_, String>(0)?);
            let f = EditFile {
                tone: 1,
                photo: r.get(1)?,
                size: r.get(2)?,
                folder: path
                    .parent()
                    .unwrap_or(Path::new(""))
                    .to_string_lossy()
                    .into(),
                project: r.get(3)?,
                taken: r.get(4)?,
                rating: r.get(5)?,
                flag: r.get(6)?,
                label: r.get(7)?,
                history: None,
            };
            Ok((
                f,
                r.get::<_, Option<String>>(8)?,
                r.get::<_, Option<String>>(9)?,
            ))
        });
        let Some((mut f, history, old)) = row.optional()? else {
            return Ok(false);
        };
        f.history = history.map(|h| serde_json::from_str(&h)).transpose()?;
        let plain = f.history.is_none() && f.rating == 0 && f.flag == 0 && f.label == 0;
        if plain && old.is_none() {
            return Ok(false);
        }
        let dir = root.join(safe_name(&f.project));
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("Cannot create {}", dir.display()))?;
        let mut to = dir.join(name_for(&f.photo, f.size));
        // A copy of a photo has the same name and size. Each needs a file of its own.
        let used = |p: &Path| -> Result<bool> {
            let sql = "SELECT EXISTS(SELECT 1 FROM edit_file WHERE path = ? AND photo <> ?)";
            let row = params![p.to_string_lossy(), id];
            Ok(self.db.query_row(sql, row, |r| r.get(0))?)
        };
        if used(&to)? {
            to = to.with_extension(format!("{id}.json"));
        }
        // Write to a second file first, so that a power cut cannot leave half a file.
        let new = to.with_extension("new");
        std::fs::write(&new, serde_json::to_vec_pretty(&f)?)
            .and_then(|_| std::fs::rename(&new, &to))
            .with_context(|| format!("Cannot write {}", to.display()))?;
        if let Some(old) = old
            .map(PathBuf::from)
            .filter(|o| *o != to && !used(o).unwrap_or(true))
        {
            // The project has a new name. Leave no second copy, and no empty folder.
            let _ = std::fs::remove_file(&old);
            let _ = old.parent().map(std::fs::remove_dir);
        }
        let sql = "INSERT OR REPLACE INTO edit_file VALUES(?, ?)";
        self.db.execute(sql, params![id, to.to_string_lossy()])?;
        Ok(true)
    }
    /// Gives new photos the edits from their edit files, if there are any. Returns the photos that got edits.
    pub fn restore_edits(&mut self, root: &Path, ids: &[i64]) -> Result<Vec<i64>> {
        if ids.is_empty() || !root.is_dir() {
            return Ok(vec![]);
        }
        let mut files: HashMap<String, PathBuf> = HashMap::new();
        for d in std::fs::read_dir(root)?
            .flatten()
            .filter(|d| d.path().is_dir())
        {
            for f in std::fs::read_dir(d.path())?.flatten() {
                files.insert(f.file_name().to_string_lossy().to_lowercase(), f.path());
            }
        }
        let mut found = vec![];
        let t = self.db.transaction()?;
        for id in ids {
            let sql = "SELECT name, size, trip FROM photo WHERE id = ? AND history IS NULL AND rating = 0 AND flag = 0 AND label = 0";
            let row = t.query_row(sql, [id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                ))
            });
            let Some((name, size, trip)) = row.optional()? else {
                continue;
            };
            let key = name_for(&name, size);
            // The file of the same project first, then one of any project.
            let own = root.join(safe_name(&trip)).join(&key);
            let file = if own.is_file() {
                Some(own)
            } else {
                files.get(&key.to_lowercase()).cloned()
            };
            let read = file.and_then(|f| std::fs::read(f).ok());
            // A damaged file must not stop the import of the photo.
            let Some(f) = read.and_then(|b| serde_json::from_slice::<EditFile>(&b).ok()) else {
                continue;
            };
            let edited = f.history.as_ref().is_some_and(|h| h.is_edited());
            let history = f.history.map(|h| serde_json::to_string(&h)).transpose()?;
            t.execute(
                "UPDATE photo SET history = ?, edited = ?, rating = ?, flag = ?, label = ? WHERE id = ?",
                params![history, edited, f.rating.min(5), f.flag.signum(), f.label.min(5), id],
            )?;
            found.push(*id);
        }
        t.commit()?;
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use photo_core::Param;
    fn files(root: &Path) -> Vec<String> {
        let mut v = vec![];
        for d in std::fs::read_dir(root).into_iter().flatten().flatten() {
            for f in std::fs::read_dir(d.path()).unwrap().flatten() {
                let d = d.file_name().to_string_lossy().to_string();
                v.push(format!("{d}/{}", f.file_name().to_string_lossy()));
            }
        }
        v.sort();
        v
    }
    #[test]
    fn edits_come_back_from_their_files() {
        let d = tempfile::tempdir().unwrap();
        let (root, pic) = (d.path().join("edits"), d.path().join("a.jpg"));
        image::RgbImage::new(50, 40).save(&pic).unwrap();
        image::RgbImage::new(60, 40)
            .save(d.path().join("b.jpg"))
            .unwrap();
        let all = [pic.clone(), d.path().join("b.jpg")];
        let go = AtomicBool::new(false);
        let add = |c: &mut Catalog, t: &str| {
            c.import(&all, t, &Placement::InPlace, &go, |_, _| {})
                .unwrap()
                .added
        };
        let mut c = Catalog::open(&d.path().join("1.db")).unwrap();
        let ids = add(&mut c, "Japan");
        // Nothing to write for photos without edits.
        assert_eq!(c.write_edit_files(&root).unwrap(), 0);
        let mut h = c.history(ids[0]).unwrap();
        h.commit(
            "Exposure",
            h.current().clone().with(Param::Exposure, 1.0),
            None,
        );
        c.save_histories([(ids[0], &h)]).unwrap();
        c.set_rating(&[ids[0]], 4).unwrap();
        assert_eq!(c.write_edit_files(&root).unwrap(), 1);
        assert_eq!(c.write_edit_files(&root).unwrap(), 0);
        let size = std::fs::metadata(&pic).unwrap().len();
        assert_eq!(files(&root), [format!("Japan/a.jpg.{size}.json")]);
        // A new project name moves the file.
        c.rename_project("Japan", "Asia").unwrap();
        c.write_edit_files(&root).unwrap();
        assert_eq!(files(&root), [format!("Asia/a.jpg.{size}.json")]);
        drop(c);
        // The library is lost. The same photos in a new library get their edits back.
        let mut c = Catalog::open(&d.path().join("2.db")).unwrap();
        let ids = add(&mut c, "Trip");
        assert_eq!(c.restore_edits(&root, &ids).unwrap(), [ids[0]]);
        assert_eq!(c.history(ids[0]).unwrap(), h);
        let p = c
            .photos()
            .unwrap()
            .into_iter()
            .find(|p| p.id == ids[0])
            .unwrap();
        assert_eq!((p.rating, p.edited), (4, true));
        // A damaged file does no harm.
        std::fs::write(root.join("Asia").join(name_for("b.jpg", 1)), b"{").unwrap();
        assert!(c.restore_edits(&root, &ids).unwrap().is_empty());
    }
}
