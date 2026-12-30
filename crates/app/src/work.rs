//! Background work, so that the window never waits for a file.
use anyhow::Result;
use eframe::egui::Context;
use half::f16;
use photo_catalog::{Catalog, ImportReport, Link, Placement, SyncReport};
use photo_core::EditState;
use photo_decode::{LinearImage, Quality};
use photo_export::Settings;
use photo_fill::Base;
use photo_render::{GpuImage, Renderer, View};
use std::{
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// The preview from the library.
    Small,
    /// A quarter of the pixels of `Half`: enough while the whole photo is on screen.
    Fit,
    Half,
    Full,
}
pub enum Job {
    Photo {
        id: i64,
        path: PathBuf,
        level: Level,
        long: u32,
        fill: u64,
        base: Base,
    },
    /// Measures colour fringes that these edits leave.
    Fringe {
        id: i64,
        path: PathBuf,
        edit: Box<EditState>,
    },
    Thumb {
        /// The key that the answer carries. A version of a photo has a key of its own.
        id: i64,
        photo: i64,
        edit: Option<Box<EditState>>,
        version: u64,
    },
}
pub struct ExportItem {
    pub path: PathBuf,
    pub edit: EditState,
    pub stem: String,
    pub folder: PathBuf,
    /** When the photo was taken. */
    pub taken: String,
}
pub enum Msg {
    Fringe {
        id: i64,
        found: Result<Option<[f32; 2]>>,
    },
    Photo {
        id: i64,
        level: Level,
        fill: u64,
        image: Result<Arc<GpuImage>>,
    },
    Thumb {
        id: i64,
        version: u64,
        size: [usize; 2],
        rgba: Vec<u8>,
    },
    Progress {
        done: usize,
        total: usize,
    },
    /// The report, and how many photos got their earlier edits back.
    Imported(Result<(ImportReport, usize)>),
    FollowProgress {
        trip: String,
        done: usize,
        total: usize,
    },
    /// The list of linked folders changed.
    Linked,
    /// All folders in a linked folder.
    Folders(PathBuf, Vec<PathBuf>),
    /// Photos were moved or copied.
    Sent {
        r: Result<photo_catalog::MoveReport>,
        copy: bool,
        why: Sent,
    },
    /// Something that the user should know.
    Note(String),
    /// Edit files could not be written.
    EditFiles(String),
    /// The result for each linked folder.
    Followed(Vec<(String, Result<SyncReport>)>),
    Exported {
        done: usize,
        failed: Vec<String>,
        /// How many got fewer pixels to stay below the size limit.
        shrunk: usize,
        /// The size limit in megabytes.
        limit: Option<f32>,
        stopped: bool,
        /// Where the files are.
        folders: Vec<PathBuf>,
    },
}
/// Why photos move to other folders.
pub enum Sent {
    /// The user sends them to the folder with this name.
    New(String),
    Undo,
    Redo,
}
/// Enough of a job to answer when it fails completely.
enum JobId {
    Photo(i64, Level, u64),
    Fringe(i64),
    Thumb(i64, u64),
}
fn job_id(j: &Job) -> JobId {
    match j {
        Job::Photo {
            id, level, fill, ..
        } => JobId::Photo(*id, *level, *fill),
        Job::Fringe { id, .. } => JobId::Fringe(*id),
        Job::Thumb { id, version, .. } => JobId::Thumb(*id, *version),
    }
}
impl JobId {
    fn broken(self) -> Msg {
        let e = || anyhow::anyhow!("This file is damaged, or Tone cannot read this type");
        match self {
            Self::Photo(id, level, fill) => Msg::Photo {
                id,
                level,
                fill,
                image: Err(e()),
            },
            Self::Fringe(id) => Msg::Fringe {
                id,
                found: Err(e()),
            },
            Self::Thumb(id, version) => Msg::Thumb {
                id,
                version,
                size: [1, 1],
                rgba: vec![90, 90, 90, 255],
            },
        }
    }
}
pub struct Workers {
    queue: Arc<(Mutex<Vec<Job>>, Condvar)>,
    tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    ctx: Context,
    r: Arc<Renderer>,
    db: PathBuf,
    pub stop: Arc<AtomicBool>,
    pub stop_follow: Arc<AtomicBool>,
    /// Folder of the edit files. The user can change it.
    pub edits: Arc<Mutex<PathBuf>>,
    /// True while edit files are being written.
    writing: Arc<AtomicBool>,
    pub long_job: Option<(&'static str, usize, usize)>,
}
/// Graphics cards keep pictures in blocks of 128 x 128 pixels. At this size, a photo of 3 by 2 fills them without
/// waste, and takes half the memory of one at 400.
pub const THUMB: u32 = 384;

impl Workers {
    pub fn new(ctx: Context, r: Arc<Renderer>, db: PathBuf, edits: PathBuf) -> Self {
        let (tx, rx) = channel();
        let queue = Arc::new((Mutex::new(Vec::<Job>::new()), Condvar::new()));
        for n in 0..4 {
            let (q, tx, ctx, r, db) = (
                queue.clone(),
                tx.clone(),
                ctx.clone(),
                r.clone(),
                db.clone(),
            );
            thread::Builder::new()
                .name(format!("loader {n}"))
                .spawn(move || {
                    let cat = Catalog::open(&db);
                    loop {
                        // Newest first: what is on screen now matters most. Worker 0 keeps free for the open photo.
                        let job = {
                            let mut g = q.0.lock().unwrap();
                            loop {
                                let i = g
                                    .iter()
                                    .rposition(|j| matches!(j, Job::Photo { .. }))
                                    .or(if n > 0 { g.len().checked_sub(1) } else { None });
                                if let Some(i) = i {
                                    break g.remove(i);
                                }
                                g = q.1.wait(g).unwrap();
                            }
                        };
                        let run = |job: Job| match job {
                            Job::Photo {
                                id,
                                path,
                                level,
                                long,
                                fill,
                                base,
                            } => {
                                let c = cat.as_ref().ok();
                                let image = photo(&r, c, id, &path, level, long, &base);
                                let image = image.map(|(i, failed)| {
                                    if let Some(e) = failed {
                                        let _ = tx.send(Msg::Note(format!("{e:#}")));
                                    }
                                    i
                                });
                                Msg::Photo {
                                    id,
                                    level,
                                    fill,
                                    image,
                                }
                            }
                            Job::Fringe { id, path, edit } => Msg::Fringe {
                                id,
                                found: photo_decode::load(&path, Quality::Half).map(|i| {
                                    let src = i.width as f32 / i.height as f32;
                                    photo_lens::measure(&i, &edit.lens_map(src))
                                }),
                            },
                            Job::Thumb {
                                id,
                                photo,
                                edit,
                                version,
                            } => match cat
                                .as_ref()
                                .ok()
                                .and_then(|c| thumb(&r, c, photo, edit.as_deref()).ok())
                            {
                                Some((size, rgba)) => Msg::Thumb {
                                    id,
                                    version,
                                    size,
                                    rgba,
                                },
                                None => Msg::Thumb {
                                    id,
                                    version,
                                    size: [1, 1],
                                    rgba: vec![90, 90, 90, 255],
                                },
                            },
                        };
                        // A damaged file must not stop this worker for all other photos.
                        let what = job_id(&job);
                        let job = std::sync::Mutex::new(Some(job));
                        let run = std::panic::AssertUnwindSafe(|| {
                            run(job.lock().unwrap().take().unwrap())
                        });
                        let m = std::panic::catch_unwind(run).unwrap_or_else(|_| what.broken());
                        if tx.send(m).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                })
                .expect("start a worker");
        }
        Self {
            queue,
            tx,
            rx,
            ctx,
            r,
            db,
            stop: Default::default(),
            stop_follow: Default::default(),
            edits: Arc::new(Mutex::new(edits)),
            writing: Default::default(),
            long_job: None,
        }
    }
    pub fn push(&self, j: Job) {
        let mut g = self.queue.0.lock().unwrap();
        g.push(j);
        drop(g);
        self.queue.1.notify_all();
    }
    /// Drops waiting loads of photos, and returns what they were.
    pub fn drop_photos(&self, gone: impl Fn(i64) -> bool) -> Vec<(i64, Level, u64)> {
        let mut out = vec![];
        self.queue.0.lock().unwrap().retain(|j| match j {
            Job::Photo {
                id, level, fill, ..
            } if gone(*id) => {
                out.push((*id, *level, *fill));
                false
            }
            _ => true,
        });
        out
    }
    /// Drops thumbnails that nobody waits for any more and returns their ids.
    pub fn trim_thumbs(&self, keep: usize) -> Vec<i64> {
        let mut g = self.queue.0.lock().unwrap();
        let mut out = vec![];
        let n = g.iter().filter(|j| matches!(j, Job::Thumb { .. })).count();
        let mut drop_n = n.saturating_sub(keep);
        g.retain(|j| match j {
            Job::Thumb { id, .. } if drop_n > 0 => {
                drop_n -= 1;
                out.push(*id);
                false
            }
            _ => true,
        });
        out
    }
    /// Imports files into one or more projects.
    pub fn import(&mut self, sets: Vec<(String, Vec<PathBuf>)>, place: Placement) {
        let total = sets.iter().map(|s| s.1.len()).sum();
        self.stop.store(false, Ordering::Relaxed);
        self.long_job = Some(("Adding", 0, total));
        let (tx, ctx, db, stop) = (
            self.tx.clone(),
            self.ctx.clone(),
            self.db.clone(),
            self.stop.clone(),
        );
        let edits = self.edits.clone();
        thread::spawn(move || {
            let mut all = ImportReport::default();
            let mut before = 0;
            let r = Catalog::open(&db).and_then(|mut c| {
                for (trip, files) in &sets {
                    let r = c.import(files, trip, &place, &stop, |done, _| {
                        let done = before + done;
                        let _ = tx.send(Msg::Progress { done, total });
                        ctx.request_repaint();
                    })?;
                    before += files.len();
                    all.added.extend(r.added);
                    all.duplicates += r.duplicates;
                    all.failed.extend(r.failed);
                }
                let folder = edits.lock().unwrap().clone();
                let back = c.restore_edits(&folder, &all.added)?.len();
                Ok((all, back))
            });
            let _ = tx.send(Msg::Imported(r));
            ctx.request_repaint();
        });
    }
    /// Writes the edit files of photos that changed, in the background.
    pub fn write_edits(&self) {
        if self.writing.swap(true, Ordering::Relaxed) {
            return;
        }
        let (tx, ctx, db) = (self.tx.clone(), self.ctx.clone(), self.db.clone());
        let (folder, writing) = (self.edits.lock().unwrap().clone(), self.writing.clone());
        thread::spawn(move || {
            let r = Catalog::open(&db).and_then(|mut c| c.write_edit_files(&folder));
            writing.store(false, Ordering::Relaxed);
            if let Err(e) = r {
                let _ = tx.send(Msg::EditFiles(format!("{e:#}")));
                ctx.request_repaint();
            }
        });
    }
    /// Runs work in the background that can send messages and be stopped.
    pub fn run(
        &self,
        f: impl FnOnce(&std::path::Path, &AtomicBool, &dyn Fn(Msg)) + Send + 'static,
    ) {
        let (tx, ctx, db, stop) = (
            self.tx.clone(),
            self.ctx.clone(),
            self.db.clone(),
            self.stop.clone(),
        );
        thread::spawn(move || {
            f(&db, &stop, &|m| {
                let _ = tx.send(m);
                ctx.request_repaint();
            })
        });
    }
    /// Checks the photos folder and the linked folders in the background.
    pub fn follow(&self) {
        self.stop_follow.store(false, Ordering::Relaxed);
        let (tx, ctx, db, stop) = (
            self.tx.clone(),
            self.ctx.clone(),
            self.db.clone(),
            self.stop_follow.clone(),
        );
        let edits = self.edits.clone();
        thread::spawn(move || {
            let mut all = vec![];
            // New folders in the photos folder show up as projects before their photos are read.
            let links = Catalog::open(&db).and_then(|mut c| {
                let before = c.links()?;
                c.follow_home()?;
                let mut now = c.links()?;
                if now != before {
                    let _ = tx.send(Msg::Linked);
                    ctx.request_repaint();
                }
                // Names often start with a date, so this reads the newest first.
                now.reverse();
                Ok(now)
            });
            let links: Vec<Link> = links.unwrap_or_else(|e| {
                all.push(("the main folder".into(), Err(e)));
                vec![]
            });
            for l in links {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let r = Catalog::open(&db).and_then(|mut c| {
                    let r = c.sync(&l, &stop, |done, total| {
                        let trip = l.trip.clone();
                        let _ = tx.send(Msg::FollowProgress { trip, done, total });
                        ctx.request_repaint();
                    })?;
                    let folder = edits.lock().unwrap().clone();
                    c.restore_edits(&folder, &r.added)?;
                    let _ = tx.send(Msg::Folders(l.folder.clone(), r.folders.clone()));
                    Ok(r)
                });
                all.push((l.trip, r));
            }
            if !stop.load(Ordering::Relaxed)
                && let Err(e) = Catalog::open(&db).and_then(|mut c| c.drop_gone())
            {
                all.push(("the main folder".into(), Err(e)));
            }
            let _ = tx.send(Msg::Followed(all));
            ctx.request_repaint();
        });
    }
    pub fn export(&mut self, items: Vec<ExportItem>, set: Settings) {
        self.stop.store(false, Ordering::Relaxed);
        let total = items.len();
        let mut folders: Vec<PathBuf> = items.iter().map(|i| i.folder.clone()).collect();
        folders.sort();
        folders.dedup();
        self.long_job = Some(("Exporting", 0, total));
        let (tx, ctx, r, stop) = (
            self.tx.clone(),
            self.ctx.clone(),
            self.r.clone(),
            self.stop.clone(),
        );
        // Three at a time: they wait for each other at the processor and the graphics card. More would need
        // too much memory at full size, and are not faster.
        let left = Arc::new(Mutex::new((items.into_iter(), 0usize, Vec::new(), 0usize)));
        let set = Arc::new(set);
        thread::spawn(move || {
            thread::scope(|s| {
                for _ in 0..3 {
                    s.spawn(|| {
                        while !stop.load(Ordering::Relaxed) {
                            let Some(i) = left.lock().unwrap().0.next() else {
                                break;
                            };
                            let set = Settings {
                                folder: i.folder,
                                ..(*set).clone()
                            };
                            let res = photo_export::export(&r, &i.path, &i.edit, &set, &i.stem);
                            let mut g = left.lock().unwrap();
                            match res {
                                Ok(o) => {
                                    photo_catalog::exported(&o.path, &i.taken);
                                    g.1 += 1;
                                    g.3 += usize::from(o.shrunk.is_some());
                                }
                                Err(e) => g.2.push(format!("{}: {e:#}", i.stem)),
                            }
                            let done = g.1 + g.2.len();
                            drop(g);
                            let _ = tx.send(Msg::Progress { done, total });
                            ctx.request_repaint();
                        }
                    });
                }
            });
            let mut g = left.lock().unwrap();
            let failed = std::mem::take(&mut g.2);
            let _ = tx.send(Msg::Exported {
                done: g.1,
                shrunk: g.3,
                limit: set
                    .limit
                    .filter(|_| set.format == photo_export::Format::Jpeg),
                stopped: g.1 + failed.len() < total,
                folders,
                failed,
            });
            ctx.request_repaint();
        });
    }
}
fn small(c: &Catalog, id: i64, edge: u32) -> Result<image::RgbImage> {
    let j = c
        .thumb(id)?
        .ok_or_else(|| anyhow::anyhow!("No thumbnail"))?;
    let i = image::load_from_memory_with_format(&j, image::ImageFormat::Jpeg)?;
    Ok(if i.width().max(i.height()) > edge {
        i.thumbnail(edge, edge)
    } else {
        i
    }
    .into_rgb8())
}
fn linear(i: &image::RgbImage) -> LinearImage {
    let t: Vec<f16> = (0..256)
        .map(|v| f16::from_f32(photo_decode::srgb_to_linear(v as f32 / 255.0)))
        .collect();
    LinearImage {
        width: i.width() as usize,
        height: i.height() as usize,
        pixels: i
            .pixels()
            .map(|p| {
                [
                    t[p[0] as usize],
                    t[p[1] as usize],
                    t[p[2] as usize],
                    f16::ONE,
                ]
            })
            .collect(),
        base_curve: None,
    }
}
fn photo(
    r: &Renderer,
    c: Option<&Catalog>,
    id: i64,
    path: &std::path::Path,
    level: Level,
    long: u32,
    base: &Base,
) -> Result<(Arc<GpuImage>, Option<anyhow::Error>)> {
    let (img, failed) = match level {
        // The small picture gets its own quick fill. The two sizes of the real photo share one.
        Level::Small => {
            let c = c.ok_or_else(|| anyhow::anyhow!("The library is closed"))?;
            let mut img = linear(&small(c, id, 2000)?);
            photo_fill::remove_all(&mut img, &path.join("small"), &base.gone, None)?;
            (img, None)
        }
        Level::Half | Level::Fit => base.load(path, Quality::Half)?,
        Level::Full => base.load(path, Quality::Full)?,
    };
    if level == Level::Fit {
        return Ok((Arc::new(r.upload_small(&img, long)), failed));
    }
    Ok((Arc::new(r.upload(&img, long)), failed))
}
/// The stored camera preview with the edits applied. It needs no RAW decoding, so bulk edits show at once.
fn thumb(
    r: &Renderer,
    c: &Catalog,
    id: i64,
    e: Option<&EditState>,
) -> Result<([usize; 2], Vec<u8>)> {
    let i = small(c, id, THUMB)?;
    let Some(e) = e else {
        return Ok((
            [i.width() as usize, i.height() as usize],
            image::DynamicImage::from(i).into_rgba8().into_raw(),
        ));
    };
    let mut i = linear(&i);
    let mut gone = e.effective().removals;
    // A model is not worth its time for so small a picture.
    gone.iter_mut().for_each(|r| r.ai = false);
    photo_fill::remove_all(
        &mut i,
        std::path::Path::new(&format!("thumb {id}")),
        &gone,
        None,
    )?;
    let g = r.upload(&i, 6000);
    let s = r.output_size(&g, e, false, Some(THUMB));
    Ok((
        [s.0 as usize, s.1 as usize],
        r.render_to_bytes(&g, e, &View::default(), s, false)?,
    ))
}
