//! Projects: groups of photos with a name, a mark and a place in the list.
use crate::*;

/// How a project looks in lists. Projects that were never edited have no entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub name: String,
    /// "flag:JP", the name of an icon, or empty.
    pub mark: String,
    pub colour: u8,
}

impl Catalog {
    /// The saved projects in the order that the user chose.
    pub fn projects(&self) -> Result<Vec<Project>> {
        let mut q = self
            .db
            .prepare("SELECT name, mark, colour FROM project ORDER BY place")?;
        let r = q.query_map([], |r| {
            Ok(Project {
                name: r.get(0)?,
                mark: r.get(1)?,
                colour: r.get(2)?,
            })
        })?;
        Ok(r.collect::<rusqlite::Result<_>>()?)
    }
    /// Saves all projects in this order.
    pub fn save_projects(&mut self, list: &[Project]) -> Result<()> {
        let t = self.db.transaction()?;
        t.execute("DELETE FROM project", [])?;
        for (i, p) in list.iter().enumerate() {
            t.execute(
                "INSERT OR REPLACE INTO project VALUES(?, ?, ?, ?)",
                params![p.name, p.mark, p.colour, i as i64],
            )?;
        }
        Ok(t.commit()?)
    }
    /// Makes a project without photos.
    pub fn create_project(&mut self, p: &Project) -> Result<()> {
        let name = p.name.trim();
        anyhow::ensure!(!name.is_empty(), "Give the project a name");
        let sql = "SELECT EXISTS(SELECT 1 FROM photo WHERE trip = ?1 UNION ALL SELECT 1 FROM link WHERE trip = ?1 UNION ALL SELECT 1 FROM project WHERE name = ?1)";
        let taken: bool = self.db.query_row(sql, [name], |r| r.get(0))?;
        anyhow::ensure!(!taken, "Another project is already called \"{name}\"");
        // New projects go to the top.
        let sql = "INSERT INTO project SELECT ?1, ?2, ?3, coalesce(min(place), 0) - 1 FROM project";
        self.db.execute(sql, params![name, p.mark, p.colour])?;
        Ok(())
    }
    /// Takes a project and its photos out of the library. All files stay on disk.
    pub fn remove_project(&mut self, name: &str) -> Result<()> {
        for l in self.links()?.iter().filter(|l| l.trip == name) {
            self.leave_out(&l.folder, true)?;
        }
        let t = self.db.transaction()?;
        for sql in [
            "DELETE FROM link WHERE trip = ?",
            "DELETE FROM photo WHERE trip = ?",
            "DELETE FROM project WHERE name = ?",
        ] {
            t.execute(sql, [name])?;
        }
        Ok(t.commit()?)
    }
    /// The folder for the imported photos of a project. A project keeps its folder when its name changes,
    /// and two projects never share one.
    pub fn project_folder(&self, root: &Path, name: &str) -> Result<PathBuf> {
        // A linked project is a folder already.
        if let Some(l) = self.links()?.into_iter().find(|l| l.trip == name) {
            return Ok(l.folder);
        }
        let below = |dir: &Path| {
            let s = links::start_of(dir);
            (s.chars().count() as i64, s)
        };
        let (n, start) = below(root);
        let sql = "SELECT path FROM photo WHERE trip = ?1 AND substr(path, 1, ?2) = ?3 LIMIT 1";
        let used: Option<String> = self
            .db
            .query_row(sql, params![name, n, start], |r| r.get(0))
            .optional()?;
        let first = used.and_then(|p| {
            let mut c = Path::new(p.get(start.len()..)?).components();
            let first = c.next()?.as_os_str().to_owned();
            c.next().map(|_| root.join(first))
        });
        if let Some(d) = first {
            return Ok(d);
        }
        let base = safe_name(name);
        for i in 1.. {
            let dir = root.join(if i == 1 {
                base.clone()
            } else {
                format!("{base} {i}")
            });
            let (n, start) = below(&dir);
            let sql =
                "SELECT EXISTS(SELECT 1 FROM photo WHERE trip <> ?1 AND substr(path, 1, ?2) = ?3)";
            if !self
                .db
                .query_row(sql, params![name, n, start], |r| r.get(0))?
            {
                return Ok(dir);
            }
        }
        unreachable!()
    }
    /// How many of these files the library already has.
    pub fn count_known(&self, files: &[PathBuf]) -> Result<usize> {
        let sql = "SELECT EXISTS(SELECT 1 FROM photo WHERE path = ?1 OR (name = ?2 AND size = ?3))";
        let mut q = self.db.prepare(sql)?;
        let mut n = 0;
        for f in files {
            let size = std::fs::metadata(f).map_or(-1, |m| m.len() as i64);
            let has: bool = q.query_row(params![f.to_string_lossy(), file_name(f), size], |r| {
                r.get(0)
            })?;
            n += usize::from(has);
        }
        Ok(n)
    }
    /// Renames a project everywhere. No file or folder on disk changes its name.
    pub fn rename_project(&mut self, old: &str, new: &str) -> Result<()> {
        let new = new.trim();
        anyhow::ensure!(!new.is_empty(), "Give the project a name");
        if new == old {
            return Ok(());
        }
        let t = self.db.transaction()?;
        let sql = "SELECT EXISTS(SELECT 1 FROM photo WHERE trip = ?1 UNION ALL SELECT 1 FROM link WHERE trip = ?1 UNION ALL SELECT 1 FROM project WHERE name = ?1)";
        let taken: bool = t.query_row(sql, [new], |r| r.get(0))?;
        anyhow::ensure!(!taken, "Another project is already called \"{new}\"");
        t.execute("UPDATE photo SET trip = ?2 WHERE trip = ?1", [old, new])?;
        t.execute("UPDATE link SET trip = ?2 WHERE trip = ?1", [old, new])?;
        t.execute("UPDATE project SET name = ?2 WHERE name = ?1", [old, new])?;
        Ok(t.commit()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projects_keep_their_look_order_and_photos() {
        let d = tempfile::tempdir().unwrap();
        for n in ["a", "b"] {
            let p = d.path().join(format!("{n}.jpg"));
            image::RgbImage::new(40 + n.len() as u32, 30)
                .save(p)
                .unwrap();
        }
        let mut c = Catalog::open(&d.path().join("l.db")).unwrap();
        let go = AtomicBool::new(false);
        for (n, t) in [("a", "Japan"), ("b", "Oslo")] {
            let f = [d.path().join(format!("{n}.jpg"))];
            // The two files have the same size. Only the name differs.
            let r = c.import(&f, t, &Placement::InPlace, &go, |_, _| {});
            assert_eq!(r.unwrap().added.len(), 1);
        }
        let new = |name: &str, mark: &str| Project {
            name: name.into(),
            mark: mark.into(),
            colour: 2,
        };
        let list = [new("Oslo", "camera"), new("Japan", "flag:JP")];
        c.save_projects(&list).unwrap();
        assert_eq!(c.projects().unwrap(), list);
        assert!(c.rename_project("Japan", "Oslo").is_err());
        assert!(c.rename_project("Japan", "  ").is_err());
        c.rename_project("Japan", " Japan 2026 ").unwrap();
        assert_eq!(c.projects().unwrap()[1], new("Japan 2026", "flag:JP"));
        let trips: Vec<String> = c.photos().unwrap().into_iter().map(|p| p.trip).collect();
        assert!(trips.contains(&"Japan 2026".to_string()) && !trips.contains(&"Japan".to_string()));
        let id = c.photos().unwrap()[0].id;
        c.set_label(&[id], 3).unwrap();
        assert_eq!(
            c.photos()
                .unwrap()
                .iter()
                .find(|p| p.id == id)
                .unwrap()
                .label,
            3
        );
    }
    #[test]
    fn projects_have_their_own_folders_and_can_be_removed() {
        let d = tempfile::tempdir().unwrap();
        let (from, root) = (d.path().join("card"), d.path().join("Tone"));
        std::fs::create_dir_all(&from).unwrap();
        let mut files = vec![];
        for i in 0..3u32 {
            files.push(from.join(format!("{i}.jpg")));
            image::RgbImage::new(40 + i, 30)
                .save(&files[i as usize])
                .unwrap();
        }
        let mut c = Catalog::open(&d.path().join("l.db")).unwrap();
        let go = AtomicBool::new(false);
        let add = |c: &mut Catalog, i: usize, t: &str| {
            let to = Placement::CopyTo(root.clone());
            let r = c.import(&files[i..=i], t, &to, &go, |_, _| {}).unwrap();
            assert_eq!(r.added.len(), 1);
        };
        let empty = |name: &str| Project {
            name: name.into(),
            ..Default::default()
        };
        c.create_project(&empty("Japan")).unwrap();
        c.create_project(&empty("Later")).unwrap();
        assert!(c.create_project(&empty("Japan")).is_err());
        assert_eq!(c.projects().unwrap()[0].name, "Later");
        add(&mut c, 0, "Japan");
        assert!(root.join("Japan/Raw/0.jpg").exists());
        // After a new name, more photos still go to the same folder. A new "Japan" gets another one.
        c.rename_project("Japan", "Asia").unwrap();
        add(&mut c, 1, "Asia");
        assert!(root.join("Japan/Raw/1.jpg").exists());
        add(&mut c, 2, "Japan");
        assert!(root.join("Japan 2/Raw/2.jpg").exists());
        assert_eq!(c.count_known(&files).unwrap(), 3);
        c.remove_project("Asia").unwrap();
        assert_eq!(
            (c.photos().unwrap().len(), c.count_known(&files).unwrap()),
            (1, 1)
        );
        assert!(root.join("Japan/Raw/0.jpg").exists() && files[0].exists());
    }
}
