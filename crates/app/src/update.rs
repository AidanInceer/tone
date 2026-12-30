//! Picks up a new build of the app. `tools/update.ps1` puts it at the same path, so shortcuts and
//! taskbar pins keep working. A running copy sees the new file and offers to start it.
use crate::app::*;
use eframe::egui::{Context, ViewportCommand};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

type Stamp = (SystemTime, u64);
fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}
pub struct Update {
    exe: Option<PathBuf>,
    /// Identifies this build. The library is backed up when it changes.
    pub build: String,
    ready: Arc<AtomicBool>,
}
impl Update {
    pub fn watch(ctx: Context) -> Self {
        let exe = std::env::current_exe().ok();
        let first = exe.as_deref().and_then(stamp);
        let ready = Arc::new(AtomicBool::new(false));
        if let (Some(exe), Some(first)) = (exe.clone(), first) {
            remove_old(&exe);
            let ready = ready.clone();
            std::thread::spawn(move || {
                watch(&exe, first, Duration::from_secs(4), || {
                    ready.store(true, Ordering::Relaxed);
                    ctx.request_repaint();
                })
            });
        }
        let build = first.map_or(String::new(), |(t, n)| {
            format!(
                "{}-{n}",
                t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
            )
        });
        Self { exe, build, ready }
    }
    pub fn ready(&self) -> bool {
        self.ready.load(Ordering::Relaxed)
    }
}
/// Waits until the file is a different one, and has stopped changing.
fn watch(exe: &Path, first: Stamp, every: Duration, found: impl FnOnce()) {
    let mut last = None;
    loop {
        std::thread::sleep(every);
        let now = stamp(exe);
        if now.is_some() && now != Some(first) && now == last {
            return found();
        }
        last = now;
    }
}
/// Copies that the update script moved aside because they were running.
fn remove_old(exe: &Path) {
    let (Some(dir), Some(stem)) = (exe.parent(), exe.file_stem()) else {
        return;
    };
    let start = format!("{}.old-", stem.to_string_lossy());
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().to_string();
        if n.starts_with(&start) && n.ends_with(".exe") {
            // This fails while that copy is still open. The next start tries again.
            let _ = std::fs::remove_file(f.path());
        }
    }
}
/// `Tone.exe --check`: can this build open a library and use the graphics card?
pub fn self_check() -> bool {
    let file = std::env::temp_dir().join(format!("tone-check-{}.db", std::process::id()));
    let ok = photo_catalog::Catalog::open(&file).is_ok_and(|c| c.photos().is_ok())
        && photo_render::Renderer::headless().is_ok();
    for end in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{end}", file.display()));
    }
    ok
}

impl App {
    /// Starts the new build and closes this one. The new one opens at the same place.
    pub fn relaunch(&mut self) {
        if self.work.long_job.is_some() {
            return self.say("Wait for the import or export to finish");
        }
        self.save("Edit");
        let place = match (self.mode, self.cur, &self.source) {
            (Mode::Edit, Some(id), _) => format!("photo {id}"),
            (_, _, Source::Project(t) | Source::Day(t, _) | Source::Folder(t, _)) => {
                format!("trip {t}")
            }
            _ => String::new(),
        };
        let r = self.cat.set_setting("resume", &place);
        self.check(r);
        let Some(exe) = self.update.exe.clone() else {
            return;
        };
        match std::process::Command::new(&exe).spawn() {
            Ok(_) => self.ctx.send_viewport_cmd(ViewportCommand::Close),
            Err(e) => self.say(format!("Cannot start the new version: {e}")),
        }
    }
    /// Goes back to where the app was before a relaunch.
    pub fn resume(&mut self) {
        let Some(place) = self
            .cat
            .setting("resume")
            .ok()
            .flatten()
            .filter(|p| !p.is_empty())
        else {
            return;
        };
        let r = self.cat.set_setting("resume", "");
        self.check(r);
        if let Some(t) = place.strip_prefix("trip ") {
            if self.photos.iter().any(|p| p.trip == t) {
                self.source = Source::Project(t.into());
            }
        } else if let Some(id) = place.strip_prefix("photo ").and_then(|i| i.parse().ok())
            && let Some(p) = self.photo(id)
        {
            self.source = Source::Project(p.trip.clone());
            self.open(id);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sees_a_swapped_file_and_removes_old_copies() {
        let d = std::env::temp_dir().join(format!("tone-update-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (exe, old, other) = (
            d.join("Tone.exe"),
            d.join("Tone.old-1.exe"),
            d.join("Tone.old-notes.txt"),
        );
        std::fs::write(&exe, b"one").unwrap();
        std::fs::write(&other, b"keep").unwrap();
        let first = stamp(&exe).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let e = exe.clone();
        std::thread::spawn(move || {
            watch(&e, first, Duration::from_millis(20), || {
                tx.send(()).unwrap()
            })
        });
        assert!(rx.recv_timeout(Duration::from_millis(150)).is_err());
        std::fs::rename(&exe, &old).unwrap();
        assert!(
            rx.recv_timeout(Duration::from_millis(150)).is_err(),
            "a missing file is not an update"
        );
        std::fs::write(&exe, b"three").unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(3)).is_ok());
        remove_old(&exe);
        assert!(exe.exists() && other.exists() && !old.exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
