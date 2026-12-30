//! "Add photos": one dialog that copies photos into Tone or links a folder, for a new or an existing project.
use crate::{
    app::*,
    dialogs::{Dialog, field, foot, title},
    projects::{line, name_of},
    theme::{Icon, LINE, bold, icon, pal},
    widgets::*,
};
use eframe::egui::*;
use photo_catalog::{Catalog, Placement, scan};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum To {
    New,
    Existing,
    /** One project for each folder in the source. */
    Split,
}
#[derive(Default)]
struct Found {
    /** Project name and files, one entry for each folder in the source. */
    groups: Vec<(String, Vec<PathBuf>)>,
    /** Already in the library. */
    known: usize,
    /** Only in the cloud. */
    online: usize,
}
enum News {
    Cards(Vec<PathBuf>),
    Name(String),
    Found(Found),
    Picture(ColorImage),
}
pub struct AddForm {
    from: Vec<PathBuf>,
    found: Option<Found>,
    cards: Vec<PathBuf>,
    pictures: Vec<TextureHandle>,
    /** Follow the folder in place of copying the files. */
    link: bool,
    /** The source is a memory card or another drive that can be unplugged. */
    removable: bool,
    /** The open project already follows a folder, and it can follow only one. */
    has_link: bool,
    to: To,
    name: String,
    project: String,
    /** The Tone folder. Each project has a folder in it. */
    folder: String,
    /** The photos folder, if there is one. New projects are folders in it. */
    home: Option<PathBuf>,
    /** A folder in the open project that the photos go to. */
    into: Option<PathBuf>,
    preset: Option<usize>,
    news: Receiver<News>,
    tell: Sender<News>,
}

/// The folder for imported photos if the user did not choose one.
pub fn tone_folder() -> PathBuf {
    crate::system::home().join("Tone")
}
/// Folders that cameras make, such as 100CANON or DCIM. Their names say nothing about the photos.
fn camera_folder(n: &str) -> bool {
    let b = n.as_bytes();
    n.eq_ignore_ascii_case("dcim")
        || b.len() == 8
            && b[..3].iter().all(u8::is_ascii_digit)
            && b[3..]
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}
/// Splits files by the first folder below `root`. Files directly in `root` take the name of `root`.
fn split(root: &Path, files: Vec<PathBuf>) -> Vec<(String, Vec<PathBuf>)> {
    let whole = name_of(root);
    let mut out: Vec<(String, Vec<PathBuf>)> = vec![];
    for f in files {
        let below = f.strip_prefix(root).ok().and_then(|p| {
            let mut c = p.components();
            let first = c.next()?;
            c.next()
                .map(|_| first.as_os_str().to_string_lossy().to_string())
        });
        let name = match below {
            Some(n) if camera_folder(&n) => whole.clone(),
            Some(n) => name_of(&root.join(n)),
            None => whole.clone(),
        };
        match out.iter_mut().find(|g| g.0 == name) {
            Some(g) => g.1.push(f),
            None => out.push((name, vec![f])),
        }
    }
    out
}

