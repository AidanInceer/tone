//! Projects: the list in the left panel, the folder view, and folders that Tone follows.
use crate::{
    app::*,
    dialogs::Dialog,
    library::{day_title, short_day},
    marks::mark,
    panels::head_button,
    theme::{Icon, ROUND, bold, icon, pal},
    widgets::*,
};
use eframe::egui::*;
use photo_catalog::{Link, Project, SyncReport};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// One project with everything that lists show about it.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub look: Project,
    pub count: usize,
    /** Up to three photos for the cover. */
    pub cover: Vec<i64>,
    pub first: String,
    pub last: String,
    pub link: Option<PathBuf>,
}
/// Work on linked folders.
pub struct Follow {
    pub links: Vec<Link>,
    /** Project, done and total, while a check runs. */
    pub busy: Option<(String, usize, usize)>,
    /** The user asked for this check, so report also if nothing changed. */
    loud: bool,
    last: Option<Instant>,
    reloaded: Instant,
    stopped: bool,
    focus: bool,
}
impl Default for Follow {
    fn default() -> Self {
        Self {
            links: vec![],
            busy: None,
            loud: false,
            last: None,
            reloaded: Instant::now(),
            stopped: false,
            focus: false,
        }
    }
}
enum Act {
    Open(String),
    /// Hides or shows the days of a project.
    Fold(String),
    Add(String),
    Edit(String),
    /** Moves a project to a place in the list. */
    Place(usize, usize),
    Check,
    Show(PathBuf),
    Unlink(PathBuf),
    Remove(String),
}
/// A project name from a folder. A folder such as "raw" takes the name of the folder around it.
pub fn name_of(d: &Path) -> String {
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_string());
    let n = name(d).unwrap_or_else(|| d.to_string_lossy().to_string());
    let plain = [
        "raw",
        "raws",
        "raw photos",
        "jpg",
        "jpeg",
        "jpgs",
        "dcim",
        "photos",
    ];
    if plain.contains(&n.to_lowercase().as_str()) {
        d.parent().and_then(name).unwrap_or(n)
    } else {
        n
    }
}
fn dates(e: &Entry) -> String {
    let (a, b) = (
        e.first.get(..10).unwrap_or(""),
        e.last.get(..10).unwrap_or(""),
    );
    if a.is_empty() || b.is_empty() {
        return String::new();
    }
    let (from, to) = (day_title(a), day_title(b));
    // "1 to 11 August 2024" says as much as two full dates.
    let from = match (a[..4] == b[..4], a[..7] == b[..7]) {
        (_, true) => from.split(' ').next().unwrap_or("").to_string(),
        (true, _) => from
            .rsplit_once(' ')
            .map_or(String::new(), |f| f.0.to_string()),
        _ => from,
    };
    if a == b {
        to
    } else {
        format!("{from} to {to}")
    }
}

