//! Settings: general choices, themes, AI models and folders.
use crate::{
    app::*,
    dialogs::{Dialog, folder_row},
    skins::{self, Skin},
    system,
    theme::{Icon, LINE, Palette, ROUND, bold, dress, icon, look, pal},
    widgets::*,
};
use eframe::egui::*;
use photo_ai::{
    Task,
    models::{self, Input, Model},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    General,
    Themes,
    Models,
    Files,
}
pub struct Settings {
    pub page: Page,
    /// The themes that come with Tone, and then the user's own.
    pub skins: Vec<Skin>,
    /** Theme files that cannot be used, and why. */
    bad: Vec<String>,
    stamp: u64,
    looked: Instant,
    /** The model that the user drags. */
    pub drag: Option<String>,
    /** The job that just got a model, for a short sign. */
    dropped: Option<(Task, Instant)>,
    /** Downloads that the user started, with the job that each one is for. */
    waiting: Vec<(String, Option<Task>)>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            page: Page::General,
            skins: skins::built_in(),
            bad: vec![],
            stamp: 0,
            looked: Instant::now(),
            drag: None,
            dropped: None,
            waiting: vec![],
        }
    }
}
fn data() -> PathBuf {
    library_file()
        .parent()
        .map_or_else(|| ".".into(), Into::into)
}
fn themes_folder() -> PathBuf {
    data().join("themes")
}
fn head(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).font(bold(12.5)));
    ui.add_space(4.0);
}
fn note(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).weak().size(11.5));
}