impl AddForm {
    fn files(&self) -> usize {
        self.found
            .as_ref()
            .map_or(0, |f| f.groups.iter().map(|g| g.1.len()).sum())
    }
    fn new(a: &App) -> Self {
        let (tell, news) = channel();
        // Card readers can be slow to answer, so look for memory cards in the background.
        let (t, ctx) = (tell.clone(), a.ctx.clone());
        std::thread::spawn(move || {
            let _ = t.send(News::Cards(crate::system::cards()));
            ctx.request_repaint();
        });
        let here = match &a.source {
            s if a.mode == Mode::Library => s.trip().cloned(),
            _ => None,
        };
        let has_link = here
            .as_ref()
            .and_then(|t| a.project(t))
            .is_some_and(|e| e.link.is_some());
        let folder = a.cat.setting("import.folder").ok().flatten();
        let home = a.home().filter(|h| h.is_dir());
        let into = match &a.source {
            Source::Folder(_, f) if here.is_some() => Some(f.clone()),
            _ => None,
        };
        Self {
            from: vec![],
            found: None,
            cards: vec![],
            pictures: vec![],
            link: false,
            removable: false,
            has_link,
            to: if here.is_some() {
                To::Existing
            } else {
                To::New
            },
            name: String::new(),
            project: here.unwrap_or_default(),
            folder: folder.unwrap_or_else(|| tone_folder().to_string_lossy().into()),
            home,
            into,
            preset: None,
            news,
            tell,
        }
    }
    /// The folder that holds the folder of each project.
    fn root(&self) -> PathBuf {
        match &self.home {
            Some(h) if self.to != To::Existing => h.clone(),
            _ => PathBuf::from(self.folder.trim()),
        }
    }
    /// The open folder, while the photos go to its project.
    fn into_here(&self, s: &Source) -> Option<PathBuf> {
        let same = self.to == To::Existing && s.trip() == Some(&self.project);
        self.into.clone().filter(|_| same)
    }
    /// Looks through the source in the background: first the count, then a few pictures.
    fn look(&mut self, from: Vec<PathBuf>, ctx: &Context) {
        // Late answers about an earlier choice must not arrive here.
        (self.tell, self.news) = channel();
        self.from = from.clone();
        self.found = None;
        self.pictures.clear();
        self.name.clear();
        if self.to == To::Split {
            self.to = To::New;
        }
        // A folder is linked unless the user chooses to copy it. Photos on a card would go missing.
        self.removable = from.iter().any(|d| photo_decode::is_removable(d));
        let folder = matches!(&from[..], [d] if d.is_dir());
        let taken = self.has_link && self.to == To::Existing;
        self.link = folder && !self.removable && !taken;
        let (t, ctx) = (self.tell.clone(), ctx.clone());
        std::thread::spawn(move || {
            let groups = match &from[..] {
                [d] if d.is_dir() => split(d, scan(d)),
                _ => {
                    let files: Vec<PathBuf> = from
                        .iter()
                        .flat_map(|p| if p.is_dir() { scan(p) } else { vec![p.clone()] })
                        .filter(|p| photo_decode::is_supported(p))
                        .collect();
                    let name = files.first().and_then(|f| f.parent()).map(name_of);
                    vec![(name.unwrap_or_default(), files)]
                }
            };
            let files: Vec<PathBuf> = groups.iter().flat_map(|g| g.1.clone()).collect();
            let is_online =
                |f: &PathBuf| std::fs::metadata(f).is_ok_and(|m| photo_decode::is_online_only(&m));
            let online = files.iter().filter(|f| is_online(f)).count();
            let known = Catalog::open(&library_file()).and_then(|c| c.count_known(&files));
            // The name of the source, unless that is a memory card. Then the month of the first photo.
            let root = from.first().map(|d| {
                if d.is_dir() {
                    name_of(d)
                } else {
                    groups[0].0.clone()
                }
            });
            let mut name = root.unwrap_or_default();
            if name.is_empty() || name.contains(':') || camera_folder(&name) {
                let first = files.iter().find(|f| !is_online(f));
                let taken = first
                    .and_then(|f| photo_decode::metadata(f).ok())
                    .and_then(|m| m.taken);
                let day = crate::library::day_title(
                    taken.as_deref().and_then(|t| t.get(..10)).unwrap_or(""),
                );
                name = day
                    .split_once(' ')
                    .filter(|_| taken.is_some())
                    .map_or(String::new(), |d| d.1.into());
            }
            let _ = t.send(News::Name(name));
            let _ = t.send(News::Found(Found {
                groups,
                known: known.unwrap_or(0),
                online,
            }));
            ctx.request_repaint();
            let n = files.len().min(7);
            for i in 0..n {
                let f = &files[i * files.len() / n];
                let pic = if is_online(f) {
                    photo_decode::shell_thumbnail(f, 256)
                } else {
                    photo_decode::thumbnail(f, 256).ok()
                };
                let Some(p) = pic else { continue };
                let size = [p.width() as usize, p.height() as usize];
                if t.send(News::Picture(ColorImage::from_rgb(size, p.as_raw())))
                    .is_err()
                {
                    return;
                }
                ctx.request_repaint();
            }
        });
    }
    fn listen(&mut self, ctx: &Context) {
        while let Ok(n) = self.news.try_recv() {
            match n {
                News::Cards(c) => self.cards = c,
                News::Name(n) if self.name.is_empty() => self.name = n,
                News::Name(_) => {}
                News::Found(f) => self.found = Some(f),
                News::Picture(i) => {
                    self.pictures
                        .push(ctx.load_texture("add", i, TextureOptions::LINEAR));
                }
            }
        }
    }
}