impl App {
    /// Collects the projects from the photos. Runs after each change of the library.
    pub fn arrange(&mut self) -> anyhow::Result<()> {
        let looks = self.cat.projects()?;
        self.follow.links = self.cat.links()?;
        let mut at: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, p) in self.photos.iter().enumerate() {
            at.entry(&p.trip).or_default().push(i);
        }
        for name in self
            .follow
            .links
            .iter()
            .map(|l| &l.trip)
            .chain(looks.iter().map(|l| &l.name))
        {
            at.entry(name).or_default();
        }
        let mut list: Vec<(usize, Entry)> = vec![];
        for (name, ids) in at {
            let place = looks.iter().position(|l| l.name == name);
            let look = place.map_or_else(
                || Project {
                    name: name.into(),
                    ..Default::default()
                },
                |i| looks[i].clone(),
            );
            let best = ids.iter().copied().max_by_key(|i| {
                let p = &self.photos[*i];
                (p.rating, p.flag, p.edited, std::cmp::Reverse(*i))
            });
            let mut cover: Vec<usize> = best.into_iter().collect();
            for k in [1, 2] {
                cover.extend(ids.get(ids.len() * k / 3).filter(|i| !cover.contains(i)));
            }
            let days = || {
                ids.iter()
                    .map(|i| &self.photos[*i].taken)
                    .filter(|t| !t.is_empty())
            };
            let e = Entry {
                look,
                count: ids.len(),
                cover: cover.into_iter().map(|i| self.photos[i].id).collect(),
                first: days().min().cloned().unwrap_or_default(),
                last: days().max().cloned().unwrap_or_default(),
                link: self
                    .follow
                    .links
                    .iter()
                    .find(|l| l.trip == name)
                    .map(|l| l.folder.clone()),
            };
            list.push((place.map_or(0, |i| i + 1), e));
        }
        // New projects come first, the newest at the top. Then the order that the user chose.
        list.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| b.1.last.cmp(&a.1.last))
                .then_with(|| a.1.look.name.cmp(&b.1.look.name))
        });
        self.projects = list.into_iter().map(|x| x.1).collect();
        Ok(())
    }
    pub fn project(&self, name: &str) -> Option<&Entry> {
        self.projects.iter().find(|e| e.look.name == name)
    }
    fn save_folded(&mut self) {
        let mut v: Vec<&str> = self.folded.iter().map(String::as_str).collect();
        v.sort();
        let r = self.cat.set_setting("folded", &v.join("\n"));
        self.check(r);
    }
    fn save_projects(&mut self) {
        let v: Vec<Project> = self.projects.iter().map(|e| e.look.clone()).collect();
        let r = self.cat.save_projects(&v);
        self.check(r);
    }
    /// Changes the name and the mark of a project. Returns false if the name cannot be used.
    pub fn change_project(&mut self, old: &str, new: Project) -> bool {
        let name = new.name.trim().to_string();
        let r = self.cat.rename_project(old, &name);
        if self.check(r).is_none() {
            return false;
        }
        if let Some(e) = self.projects.iter_mut().find(|e| e.look.name == old) {
            e.look = Project {
                name: name.clone(),
                ..new
            };
        }
        if self.folded.remove(old) {
            self.folded.insert(name.clone());
            self.save_folded();
        }
        self.save_projects();
        self.edits_due = true;
        match &mut self.source {
            Source::Project(t) | Source::Day(t, _) if t == old => *t = name,
            _ => {}
        }
        let r = self.reload();
        self.check(r);
        true
    }
    pub fn new_project(&mut self, p: Project) -> bool {
        let r = self.cat.create_project(&p);
        if self.check(r).is_none() {
            return false;
        }
        let r = self.reload();
        self.check(r);
        self.source = Source::Project(p.name.trim().into());
        self.sel.clear();
        true
    }
    pub fn projects_tray(&mut self, ui: &mut Ui) {
        let mut open = !self.ui.closed.contains("Projects");
        let mut new = false;
        tray(
            ui,
            "Projects",
            &mut open,
            false,
            |ui, r| new = head_button(ui, r, 12.0, "New", "Make a new project"),
            |ui| self.project_list(ui),
        );
        self.set_open("Projects", open);
        if new {
            self.ask_new_project();
        }
    }
    pub fn ask_new_project(&mut self) {
        let (old, new) = (String::new(), Project::default());
        self.dialog = Some(Dialog::Project { old, new });
    }
    /// The days of a project, each with its number of photos.
    fn days_of(&self, name: &str) -> Vec<(String, usize)> {
        let mut days = std::collections::BTreeMap::<&str, usize>::new();
        for x in self.photos.iter().filter(|x| x.trip == name) {
            *days.entry(x.day()).or_default() += 1;
        }
        days.into_iter().map(|(d, n)| (d.into(), n)).collect()
    }
    fn project_list(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        if self.projects.is_empty() {
            let text = "Add photos, or link a folder that you already have.";
            ui.label(RichText::new(text).weak());
            return;
        }
        let mut act = None;
        let mut mids = vec![];
        let mut drag = None;
        let list = std::mem::take(&mut self.projects);
        for (n, e) in list.iter().enumerate() {
            let name = &e.look.name;
            let here = matches!(&self.source, Source::Project(x) | Source::Day(x, _) if x == name);
            let on = matches!(&self.source, Source::Project(x) if x == name);
            let size = vec2(ui.available_width(), 44.0);
            let (r, s) = ui.allocate_exact_size(size, Sense::click_and_drag());
            s.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
            mids.push(r);
            let fill = if on {
                ui.visuals().widgets.active.weak_bg_fill
            } else {
                ui.style().interact(&s).weak_bg_fill
            };
            ui.painter().rect_filled(r, ROUND, fill);
            let c = Rect::from_min_size(r.min + vec2(8.0, 5.0), Vec2::splat(34.0));
            if ui.is_rect_visible(r) && !mark(ui, c.shrink(1.0), &e.look.mark, e.look.colour) {
                self.picture(ui.painter(), c, e.cover.first().copied(), 6.0.into());
            }
            let more =
                Rect::from_center_size(pos2(r.right() - 17.0, r.center().y), vec2(26.0, 28.0));
            let over = ui.rect_contains_pointer(r);
            // The open project has an arrow that folds its days.
            let days = if here { self.days_of(name) } else { vec![] };
            let folds = days.len() > 1;
            let shut = self.folded.contains(name);
            let fold = more.translate(vec2(-24.0, 0.0));
            let left = c.right() + 10.0;
            let end = if folds { fold.left() } else { more.left() };
            let room = end - left - 2.0;
            let f = FontId::proportional;
            let y = r.center().y;
            line(ui, pos2(left, y - 8.0), name, f(12.5), p.ink, room);
            line(
                ui,
                pos2(left, y + 8.0),
                &plural(e.count),
                f(11.5),
                p.dim,
                room,
            );
            let id = ui.scope_id().with(("more", name));
            let m = ui.interact(more, id, Sense::click());
            m.widget_info(|| {
                WidgetInfo::labeled(Role::Button, true, format!("Options for {name}"))
            });
            let q = Rect::from_center_size(more.center(), Vec2::splat(15.0));
            if over || here || Popup::menu(&m).is_open() {
                if m.hovered() {
                    ui.painter().rect_filled(more, 6.0, p.raise);
                }
                icon(ui.painter(), q, Icon::More, p.ink);
            } else if e.link.is_some() {
                icon(ui.painter(), q, Icon::Link, p.dim);
            }
            if folds {
                let id = ui.scope_id().with(("fold", name));
                let f = ui.interact(fold, id, Sense::click());
                let tip = if shut {
                    "Show the dates"
                } else {
                    "Hide the dates"
                };
                f.widget_info(|| WidgetInfo::labeled(Role::Button, true, tip));
                if f.hovered() {
                    ui.painter().rect_filled(fold, 6.0, p.raise);
                }
                let i = if shut {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                };
                let q = Rect::from_center_size(fold.center(), Vec2::splat(15.0));
                icon(ui.painter(), q, i, if f.hovered() { p.ink } else { p.dim });
                if f.hint(tip).clicked() {
                    act = Some(Act::Fold(name.clone()));
                }
            }
            Popup::menu(&m).show(|ui| project_menu(ui, n, list.len(), e, true, &mut act));
            s.context_menu(|ui| project_menu(ui, n, list.len(), e, true, &mut act));
            if s.clicked() {
                act = Some(Act::Open(name.clone()));
            }
            if s.dragged() || s.drag_stopped() {
                drag = Some((n, s.drag_stopped()));
            }
            if folds && !shut {
                // In a narrow panel, "6 December 2021" becomes "6 Dec 2021", for all days alike.
                let room = size.x - 52.0 - 8.0 - 8.0;
                let wide = |t: String| {
                    let g = ui.painter().layout_no_wrap(t, f(12.5), p.ink);
                    g.size().x
                };
                let short = days
                    .iter()
                    .any(|(d, n)| wide(day_title(d)) + wide(n.to_string()) > room);
                for (d, n) in days {
                    let l = if short { short_day(&d) } else { day_title(&d) };
                    self.side_row(ui, Source::Day(name.clone(), d), None, &l, n);
                }
            }
        }
        self.projects = list;
        // Drag a project to a new place.
        if let (Some((n, done)), Some(m)) = (drag, ui.input(|i| i.pointer.latest_pos())) {
            let to = mids.iter().filter(|r| r.center().y < m.y).count();
            let y = mids
                .get(to)
                .map_or_else(|| mids[mids.len() - 1].bottom(), |r| r.top());
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            let x = mids[0].x_range();
            ui.painter().hline(x, y, Stroke::new(2.0, p.accent));
            if done {
                act = Some(Act::Place(n, if to > n { to - 1 } else { to }));
            }
        }
        self.project_act(act);
    }
    fn project_act(&mut self, act: Option<Act>) {
        match act {
            None => {}
            Some(Act::Open(t)) => {
                self.source = Source::Project(t);
                self.sel.clear();
                self.scroll_to = self.list().first().copied();
            }
            Some(Act::Fold(t)) => {
                if !self.folded.remove(&t) {
                    // A day that nobody can see must not stay the choice.
                    if matches!(&self.source, Source::Day(x, _) if *x == t) {
                        self.source = Source::Project(t.clone());
                        self.sel.clear();
                    }
                    self.folded.insert(t);
                }
                self.save_folded();
            }
            Some(Act::Add(t)) => {
                self.source = Source::Project(t);
                Dialog::add(self);
            }
            Some(Act::Edit(t)) => {
                if let Some(e) = self.project(&t) {
                    self.dialog = Some(Dialog::Project {
                        old: t,
                        new: e.look.clone(),
                    });
                }
            }
            Some(Act::Place(from, to)) => {
                let e = self.projects.remove(from);
                self.projects.insert(to.min(self.projects.len()), e);
                self.save_projects();
            }
            Some(Act::Check) => {
                self.follow.stopped = false;
                self.check_links(true);
            }
            Some(Act::Show(f)) => {
                if let Err(e) = crate::system::open_folder(&f) {
                    self.say(format!("Cannot open the folder: {e}"));
                }
            }
            Some(Act::Unlink(f)) => {
                let r = self.cat.unlink(&f);
                if self.check(r).is_some() {
                    self.say(
                        "Unlinked. The photos stay in the project, but new files no longer appear.",
                    );
                }
                let r = self.reload();
                self.check(r);
            }
            Some(Act::Remove(t)) => self.dialog = Some(Dialog::RemoveProject(t)),
        }
    }
    /// All projects as cards.
    pub fn folder_view(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let list = std::mem::take(&mut self.projects);
        let (mut act, mut new) = (None, false);
        let least = self.cell * 1.2 + 50.0;
        let wide = ui.available_width() - 14.0;
        let (places, height) = crate::layout::cards(list.len() + 1, wide, least, 16.0, |w| {
            (w * 0.62).round() + 52.0
        });
        let mut area = ScrollArea::vertical().auto_shrink(false).id_salt("folders");
        let keep = ui.scope_id().with("folders top");
        let top: f32 = ui.data(|d| d.get_temp(keep)).unwrap_or(0.0);
        if let Some(y) = self.glide(ui, ui.available_rect_before_wrap(), top) {
            let most = (height + 20.0 - ui.available_height()).max(0.0);
            area = area.vertical_scroll_offset(y.min(most));
        }
        let gliding = self.gliding.is_some();
        let out = area.show(ui, |ui| {
            let (all, _) = ui.allocate_exact_size(vec2(wide, height + 20.0), Sense::hover());
            // The last card makes a new project.
            if let Some(r) = places.last().map(|r| r.translate(all.min.to_vec2())) {
                let c = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 52.0));
                let s = ui.interact(c, ui.scope_id().with("new card"), Sense::click());
                s.widget_info(|| WidgetInfo::labeled(Role::Button, true, "New project"));
                let ink = if s.hovered() { p.ink } else { p.dim };
                let fill = if s.hovered() { p.raise } else { p.stage };
                let edge = Stroke::new(1.0, p.line);
                ui.painter().rect(c, 9.0, fill, edge, StrokeKind::Inside);
                let q = Rect::from_center_size(c.center() - vec2(0.0, 11.0), Vec2::splat(22.0));
                icon(ui.painter(), q, Icon::Plus, ink);
                let at = c.center() + vec2(0.0, 14.0);
                ui.painter().text(
                    at,
                    Align2::CENTER_CENTER,
                    "New project",
                    FontId::proportional(12.5),
                    ink,
                );
                new = s.clicked() && !gliding;
            }
            for (n, (e, r)) in list.iter().zip(places).enumerate() {
                let r = r.translate(all.min.to_vec2());
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let name = &e.look.name;
                let s = ui.interact(r, ui.scope_id().with(("card", name)), Sense::click());
                s.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                if s.hovered() {
                    let hover = ui.visuals().widgets.hovered.weak_bg_fill;
                    ui.painter().rect_filled(r.expand(6.0), 13.0, hover);
                }
                // One large picture and two small ones, as one shape.
                let c = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 52.0));
                let round = |nw, ne, sw, se| CornerRadius { nw, ne, sw, se };
                if e.cover.len() < 3 {
                    self.picture(ui.painter(), c, e.cover.first().copied(), 9.0.into());
                } else {
                    let (x, y) = (c.left() + c.width() * 0.66, c.center().y);
                    let big = Rect::from_min_max(c.min, pos2(x - 1.5, c.bottom()));
                    let top = Rect::from_min_max(pos2(x + 1.5, c.top()), pos2(c.right(), y - 1.5));
                    let low = Rect::from_min_max(pos2(x + 1.5, y + 1.5), c.max);
                    let q = ui.painter();
                    self.picture(q, big, Some(e.cover[0]), round(9, 0, 9, 0));
                    self.picture(q, top, Some(e.cover[1]), round(0, 9, 0, 0));
                    self.picture(q, low, Some(e.cover[2]), round(0, 0, 0, 9));
                }
                let m =
                    Rect::from_min_size(pos2(r.left() + 1.0, c.bottom() + 12.0), Vec2::splat(28.0));
                let has = mark(ui, m, &e.look.mark, e.look.colour);
                let x = if has {
                    m.right() + 10.0
                } else {
                    r.left() + 2.0
                };
                let end = if e.link.is_some() {
                    r.right() - 22.0
                } else {
                    r.right()
                };
                line(
                    ui,
                    pos2(x, c.bottom() + 18.0),
                    name,
                    bold(13.5),
                    p.ink,
                    end - x,
                );
                let days = dates(e);
                let sub = if days.is_empty() {
                    plural(e.count)
                } else {
                    format!("{}, {days}", plural(e.count))
                };
                let f = FontId::proportional(12.0);
                line(
                    ui,
                    pos2(x, c.bottom() + 36.0),
                    &sub,
                    f,
                    p.dim,
                    r.right() - x,
                );
                if e.link.is_some() {
                    let q = Rect::from_center_size(
                        pos2(r.right() - 9.0, c.bottom() + 18.0),
                        Vec2::splat(15.0),
                    );
                    icon(ui.painter(), q, Icon::Link, p.dim);
                }
                s.context_menu(|ui| project_menu(ui, n, list.len(), e, true, &mut act));
                if s.clicked() && !gliding {
                    act = Some(Act::Open(name.clone()));
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(keep, out.state.clamped_offset().y));
        self.glide_done();
        self.projects = list;
        self.project_act(act);
        if new {
            self.ask_new_project();
        }
    }
    /// The "…" button for the project that is open.
    pub fn project_options(&mut self, ui: &mut Ui, name: &str) {
        let Some(n) = self.projects.iter().position(|e| e.look.name == name) else {
            return;
        };
        let e = self.projects[n].clone();
        let mut act = None;
        let s = crate::bar::square(ui, Icon::More, "Project options");
        // The button next to it already adds photos.
        Popup::menu(&s).show(|ui| project_menu(ui, n, self.projects.len(), &e, false, &mut act));
        self.project_act(act);
    }
    /// Draws a photo so that it fills a box.
    fn picture(&mut self, q: &Painter, r: Rect, id: Option<i64>, round: CornerRadius) {
        match id.and_then(|i| self.thumb(i)) {
            Some((t, s)) => {
                let k = (r.width() / s.x).max(r.height() / s.y);
                let uv = Rect::from_center_size(pos2(0.5, 0.5), r.size() / (s * k));
                q.add(epaint::RectShape::filled(r, round, Color32::WHITE).with_texture(t, uv));
            }
            None => {
                let p = crate::theme::look(self.ctx.theme() == Theme::Dark);
                q.rect_filled(r, round, crate::skins::mix(p.panel, p.ink, 0.09));
            }
        }
    }

    /* linked folders */
    /// Follows a folder as a new project, or as part of an existing one.
    pub fn link_folder(&mut self, f: &Path, name: &str) -> bool {
        let r = self.cat.add_link(f, name);
        if self.check(r).is_none() {
            return false;
        }
        let r = self.reload();
        self.check(r);
        self.source = Source::Project(name.into());
        self.sel.clear();
        self.filter = Filter::All;
        self.label_filter = 0;
        self.follow.stopped = false;
        self.say(format!(
            "Linked {name}. Its photos appear as Tone reads them."
        ));
        self.check_links(true);
        true
    }
    /// Looks for changes in linked folders: at the start, when the window gets the focus, and once a minute.
    pub fn follow_links(&mut self) {
        let focus = self.ctx.input(|i| i.focused);
        let came_back = focus && !self.follow.focus;
        self.follow.focus = focus;
        if self.follow.links.is_empty() || self.follow.stopped || self.follow.busy.is_some() {
            return;
        }
        let wait = Duration::from_secs(if came_back { 5 } else { 60 });
        if self.follow.last.is_none_or(|t| t.elapsed() >= wait) {
            self.check_links(false);
        }
        self.ctx.request_repaint_after(Duration::from_secs(61));
    }
    fn check_links(&mut self, loud: bool) {
        self.follow.loud |= loud;
        if self.follow.busy.is_some() || self.work.long_job.is_some() {
            return;
        }
        self.follow.last = Some(Instant::now());
        self.follow.busy = Some((String::new(), 0, 0));
        self.work.follow(self.follow.links.clone());
    }
    pub fn stop_following(&mut self) {
        self.follow.stopped = true;
        self.work
            .stop_follow
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn follow_progress(&mut self, trip: String, done: usize, total: usize) {
        self.follow.busy = Some((trip, done, total));
        // Show new photos while a large folder is still being read.
        if self.follow.reloaded.elapsed() > Duration::from_millis(1500) {
            let r = self.reload();
            self.check(r);
            self.follow.reloaded = Instant::now();
            self.ask_empty_thumbs();
        }
    }
    /// Pictures of online-only photos can arrive later. Look again for those that are still empty.
    fn ask_empty_thumbs(&mut self) {
        for (id, t) in &self.thumbs {
            if t.tex.as_ref().is_some_and(|t| t.resolution() == [1, 1]) {
                self.shown.remove(id);
            }
        }
    }
    pub fn followed(&mut self, all: Vec<(String, anyhow::Result<SyncReport>)>) {
        self.follow.busy = None;
        let loud = std::mem::take(&mut self.follow.loud);
        let (mut added, mut removed, mut failed, mut bad) = (vec![], 0, 0, None);
        for (trip, r) in all {
            match r {
                Ok(r) => {
                    if !r.added.is_empty() {
                        added.push(format!("{} to {trip}", plural(r.added.len())));
                    }
                    removed += r.removed;
                    failed += r.failed.len();
                }
                Err(e) => bad = Some(format!("Could not check {trip}: {e:#}")),
            }
        }
        self.ask_empty_thumbs();
        // Always reload: a photo can also be found again, go missing, or be downloaded.
        let r = self.reload();
        self.check(r);
        let mut t = vec![];
        if !added.is_empty() {
            t.push(format!("Added {}", added.join(", ")));
        }
        if removed > 0 {
            t.push(format!("{} no longer in the folder", plural(removed)));
        }
        if failed > 0 {
            t.push(format!("{failed} could not be read"));
        }
        if loud && t.is_empty() {
            t.push("No new photos".into());
        }
        if let Some(b) = bad.filter(|_| loud) {
            t = vec![b];
        }
        if !t.is_empty() {
            self.say(t.join(". "));
        }
    }
}
fn project_menu(ui: &mut Ui, n: usize, of: usize, e: &Entry, add: bool, act: &mut Option<Act>) {
    ui.set_min_width(190.0);
    let mut hit = |ui: &mut Ui, on: bool, t: &str, a: Act| {
        if ui.add_enabled(on, Button::new(t)).clicked() {
            *act = Some(a);
            ui.close();
        }
    };
    let name = &e.look.name;
    if add {
        hit(ui, true, "Add photos", Act::Add(name.clone()));
    }
    hit(ui, true, "Edit name and icon", Act::Edit(name.clone()));
    hit(ui, n > 0, "Move up", Act::Place(n, n.saturating_sub(1)));
    hit(ui, n + 1 < of, "Move down", Act::Place(n, n + 1));
    ui.separator();
    if let Some(f) = &e.link {
        hit(ui, true, "Check for new photos", Act::Check);
        hit(ui, true, crate::system::SHOW_FOLDER, Act::Show(f.clone()));
        hit(ui, true, "Unlink folder", Act::Unlink(f.clone()));
        ui.separator();
    }
    hit(ui, true, "Remove project", Act::Remove(name.clone()));
}
/// One line of text that ends with "…" if it is too long. Returns its width.
pub fn line(ui: &Ui, left_middle: Pos2, t: &str, f: FontId, c: Color32, width: f32) -> f32 {
    let mut job = text::LayoutJob::simple_singleline(t.into(), f, c);
    job.wrap = text::TextWrapping::truncate_at_width(width.max(0.0));
    let g = ui.painter().layout_job(job);
    let w = g.size().x;
    ui.painter()
        .galley(left_middle - vec2(0.0, g.size().y / 2.0), g, c);
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_names() {
        assert_eq!(
            name_of(Path::new("C:/Photos/26-10 - Japan/raw")),
            "26-10 - Japan"
        );
        assert_eq!(name_of(Path::new("C:/Photos/Oslo")), "Oslo");
    }
}
