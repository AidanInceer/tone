//! The photos folder: one folder on disk that holds all projects. Each folder in it is a project.
use crate::{links::start_of, moves::disk, *};

/// What a folder in a project is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    /// Photos from the camera.
    Start,
    /// Finished photos.
    End,
    Other,
}
/// Reads it from the name of the folder.
pub fn role(name: &str) -> Role {
    match name.trim().to_lowercase().as_str() {
        "raw" | "raws" | "raw photos" | "raw files" | "originals" => Role::Start,
        "edit" | "edits" | "edited" | "final" | "finals" | "finished" => Role::End,
        _ => Role::Other,
    }
}
/// The folders that a new project gets.
const BASICS: [(&str, Role); 2] = [("Raw", Role::Start), ("Edits", Role::End)];
/// Makes one folder, and says what to do if the system does not allow it.
pub(crate) fn make_dir(d: &Path) -> Result<()> {
    std::fs::create_dir(d).map_err(|e| {
        if e.kind() != std::io::ErrorKind::PermissionDenied {
            return anyhow::Error::from(e).context(format!("Cannot make {}", d.display()));
        }
        let more = if cfg!(windows) {
            " If Controlled folder access is on in Windows Security, allow Tone there."
        } else {
            ""
        };
        let at = d.parent().unwrap_or(d).display();
        anyhow::anyhow!("Your computer does not let Tone make folders in {at}.{more}")
    })
}
/// Folders that hold no photos of the user, such as the previews of Lightroom.
pub(crate) fn skipped(d: &Path) -> bool {
    let n = file_name(d).to_lowercase();
    n.starts_with(['.', '$']) || n.ends_with(".lrdata") || n.ends_with(".lrcat-data")
}
fn folders_in(d: &Path) -> Result<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d)
        .with_context(|| format!("Cannot open {}", d.display()))?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|p| !skipped(p))
        .collect();
    v.sort();
    Ok(v)
}