/* themes */
impl App {
    /// Reads the user's themes and puts on the chosen ones.
    pub fn load_skins(&mut self) {
        let f = themes_folder();
        let (own, bad) = skins::load(&f);
        self.settings.stamp = skins::stamp(&f);
        self.settings.skins = skins::built_in();
        self.settings.skins.extend(own);
        self.settings.bad = bad;
        self.dress();
    }
    /// The theme for dark or light mode: the user's choice, or the normal one.
    fn skin(&self, dark: bool) -> &Skin {
        let key = if dark { "skin.dark" } else { "skin.light" };
        let id = self.cat.setting(key).ok().flatten();
        let all = || self.settings.skins.iter().filter(|s| s.dark == dark);
        all()
            .find(|s| Some(&s.id) == id.as_ref())
            .or_else(|| all().next())
            .expect("Tone has themes of both kinds")
    }
    fn dress(&mut self) {
        let (d, l) = (self.skin(true).look, self.skin(false).look);
        dress(&self.ctx, d, l);
    }
    fn wear(&mut self, s: &Skin) {
        let key = if s.dark { "skin.dark" } else { "skin.light" };
        let r = self.cat.set_setting(key, &s.id);
        self.check(r);
        self.dress();
        // Show the choice now, also if Windows would use the other kind.
        let kind = if s.dark { Theme::Dark } else { Theme::Light };
        if self.ctx.theme() != kind {
            self.toggle_theme();
        }
    }
    pub fn add_themes(&mut self, files: &[PathBuf]) {
        let folder = themes_folder();
        let mut last = None;
        for f in files {
            let n = f
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let r = std::fs::read_to_string(f)
                .map_err(Into::into)
                .and_then(|t| skins::read(&t, &n).map(|s| (t, s)));
            let (text, s) = match r {
                Ok(x) => x,
                Err(e) => return self.say(format!("{n}: {e:#}")),
            };
            let r = std::fs::create_dir_all(&folder)
                .and_then(|_| new_file(&folder, &n))
                .and_then(|to| std::fs::write(&to, text).map(|_| to));
            match r {
                Ok(to) => {
                    last = to
                        .file_stem()
                        .map(|n| (n.to_string_lossy().to_string(), s.name))
                }
                Err(e) => return self.say(format!("Cannot save the theme: {e}")),
            }
        }
        self.load_skins();
        if let Some((n, name)) = last {
            let id = format!("file:{n}");
            if let Some(s) = self.settings.skins.iter().find(|s| s.id == id).cloned() {
                self.wear(&s);
            }
            self.say(format!("Added the theme {name}"));
        }
    }
    /// Writes the theme in use as a file that the user can change, and opens it.
    fn copy_theme(&mut self) {
        let s = self.skin(self.ctx.theme() == Theme::Dark).clone();
        let name = format!("My {}", s.name.to_lowercase());
        let folder = themes_folder();
        let r = std::fs::create_dir_all(&folder)
            .and_then(|_| new_file(&folder, &name))
            .and_then(|f| {
                std::fs::write(&f, skins::write(&name, s.dark, &s.look))?;
                Ok(f)
            });
        match r {
            Ok(f) => {
                self.load_skins();
                if let Some(s) = self
                    .settings
                    .skins
                    .iter()
                    .find(|s| s.file.as_ref() == Some(&f))
                {
                    let s = s.clone();
                    self.wear(&s);
                }
                if let Err(e) = system::open_text(&f) {
                    self.say(format!(
                        "The copy is in the themes folder. It does not open: {e}"
                    ));
                }
            }
            Err(e) => self.say(format!("Cannot write the theme: {e}")),
        }
    }
    /// The file moves to a folder next to the themes, so that nothing is lost.
    fn remove_theme(&mut self, s: &Skin) {
        let Some(f) = &s.file else { return };
        let old = themes_folder().join("removed");
        let n = f.file_stem().unwrap_or_default().to_string_lossy();
        let r = std::fs::create_dir_all(&old)
            .and_then(|_| new_file(&old, &n))
            .and_then(|to| std::fs::rename(f, to));
        match r {
            Ok(()) => self.say(format!(
                "Removed {}. The file is in themes/removed.",
                s.name
            )),
            Err(e) => self.say(format!("Cannot remove the theme: {e}")),
        }
        self.load_skins();
    }
    fn themes_page(&mut self, ui: &mut Ui) {
        // Changes in the folder show at once, so that people can work on a theme.
        if self.settings.looked.elapsed() > Duration::from_millis(700) {
            self.settings.looked = Instant::now();
            if skins::stamp(&themes_folder()) != self.settings.stamp {
                self.load_skins();
            }
        }
        ui.ctx().request_repaint_after(Duration::from_millis(750));
        let mut same = self.ctx.options(|o| o.theme_preference) == ThemePreference::System;
        let t = format!("Follow {}: dark or light", system::NAME);
        let tip = "Tone then changes between the dark and the light theme that you choose here.";
        if check(ui, &mut same, &t, tip) {
            let now = self.ctx.theme();
            let (p, n) = match (same, now) {
                (true, _) => (ThemePreference::System, "system"),
                (_, Theme::Dark) => (ThemePreference::Dark, "dark"),
                _ => (ThemePreference::Light, "light"),
            };
            self.ctx.set_theme(p);
            let r = self.cat.set_setting("theme", n);
            self.check(r);
        }
        ui.add_space(8.0);
        let (mut wear, mut remove) = (None, None);
        for dark in [true, false] {
            let used = self.ctx.theme() == Theme::Dark;
            ui.horizontal(|ui| {
                ui.label(RichText::new(if dark { "Dark" } else { "Light" }).font(bold(12.5)));
                if used == dark {
                    note(ui, "in use now");
                }
            });
            ui.add_space(4.0);
            let on = self.skin(dark).id.clone();
            let list: Vec<&Skin> = self
                .settings
                .skins
                .iter()
                .filter(|s| s.dark == dark)
                .collect();
            let (cols, gap) = (4, 10.0);
            let w = (ui.available_width() - 4.0 - gap * (cols as f32 - 1.0)) / cols as f32;
            let h = w * 0.56 + 25.0;
            let rows = list.len().div_ceil(cols);
            let size = vec2(ui.available_width(), rows as f32 * (h + gap));
            let (all, _) = ui.allocate_exact_size(size, Sense::hover());
            for (n, s) in list.iter().enumerate() {
                let at = vec2(
                    (n % cols) as f32 * (w + gap) + 2.0,
                    (n / cols) as f32 * (h + gap) + 2.0,
                );
                let r = Rect::from_min_size(all.min + at, vec2(w, h));
                let hit = theme_card(ui, r, s, s.id == on);
                if hit.clicked() {
                    wear = Some((*s).clone());
                }
                if let Some(f) = &s.file {
                    hit.context_menu(|ui| {
                        if ui.button("Edit the file").clicked() {
                            let _ = system::open_text(f);
                            ui.close();
                        }
                        if ui.button("Remove").clicked() {
                            remove = Some((*s).clone());
                            ui.close();
                        }
                    });
                }
            }
        }
        if let Some(s) = wear {
            self.wear(&s);
        }
        if let Some(s) = remove {
            self.remove_theme(&s);
        }
        for b in &self.settings.bad {
            ui.label(RichText::new(b).size(11.5).color(pal(ui).accent));
        }
        ui.horizontal(|ui| {
            let tip = "A theme file for Tone or for VS Code. You can also drop it here.";
            if line_button(ui, "Add a theme").hint(tip).clicked()
                && let Some(v) = rfd::FileDialog::new()
                    .add_filter("Themes", &["json", "jsonc"])
                    .pick_files()
            {
                self.add_themes(&v);
            }
            let tip = "Opens a copy of the theme in use as a text file. Save it, and Tone shows the change.";
            if line_button(ui, "Make your own").hint(tip).clicked() {
                self.copy_theme();
            }
            if line_button(ui, "Open folder").clicked() {
                let f = themes_folder();
                let _ = std::fs::create_dir_all(&f).and_then(|_| system::open_folder(&f));
            }
        });
        ui.add_space(4.0);
        note(
            ui,
            "A theme is a small file with colours. VS Code themes work too. Right-click your own theme to edit or remove it. Grey themes are best for judging colour.",
        );
    }
}
/// A name that is not in use yet.
fn new_file(folder: &std::path::Path, name: &str) -> std::io::Result<PathBuf> {
    let ok = |c: char| c.is_alphanumeric() || " -_.()".contains(c);
    let n: String = name.chars().filter(|c| ok(*c)).take(60).collect();
    let n = if n.trim().is_empty() {
        "theme"
    } else {
        n.trim()
    };
    let mut f = folder.join(format!("{n}.json"));
    let mut k = 2;
    while f.exists() {
        f = folder.join(format!("{n} {k}.json"));
        k += 1;
    }
    Ok(f)
}
/// A small Tone window in the colours of the theme.
fn theme_card(ui: &Ui, r: Rect, s: &Skin, on: bool) -> Response {
    let p = pal(ui);
    let hit = ui.interact(r, ui.scope_id().with(("theme", &s.id)), Sense::click());
    hit.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, &s.name));
    let q = ui.painter();
    let b = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 25.0));
    let c = &s.look;
    q.rect_filled(b, 8.0, c.base);
    let part = |x0: f32, y0: f32, x1: f32, y1: f32| {
        Rect::from_min_max(b.lerp_inside(vec2(x0, y0)), b.lerp_inside(vec2(x1, y1)))
    };
    // The title bar, the left panel, the photo and the sliders.
    q.rect_filled(part(0.05, 0.08, 0.20, 0.14), 2.0, c.ink);
    q.rect_filled(part(0.05, 0.24, 0.24, 0.90), 3.0, c.head);
    for (n, w) in [0.17, 0.13, 0.15].into_iter().enumerate() {
        let y = 0.33 + n as f32 * 0.13;
        q.rect_filled(part(0.075, y, 0.06 + w, y + 0.045), 1.0, c.dim);
    }
    let photo = part(0.28, 0.24, 0.70, 0.90);
    q.rect_filled(photo, 3.0, c.stage);
    let sky = photo.shrink2(vec2(photo.width() * 0.07, photo.height() * 0.12));
    let mut m = Mesh::default();
    for (i, k) in [(0, 0.0), (1, 1.0)] {
        let col = [
            Color32::from_rgb(0x2f, 0x4a, 0x86),
            Color32::from_rgb(0xf0, 0xa0, 0x6a),
        ][i];
        m.colored_vertex(pos2(sky.left(), sky.top() + k * sky.height()), col);
        m.colored_vertex(pos2(sky.right(), sky.top() + k * sky.height()), col);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    q.add(m);
    let at = |x: f32, y: f32| sky.lerp_inside(vec2(x, y));
    let hill = vec![
        at(0.0, 1.0),
        at(0.0, 0.8),
        at(0.35, 0.5),
        at(0.6, 0.74),
        at(0.8, 0.6),
        at(1.0, 0.85),
        at(1.0, 1.0),
    ];
    let mut m = Mesh::default();
    for (n, v) in hill[1..6].iter().enumerate() {
        let n = n as u32 * 2;
        let dark = Color32::from_rgb(0x1d, 0x2b, 0x3c);
        m.colored_vertex(*v, dark);
        m.colored_vertex(pos2(v.x, sky.bottom()), dark);
        if n > 0 {
            m.add_triangle(n - 2, n - 1, n);
            m.add_triangle(n - 1, n, n + 1);
        }
    }
    q.add(m);
    q.rect_filled(part(0.74, 0.24, 0.95, 0.90), 3.0, c.head);
    for (n, v) in [0.6, 0.3, 0.75].into_iter().enumerate() {
        let y = 0.36 + n as f32 * 0.17;
        let bar = part(0.77, y, 0.92, y);
        q.hline(bar.x_range(), bar.top(), Stroke::new(1.5, c.track));
        let col = if n == 0 { c.accent } else { c.ink };
        q.circle_filled(pos2(bar.left() + v * bar.width(), bar.top()), 2.4, col);
    }
    let edge = if on {
        Stroke::new(2.0, p.accent)
    } else if hit.hovered() || hit.has_focus() {
        Stroke::new(1.5, p.dim)
    } else {
        Stroke::new(LINE, p.line)
    };
    q.rect_stroke(b, 8.0, edge, StrokeKind::Outside);
    let y = b.bottom() + 13.0;
    let f = if on {
        bold(12.0)
    } else {
        FontId::proportional(12.0)
    };
    let ink = if on || hit.hovered() { p.ink } else { p.dim };
    crate::projects::line(
        ui,
        pos2(b.left() + 2.0, y),
        &s.name,
        f,
        ink,
        b.width() - 4.0,
    );
    hit
}