impl Dialog {
    /// Opens "Add photos". Inside a project, the photos go to that project unless the user changes it.
    pub fn add(a: &mut App) {
        if a.work.long_job.is_some() {
            return a.say("Wait for the current job to finish");
        }
        let f = AddForm::new(a);
        a.dialog = Some(Self::Add(Box::new(f)));
    }
    /// The same with a source, for example from files that were dropped on the window.
    pub fn add_from(a: &mut App, v: Vec<PathBuf>) {
        if a.work.long_job.is_some() {
            return a.say("Wait for the current job to finish");
        }
        let mut f = match a.dialog.take() {
            Some(Self::Add(f)) => f,
            _ => Box::new(AddForm::new(a)),
        };
        f.look(v, &a.ctx);
        a.dialog = Some(Self::Add(f));
    }
    /// The same for a folder to link. The folder window opens at once.
    pub fn link(a: &mut App) {
        let Some(d) = rfd::FileDialog::new()
            .set_title("Choose a folder to link")
            .pick_folder()
        else {
            return;
        };
        Self::add_from(a, vec![d]);
        if let Some(Self::Add(f)) = &mut a.dialog {
            f.link = true;
        }
    }
}
impl App {
    pub fn add_body(&mut self, ui: &mut Ui, f: &mut AddForm) -> bool {
        let p = pal(ui);
        f.listen(ui.ctx());
        title(ui, "Add photos");
        self.source_box(ui, f);
        if f.from.is_empty() && f.home.is_none() {
            self.home_offer(ui);
        }
        ui.add_space(12.0);

        let one_folder = matches!(&f.from[..], [d] if d.is_dir());
        if one_folder {
            field(ui, "Files", |ui| {
                let items = [(true, "Link the folder"), (false, "Copy into Tone")];
                segments(ui, &mut f.link, &items);
                let text = if f.link {
                    "The files stay where they are. New files in the folder appear in Tone by themselves."
                } else if f.removable {
                    "This drive can be unplugged, so Tone copies the photos. The originals do not change."
                } else {
                    "Tone keeps its own copies. The originals do not change."
                };
                ui.label(RichText::new(text).weak().size(11.5));
            });
        }
        if f.link && f.to == To::Split {
            f.to = To::New;
        }
        field(ui, "Project", |ui| {
            let mut items = vec![(To::New, "New project")];
            // A project can follow one folder.
            let free = |f: &AddForm, e: &crate::projects::Entry| !f.link || e.link.is_none();
            let names: Vec<String> = self
                .projects
                .iter()
                .filter(|e| free(f, e))
                .map(|e| e.look.name.clone())
                .collect();
            if !names.is_empty() {
                items.push((To::Existing, "Existing project"));
            } else if f.to == To::Existing {
                f.to = To::New;
            }
            let groups = f.found.as_ref().map_or(0, |f| f.groups.len());
            if groups > 1 && !f.link {
                items.push((To::Split, "One for each folder"));
            }
            // One choice is no choice.
            if items.len() > 1 {
                segments(ui, &mut f.to, &items);
            }
            match f.to {
                To::New => {
                    let t = TextEdit::singleline(&mut f.name).char_limit(80);
                    ui.add(
                        t.desired_width(f32::INFINITY)
                            .hint_text("Name, for example Japan 2026"),
                    );
                }
                To::Existing => {
                    if !names.contains(&f.project) {
                        // Never switch silently from the open project to another one.
                        if f.link && f.has_link {
                            f.to = To::New;
                            return;
                        }
                        f.project = names[0].clone();
                    }
                    boxed(ui);
                    ComboBox::from_id_salt("project")
                        .width(ui.available_width())
                        .selected_text(&f.project)
                        .truncate()
                        .show_ui(ui, |ui| {
                            for n in &names {
                                ui.selectable_value(&mut f.project, n.clone(), n);
                            }
                        });
                }
                To::Split => {
                    let g = &f.found.as_ref().unwrap().groups;
                    let some: Vec<String> = g
                        .iter()
                        .take(6)
                        .map(|g| format!("{} ({})", g.0, g.1.len()))
                        .collect();
                    let mut t = some.join(", ");
                    if g.len() > 6 {
                        t += &format!(" and {} more", g.len() - 6);
                    }
                    ui.label(RichText::new(t).weak());
                }
            }
        });
        if !f.link {
            field(ui, "Preset", |ui| {
                boxed(ui);
                ComboBox::from_id_salt("pre")
                    .width(ui.available_width())
                    .selected_text(f.preset.map_or("None", |i| &self.presets[i].0))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut f.preset, None, "None");
                        for (i, x) in self.presets.iter().enumerate() {
                            ui.selectable_value(&mut f.preset, Some(i), &x.0);
                        }
                    });
            });
            let name = match f.to {
                To::New => f.name.trim().to_string(),
                To::Existing => f.project.clone(),
                To::Split => "each project".into(),
            };
            let root = f.root();
            let at = match (f.to, name.is_empty()) {
                (_, true) => root,
                (To::Split, _) => root.join("(project name)").join("Raw"),
                _ => f
                    .into_here(&self.source)
                    .unwrap_or_else(|| self.cat.import_folder(&root, &name).unwrap_or(root)),
            };
            // A project that is a folder on disk decides itself where its photos are.
            let linked =
                f.to == To::Existing && self.project(&name).is_some_and(|e| e.link.is_some());
            let fixed = linked || f.to != To::Existing && f.home.is_some();
            field(ui, "Saved in", |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(
                        vec2(ui.available_width() - 66.0, 28.0),
                        Sense::hover(),
                    );
                    let q =
                        Rect::from_center_size(r.left_center() + vec2(9.0, 0.0), Vec2::splat(15.0));
                    icon(ui.painter(), q, Icon::Folder, p.dim);
                    let t = at.to_string_lossy();
                    line(
                        ui,
                        r.left_center() + vec2(24.0, 0.0),
                        &t,
                        FontId::proportional(12.0),
                        p.dim,
                        r.width() - 24.0,
                    );
                    let tip =
                        "Choose another Tone folder. Photos that are already in Tone do not move.";
                    if !fixed
                        && line_button(ui, "Change").hint(tip).clicked()
                        && let Some(d) = rfd::FileDialog::new()
                            .set_directory(&f.folder)
                            .pick_folder()
                    {
                        f.folder = d.to_string_lossy().into();
                    }
                });
            });
        }
        let n = f.files() - f.found.as_ref().map_or(0, |x| x.known).min(f.files());
        let named = f.to != To::New || !f.name.trim().is_empty();
        let ready = named
            && if f.link {
                one_folder && f.found.is_some()
            } else {
                n > 0 && !f.folder.trim().is_empty()
            };
        let ok = if f.link {
            "Link folder".into()
        } else if n > 0 {
            format!("Add {}", plural(n))
        } else {
            "Add photos".into()
        };
        let (ok, no) = foot(ui, &ok, ready);
        if ok {
            return !self.add_now(f);
        }
        !no
    }
    /// A row of its own for people whose trips are in one folder already.
    fn home_offer(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        ui.add_space(8.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
        let ui = &mut ui.new_child(UiBuilder::new().max_rect(r));
        ui.painter().rect_filled(r, 12.0, p.stage);
        let q = Rect::from_center_size(r.left_center() + vec2(26.0, 0.0), Vec2::splat(20.0));
        icon(ui.painter(), q, Icon::Stack, p.ink);
        let (w, y) = (128.0, r.center().y);
        let b = Rect::from_min_size(pos2(r.right() - w - 14.0, y - 15.0), vec2(w, 30.0));
        let (x, room) = (r.left() + 50.0, b.left() - r.left() - 62.0);
        let t = "Are all your trips in one folder?";
        line(ui, pos2(x, y - 9.0), t, bold(13.0), p.ink, room);
        let t = "Tone shows each trip as a project, with its subfolders.";
        let small = FontId::proportional(12.0);
        line(ui, pos2(x, y + 9.0), t, small, p.dim, room);
        let choose = Button::new("Set main folder")
            .fill(p.raise)
            .stroke(Stroke::new(LINE, p.line));
        if ui.put(b, choose).clicked() {
            self.ask_home();
        }
    }
    /// Starts the import or the link. Returns false if the user must change something first.
    fn add_now(&mut self, f: &mut AddForm) -> bool {
        let name = if f.to == To::Existing {
            f.project.clone()
        } else {
            f.name.trim().to_string()
        };
        if f.link {
            return self.link_folder(&f.from[0], &name);
        }
        let Some(found) = f.found.take() else {
            return false;
        };
        let sets = if f.to == To::Split {
            found.groups
        } else {
            vec![(name, found.groups.into_iter().flat_map(|g| g.1).collect())]
        };
        let r = self.cat.set_setting("import.folder", f.folder.trim());
        self.check(r);
        self.preset_after_import = f.preset.map(|i| self.presets[i].1.clone());
        let place = match f.into_here(&self.source) {
            Some(d) => Placement::Into(d),
            None => Placement::CopyTo(f.root()),
        };
        self.work.import(sets, place);
        true
    }
    /// Where the photos come from: a place to drop them, and then a look at what was found.
    fn source_box(&mut self, ui: &mut Ui, f: &mut AddForm) {
        let p = pal(ui);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 138.0), Sense::hover());
        // What stands in the box must not move the rows below it.
        let ui = &mut ui.new_child(UiBuilder::new().max_rect(r));
        ui.painter().rect_filled(r, 12.0, p.stage);
        let over = ui.input(|i| !i.raw.hovered_files.is_empty());
        let edge = Stroke::new(
            if over { 1.6 } else { LINE },
            if over { p.accent } else { p.track },
        );
        let mut pick = None;
        if f.from.is_empty() {
            let b = r.shrink(0.5);
            let q = ui.painter();
            for (a, z) in [
                (
                    b.left_top() + vec2(12.0, 0.0),
                    b.right_top() - vec2(12.0, 0.0),
                ),
                (
                    b.right_top() + vec2(0.0, 12.0),
                    b.right_bottom() - vec2(0.0, 12.0),
                ),
                (
                    b.left_bottom() + vec2(12.0, 0.0),
                    b.right_bottom() - vec2(12.0, 0.0),
                ),
                (
                    b.left_top() + vec2(0.0, 12.0),
                    b.left_bottom() - vec2(0.0, 12.0),
                ),
            ] {
                q.extend(Shape::dashed_line(&[a, z], edge, 5.0, 4.0));
            }
            let c = r.center();
            icon(
                q,
                Rect::from_center_size(pos2(c.x, r.top() + 30.0), Vec2::splat(24.0)),
                Icon::Import,
                p.ink,
            );
            let t = "Drop photos or a folder here";
            q.text(
                pos2(c.x, r.top() + 62.0),
                Align2::CENTER_CENTER,
                t,
                FontId::proportional(13.5),
                p.ink,
            );
            let mut names = vec!["Choose a folder".to_string(), "Choose files".into()];
            names.extend(f.cards.iter().map(|c| {
                format!(
                    "Memory card {}",
                    c.to_string_lossy().chars().take(2).collect::<String>()
                )
            }));
            let w = 122.0;
            let mut x = c.x - (names.len().min(4) as f32 * (w + 8.0) - 8.0) / 2.0;
            for (i, n) in names.iter().take(4).enumerate() {
                let b = Rect::from_min_size(pos2(x, r.bottom() - 46.0), vec2(w, 30.0));
                x += w + 8.0;
                let on = Button::new(n)
                    .fill(p.raise)
                    .stroke(Stroke::new(LINE, p.line));
                if ui.put(b, on).clicked() {
                    pick = Some(i);
                }
            }
        } else {
            ui.painter().rect_stroke(r, 12.0, edge, StrokeKind::Inside);
            // A row of pictures, all with the same height.
            let (h, inner) = (66.0, r.shrink(12.0));
            let mut x = inner.left();
            for t in &f.pictures {
                let w = (h * t.aspect_ratio()).min(h * 1.5);
                if x + w > inner.right() + 0.5 {
                    break;
                }
                let b = Rect::from_min_size(pos2(x, inner.top()), vec2(w, h));
                let uv =
                    Rect::from_center_size(pos2(0.5, 0.5), vec2(w / (h * t.aspect_ratio()), 1.0));
                ui.painter().add(
                    epaint::RectShape::filled(b, 6.0, Color32::WHITE).with_texture(t.id(), uv),
                );
                x += w + 6.0;
            }
            if f.pictures.is_empty() {
                let b = Rect::from_center_size(
                    inner.center_top() + vec2(0.0, h / 2.0),
                    Vec2::splat(18.0),
                );
                if f.found.is_none() || f.files() > 0 {
                    ui.put(b, Spinner::new());
                }
            }
            let room = inner.width() - 80.0;
            let from = match &f.from[..] {
                [one] => one.to_string_lossy().to_string(),
                many => format!("{} and {} more", many[0].display(), many.len() - 1),
            };
            let (first, second) = match &f.found {
                None => ("Looking for photos".to_string(), from),
                Some(x) => {
                    let mut notes = vec![];
                    if x.known > 0 && !f.link {
                        notes.push(format!("{} already in Tone, these are skipped", x.known));
                    }
                    if x.online > 0 && !f.link {
                        notes.push(format!(
                            "{} only in the cloud, these download first",
                            x.online
                        ));
                    }
                    let n = f.files();
                    let t = if n == 0 {
                        "No photos found".into()
                    } else {
                        plural(n)
                    };
                    (
                        t,
                        if notes.is_empty() {
                            from
                        } else {
                            notes.join(". ")
                        },
                    )
                }
            };
            line(
                ui,
                pos2(inner.left(), inner.bottom() - 25.0),
                &first,
                bold(13.0),
                p.ink,
                room,
            );
            line(
                ui,
                pos2(inner.left(), inner.bottom() - 7.0),
                &second,
                FontId::proportional(12.0),
                p.dim,
                room,
            );
            let b = Rect::from_min_size(inner.right_bottom() - vec2(70.0, 30.0), vec2(70.0, 28.0));
            if ui
                .put(
                    b,
                    Button::new("Change")
                        .fill(p.raise)
                        .stroke(Stroke::new(LINE, p.line)),
                )
                .clicked()
            {
                f.from.clear();
                f.found = None;
                f.pictures.clear();
                f.link = false;
            }
        }
        let ctx = ui.ctx().clone();
        match pick {
            Some(0) => {
                if let Some(d) = rfd::FileDialog::new().pick_folder() {
                    f.look(vec![d], &ctx);
                }
            }
            Some(1) => {
                let e: Vec<&str> = photo_decode::RAW_EXTENSIONS
                    .iter()
                    .chain(photo_decode::IMAGE_EXTENSIONS)
                    .copied()
                    .collect();
                if let Some(v) = rfd::FileDialog::new().add_filter("Photos", &e).pick_files() {
                    f.look(v, &ctx);
                }
            }
            Some(i) => f.look(vec![f.cards[i - 2].clone()], &ctx),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_folder_with_folders_gives_a_project_for_each() {
        let root = Path::new("C:/Photos/2026");
        let f = |s: &str| root.join(s);
        let v = vec![
            f("Oslo/raw/a.cr3"),
            f("Oslo/b.jpg"),
            f("Japan/c.jpg"),
            f("d.jpg"),
        ];
        let g = split(root, v);
        let names: Vec<(&str, usize)> = g.iter().map(|g| (g.0.as_str(), g.1.len())).collect();
        assert_eq!(names, [("Oslo", 2), ("Japan", 1), ("2026", 1)]);
        // Folders named after a file type or by the camera do not become projects.
        let g = split(
            root,
            vec![f("raw/a.cr3"), f("100CANON/b.cr3"), f("101_PANA/c.jpg")],
        );
        assert_eq!((g.len(), g[0].0.as_str(), g[0].1.len()), (1, "2026", 3));
    }
}
