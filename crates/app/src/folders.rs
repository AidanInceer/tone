//! Folders on disk: the rows below a project, dragging photos to them, and the photos folder.
use crate::{
    app::*,
    dialogs::{Dialog, field, foot, title},
    projects::{Entry, glow, line},
    theme::{Icon, ROUND, bold, icon, pal},
    widgets::*,
    work::{Msg, Sent},
};
use eframe::egui::*;
use photo_catalog::{Catalog, Goal, Role as Kind, role};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

/// Height of a folder row.
const HIGH: f32 = 36.0;
/// From the edge of a row to the middle of the pictures in it.
const MIDDLE: f32 = 35.0;
/// How much further in a subfolder stands.
const STEP: f32 = 24.0;

/// From the start of a row's highlight to the middle of its icon.
const LIT: f32 = 17.0;

/// One folder in a linked project.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub path: PathBuf,
    pub name: String,
    /** 0 for a folder directly in the project. */
    pub depth: usize,
    /** With the photos in its subfolders. */
    pub count: usize,
    pub parent: bool,
    pub role: Kind,
}
/// A folder that photos can go to.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub folder: PathBuf,
    pub trip: String,
    pub name: String,
    /** Its icon in a list. */
    pub mark: String,
}
/// Photos that the user drags.
pub struct Carry {
    ids: Vec<i64>,
    over: Option<Place>,
    /** A closed project or folder below the mouse, and since when. It opens after a moment. */
    wait: Option<(PathBuf, Instant)>,
}
/// What the dialog with one name does.
#[derive(Clone, Debug)]
pub enum FolderJob {
    New(PathBuf),
    Rename(PathBuf),
}
pub enum FolderAct {
    New(PathBuf),
    Rename(PathBuf),
    Delete(PathBuf),
    Show(PathBuf),
    Export(PathBuf),
    Fold(PathBuf),
    Open(Source),
}
pub struct HomeForm {
    folder: PathBuf,
    /** Folder names, and the number of photos. */
    found: Option<(Vec<String>, usize)>,
    news: Option<Receiver<(Vec<String>, usize)>>,
}

/// Where the line goes down that leads to the folders of this depth: below the arrow of the project, or
/// below the icon of the folder around them.
fn trunk(left: f32, depth: usize) -> f32 {
    match depth {
        0 => left + 9.0,
        d => left + MIDDLE + (d - 1) as f32 * STEP,
    }
}
/// A row that a line leads to.
struct Kid {
    /// The middle of the row.
    y: f32,
    /// Where the icon starts.
    icon: f32,
    /// Its arrow stands on the line, which makes room for it.
    arrow: bool,
}
/// One line down from the row above, with a branch to each row that belongs to it. Only the last branch
/// has a round corner, so the line down stays one clean stroke. All parts sit on whole pixels.
fn branches(ui: &Ui, x: f32, from: f32, kids: &[Kid]) {
    const CORNER: f32 = 6.0;
    const GAP: f32 = 9.0;
    /// Room between a branch and its icon.
    const AIR: f32 = 4.0;
    let p = pal(ui);
    let ink = crate::skins::mix(p.head, p.dim, 0.55);
    let q = ui.painter();
    let one = 1.0 / ui.ctx().pixels_per_point();
    let snap = |v: f32| (v / one).floor() * one;
    let x = snap(x);
    let fill = |a: Pos2, b: Pos2| {
        if b.x > a.x && b.y > a.y {
            q.rect_filled(Rect::from_min_max(a, b), 0.0, ink);
        }
    };
    let mut top = snap(from);
    for (i, k) in kids.iter().enumerate() {
        let (y, end) = (snap(k.y), snap(k.icon - AIR));
        if k.arrow {
            fill(pos2(x, top), pos2(x + one, y - GAP));
            top = y + GAP;
        } else if i + 1 < kids.len() {
            fill(pos2(x, top), pos2(x + one, y + one));
            fill(pos2(x + one, y), pos2(end, y + one));
            top = y + one;
        } else {
            fill(pos2(x, top), pos2(x + one, y - CORNER));
            fill(pos2(x + CORNER, y), pos2(end, y + one));
            // The arc runs through the middle of the pixels of both strokes.
            let half = one / 2.0;
            let c = pos2(x + half + CORNER, y + half - CORNER);
            let arc = (0..=10).map(|k| {
                let a = std::f32::consts::FRAC_PI_2 * k as f32 / 10.0;
                c + CORNER * vec2(-a.cos(), a.sin())
            });
            q.add(Shape::line(arc.collect(), Stroke::new(one, ink)));
        }
    }
}
/// True if a file is in this folder or below it. Much faster than `Path::starts_with`, because it runs for
/// each photo in each frame.
pub fn is_in(file: &Path, folder: &Path) -> bool {
    let (a, b) = (
        file.as_os_str().as_encoded_bytes(),
        folder.as_os_str().as_encoded_bytes(),
    );
    a.len() > b.len() && a.starts_with(b) && std::path::is_separator(a[b.len()] as char)
}
/// The folders below `root` as a tree, in the order that a list shows them.
pub fn tree<'a>(
    root: &Path,
    known: &BTreeSet<PathBuf>,
    photos: impl Iterator<Item = &'a Path>,
) -> Vec<Node> {
    let mut own: BTreeMap<&Path, usize> = BTreeMap::new();
    for d in photos.filter_map(Path::parent) {
        *own.entry(d).or_default() += 1;
    }
    let mut all: BTreeMap<PathBuf, usize> = known
        .iter()
        .filter(|d| is_in(d, root))
        .map(|d| (d.clone(), 0))
        .collect();
    for (d, n) in own {
        for up in d.ancestors().take_while(|u| is_in(u, root)) {
            *all.entry(up.into()).or_default() += n;
        }
    }
    let mut v: Vec<Node> = all
        .into_iter()
        .filter_map(|(path, count)| {
            let rest = path.strip_prefix(root).ok()?;
            let name = path.file_name()?.to_string_lossy().to_string();
            Some(Node {
                role: role(&name),
                name,
                depth: rest.components().count() - 1,
                count,
                parent: false,
                path,
            })
        })
        .collect();
    // Where a project starts comes first, then the finished photos, then the rest by name.
    let key = |n: &Node| -> Vec<(Kind, String)> {
        let rest = n.path.strip_prefix(root).unwrap_or(&n.path);
        let part = |c: std::path::Component| {
            let n = c.as_os_str().to_string_lossy().to_lowercase();
            (role(&n), n)
        };
        rest.components().map(part).collect()
    };
    v.sort_by_cached_key(key);
    for i in 1..v.len() {
        v[i - 1].parent = v[i].depth > v[i - 1].depth;
    }
    v
}