/* models */
/// Three dots, of which some are full.
fn dots(q: &Painter, at: Pos2, name: &str, n: u8, p: &Palette) -> f32 {
    let g = q.layout_no_wrap(name.into(), FontId::proportional(11.0), p.dim);
    let w = g.size().x;
    q.galley(at - vec2(0.0, g.size().y / 2.0), g, p.dim);
    for i in 0..3 {
        let c = pos2(at.x + w + 9.0 + i as f32 * 8.0, at.y + 0.5);
        q.circle_filled(c, 2.6, if i < n { p.ink } else { p.track });
    }
    w + 34.0
}
fn dashed(q: &Painter, r: Rect, s: Stroke) {
    let r = r.shrink(4.0);
    let corners = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    q.extend(Shape::dashed_line(&corners, s, 5.0, 4.0));
}
fn task_icon(t: Task) -> Icon {
    match t {
        Task::RawNoise => Icon::Mosaic,
        Task::PhotoNoise => Icon::Grid,
        Task::Remove => Icon::Heal,
    }
}
impl App {
    pub fn open_models(&mut self) {
        self.settings.page = Page::Models;
        self.dialog = Some(Dialog::Settings);
    }
    /// The choices from the last time.
    pub fn load_choices(&mut self) {
        for t in Task::ALL {
            models::choose(t, self.cat.setting(t.key()).ok().flatten());
        }
    }
    /// Gives a job to a model. A model that is not here yet is downloaded first, by the browser.
    pub fn use_model(&mut self, t: Task, id: &str) {
        let Some(m) = models::all().into_iter().find(|m| m.id == id) else {
            return;
        };
        if !m.tasks.contains(&t) {
            return self.say(format!("{} cannot do this job", m.name));
        }
        if m.file.is_none() {
            return self.download(id, Some(t));
        }
        models::choose(t, Some(id.into()));
        let r = self.cat.set_setting(t.key(), id);
        self.check(r);
        self.settings.dropped = Some((t, Instant::now()));
        // Photos with AI edits get a new picture.
        self.images.clear();
        self.say(format!("{}: {}", t.label(), m.name));
    }
    fn download(&mut self, id: &str, t: Option<Task>) {
        let mut open = vec![(id.to_string(), t)];
        if models::engine().is_none() && id != models::ENGINE.id {
            open.insert(0, (models::ENGINE.id.into(), None));
        }
        for (id, t) in open {
            let known = models::ITEMS.iter().chain([&models::ENGINE]);
            let Some(i) = known.into_iter().find(|i| i.id == id) else {
                continue;
            };
            if let Err(e) = system::open_link(i.url) {
                return self.say(format!("Cannot open the browser: {e}"));
            }
            self.settings.waiting.retain(|w| w.0 != id);
            self.settings.waiting.push((id, t));
        }
        self.say("Your browser downloads it. Tone adds it when it is ready.");
    }
    /// Takes finished downloads from the Downloads folder. Only files that the user just asked for.
    pub fn take_downloads(&mut self) {
        if self.settings.waiting.is_empty() || self.frame % 60 != 0 {
            return;
        }
        self.ctx.request_repaint_after(Duration::from_secs(1));
        let folder = system::home().join("Downloads");
        for (id, t) in self.settings.waiting.clone() {
            let known = models::ITEMS.iter().chain([&models::ENGINE]);
            let Some(i) = known.into_iter().find(|i| i.id == id) else {
                continue;
            };
            let name = i.url.rsplit('/').next().unwrap_or_default();
            let f = folder.join(name);
            // The browser writes for a while. Before that, the file is too small.
            let least = i.megabytes as u64 * 1_000_000 * 9 / 10;
            if f.metadata().is_ok_and(|m| m.len() > least) {
                self.settings.waiting.retain(|w| w.0 != id);
                self.add_models(&[f]);
                if let Some(t) = t {
                    self.use_model(t, &id);
                }
            }
        }
    }
    pub fn add_models(&mut self, files: &[PathBuf]) {
        let mut added = vec![];
        for f in files {
            match models::add(f) {
                Ok((id, name)) => {
                    self.settings.waiting.retain(|w| w.0 != id);
                    let new = id.starts_with("addon:");
                    added.push(if new {
                        format!("{name}. Drag it onto a job to use it")
                    } else {
                        name
                    });
                }
                Err(e) => return self.say(format!("{e:#}")),
            }
        }
        // The open photo can now show edits that needed the model.
        self.images.clear();
        self.say(format!("Added {}", added.join(", ")));
    }
    fn models_page(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let all = models::all();
        self.engine_row(ui);
        ui.add_space(10.0);
        head(ui, "What each job uses");
        let mouse = ui.input(|i| i.pointer.latest_pos());
        let drag = self
            .settings
            .drag
            .clone()
            .and_then(|d| all.iter().find(|m| m.id == d));
        let gap = 10.0;
        let w = (ui.available_width() - 2.0 * gap) / 3.0;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
        let mut give: Option<(Task, String)> = None;
        for (n, t) in Task::ALL.into_iter().enumerate() {
            let r = Rect::from_min_size(row.min + vec2(n as f32 * (w + gap), 0.0), vec2(w, 96.0));
            let over = drag.is_some() && mouse.is_some_and(|m| r.contains(m));
            if let Some(id) = self.slot(ui, r, t, &all, drag, over) {
                give = Some((t, id));
            }
            if over
                && ui.input(|i| i.pointer.any_released())
                && let Some(m) = drag.filter(|m| m.tasks.contains(&t))
            {
                give = Some((t, m.id.clone()));
            }
        }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Models").font(bold(12.5)));
            note(ui, "Drag one onto a job, or click it");
        });
        ui.add_space(4.0);
        let w = (ui.available_width() - gap) / 2.0;
        let h = 74.0;
        let rows = all.len().div_ceil(2) as f32;
        let (box_, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), rows * (h + gap) - gap),
            Sense::hover(),
        );
        let mut act = None;
        for (n, m) in all.iter().enumerate() {
            let at = vec2((n % 2) as f32 * (w + gap), (n / 2) as f32 * (h + gap));
            let r = Rect::from_min_size(box_.min + at, vec2(w, h));
            let wait = self.settings.waiting.iter().any(|x| x.0 == m.id);
            let s = model_card(ui, r, m, wait, drag.is_some_and(|d| d.id == m.id));
            if s.drag_started() {
                self.settings.drag = Some(m.id.clone());
            }
            let menu = |ui: &mut Ui| model_menu(ui, m);
            if let Some(Some(a)) = Popup::menu(&s).show(menu).map(|x| x.inner) {
                act = Some((a, m.id.clone()));
            }
        }
        if let Some(m) = drag {
            if let Some(at) = mouse {
                ghost(ui, at, m);
            }
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if ui.input(|i| !i.pointer.any_down()) {
                self.settings.drag = None;
            }
        }
        match act {
            Some((CardAct::Use(t), id)) => give = Some((t, id)),
            Some((CardAct::About, id)) => {
                let page = all.iter().find(|m| m.id == id).map(|m| m.page.clone());
                if let Some(u) = page
                    && let Err(e) = system::open_link(&u)
                {
                    self.say(format!("Cannot open the browser: {e}"));
                }
            }
            Some((CardAct::Remove, id)) => {
                let r = models::remove(&id);
                if self.check(r).is_some() {
                    photo_ai::release();
                    self.images.clear();
                }
            }
            None => {}
        }
        if let Some((t, id)) = give {
            self.use_model(t, &id);
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let tip = "A file that you downloaded, an add-on (zip) or a darktable model (dtmodel). You can also drop it here.";
            if line_button(ui, "Add a model file").hint(tip).clicked()
                && let Some(v) = rfd::FileDialog::new()
                    .set_directory(system::home().join("Downloads"))
                    .pick_files()
            {
                self.add_models(&v);
            }
            if line_button(ui, "Open folder").clicked()
                && let Some(f) = models::folder()
            {
                let _ = std::fs::create_dir_all(f).and_then(|_| system::open_folder(f));
            }
            if line_button(ui, "How to make an add-on").hint("Opens the guide in your browser").clicked() {
                let _ = system::open_link("https://github.com/AidanInceer/tone/blob/main/docs/ADD-ONS.md");
            }
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Models run on this computer, and your photos stay here. The ones with dots are tested with Tone on Windows.").size(11.5).color(p.dim));
    }
    fn engine_row(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let e = &models::ENGINE;
        let here = models::engine().is_some();
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        ui.painter().rect(
            r,
            9.0,
            p.head,
            Stroke::new(LINE, p.line),
            StrokeKind::Inside,
        );
        let c = pos2(r.left() + 18.0, r.center().y);
        // Green when all is well, and a ring when something is missing.
        if here {
            ui.painter()
                .circle_filled(c, 4.5, Color32::from_rgb(0x46, 0xa7, 0x58));
        } else {
            ui.painter()
                .circle_stroke(c, 4.0, Stroke::new(1.6, p.accent));
        }
        let x = r.left() + 34.0;
        let room = r.width() - 150.0;
        let f = FontId::proportional(11.5);
        crate::projects::line(
            ui,
            pos2(x, r.center().y - 8.0),
            e.name,
            bold(12.5),
            p.ink,
            room,
        );
        let wait = self.settings.waiting.iter().any(|w| w.0 == e.id);
        let t = match (here, photo_ai::device(), wait) {
            (true, Some(d), _) => format!("Ready. It runs on {d}."),
            (true, None, _) => "Ready. It starts when a photo needs it.".into(),
            (_, _, true) => "Waiting for the download".into(),
            _ => format!("{} {} MB, {}.", e.what, e.megabytes, e.licence),
        };
        crate::projects::line(ui, pos2(x, r.center().y + 8.0), &t, f, p.dim, room);
        if !here {
            let b = Rect::from_min_max(
                pos2(r.right() - 100.0, r.top()),
                pos2(r.right() - 12.0, r.bottom()),
            );
            let l = Layout::right_to_left(Align::Center);
            let hit = ui.scope_builder(UiBuilder::new().max_rect(b).layout(l), |ui| {
                solid_button(ui, "Download", true)
                    .hint("Opens your browser")
                    .clicked()
            });
            if hit.inner {
                self.download(e.id, None);
            }
        }
    }
    /// One job and its model. Returns the model that the user chose from the menu.
    fn slot(
        &self,
        ui: &mut Ui,
        r: Rect,
        t: Task,
        all: &[Model],
        drag: Option<&Model>,
        over: bool,
    ) -> Option<String> {
        let p = pal(ui);
        let now = models::chosen(t);
        let fits = drag.is_some_and(|m| m.tasks.contains(&t));
        let s = ui.interact(r, ui.scope_id().with(("job", t)), Sense::click());
        let name = now.as_ref().map_or("no model", |m| m.name.as_str());
        s.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}: {name}", t.label())));
        let lit = ui
            .ctx()
            .animate_bool_responsive(s.id.with("lit"), fits && over);
        let q = ui.painter();
        let r = r.expand(lit * 2.0);
        let mut fill = p.head;
        if fits {
            fill = skins::mix(p.head, p.accent, 0.08 + 0.12 * lit);
        } else if s.hovered() && drag.is_none() {
            fill = skins::mix(p.head, p.ink, 0.04);
        }
        let edge = if fits { p.accent } else { p.line };
        q.rect(r, 11.0, fill, Stroke::new(LINE, edge), StrokeKind::Inside);
        if now.is_none() || fits {
            dashed(
                q,
                r,
                Stroke::new(1.2, if fits { p.accent } else { p.track }),
            );
        }
        // A ring that grows and fades when a model lands here.
        if let Some((_, at)) = self.settings.dropped.filter(|d| d.0 == t) {
            let k = at.elapsed().as_secs_f32() / 0.55;
            if k < 1.0 {
                let line = Stroke::new(2.5 * (1.0 - k), p.accent.gamma_multiply(1.0 - k));
                q.rect_stroke(r.expand(9.0 * k), 11.0 + 9.0 * k, line, StrokeKind::Outside);
                ui.ctx().request_repaint();
            }
        }
        let quiet = if drag.is_some() && !fits { 0.4 } else { 1.0 };
        let (ink, dim) = (p.ink.gamma_multiply(quiet), p.dim.gamma_multiply(quiet));
        let x = r.left() + 13.0;
        icon(
            q,
            Rect::from_min_size(pos2(x, r.top() + 12.0), Vec2::splat(14.0)),
            task_icon(t),
            dim,
        );
        let room = r.width() - 26.0;
        let f = FontId::proportional;
        crate::projects::line(
            ui,
            pos2(x + 20.0, r.top() + 19.0),
            t.label(),
            f(11.5),
            dim,
            room - 36.0,
        );
        let c = Rect::from_center_size(pos2(r.right() - 18.0, r.top() + 19.0), Vec2::splat(12.0));
        icon(q, c, Icon::ChevronDown, dim);
        match &now {
            _ if fits && over => {
                let t = format!("Use {}", drag.unwrap().name);
                crate::projects::line(ui, pos2(x, r.top() + 48.0), &t, bold(14.0), p.ink, room);
            }
            Some(m) => {
                crate::projects::line(ui, pos2(x, r.top() + 46.0), &m.name, bold(14.0), ink, room);
                let y = r.top() + 72.0;
                if m.tested() && quiet == 1.0 {
                    let w = dots(ui.painter(), pos2(x, y), "Quality", m.quality, &p);
                    dots(ui.painter(), pos2(x + w + 6.0, y), "Speed", m.speed, &p);
                } else if quiet == 1.0 {
                    crate::projects::line(ui, pos2(x, y), "Not tested by Tone", f(11.0), dim, room);
                }
            }
            None => {
                crate::projects::line(
                    ui,
                    pos2(x, r.top() + 48.0),
                    "Drag a model here",
                    bold(13.0),
                    ink,
                    room,
                );
                crate::projects::line(
                    ui,
                    pos2(x, r.top() + 70.0),
                    "or click to choose",
                    f(11.5),
                    dim,
                    room,
                );
            }
        }
        let mut hit = None;
        Popup::menu(&s).show(|ui| {
            ui.set_min_width(210.0);
            for m in all.iter().filter(|m| m.tasks.contains(&t)) {
                let on = now.as_ref().is_some_and(|n| n.id == m.id);
                let side = if m.file.is_some() {
                    String::new()
                } else {
                    format!("Download, {} MB", m.megabytes)
                };
                let b = Button::selectable(on, &m.name).shortcut_text(RichText::new(side).weak());
                if ui.add(b).clicked() {
                    hit = Some(m.id.clone());
                    ui.close();
                }
            }
        });
        hit
    }
}
enum CardAct {
    Use(Task),
    About,
    Remove,
}
fn model_menu(ui: &mut Ui, m: &Model) -> Option<CardAct> {
    ui.set_min_width(230.0);
    let mut hit = None;
    for t in &m.tasks {
        let verb = if m.file.is_some() {
            "Use for"
        } else {
            "Download for"
        };
        if ui.button(format!("{verb}: {}", t.label())).clicked() {
            hit = Some(CardAct::Use(*t));
        }
    }
    ui.separator();
    if m.page.starts_with("https://") && ui.button("About this model").hint(&m.page).clicked() {
        hit = Some(CardAct::About);
    }
    if m.file.is_some() && ui.button("Remove from this computer").clicked() {
        hit = Some(CardAct::Remove);
    }
    if hit.is_some() {
        ui.close();
    }
    hit
}
/// A model that can be dragged. A click opens its menu.
fn model_card(ui: &Ui, r: Rect, m: &Model, wait: bool, away: bool) -> Response {
    let p = pal(ui);
    let s = ui.interact(
        r,
        ui.scope_id().with(("model", &m.id)),
        Sense::click_and_drag(),
    );
    let here = m.file.is_some();
    s.widget_info(|| {
        let t = if here {
            "on this computer"
        } else {
            "not downloaded"
        };
        WidgetInfo::labeled(Role::Button, true, format!("{}, {t}", m.name))
    });
    if s.hovered() && !away {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    let q = ui.painter();
    if away {
        // Its place stays free while the user drags it.
        dashed(q, r, Stroke::new(1.2, p.track));
        return s;
    }
    let t = ui.ctx().animate_bool_responsive(s.id, s.hovered());
    let r = r.translate(vec2(0.0, -1.5 * t));
    let fill = skins::mix(p.head, p.ink, 0.04 * t);
    let edge = skins::mix(p.line, p.track, t);
    q.rect(r, 10.0, fill, Stroke::new(LINE, edge), StrokeKind::Inside);
    // Six dots: this can be moved.
    for i in 0..6 {
        let c = r.left_top() + vec2(11.0 + (i % 2) as f32 * 5.0, 14.0 + (i / 2) as f32 * 5.0);
        q.circle_filled(c, 1.1, skins::mix(p.track, p.dim, t));
    }
    let x = r.left() + 26.0;
    let state = match (here, wait) {
        (true, _) => "On this computer".into(),
        (_, true) => "Downloading".into(),
        _ => format!("Download, {} MB", m.megabytes),
    };
    let f = FontId::proportional;
    let g = q.layout_no_wrap(state, f(11.0), if here || wait { p.dim } else { p.ink });
    let end = r.right() - 12.0 - g.size().x;
    let y = r.top() + 18.0;
    q.galley(pos2(end, y - g.size().y / 2.0), g, p.ink);
    crate::projects::line(ui, pos2(x, y), &m.name, bold(13.0), p.ink, end - x - 8.0);
    let room = r.right() - 12.0 - x;
    crate::projects::line(ui, pos2(x, y + 19.0), &m.what, f(11.5), p.dim, room);
    let y = y + 38.0;
    if m.tested() {
        let w = dots(q, pos2(x, y), "Quality", m.quality, &p);
        let w = w + 8.0 + dots(q, pos2(x + w + 8.0, y), "Speed", m.speed, &p);
        crate::projects::line(
            ui,
            pos2(x + w + 10.0, y),
            &m.licence,
            f(11.0),
            p.dim,
            room - w - 10.0,
        );
    } else {
        let t = format!("Add-on, not tested by Tone. {}", m.licence);
        crate::projects::line(ui, pos2(x, y), &t, f(11.0), p.dim, room);
    }
    s
}
/// The model under the mouse.
fn ghost(ui: &Ui, at: Pos2, m: &Model) {
    let p = look(ui.visuals().dark_mode);
    let q = ui
        .ctx()
        .layer_painter(LayerId::new(Order::Tooltip, Id::unique("dragged model")));
    let g = q.layout_no_wrap(m.name.clone(), bold(13.0), p.ink);
    let r = Rect::from_min_size(at + vec2(10.0, -14.0), g.size() + vec2(44.0, 16.0));
    q.rect_filled(
        r.translate(vec2(0.0, 4.0)).expand(2.0),
        11.0,
        Color32::from_black_alpha(70),
    );
    q.rect(
        r,
        9.0,
        p.raise,
        Stroke::new(1.5, p.accent),
        StrokeKind::Inside,
    );
    let i = Rect::from_center_size(pos2(r.left() + 17.0, r.center().y), Vec2::splat(14.0));
    let what = if m.input == Input::PictureAndMask {
        Icon::Heal
    } else {
        Icon::Mosaic
    };
    icon(&q, i, what, p.accent);
    q.galley(
        pos2(r.left() + 31.0, r.center().y - g.size().y / 2.0),
        g,
        p.ink,
    );
}

/* pages */
impl App {
    /// Files that the user drops while Settings is open. Returns false if they are not for Settings.
    pub fn drop_on_settings(&mut self, files: &[PathBuf]) -> bool {
        if !matches!(self.dialog, Some(Dialog::Settings)) {
            return false;
        }
        let ends = |f: &PathBuf, all: &[&str]| {
            let e = f
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            all.contains(&e.as_str())
        };
        if files.iter().all(|f| ends(f, &["json", "jsonc"])) {
            self.settings.page = Page::Themes;
            self.add_themes(files);
        } else if files
            .iter()
            .all(|f| ends(f, &["zip", "dtmodel", "onnx", "nupkg", "tgz"]))
        {
            self.settings.page = Page::Models;
            self.add_models(files);
        } else {
            self.say("Drop a theme (json) or a model (zip, dtmodel) here");
        }
        true
    }
    /// Draws Settings. Returns false when the user closes it.
    pub fn settings_body(&mut self, ui: &mut Ui) -> bool {
        let p = pal(ui);
        let tall = (ui.ctx().content_rect().height() - 110.0).clamp(380.0, 590.0);
        let mut go = true;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui(vec2(148.0, tall), |ui| {
                ui.set_width(148.0);
                ui.set_height(tall);
                ui.vertical(|ui| {
                    ui.label(RichText::new("Settings").font(bold(15.0)));
                    ui.add_space(12.0);
                    for (page, i, t) in [
                        (Page::General, Icon::Sliders, "General"),
                        (Page::Themes, Icon::Theme, "Themes"),
                        (Page::Models, Icon::Spark, "AI models"),
                        (Page::Files, Icon::Folder, "Files"),
                    ] {
                        if nav(ui, i, t, self.settings.page == page).clicked() {
                            self.settings.page = page;
                        }
                    }
                    if nav(ui, Icon::Keys, "Shortcuts", false).clicked() {
                        self.dialog = Some(Dialog::Keys);
                        go = false;
                    }
                });
            });
            ui.add_space(14.0);
            let line = ui.cursor().min;
            ui.painter()
                .vline(line.x, line.y..=line.y + tall, Stroke::new(LINE, p.line));
            ui.add_space(18.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                let page = self.settings.page;
                ScrollArea::vertical()
                    .id_salt(("settings", page as u8))
                    .max_height(tall - 38.0)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width() - 8.0);
                        match page {
                            Page::General => self.general_page(ui),
                            Page::Themes => self.themes_page(ui),
                            Page::Models => self.models_page(ui),
                            Page::Files => self.files_page(ui),
                        }
                    });
                ui.with_layout(Layout::right_to_left(Align::BOTTOM), |ui| {
                    if solid_button(ui, "Done", true).clicked() {
                        go = false;
                    }
                });
            });
        });
        go
    }
    fn general_page(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Photos without edits").font(bold(12.5)));
        ui.add_space(6.0);
        let [mut profile, mut ca] = self.lens_default;
        let a = check(ui, &mut profile, "Use the lens profile", "");
        let b = check(ui, &mut ca, "Remove chromatic aberration", "");
        if a || b {
            self.lens_default = [profile, ca];
            let v = format!("{}{}", profile as u8, ca as u8);
            let r = self.cat.set_setting("lens", &v);
            self.check(r);
            // Photos without edits start again with the new choice.
            let cur = self.cur.filter(|_| self.mode == Mode::Edit);
            self.hist.retain(|_, h| !h.is_new());
            if let Some(c) = cur {
                self.history(c);
            }
        }
        ui.add_space(2.0);
        let text = "For RAW files whose lens Tone knows. JPEG files stay as they are, because most cameras correct them already.";
        ui.label(RichText::new(text).weak().size(11.5));
        ui.add_space(8.0);
        let ids = self.lens_missing();
        let t = if ids.is_empty() {
            "All edited photos have these corrections".to_string()
        } else {
            format!("Also add to {} with edits", plural(ids.len()))
        };
        ui.add_enabled_ui(!ids.is_empty() && (profile || ca), |ui| {
            let tip =
                "Adds the lens corrections and keeps all other edits. Ctrl+Z in Library undoes it.";
            if line_button(ui, &t).hint(tip).clicked() {
                self.add_lens(&ids);
            }
        });
        ui.add_space(14.0);
        ui.label(RichText::new("Sorting").font(bold(12.5)));
        ui.add_space(6.0);
        let mut on = self.advance;
        let tip = "After stars or a colour label. Pick and reject stay on the photo, so that the same key can undo them.";
        if check(ui, &mut on, "Go to the next photo after a rating", tip) {
            self.advance = on;
            let r = self.cat.set_setting("advance", if on { "1" } else { "0" });
            self.check(r);
        }
        ui.add_space(14.0);
        ui.label(RichText::new("Export").font(bold(12.5)));
        ui.add_space(6.0);
        let mut on = self.to_edits;
        let tip = "You can still choose another folder for one export. If this is off, Export uses the last folder.";
        if check(
            ui,
            &mut on,
            "Export to the Edits folder of each project",
            tip,
        ) {
            self.to_edits = on;
            let r = self
                .cat
                .set_setting("export.edits", if on { "1" } else { "0" });
            self.check(r);
        }
    }
    fn files_page(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Main folder").font(bold(12.5)));
        ui.add_space(2.0);
        let text = "The folder that holds all your trips or projects. Each folder in it is a project in Tone.";
        ui.label(RichText::new(text).weak().size(11.5));
        ui.add_space(4.0);
        let home = self.home();
        ui.horizontal(|ui| {
            let path = home
                .as_ref()
                .map_or(String::new(), |h| h.to_string_lossy().into());
            let buttons = if home.is_some() { 176.0 } else { 74.0 };
            path_box(ui, &path, ui.available_width() - buttons);
            let word = if home.is_some() { "Change" } else { "Choose" };
            if line_button(ui, word).clicked() {
                self.ask_home();
            }
            let tip = "The projects stay, but new folders no longer become projects.";
            if home.is_some() && line_button(ui, "Stop using it").hint(tip).clicked() {
                self.leave_home();
            }
        });
        ui.add_space(14.0);
        ui.label(RichText::new("Folder for added photos").font(bold(12.5)));
        ui.add_space(6.0);
        if self.home().is_some() {
            let text = "Only for projects that are not in the main folder.";
            ui.label(RichText::new(text).weak().size(11.5));
            ui.add_space(2.0);
        }
        let saved = self.cat.setting("import.folder").ok().flatten();
        let old = saved.unwrap_or_else(|| crate::add::tone_folder().to_string_lossy().into());
        let mut f = old.clone();
        folder_row(ui, &mut f);
        if f != old && !f.trim().is_empty() {
            let r = self.cat.set_setting("import.folder", f.trim());
            self.check(r);
        }
        ui.add_space(10.0);
        ui.label(RichText::new("Edit files").font(bold(12.5)));
        ui.add_space(2.0);
        let text = "Tone keeps a small file with all steps and versions of each edited photo here. If you add the photo again, its edits come back.";
        ui.label(RichText::new(text).weak().size(11.5));
        ui.add_space(4.0);
        let old = self
            .work
            .edits
            .lock()
            .unwrap()
            .to_string_lossy()
            .to_string();
        let mut f = old.clone();
        folder_row(ui, &mut f);
        if f != old && std::path::Path::new(f.trim()).is_dir() {
            let r = self.cat.set_setting("edits.folder", f.trim());
            let r = r.and_then(|_| self.cat.write_all_edit_files_again());
            self.check(r);
            *self.work.edits.lock().unwrap() = PathBuf::from(f.trim());
            self.edits_due = true;
        }
    }
}
/// One page in the list on the left.
fn nav(ui: &mut Ui, i: Icon, t: &str, on: bool) -> Response {
    let p = pal(ui);
    let (r, s) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    s.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, t));
    let fill = if on {
        p.chosen()
    } else {
        ui.style().interact(&s).weak_bg_fill
    };
    ui.painter().rect_filled(r, ROUND, fill);
    let ink = if on || s.hovered() { p.ink } else { p.dim };
    let b = Rect::from_center_size(pos2(r.left() + 17.0, r.center().y), Vec2::splat(15.0));
    icon(ui.painter(), b, i, ink);
    let f = FontId::proportional(12.5);
    let at = pos2(r.left() + 33.0, r.center().y);
    ui.painter().text(at, Align2::LEFT_CENTER, t, f, ink);
    s
}