impl Catalog {
    /// The photos folder, if the user chose one.
    pub fn home(&self) -> Result<Option<PathBuf>> {
        let v = self.setting("home")?.filter(|v| !v.is_empty());
        Ok(v.map(PathBuf::from))
    }
    /// Sets the photos folder. `follow_home` then makes the projects.
    pub fn set_home(&self, folder: &Path) -> Result<()> {
        folders_in(folder)?;
        let folder = &*moves::clean(folder);
        let a = start_of(folder).to_lowercase();
        for l in self.links()? {
            let b = start_of(&l.folder).to_lowercase();
            anyhow::ensure!(
                a == b || !a.starts_with(&b),
                "\"{}\" already follows a folder around this one. Unlink it first.",
                l.trip
            );
        }
        self.set_setting("home.skip", "")?;
        self.set_setting("home", &folder.to_string_lossy())
    }
    /// The folder in a project that new photos from a camera go to, or the project folder itself.
    fn start_in(dir: PathBuf) -> PathBuf {
        let all = folders_in(&dir).unwrap_or_default();
        let raw = all.into_iter().find(|d| role(&file_name(d)) == Role::Start);
        raw.unwrap_or(dir)
    }
    /// Where imported photos of a project will go. Makes nothing.
    pub fn import_folder(&self, root: &Path, trip: &str) -> Result<PathBuf> {
        let dir = self.project_folder(root, trip)?;
        Ok(if dir.exists() {
            Self::start_in(dir)
        } else {
            dir.join(BASICS[0].0)
        })
    }
    /// The same, and makes the folders of a new project.
    pub(crate) fn make_import_folder(&self, root: &Path, trip: &str) -> Result<PathBuf> {
        let dir = self.project_folder(root, trip)?;
        if !dir.exists() {
            self.make_project_folder(&dir)?;
            self.add_link(&dir, trip)?;
        }
        Ok(Self::start_in(dir))
    }
    /// Makes the folder for a new project, with Raw and Edits in it.
    pub fn make_project_folder(&self, dir: &Path) -> Result<()> {
        if let Some(up) = dir.parent()
            && !up.exists()
        {
            std::fs::create_dir_all(up).with_context(|| format!("Cannot make {}", up.display()))?;
        }
        make_dir(dir)?;
        self.add_basics(dir).map(|_| ()).inspect_err(|_| {
            // Only goes if it is empty.
            let _ = std::fs::remove_dir(dir);
        })
    }
    /// Makes a folder for finished photos, if it is not there.
    pub fn make_edits(&self, folder: &Path) -> Result<()> {
        if folder.is_dir() {
            return Ok(());
        }
        make_dir(folder)
    }
    /// Makes Raw and Edits in a project folder if it has no folder of that kind. Returns the new ones.
    pub fn add_basics(&self, dir: &Path) -> Result<Vec<PathBuf>> {
        let have: Vec<Role> = folders_in(dir)?
            .iter()
            .map(|d| role(&file_name(d)))
            .collect();
        let mut made = vec![];
        for (name, r) in BASICS {
            if !have.contains(&r) {
                make_dir(&dir.join(name))?;
                made.push(dir.join(name));
            }
        }
        Ok(made)
    }
    /// The icons that the user chose for folders.
    pub fn folder_marks(&self) -> Result<std::collections::HashMap<PathBuf, String>> {
        let mut q = self.db.prepare("SELECT path, mark FROM folder_mark")?;
        let r = q.query_map([], |r| {
            Ok((PathBuf::from(r.get::<_, String>(0)?), r.get(1)?))
        })?;
        Ok(r.collect::<rusqlite::Result<_>>()?)
    }
    /// Sets the icon of a folder. An empty name gives back the usual icon.
    pub fn set_folder_mark(&self, folder: &Path, mark: &str) -> Result<()> {
        let f = folder.to_string_lossy();
        if mark.is_empty() {
            self.db
                .execute("DELETE FROM folder_mark WHERE path = ?", [f])?;
        } else {
            // The colour is not used any more.
            let sql = "INSERT OR REPLACE INTO folder_mark VALUES(?, ?, 0)";
            self.db.execute(sql, params![f, mark])?;
        }
        Ok(())
    }
    /// The projects stay, each as a linked folder.
    pub fn leave_home(&self) -> Result<()> {
        self.set_setting("home", "")
    }
    fn left_out(&self) -> Result<Vec<PathBuf>> {
        let v = self.setting("home.skip")?.unwrap_or_default();
        Ok(v.lines().map(PathBuf::from).collect())
    }
    /// The user took this project out. Without this, the next check would bring it back.
    pub(crate) fn leave_out(&self, folder: &Path, out: bool) -> Result<()> {
        let Some(home) = self.home()? else {
            return Ok(());
        };
        let mut v = self.left_out()?;
        v.retain(|f| f != folder);
        if out && folder.parent() == Some(&*home) {
            v.push(folder.into());
        }
        let v: Vec<_> = v.iter().map(|f| f.to_string_lossy()).collect();
        self.set_setting("home.skip", &v.join("\n"))
    }
    /// Follows a new folder in the photos folder. The project gets its name, with a number if that is in use.
    pub fn add_home_folder(&mut self, folder: &Path) -> Result<String> {
        let base = file_name(folder);
        let sql = "SELECT EXISTS(SELECT 1 FROM photo WHERE trip = ?1 AND substr(path, 1, ?2) <> ?3 UNION ALL SELECT 1 FROM link WHERE trip = ?1)";
        let start = start_of(folder);
        let n = start.chars().count() as i64;
        let mut name = base.clone();
        for i in 2.. {
            if !self
                .db
                .query_row(sql, params![name, n, start], |r| r.get::<_, bool>(0))?
            {
                break;
            }
            name = format!("{base} {i}");
        }
        self.add_link(folder, &name)?;
        // Photos from here that were in another project.
        self.db.execute(
            "UPDATE photo SET trip = ?1 WHERE trip <> ?1 AND substr(path, 1, ?2) = ?3",
            params![name, n, start],
        )?;
        Ok(name)
    }
    /// Brings the list of projects in line with the folders in the photos folder.
    pub fn follow_home(&mut self) -> Result<()> {
        let Some(home) = self.home()?.filter(|h| h.is_dir()) else {
            return Ok(());
        };
        let _disk = disk();
        let now = folders_in(&home)?;
        // Links from before: the photos folder itself, or a folder deeper in it.
        for l in self.links()? {
            let Ok(rest) = l.folder.strip_prefix(&home) else {
                continue;
            };
            let mut parts = rest.components();
            match (parts.next(), parts.next()) {
                (None, _) => {
                    self.db
                        .execute("DELETE FROM link WHERE trip = ?", [&l.trip])?;
                }
                (Some(first), Some(_)) => {
                    let whole = home.join(first);
                    let taken = self.links()?.iter().any(|x| x.folder == whole);
                    let (a, b) = (l.folder.to_string_lossy(), whole.to_string_lossy());
                    if taken {
                        self.db.execute("DELETE FROM link WHERE folder = ?", [a])?;
                        let start = start_of(&l.folder);
                        self.db.execute(
                            "UPDATE photo SET trip = (SELECT trip FROM link WHERE folder = ?1) WHERE substr(path, 1, ?2) = ?3",
                            params![b, start.chars().count() as i64, start],
                        )?;
                    } else {
                        self.db
                            .execute("UPDATE link SET folder = ?2 WHERE folder = ?1", [a, b])?;
                    }
                }
                _ => {}
            }
        }
        let skip = self.left_out()?;
        let links = self.links()?;
        let mut fresh: Vec<PathBuf> = now
            .into_iter()
            .filter(|d| !skip.contains(d) && !links.iter().any(|l| l.folder == *d))
            .collect();
        // A folder that is gone while a new one has the same photos: it got another name.
        for l in links {
            if l.folder.parent() != Some(&*home) || l.folder.is_dir() || fresh.is_empty() {
                continue;
            }
            let start = start_of(&l.folder);
            let known: Vec<(String, i64)> = {
                let sql = "SELECT path, size FROM photo WHERE substr(path, 1, ?1) = ?2 AND missing = 0 ORDER BY id LIMIT 40";
                let mut q = self.db.prepare(sql)?;
                let n = start.chars().count() as i64;
                let r = q.query_map(params![n, start], |r| Ok((r.get(0)?, r.get(1)?)))?;
                r.collect::<rusqlite::Result<_>>()?
            };
            let has = |d: &PathBuf| {
                let there = known.iter().filter(|(p, size)| {
                    let f = p.get(start.len()..).map(|r| d.join(r));
                    f.and_then(|f| std::fs::metadata(f).ok())
                        .is_some_and(|m| m.len() as i64 == *size)
                });
                // A few photos can have changed as well.
                !known.is_empty() && there.count() * 2 > known.len()
            };
            let Some(i) = fresh.iter().position(has) else {
                continue;
            };
            let new = fresh.remove(i);
            self.repoint(&l.folder, &new)?;
            if l.trip == file_name(&l.folder) {
                // If another project has this name, the old one stays.
                let _ = self.rename_project(&l.trip, &file_name(&new));
            }
        }
        for d in fresh {
            self.add_home_folder(&d)?;
        }
        Ok(())
    }
    /// Takes out projects whose folders are gone from the photos folder. Photos with edits stay, as missing.
    /// Runs after all folders were checked, because their photos can be in another folder now.
    pub fn drop_gone(&mut self) -> Result<usize> {
        let Some(home) = self.home()?.filter(|h| h.is_dir()) else {
            return Ok(0);
        };
        let _disk = disk();
        let mut removed = 0;
        for l in self.links()? {
            if l.folder.parent() != Some(&*home) || l.folder.is_dir() {
                continue;
            }
            let start = start_of(&l.folder);
            let n = start.chars().count() as i64;
            let t = self.db.transaction()?;
            removed += t.execute(
                "DELETE FROM photo WHERE substr(path, 1, ?1) = ?2 AND NOT edited AND history IS NULL AND rating = 0 AND flag = 0 AND label = 0",
                params![n, start],
            )?;
            let left = t.execute(
                "UPDATE photo SET missing = 1 WHERE substr(path, 1, ?1) = ?2",
                params![n, start],
            )?;
            if left == 0 {
                t.execute(
                    "DELETE FROM link WHERE folder = ?",
                    [l.folder.to_string_lossy()],
                )?;
                t.execute(
                    "DELETE FROM project WHERE name = ?1 AND NOT EXISTS(SELECT 1 FROM photo WHERE trip = ?1)",
                    [&l.trip],
                )?;
            }
            t.commit()?;
        }
        Ok(removed)
    }
}