impl App {
    pub fn home(&self) -> Option<PathBuf> {
        self.follow.home.clone()
    }
    /// True for a project that is a folder in the photos folder.
    pub fn at_home(&self, e: &Entry) -> bool {
        let up = e.link.as_ref().and_then(|l| l.parent());
        up.is_some() && up == self.follow.home.as_deref()
    }
    /// Where photos go when they come to this project.
    pub fn place_of(&self, e: &Entry) -> Option<Place> {
        let name = e.look.name.clone();
        let folder = match &e.link {
            Some(l) => l.clone(),
            None => {
                let saved = self.cat.setting("import.folder").ok().flatten();
                let root = saved.map_or_else(crate::add::tone_folder, PathBuf::from);
                self.cat.project_folder(&root, &name).ok()?
            }
        };
        Some(Place {
            folder,
            trip: name.clone(),
            name,
            mark: e.mark.clone(),
        })
    }

    /* the rows */
    /// The folders of a project, with lines that show what belongs to what.
    pub fn folder_rows(&mut self, ui: &mut Ui, e: &Entry, top: Rect, act: &mut Option<FolderAct>) {
        let trip = &e.look.name;
        // Depth of a closed folder. Everything deeper stays hidden.
        let mut shut = usize::MAX;
        // The rows that show: depth, middle, and true for a row with an arrow.
        let mut rows: Vec<(usize, f32, bool, f32)> = vec![];
        for n in &e.tree {
            if n.depth > shut {
                continue;
            }
            shut = usize::MAX;
            let s = Source::Folder(trip.clone(), n.path.clone());
            let inside = matches!(&self.source, Source::Folder(_, f) if is_in(f, &n.path));
            let open = self.unfolded.contains(&n.path) || inside;
            if n.parent && !open {
                shut = n.depth;
            }
            let on = self.source == s;
            let mark = self.folder_mark(&n.path, &n.name);
            let (r, resp) = self.tree_row(ui, n.depth, &n.name, (n.count, &mark), on);
            let half = crate::marks::half_width(&mark);
            let middle = r.left() + MIDDLE + n.depth as f32 * STEP;
            // The branch stops before the icon, or before the highlight if that shows.
            let icon = if on || resp.hovered() {
                middle - LIT + 3.0
            } else {
                middle - half
            };
            rows.push((n.depth, r.center().y, n.parent, icon));
            let resp = match n.role {
                Kind::Start => resp.hint("The start: photos from the camera"),
                Kind::End => resp.hint("The end: finished photos"),
                Kind::Other => resp,
            };
            if n.parent && self.arrow(ui, r, n.depth, open, &n.name) {
                *act = Some(FolderAct::Fold(n.path.clone()));
            } else if resp.clicked() {
                *act = Some(FolderAct::Open(s));
            }
            let place = Place {
                folder: n.path.clone(),
                trip: trip.clone(),
                name: n.name.clone(),
                mark: String::new(),
            };
            let closed = (n.parent && !open).then(|| n.path.clone());
            self.drop_row(ui, r, closed, || Some(place));
            resp.context_menu(|ui| self.folder_menu(ui, n, act));
        }
        let kid = |x: &(usize, f32, bool, f32)| Kid {
            y: x.1,
            icon: x.3,
            arrow: x.2,
        };
        for (i, row) in rows.iter().enumerate() {
            // Each folder draws the line to the folders in it.
            let below = rows[i + 1..].iter().take_while(|x| x.0 > row.0);
            let kids: Vec<_> = below.filter(|x| x.0 == row.0 + 1).map(kid).collect();
            branches(ui, trunk(top.left(), row.0 + 1), row.1 + HIGH / 2.0, &kids);
        }
        let first: Vec<_> = rows.iter().filter(|x| x.0 == 0).map(kid).collect();
        branches(ui, trunk(top.left(), 0), top.bottom(), &first);
    }
    /// The icon of a folder: what the user chose, or the usual one for its name.
    fn folder_mark(&self, f: &Path, name: &str) -> String {
        let own = self.follow.marks.get(f).cloned();
        own.unwrap_or_else(|| crate::marks::usual(name).into())
    }
    /// The folder that holds the folders of new projects.
    pub fn projects_root(&self) -> PathBuf {
        let saved = || self.cat.setting("import.folder").ok().flatten();
        self.home()
            .filter(|h| h.is_dir())
            .or_else(|| saved().map(PathBuf::from))
            .unwrap_or_else(crate::add::tone_folder)
    }
    /// Where the finished version of a photo goes: the Edits folder next to it, or the one of its project.
    /// The folder may not be there yet.
    pub fn edits_for(&self, id: i64) -> Option<PathBuf> {
        let p = self.photo(id)?;
        let e = self.project(&p.trip)?;
        let root = match &e.link {
            Some(l) => l.clone(),
            None => self.place_of(e)?.folder,
        };
        let ends = || e.tree.iter().filter(|n| n.role == Kind::End);
        let mut at = p.path.parent();
        while let Some(d) = at.filter(|d| *d == root || is_in(d, &root)) {
            // The photo is a finished one itself, or a folder for them is beside it.
            let hit = ends().find(|n| n.path == d || n.path.parent() == Some(d));
            if let Some(n) = hit {
                return Some(n.path.clone());
            }
            at = d.parent();
        }
        Some(root.join("Edits"))
    }
    /// The folders that these photos go to, each with true if it is there already.
    pub fn edits_folders(&self, ids: &[i64]) -> Vec<(PathBuf, bool)> {
        let all: BTreeSet<PathBuf> = ids.iter().filter_map(|i| self.edits_for(*i)).collect();
        all.into_iter().map(|f| (f.clone(), f.is_dir())).collect()
    }
    /// Makes the folders for finished photos that are not there yet. Returns false if one cannot be made.
    pub fn make_edits(&mut self, ids: &[i64]) -> bool {
        let trips: BTreeSet<String> = ids
            .iter()
            .filter_map(|i| Some(self.photo(*i)?.trip.clone()))
            .collect();
        for t in trips {
            if self.folder_of(&t).is_none() {
                return false;
            }
        }
        for (f, there) in self.edits_folders(ids) {
            let r = self.cat.make_edits(&f);
            if self.check(r).is_none() {
                return false;
            }
            if !there {
                self.learn(&f);
            }
        }
        true
    }
    /// The folder of a project on disk. A project without one gets it now.
    fn folder_of(&mut self, trip: &str) -> Option<PathBuf> {
        let e = self.project(trip)?;
        if let Some(l) = &e.link {
            return Some(l.clone());
        }
        let f = self.place_of(e)?.folder;
        let r = std::fs::create_dir_all(&f).map_err(anyhow::Error::from);
        let r = r.and_then(|_| self.cat.link_own_folder(&f, trip));
        self.check(r)?;
        let r = self.reload();
        self.check(r);
        Some(f)
    }
    /// The plus on a project: asks for the name of a new folder in it.
    pub fn add_folder_to(&mut self, trip: &str) {
        if let Some(f) = self.folder_of(trip) {
            self.folder_act(Some(FolderAct::New(f)));
        }
    }
    /// Makes Raw and Edits in a project that does not have them.
    pub fn add_basics(&mut self, trip: &str) {
        let Some(f) = self.folder_of(trip) else {
            return;
        };
        let r = self.cat.add_basics(&f);
        if let Some(made) = self.check(r) {
            for d in &made {
                self.learn(d);
            }
            self.shown_projects.insert(trip.into());
            let r = self.arrange();
            self.check(r);
            let names: Vec<_> = made
                .iter()
                .filter_map(|d| Some(d.file_name()?.to_string_lossy()))
                .collect();
            self.say(format!("Made {} in {trip}", names.join(" and ")));
        }
    }
    fn tree_row(
        &mut self,
        ui: &mut Ui,
        depth: usize,
        name: &str,
        (count, mark): (usize, &str),
        on: bool,
    ) -> (Rect, Response) {
        let p = pal(ui);
        let (r, s) = ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::click());
        s.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
        let fill = if on {
            ui.visuals().widgets.active.weak_bg_fill
        } else {
            ui.style().interact(&s).weak_bg_fill
        };
        // The icons stand below the middle of the project's picture, and the names below its name.
        let x = r.left() + MIDDLE + depth as f32 * STEP;
        // The highlight starts after the lines, so that they never run over it.
        let lit = r.with_min_x(x - LIT);
        ui.painter().rect_filled(lit, ROUND, fill);
        let y = r.center().y;
        let f = FontId::proportional(12.5);
        let at = pos2(r.right() - 8.0, y);
        let c = ui.painter().text(at, Align2::RIGHT_CENTER, count, f, p.dim);
        let end = c.left() - 8.0;
        let left = x + 27.0;
        let b = Rect::from_center_size(pos2(x, y), Vec2::splat(24.0));
        let ink = if on || s.hovered() { p.ink } else { p.dim };
        crate::marks::outline(ui, b, mark, ink);
        let f = FontId::proportional(13.0);
        let g = ui.painter().layout_no_wrap(name.into(), f.clone(), p.ink);
        line(ui, pos2(left, y), name, f, p.ink, end - left);
        let s = if g.size().x > end - left {
            s.hint(name)
        } else {
            s
        };
        (r, s)
    }
    /// The small arrow in front of a row that has more rows below it.
    fn arrow(&self, ui: &Ui, r: Rect, depth: usize, open: bool, name: &str) -> bool {
        let p = pal(ui);
        let c = pos2(trunk(r.left(), depth), r.center().y);
        let b = Rect::from_center_size(c, vec2(18.0, HIGH));
        let s = ui.interact(
            b,
            ui.scope_id().with(("arrow", r.top() as i32)),
            Sense::click(),
        );
        let word = if open { "Hide" } else { "Show" };
        let tip = format!("{word} what is in {name}");
        s.widget_info(|| WidgetInfo::labeled(Role::Button, true, &tip));
        let i = if open {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        if s.hovered() {
            glow(ui, c, 16.0);
        }
        let q = Rect::from_center_size(c, Vec2::splat(12.0));
        icon(ui.painter(), q, i, if s.hovered() { p.ink } else { p.dim });
        s.clicked()
    }
    fn folder_menu(&self, ui: &mut Ui, n: &Node, act: &mut Option<FolderAct>) {
        ui.set_min_width(200.0);
        let mut hit = |ui: &mut Ui, on: bool, t: &str, a: FolderAct| {
            if ui.add_enabled(on, Button::new(t)).clicked() {
                *act = Some(a);
                ui.close();
            }
        };
        let f = || n.path.clone();
        hit(ui, true, "New folder in it", FolderAct::New(f()));
        hit(ui, true, "Edit name and icon", FolderAct::Rename(f()));
        let some = !self.sel.is_empty();
        let t = "Export the selected photos here";
        hit(ui, some, t, FolderAct::Export(f()));
        hit(ui, true, crate::system::SHOW_FOLDER, FolderAct::Show(f()));
        let empty = n.count == 0 && !n.parent;
        ui.separator();
        hit(ui, empty, "Delete empty folder", FolderAct::Delete(f()));
    }
    pub fn folder_options(&mut self, ui: &mut Ui, trip: &str, f: &Path) {
        let node = self
            .project(trip)
            .and_then(|e| e.tree.iter().find(|n| n.path == *f))
            .cloned();
        let Some(n) = node else { return };
        let mut act = None;
        let s = crate::bar::square(ui, Icon::More, "Folder options");
        Popup::menu(&s).show(|ui| self.folder_menu(ui, &n, &mut act));
        self.folder_act(act);
    }
    pub fn folder_act(&mut self, act: Option<FolderAct>) {
        let mark = match &act {
            Some(FolderAct::Rename(f)) => self.follow.marks.get(f).cloned().unwrap_or_default(),
            _ => Default::default(),
        };
        let ask = |job: FolderJob, text: String| Some(Dialog::Folder { job, text, mark });
        match act {
            None => {}
            Some(FolderAct::Open(s)) => {
                self.source = s;
                self.sel.clear();
                self.scroll_to = self.list().first().copied();
            }
            Some(FolderAct::Fold(f)) => {
                if self.unfolded.remove(&f) {
                    // A row that nobody can see must not stay the choice.
                    if let Source::Folder(t, x) = &self.source
                        && is_in(x, &f)
                    {
                        self.source = Source::Folder(t.clone(), f);
                        self.sel.clear();
                    }
                    return;
                }
                match &self.source {
                    Source::Folder(t, x) if is_in(x, &f) => {
                        self.source = Source::Folder(t.clone(), f);
                        self.sel.clear();
                    }
                    _ => {
                        self.unfolded.insert(f);
                    }
                }
            }
            Some(FolderAct::New(f)) => self.dialog = ask(FolderJob::New(f), String::new()),
            Some(FolderAct::Rename(f)) => {
                let n = f.file_name().unwrap_or_default().to_string_lossy().into();
                self.dialog = ask(FolderJob::Rename(f), n);
            }
            Some(FolderAct::Show(f)) => {
                if let Err(e) = crate::system::open_folder(&f) {
                    self.say(format!("Cannot open the folder: {e}"));
                }
            }
            Some(FolderAct::Export(f)) => {
                Dialog::export(self);
                if let Some(Dialog::Export {
                    folder, elsewhere, ..
                }) = &mut self.dialog
                {
                    *elsewhere = true;
                    *folder = f.to_string_lossy().into();
                }
            }
            Some(FolderAct::Delete(f)) => {
                let r = self.cat.remove_empty_folder(&f);
                if self.check(r).is_some() {
                    for v in self.follow.folders.values_mut() {
                        v.remove(&f);
                    }
                    if let Source::Folder(t, x) = &self.source
                        && *x == f
                    {
                        self.source = Source::Project(t.clone());
                    }
                    self.say("Deleted the empty folder");
                    let r = self.reload();
                    self.check(r);
                }
            }
        }
    }
    /// Remembers a folder that Tone just made, so that it shows before the next check.
    fn learn(&mut self, f: &Path) {
        let root = self
            .follow
            .links
            .iter()
            .find(|l| is_in(f, &l.folder))
            .map(|l| l.folder.clone());
        if let Some(r) = root {
            self.follow.folders.entry(r).or_default().insert(f.into());
        }
    }
    /// The name of a folder on disk changes. All lists follow.
    pub fn rename_folder(&mut self, old: &Path, name: &str) -> Option<PathBuf> {
        let r = self.cat.rename_folder(old, name);
        let new = self.check(r)?;
        let fix = |p: &PathBuf| match p.strip_prefix(old) {
            Ok(r) if r.as_os_str().is_empty() => new.clone(),
            Ok(r) => new.join(r),
            Err(_) => p.clone(),
        };
        let all = std::mem::take(&mut self.follow.folders);
        self.follow.folders = all
            .iter()
            .map(|(k, v)| (fix(k), v.iter().map(fix).collect()))
            .collect();
        self.unfolded = self.unfolded.iter().map(fix).collect();
        if let Source::Folder(_, f) = &mut self.source {
            *f = fix(f);
        }
        self.edits_due = true;
        Some(new)
    }
    pub fn folder_dialog(
        &mut self,
        ui: &mut Ui,
        job: &FolderJob,
        text: &mut String,
        mark: &mut String,
    ) -> bool {
        let (t, ok, at) = match job {
            FolderJob::New(f) => ("New folder", "Create folder", f),
            FolderJob::Rename(f) => ("Edit folder", "Save", f),
        };
        title(ui, t);
        let old = at.file_name().unwrap_or_default().to_string_lossy();
        let what = match job {
            FolderJob::New(_) => format!("Tone makes it on disk, in {}", at.display()),
            FolderJob::Rename(_) if old != text.trim() => {
                "The folder on disk gets this name too.".into()
            }
            _ => String::new(),
        };
        let mut enter = false;
        field(ui, "Name", |ui| {
            let t = TextEdit::singleline(text).hint_text("For example Edits");
            let r = ui.add(t.desired_width(f32::INFINITY).char_limit(100));
            if ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if !what.is_empty() {
                ui.label(RichText::new(what).weak().size(11.5));
            }
        });
        field(ui, "Icon", |ui| {
            crate::marks::folder_picker(ui, mark, crate::marks::usual(text));
        });
        let good = !text.trim().is_empty();
        let (ok, no) = foot(ui, ok, good);
        if !((ok || enter) && good) {
            return !no;
        }
        match job {
            FolderJob::New(f) => {
                let r = self.cat.create_folder(f, text);
                let Some(d) = self.check(r) else { return true };
                self.learn(&d);
                let r = self.cat.set_folder_mark(&d, mark);
                self.check(r);
                // Show the new row.
                if let Some(l) = self.follow.links.iter().find(|l| is_in(&d, &l.folder)) {
                    self.folded.remove(&l.trip);
                    self.shown_projects.insert(l.trip.clone());
                }
                self.unfolded.insert(f.clone());
            }
            FolderJob::Rename(f) => {
                let Some(d) = self.rename_folder(f, text) else {
                    return true;
                };
                let r = self.cat.set_folder_mark(&d, mark);
                self.check(r);
            }
        }
        let r = self.reload();
        self.check(r);
        false
    }

    /* dragging */
    pub fn start_carry(&mut self, ids: Vec<i64>) {
        if ids.is_empty() || self.mode != Mode::Library {
            return;
        }
        // The folders must be on screen.
        if !self.left {
            self.toggle_left();
        }
        self.carry = Some(Carry {
            ids,
            over: None,
            wait: None,
        });
    }
    /// Lets photos fall on this row. `closed` names what opens when the mouse waits here.
    pub fn drop_row(
        &mut self,
        ui: &Ui,
        r: Rect,
        closed: Option<PathBuf>,
        place: impl FnOnce() -> Option<Place>,
    ) {
        if self.carry.is_none() || !ui.rect_contains_pointer(r) {
            return;
        }
        let p = pal(ui);
        let place = place();
        ui.painter()
            .rect_stroke(r, ROUND, Stroke::new(1.5, p.accent), StrokeKind::Inside);
        let Some(c) = &mut self.carry else { return };
        c.over = place;
        match (&c.wait, closed) {
            (_, None) => c.wait = None,
            (Some((f, t)), Some(n)) if *f == n => {
                if t.elapsed() > Duration::from_millis(600) {
                    c.wait = None;
                    match n.strip_prefix("project") {
                        Ok(n) => {
                            let n = n.to_string_lossy().to_string();
                            self.folded.remove(&n);
                            self.shown_projects.insert(n);
                        }
                        Err(_) => {
                            self.unfolded.insert(n);
                        }
                    }
                }
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
            (_, Some(n)) => {
                c.wait = Some((n, Instant::now()));
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
        }
    }
    /// The left panel scrolls when the user drags photos to its top or bottom edge.
    pub fn carry_scroll(&self, ui: &mut Ui) {
        let Some(at) = ui
            .input(|i| i.pointer.latest_pos())
            .filter(|_| self.carry.is_some())
        else {
            return;
        };
        let r = ui.clip_rect();
        if !r.x_range().contains(at.x) {
            return;
        }
        let edge = 44.0;
        let past = (at.y - (r.bottom() - edge)).max(0.0) + (at.y - (r.top() + edge)).min(0.0);
        if past != 0.0 {
            let dt = ui.input(|i| i.stable_dt.min(0.05));
            let step = vec2(0.0, -past.clamp(-edge, edge) * 14.0 * dt);
            ui.scroll_with_delta_animation(step, style::ScrollAnimation::none());
            ui.ctx().request_repaint();
        }
    }
    pub fn carry_over(&mut self, p: Option<Place>) {
        if let Some(c) = &mut self.carry {
            c.over = p;
        }
    }
    pub fn before_carry(&mut self) {
        if let Some(c) = &mut self.carry {
            c.over = None;
        }
    }
    /// Draws the photos at the mouse, and moves them when the user lets go.
    pub fn end_carry(&mut self, ui: &Ui) {
        let Some(c) = &self.carry else { return };
        let (at, down, esc, copy) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_down(),
                i.key_pressed(Key::Escape),
                i.modifiers.command || i.modifiers.alt,
            )
        });
        let n = plural(c.ids.len());
        let here = |f: &Path| {
            c.ids
                .iter()
                .all(|i| self.photo(*i).is_some_and(|p| p.path.parent() == Some(f)))
        };
        let there = c.over.as_ref().is_some_and(|o| here(&o.folder));
        let verb = if copy { "Copy" } else { "Move" };
        let (text, more) = match &c.over {
            Some(o) if there => (format!("Already in {}", o.name), String::new()),
            Some(o) => (
                format!("{verb} {n} to {}", o.name),
                if copy {
                    String::new()
                } else {
                    crate::system::keys("Hold Ctrl to copy")
                },
            ),
            None => (n, "Drop on a folder in the left panel".into()),
        };
        let (first, over, ids) = (c.ids[0], c.over.clone(), c.ids.clone());
        if esc || !down {
            self.carry = None;
            if let Some(o) = over.filter(|_| !esc && !there) {
                self.send(ids, o, copy);
            }
            return;
        }
        let Some(at) = at else { return };
        ui.ctx().set_cursor_icon(if over.is_some() && !there {
            if copy {
                CursorIcon::Copy
            } else {
                CursorIcon::Grabbing
            }
        } else {
            CursorIcon::Grabbing
        });
        let p = pal(ui);
        let layer = LayerId::new(Order::Tooltip, ui.scope_id().with("carry"));
        let q = ui.ctx().layer_painter(layer);
        let f = FontId::proportional(12.5);
        let a = q.layout_no_wrap(text, f, p.ink);
        let b = q.layout_no_wrap(more, FontId::proportional(11.5), p.dim);
        let pic = 40.0;
        let two = b.size().x > 0.0;
        let size = vec2(pic + 26.0 + a.size().x.max(b.size().x), pic + 12.0);
        let mut r = Rect::from_min_size(at + vec2(14.0, 10.0), size);
        let all = ui.ctx().content_rect();
        r = r.translate(vec2(
            (all.right() - 6.0 - r.right()).min(0.0),
            (all.bottom() - 6.0 - r.bottom()).min(0.0),
        ));
        let edge = Stroke::new(1.0, p.track);
        q.rect(r, 9.0, p.raise, edge, StrokeKind::Inside);
        let c = Rect::from_min_size(r.min + Vec2::splat(6.0), Vec2::splat(pic));
        if ids.len() > 1 {
            // A second picture looks out behind the first.
            let back = c.translate(vec2(3.0, -3.0)).shrink(1.0);
            q.rect_filled(back, 5.0, p.track);
        }
        self.picture(&q, c, Some(first), 5.0.into());
        let x = c.right() + 11.0;
        let mid = r.center().y;
        let (ha, hb) = (a.size().y, b.size().y);
        let top = if two {
            mid - (ha + hb) / 2.0
        } else {
            mid - ha / 2.0
        };
        q.galley(pos2(x, top), a, p.ink);
        q.galley(pos2(x, top + ha), b, p.dim);
        ui.ctx().request_repaint();
    }
    /// Starts to move or copy photos, in the background.
    pub fn send(&mut self, ids: Vec<i64>, to: Place, copy: bool) {
        let goals = ids
            .iter()
            .filter_map(|i| self.photo(*i))
            .filter_map(|p| {
                Some(Goal {
                    id: p.id,
                    to: to.folder.join(p.path.file_name()?),
                    trip: to.trip.clone(),
                })
            })
            .collect();
        self.send_goals(goals, copy, Sent::New(to.name));
    }
    pub fn send_goals(&mut self, goals: Vec<Goal>, copy: bool, why: Sent) -> bool {
        if self.work.long_job.is_some() {
            self.say("Wait for the current job to finish");
            return false;
        }
        self.work.send(goals, copy, why);
        true
    }
    pub fn sent(&mut self, r: photo_catalog::MoveReport, copy: bool, why: Sent) {
        self.work.long_job = None;
        for g in &r.done {
            self.failed.remove(&g.id);
        }
        let l = self.reload();
        self.check(l);
        // A selected photo that is not on screen would change without the user seeing it.
        let seen: BTreeSet<i64> = self.list().into_iter().collect();
        self.sel.retain(|i| seen.contains(i));
        if self.anchor.is_some_and(|a| !seen.contains(&a)) {
            self.anchor = None;
        }
        self.edits_due = true;
        let (n, made) = (plural(r.done.len()), plural(r.copies.len()));
        let step = Step::Moved(r.before);
        let some = !r.done.is_empty();
        let mut t = match why {
            Sent::New(to) if copy => format!("Copied {made} to {to}"),
            Sent::New(to) => {
                if some {
                    self.moved(step);
                    format!("Moved {n} to {to}. Ctrl+Z puts them back.")
                } else {
                    format!("No photos moved to {to}")
                }
            }
            Sent::Undo => {
                if some {
                    self.undone_push(step);
                }
                format!("Put {n} back")
            }
            Sent::Redo => {
                if some {
                    self.batch_push(step);
                }
                format!("Moved {n} again")
            }
        };
        if r.same > 0 {
            t += &format!(" {} already there.", plural(r.same));
        }
        if let Some((f, e)) = r.failed.first() {
            t = format!("{t} {} did not work, first: {f}: {e}", r.failed.len());
        }
        self.say(t);
    }
    /// All folders that photos can go to, with their depth in the list.
    fn places(&self) -> Vec<(Place, usize)> {
        let mut v = vec![];
        for e in &self.projects {
            let Some(p) = self.place_of(e) else { continue };
            v.push((p, 0));
            for n in &e.tree {
                let p = Place {
                    folder: n.path.clone(),
                    trip: e.look.name.clone(),
                    name: n.name.clone(),
                    mark: self.folder_mark(&n.path, &n.name),
                };
                v.push((p, n.depth + 1));
            }
        }
        v
    }
    pub fn ask_send(&mut self, ids: Vec<i64>, copy: bool) {
        self.dialog = Some(Dialog::Send {
            ids,
            copy,
            find: String::new(),
            places: self.places(),
        });
    }
    /// The same as dragging, with a list to click.
    pub fn send_dialog(
        &mut self,
        ui: &mut Ui,
        ids: &[i64],
        copy: &mut bool,
        find: &mut String,
        places: &[(Place, usize)],
    ) -> bool {
        let p = pal(ui);
        let verb = if *copy { "Copy" } else { "Move" };
        title(ui, &format!("{verb} {} to a folder", plural(ids.len())));
        segments(ui, copy, &[(false, "Move"), (true, "Copy")]);
        ui.add_space(6.0);
        let r = ui.add(
            TextEdit::singleline(find)
                .desired_width(f32::INFINITY)
                .hint_text("Find a project or a folder"),
        );
        if ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        ui.add_space(6.0);
        let word = find.trim().to_lowercase();
        let hit = |x: &Place| {
            x.name.to_lowercase().contains(&word) || x.trip.to_lowercase().contains(&word)
        };
        let list: Vec<&(Place, usize)> = places.iter().filter(|x| hit(&x.0)).collect();
        let mut go = None;
        ScrollArea::vertical()
            .max_height(340.0)
            .min_scrolled_height(340.0)
            .auto_shrink(false)
            .show_rows(ui, 28.0, list.len(), |ui, rows| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (x, depth) in &list[rows] {
                    let size = vec2(ui.available_width() - 8.0, 28.0);
                    let (r, s) = ui.allocate_exact_size(size, Sense::click());
                    s.widget_info(|| WidgetInfo::labeled(Role::Button, true, &x.name));
                    let fill = ui.style().interact(&s).weak_bg_fill;
                    ui.painter().rect_filled(r, ROUND, fill);
                    let left = r.left() + 10.0 + *depth as f32 * 20.0;
                    let y = r.center().y;
                    // The same icons as in the left panel.
                    let q = Rect::from_center_size(pos2(left + 9.0, y), Vec2::splat(20.0));
                    if !x.mark.starts_with("flag:") || !crate::marks::mark(ui, q, &x.mark, 0) {
                        crate::marks::outline(ui, q, &x.mark, p.dim);
                    }
                    let f = if *depth == 0 {
                        bold(12.5)
                    } else {
                        FontId::proportional(12.5)
                    };
                    let w = r.right() - left - 34.0;
                    let used = line(ui, pos2(left + 28.0, y), &x.name, f, p.ink, w);
                    // A folder such as "raw" says little without its project.
                    if *depth > 0 && !word.is_empty() {
                        let at = pos2(left + 38.0 + used, y);
                        let f = FontId::proportional(11.5);
                        line(ui, at, &x.trip, f, p.dim, w - used - 10.0);
                    }
                    if s.clicked() {
                        go = Some(x.clone());
                    }
                }
            });
        if list.is_empty() {
            ui.label(RichText::new("No folder has this name.").weak());
        }
        ui.add_space(8.0);
        let text = if *copy {
            "The copies get the same edits, stars and labels."
        } else {
            "The files move on disk too. Edits, stars and labels stay with them."
        };
        let no = ui
            .horizontal(|ui| {
                ui.label(RichText::new(text).weak().size(11.5));
                let right = Layout::right_to_left(Align::Center);
                ui.with_layout(right, |ui| ui.button("Cancel").clicked())
                    .inner
            })
            .inner;
        if let Some(x) = go {
            self.send(ids.to_vec(), x, *copy);
            return false;
        }
        !no
    }

    /* the photos folder */
    /// Opens the dialog for the photos folder, with a good guess: the folder around the linked ones.
    pub fn ask_home(&mut self) {
        let now = self.home();
        let guess = || {
            let mut up = self.follow.links.iter().filter_map(|l| l.folder.parent());
            let first = up.next()?;
            up.all(|u| u == first).then(|| first.to_path_buf())
        };
        let f = now.or_else(guess).unwrap_or_default();
        let mut form = HomeForm {
            folder: PathBuf::new(),
            found: None,
            news: None,
        };
        if f.is_dir() {
            form.look(f, &self.ctx);
        }
        self.dialog = Some(Dialog::Home(form));
    }
    pub fn home_dialog(&mut self, ui: &mut Ui, f: &mut HomeForm) -> bool {
        if let Some(x) = f.news.as_ref().and_then(|n| n.try_recv().ok()) {
            (f.found, f.news) = (Some(x), None);
        }
        title(ui, "Main folder");
        let text = "Choose the folder that holds all your trips or projects. Each folder in it becomes a project in Tone, with its subfolders.";
        ui.label(text);
        ui.add_space(10.0);
        let none = f.folder.as_os_str().is_empty();
        ui.horizontal(|ui| {
            let wide = ui.available_width() - 74.0;
            path_box(ui, &f.folder.to_string_lossy(), wide);
            if line_button(ui, "Browse").clicked() {
                let mut d = rfd::FileDialog::new().set_title("Choose your main folder");
                if !none {
                    d = d.set_directory(&f.folder);
                }
                if let Some(d) = d.pick_folder() {
                    f.look(d, ui.ctx());
                }
            }
        });
        ui.add_space(6.0);
        match &f.found {
            _ if none => {}
            None => {
                ui.horizontal(|ui| {
                    ui.add(Spinner::new().size(14.0));
                    ui.label(RichText::new("Looking for photos").weak());
                });
            }
            Some((v, n)) if v.is_empty() => {
                let t = format!("There are no folders in it, only {}.", plural(*n));
                ui.label(RichText::new(t).weak());
            }
            Some((v, n)) => {
                let s = if v.len() == 1 { "" } else { "s" };
                let t = format!("{} project{s} with {}", v.len(), plural(*n));
                ui.label(RichText::new(t).font(bold(12.5)));
                let mut names = v.iter().take(6).cloned().collect::<Vec<_>>().join(", ");
                if v.len() > 6 {
                    names += &format!(" and {} more", v.len() - 6);
                }
                ui.label(RichText::new(names).weak());
            }
        }
        ui.add_space(8.0);
        let text = "Your files stay where they are. When you move photos or make and rename folders in Tone, the same happens on disk. Tone never deletes photo files.";
        ui.label(RichText::new(text).weak().size(11.5));
        let ready = f.found.as_ref().is_some_and(|x| !x.0.is_empty());
        let (ok, no) = foot(ui, "Use this folder", ready);
        if ok {
            let r = self.cat.set_home(&f.folder);
            if self.check(r).is_none() {
                return true;
            }
            self.set_project_order(ProjectOrder::Newest);
            self.source = Source::All;
            self.sel.clear();
            self.follow_now();
            self.say("Your folders appear in the left panel. Tone reads the photos now.");
        }
        !(ok || no)
    }
    pub fn leave_home(&mut self) {
        let r = self.cat.leave_home().and_then(|_| self.arrange());
        if self.check(r).is_some() {
            self.say("New folders no longer become projects. The projects that you have stay.");
        }
    }
}
impl HomeForm {
    pub fn look(&mut self, d: PathBuf, ctx: &Context) {
        let (tx, rx) = channel();
        (self.folder, self.found, self.news) = (d.clone(), None, Some(rx));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let (files, dirs) = photo_catalog::walk(&d);
            let name = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().into();
            let top = dirs.iter().filter(|x| x.parent() == Some(&*d));
            // The newest first, as in the list of projects, if the names start with a date.
            let _ = tx.send((top.rev().map(name).collect(), files.len()));
            ctx.request_repaint();
        });
    }
}
impl crate::work::Workers {
    /// Moves or copies photos in the background.
    pub fn send(&mut self, goals: Vec<Goal>, copy: bool, why: Sent) {
        self.stop.store(false, std::sync::atomic::Ordering::Relaxed);
        let word = if copy { "Copying" } else { "Moving" };
        self.long_job = Some((word, 0, goals.len()));
        self.run(move |db, stop, tell| {
            let r = Catalog::open(db).map(|mut c| {
                // Many small steps: tell the window at most 30 times a second.
                let mut last = Instant::now();
                c.send_photos(&goals, copy, stop, |done, total| {
                    if last.elapsed() > Duration::from_millis(33) {
                        last = Instant::now();
                        tell(Msg::Progress { done, total });
                    }
                })
            });
            tell(Msg::Sent { r, copy, why });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_as_a_tree() {
        let root = Path::new("P").join("Japan");
        let f = |s: &str| s.split('/').fold(root.clone(), |p, x| p.join(x));
        let known: BTreeSet<PathBuf> = [f("raw"), f("people"), f("Edits"), f("Edits/small")].into();
        let photos = [
            f("raw/a.cr3"),
            f("raw/day 1/b.cr3"),
            f("c.jpg"),
            f("Edits/small/d.jpg"),
        ];
        let v = tree(&root, &known, photos.iter().map(PathBuf::as_path));
        let v: Vec<(&str, usize, usize, bool)> = v
            .iter()
            .map(|n| (n.name.as_str(), n.depth, n.count, n.parent))
            .collect();
        assert_eq!(
            v,
            [
                ("raw", 0, 2, true),
                ("day 1", 1, 1, false),
                ("Edits", 0, 1, true),
                ("small", 1, 1, false),
                ("people", 0, 0, false)
            ]
        );
        assert!(is_in(&f("raw/a.cr3"), &f("raw")) && !is_in(&f("raw 2/a.cr3"), &f("raw")));
    }
}
