//! Import, export, paste and other dialogs.
use crate::{
    app::*,
    marks,
    theme::{Icon, bold, icon, pal},
    widgets::*,
    work::ExportItem,
};
use eframe::egui::*;
use photo_catalog::Project;
use photo_core::{EditState, Section};
use photo_export::{Format, Settings};
use std::{path::PathBuf, time::Duration};

/// Room for the flags in the dialog of a project. The rest scrolls.
const FLAGS_HIGH: f32 = 132.0;

#[derive(Clone, Copy, PartialEq)]
pub enum NameFor {
    Preset,
    Step,
    Version(usize),
    Mask(usize),
}
/// Which versions of the photos an export writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    Current,
    All,
    /** One version of one photo. */
    Only(usize),
}
pub enum Dialog {
    Add(Box<crate::add::AddForm>),
    Export {
        ids: Vec<i64>,
        set: Settings,
        folder: String,
        which: Which,
        /** Save to `folder`, and not to the Edits folder of each project. */
        elsewhere: bool,
        /** The Edits folders for these photos, and if they are there. */
        edits: Vec<(PathBuf, bool)>,
    },
    Paste {
        to: usize,
        sets: [Vec<i64>; 3],
        names: [String; 3],
        sections: Vec<(Section, bool, bool)>,
    },
    Remove(Vec<i64>),
    RemoveProject(String),
    /// Names of versions that a prune removes.
    Prune(Vec<String>),
    Settings,
    Project {
        old: String,
        new: Project,
    },
    Name {
        what: NameFor,
        text: String,
    },
    Keys,
    /// Makes or renames a folder on disk.
    Folder {
        job: crate::folders::FolderJob,
        text: String,
        /** The icon, or empty for the usual one. */
        mark: String,
    },
    /// Moves or copies photos to a folder from a list.
    Send {
        ids: Vec<i64>,
        copy: bool,
        find: String,
        places: Vec<(crate::folders::Place, usize)>,
    },
    Home(crate::folders::HomeForm),
}
fn pictures() -> PathBuf {
    crate::system::home().join("Pictures")
}

impl Dialog {
    pub fn export(a: &mut App) {
        if a.work.long_job.is_some() {
            return a.say("Wait for the current job to finish");
        }
        let ids = a.targets();
        if ids.is_empty() {
            return a.say("Select photos to export first");
        }
        let get = |k| a.cat.setting(k).ok().flatten();
        let folder = get("export.folder")
            .unwrap_or_else(|| pictures().join("Exports").to_string_lossy().into());
        let set = Settings {
            format: get("export.format")
                .and_then(|f| Format::ALL.into_iter().find(|x| x.label() == f))
                .unwrap_or(Format::Jpeg),
            quality: get("export.quality")
                .and_then(|q| q.parse().ok())
                .unwrap_or(92),
            limit: get("export.limit").and_then(|q| q.parse().ok()),
            long_edge: get("export.edge").and_then(|q| q.parse().ok()),
            folder: PathBuf::new(),
            template: get("export.name").unwrap_or_else(|| "{date}_{name}".into()),
            camera_data: get("export.exif").is_none_or(|v| v == "1"),
        };
        a.dialog = Some(Self::Export {
            elsewhere: !a.to_edits,
            edits: a.edits_folders(&ids),
            ids,
            set,
            folder,
            which: Which::Current,
        });
    }
    pub fn paste(a: &mut App) {
        let Some((_, from, e)) = a.clip.clone() else {
            return a.say("Copy edits from a photo first (Ctrl+C)");
        };
        let at = if a.mode == Mode::Edit {
            a.cur
        } else {
            a.anchor.or(a.sel.first().copied())
        };
        let Some(x) = at.and_then(|i| a.photo(i)).cloned() else {
            return a.say("Select photos to paste to");
        };
        let pick = |f: &dyn Fn(&photo_catalog::Photo) -> bool| {
            a.photos
                .iter()
                .filter(|q| q.id != from && f(q))
                .map(|q| q.id)
                .collect::<Vec<_>>()
        };
        let sets = [
            a.targets().into_iter().filter(|i| *i != from).collect(),
            pick(&|q| q.trip == x.trip && q.day() == x.day()),
            pick(&|q| q.trip == x.trip),
        ];
        let day = crate::library::day_title(x.day());
        a.dialog = Some(Self::Paste {
            to: 0,
            sets,
            names: [
                "Selected photos".into(),
                format!("{}, {day}", x.trip),
                format!("Everything in {}", x.trip),
            ],
            sections: Section::ALL
                .into_iter()
                .map(|s| (s, !s.per_photo(), e.is_changed(s)))
                .collect(),
        });
    }
}
/// One row of a dialog: a name on the left, and its control on the right. All rows have the same rhythm.
pub fn field(ui: &mut Ui, l: &str, body: impl FnOnce(&mut Ui)) {
    const NAME: f32 = 108.0;
    const HIGH: f32 = 28.0;
    let p = pal(ui);
    let r = ui.available_rect_before_wrap();
    let at = pos2(r.left(), r.top() + HIGH / 2.0);
    let f = FontId::proportional(12.5);
    ui.painter().text(at, Align2::LEFT_CENTER, l, f, p.dim);
    let place = UiBuilder::new().max_rect(r.with_min_x(r.left() + NAME));
    let out = ui.scope_builder(place, body);
    // The next row starts at the same distance, also below a control that is not as high.
    let used = out.response.rect.height();
    ui.add_space((HIGH - used).max(0.0) + 6.0);
}
pub fn title(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).font(bold(15.0)));
    ui.add_space(4.0);
    let r = ui.max_rect();
    let y = ui.cursor().top();
    ui.painter()
        .hline(r.x_range(), y, Stroke::new(1.0, pal(ui).track));
    ui.add_space(10.0);
}
/// Buttons at the bottom right. Returns (confirmed, cancelled).
pub fn foot(ui: &mut Ui, ok: &str, on: bool) -> (bool, bool) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let a = solid_button(ui, ok, on).clicked();
            (a, ui.button("Cancel").clicked())
        })
        .inner
    })
    .inner
}
/// The file name of a version, so that versions do not get the same name.
fn with_version(name: String, version: &Option<String>) -> String {
    match version {
        Some(v) => format!("{name} {v}"),
        None => name,
    }
}
/// Shows which Edits folders an export goes to, and says so if Tone has to make one.
fn edits_rows(ui: &mut Ui, edits: &[(PathBuf, bool)]) {
    let p = pal(ui);
    for (f, there) in edits.iter().take(3) {
        let (r, s) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        let q = Rect::from_center_size(r.left_center() + vec2(8.0, 0.0), Vec2::splat(15.0));
        icon(ui.painter(), q, Icon::Folder, p.dim);
        // The project and the folder say enough. The full path is in the hint.
        let mut names: Vec<_> = f
            .iter()
            .rev()
            .take(2)
            .map(|n| n.to_string_lossy())
            .collect();
        names.reverse();
        let mut t = names.join(", ");
        if !there {
            t += " (Tone makes this folder)";
        }
        let at = r.left_center() + vec2(24.0, 0.0);
        let f13 = FontId::proportional(13.0);
        crate::projects::line(ui, at, &t, f13, p.ink, r.width() - 24.0);
        s.hint(f.to_string_lossy());
    }
    if edits.len() > 3 {
        let new = edits[3..].iter().filter(|e| !e.1).count();
        let mut t = format!("and {} more, each in its own project", edits.len() - 3);
        if new > 0 {
            t += &format!(". Tone makes {new} of them");
        }
        ui.label(RichText::new(t).weak());
    }
}
pub fn folder_row(ui: &mut Ui, v: &mut String) {
    ui.horizontal(|ui| {
        ui.add(TextEdit::singleline(v).desired_width(ui.available_width() - 74.0));
        if line_button(ui, "Browse").clicked()
            && let Some(p) = rfd::FileDialog::new().set_directory(&*v).pick_folder()
        {
            *v = p.to_string_lossy().into();
        }
    });
}

impl App {
    /// Exports photos in the background. Each entry is a photo, its version if that is in the name, and a step.
    /// Without a folder, each photo goes to the Edits folder of its project. Returns false if that cannot be.
    fn start_export(
        &mut self,
        list: &[(i64, Option<String>, usize)],
        set: &Settings,
        folder: Option<PathBuf>,
    ) -> bool {
        if folder.is_none() {
            let ids: Vec<i64> = list.iter().map(|l| l.0).collect();
            if !self.make_edits(&ids) {
                return false;
            }
        }
        let mut items = vec![];
        for (id, version, tip) in list {
            let to = folder.clone().or_else(|| self.edits_for(*id));
            let (Some(x), Some(folder)) = (self.photo(*id).cloned(), to) else {
                continue;
            };
            let name = with_version(x.name(), version);
            items.push(ExportItem {
                edit: self.history(*id).commits()[*tip].edit.clone(),
                stem: photo_export::file_stem(&set.template, &name, &x.taken, &x.trip),
                path: x.path,
                folder,
                taken: x.taken,
            });
        }
        self.work.export(items, set.clone());
        true
    }
    /// Exports with the settings of the last export, without asking.
    pub fn export_again(&mut self) {
        Dialog::export(self);
        let Some(Dialog::Export {
            ids,
            set,
            folder,
            elsewhere,
            ..
        }) = &self.dialog
        else {
            return;
        };
        if self.cat.setting("export.format").ok().flatten().is_none() {
            // Nothing was exported yet, so the user has to choose first.
            return;
        }
        let to = elsewhere.then(|| PathBuf::from(folder.trim()));
        let (ids, set) = (ids.clone(), set.clone());
        self.dialog = None;
        let list: Vec<_> = ids
            .iter()
            .map(|i| (*i, None, self.history(*i).head()))
            .collect();
        self.start_export(&list, &set, to);
    }
    /// Forgets photos that left the library.
    fn drop_photos(&mut self, ids: &[i64]) {
        for i in ids {
            self.hist.remove(i);
            self.thumbs.remove(i);
            self.shown.remove(i);
        }
        self.sel.clear();
        self.anchor = None;
        let r = self.reload();
        self.check(r);
    }
    pub fn toast(&mut self, ctx: &Context) {
        let Some((t, at)) = &self.toast else { return };
        let more = if self.toast_folder.is_some() { 6000 } else { 0 };
        let life = Duration::from_millis(2600 + more + t.len() as u64 * 35);
        if at.elapsed() > life {
            self.toast = None;
            return;
        }
        // In the middle of the photo or the grid, not of the window.
        let side = |open: bool, n: usize| if open { self.widths[n] } else { 0.0 };
        let right = side(self.right && self.mode == Mode::Edit, 1);
        let middle = if self.full {
            0.0
        } else {
            (side(self.left, 0) - right) / 2.0
        };
        let p = crate::theme::look(ctx.theme() == Theme::Dark);
        let (f, c) = (p.ink, p.panel);
        Area::new(Id::unique("toast"))
            .order(Order::Tooltip)
            .interactable(self.toast_folder.is_some())
            .anchor(Align2::CENTER_BOTTOM, vec2(middle, -126.0))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(f)
                    .corner_radius(10)
                    .inner_margin(Margin::symmetric(13, 7))
                    .show(ui, |ui| {
                        ui.set_max_width(560.0);
                        let Some(folder) = &self.toast_folder else {
                            ui.label(RichText::new(t).color(c));
                            return;
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t).color(c));
                            ui.add_space(6.0);
                            let b = Button::new(RichText::new("Open folder").color(f));
                            if ui.add(b.fill(c)).clicked() {
                                let _ = crate::system::open_folder(folder);
                            }
                        });
                    });
            });
        ctx.request_repaint_after(life.saturating_sub(at.elapsed()) + Duration::from_millis(20));
    }
    pub fn dialogs(&mut self, ctx: &Context) {
        let Some(mut d) = self.dialog.take() else {
            self.dialog_open = false;
            return;
        };
        // An older message must not cover the dialog. New ones, such as errors, still show.
        if !std::mem::replace(&mut self.dialog_open, true) {
            self.toast = None;
        }
        let width = match d {
            Dialog::Keys => 900.0,
            Dialog::Settings => (ctx.content_rect().width() - 80.0).min(860.0),
            Dialog::Name { .. } | Dialog::Remove(_) | Dialog::RemoveProject(_) => 400.0,
            _ => 540.0,
        };
        let p = crate::theme::look(ctx.theme() == Theme::Dark).panel;
        let out = Modal::new(Id::unique("dialog"))
            .frame(
                Frame::new()
                    .fill(p)
                    .stroke(ctx.style_of(ctx.theme()).visuals.window_stroke)
                    .corner_radius(14)
                    .inner_margin(Margin::same(18)),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                self.dialog_body(ui, &mut d)
            });
        let keep = out.inner && !out.should_close();
        if keep && self.dialog.is_none() {
            self.dialog = Some(d);
        }
    }
    /// Draws the dialog. Returns false when it is finished.
    fn dialog_body(&mut self, ui: &mut Ui, d: &mut Dialog) -> bool {
        match d {
            Dialog::Add(f) => self.add_body(ui, f),
            Dialog::Export {
                ids,
                set,
                folder,
                which,
                elsewhere,
                edits,
            } => {
                // Photo, its version if that is part of the name, and the edits.
                let mut list = vec![];
                let mut most = 1;
                for i in ids.iter() {
                    let h = self.history(*i);
                    let n = h.versions().len();
                    most = most.max(n);
                    match which {
                        Which::All if n > 1 => {
                            let each = h
                                .versions()
                                .iter()
                                .map(|v| (*i, Some(v.name.clone()), v.tip()));
                            list.extend(each);
                        }
                        Which::Only(k) if *k < n => {
                            let v = &h.versions()[*k];
                            list.push((*i, Some(v.name.clone()), v.tip()));
                        }
                        _ => list.push((*i, None, h.head())),
                    }
                }
                title(ui, &format!("Export {}", plural(list.len())));
                if let Which::Only(_) = which {
                    field(ui, "Version", |ui| {
                        ui.label(list[0].1.as_deref().unwrap_or(""));
                    });
                } else if most > 1 {
                    field(ui, "Versions", |ui| {
                        let items = [
                            (Which::Current, "Current one"),
                            (Which::All, "All versions"),
                        ];
                        segments_sized(ui, which, &items, ui.available_width());
                    });
                }
                field(ui, "Format", |ui| {
                    let all = Format::ALL.map(|f| (f, f.label()));
                    segments_sized(ui, &mut set.format, &all, ui.available_width());
                });
                if set.format == Format::Jpeg {
                    let mut by = set.limit.is_some();
                    field(ui, "Set by", |ui| {
                        let all = [(false, "Quality"), (true, "File size")];
                        if segments_sized(ui, &mut by, &all, ui.available_width()) {
                            let last = self.cat.setting("export.mb").ok().flatten();
                            let last = last.and_then(|m| m.parse().ok()).unwrap_or(8.0);
                            set.limit = by.then_some(last);
                        }
                    });
                    match &mut set.limit {
                        None => field(ui, "Quality", |ui| {
                            let mut q = set.quality as f32;
                            slider(
                                ui,
                                Row {
                                    label: "Quality",
                                    min: 40.0,
                                    max: 100.0,
                                    step: 1.0,
                                    default: 92.0,
                                    track: &[],
                                    label_width: 0.0,
                                },
                                &mut q,
                            );
                            set.quality = q as u8;
                        }),
                        Some(mb) => {
                            field(ui, "At most, MB", |ui| {
                                let row = Row {
                                    label: "Megabytes",
                                    min: 1.0,
                                    max: 30.0,
                                    step: 0.5,
                                    default: 8.0,
                                    track: &[],
                                    label_width: 0.0,
                                };
                                let marks = [(2.0, "2 MB"), (8.0, "8 MB"), (20.0, "20 MB")];
                                slider_with(ui, row, mb, &marks);
                                ui.add_space(2.0);
                                let text =
                                    "Each photo gets the best quality that stays below this.";
                                ui.label(RichText::new(text).weak().size(11.5));
                            });
                        }
                    }
                }
                field(ui, "Pixels", |ui| {
                    boxed(ui);
                    let l = |v: Option<u32>| {
                        v.map_or("Full size".to_string(), |v| format!("{v} px long edge"))
                    };
                    ComboBox::from_id_salt("size")
                        .width(220.0)
                        .selected_text(l(set.long_edge))
                        .show_ui(ui, |ui| {
                            for v in [None, Some(4096), Some(2560), Some(2048), Some(1080)] {
                                ui.selectable_value(&mut set.long_edge, v, l(v));
                            }
                        });
                });
                let edits_on = self.to_edits;
                field(ui, "Folder", |ui| {
                    if !*elsewhere {
                        edits_rows(ui, edits);
                    }
                    if edits_on {
                        let tip =
                            "For this export only. The next one goes to the Edits folder again.";
                        check(ui, elsewhere, "Save somewhere else", tip);
                    }
                    if !*elsewhere {
                        return;
                    }
                    folder_row(ui, folder);
                    if edits_on {
                        return;
                    }
                    // The Edits folder is one click away when it is not the default.
                    if let [(f, true)] = &edits[..] {
                        let f = f.to_string_lossy().to_string();
                        if *folder != f
                            && line_button(ui, "Use the Edits folder").hint(&f).clicked()
                        {
                            *folder = f;
                        }
                    }
                });
                field(ui, "File name", |ui| {
                    ui.add(TextEdit::singleline(&mut set.template).desired_width(f32::INFINITY));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Add").weak());
                        for (t, word) in [
                            ("Name", "{name}"),
                            ("Date", "{date}"),
                            ("Project", "{project}"),
                        ] {
                            if line_button(ui, t).clicked() {
                                if !set.template.is_empty() {
                                    set.template.push('_');
                                }
                                set.template += word;
                            }
                        }
                    });
                    if let Some((x, v)) = list.first().and_then(|l| Some((self.photo(l.0)?, &l.1)))
                    {
                        ui.label(
                            RichText::new(format!(
                                "{}.{}",
                                photo_export::file_stem(
                                    &set.template,
                                    &with_version(x.name(), v),
                                    &x.taken,
                                    &x.trip
                                ),
                                set.format.extension()
                            ))
                            .weak(),
                        );
                    }
                });
                if set.format == Format::Jpeg {
                    field(ui, "Metadata", |ui| {
                        check(ui, &mut set.camera_data, "Keep camera data", "");
                    });
                }
                ui.label(RichText::new("Colour space is sRGB. Location is never written. Files are never overwritten.").weak());
                let (ok, no) = foot(
                    ui,
                    &format!("Export {}", plural(list.len())),
                    !(*elsewhere && folder.trim().is_empty()) && !set.template.trim().is_empty(),
                );
                if ok {
                    if *elsewhere {
                        let _ = self.cat.set_setting("export.folder", folder.trim());
                    }
                    for (k, v) in [
                        ("export.format", set.format.label().into()),
                        ("export.quality", set.quality.to_string()),
                        (
                            "export.edge",
                            set.long_edge.map_or(String::new(), |v| v.to_string()),
                        ),
                        (
                            "export.limit",
                            set.limit.map_or(String::new(), |v| v.to_string()),
                        ),
                        ("export.name", set.template.clone()),
                        (
                            "export.exif",
                            if set.camera_data { "1" } else { "0" }.into(),
                        ),
                    ] {
                        let _ = self.cat.set_setting(k, &v);
                    }
                    if let Some(mb) = set.limit {
                        let _ = self.cat.set_setting("export.mb", &mb.to_string());
                    }
                    let to = elsewhere.then(|| PathBuf::from(folder.trim()));
                    if !self.start_export(&list, set, to) {
                        return true;
                    }
                }
                !(ok || no)
            }
            Dialog::Paste {
                to,
                sets,
                names,
                sections,
            } => {
                let (n, _, e) = self.clip.clone().unwrap();
                title(ui, &format!("Paste edits from {n}"));
                field(ui, "Paste to", |ui| {
                    for i in 0..3 {
                        ui.radio_value(to, i, format!("{}   {}", names[i], sets[i].len()));
                    }
                });
                ui.add_space(4.0);
                field(ui, "Include", |ui| {
                    Grid::new("inc")
                        .num_columns(2)
                        .spacing(vec2(26.0, 4.0))
                        .show(ui, |ui| {
                            for (i, (s, on, ch)) in sections.iter_mut().enumerate() {
                                ui.scope(|ui| {
                                    if !*ch {
                                        ui.set_opacity(0.6);
                                    }
                                    check(ui, on, s.label(), "");
                                });
                                if i % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                    ui.horizontal(|ui| {
                        if line_button(ui, "All").clicked() {
                            for s in sections.iter_mut() {
                                s.1 = true;
                            }
                        }
                        if line_button(ui, "None").clicked() {
                            for s in sections.iter_mut() {
                                s.1 = false;
                            }
                        }
                        if line_button(ui, "Only what changed").clicked() {
                            for s in sections.iter_mut() {
                                s.1 = s.2 && !s.0.per_photo();
                            }
                        }
                    });
                });
                let s: Vec<Section> = sections.iter().filter(|s| s.1).map(|s| s.0).collect();
                let (ok, no) = foot(
                    ui,
                    &format!("Paste to {}", plural(sets[*to].len())),
                    !sets[*to].is_empty() && !s.is_empty(),
                );
                if ok {
                    self.bulk(&sets[*to].clone(), &e, &s, &format!("Pasted from {n}"));
                }
                !(ok || no)
            }
            Dialog::Remove(ids) => {
                title(
                    ui,
                    &format!("Remove {} from the library?", plural(ids.len())),
                );
                ui.label("The photo files stay on disk. Their edits, stars, flags and labels are deleted from the library. You cannot undo this.");
                let (ok, no) = foot(ui, "Remove", true);
                if ok {
                    let r = self.cat.forget(ids);
                    if self.check(r).is_some() {
                        self.drop_photos(ids);
                        if self.list().is_empty() {
                            self.source = Source::All;
                        }
                        self.say(format!("Removed {}", plural(ids.len())));
                    }
                }
                !(ok || no)
            }
            Dialog::Prune(names) => {
                title(ui, "Remove the other versions?");
                let list = names.join(", ");
                ui.label(crate::system::keys(&format!("This removes these versions and their steps: {list}. Ctrl+Z brings them back until your next change.")));
                let (ok, no) = foot(ui, "Prune others", true);
                if ok {
                    self.prune(|h| h.prune_others());
                }
                !(ok || no)
            }
            Dialog::Settings => self.settings_body(ui),
            Dialog::Folder { job, text, mark } => self.folder_dialog(ui, job, text, mark),
            Dialog::Home(f) => self.home_dialog(ui, f),
            Dialog::Send {
                ids,
                copy,
                find,
                places,
            } => self.send_dialog(ui, ids, copy, find, places),
            Dialog::RemoveProject(name) => {
                title(ui, "Remove this project?");
                let ids: Vec<i64> = self
                    .photos
                    .iter()
                    .filter(|p| p.trip == *name)
                    .map(|p| p.id)
                    .collect();
                ui.label(RichText::new(name.as_str()).font(bold(13.5)));
                ui.add_space(4.0);
                ui.label(format!("{} and their edits leave Tone. All photo files stay on disk. Tone makes a backup of the library first.", plural(ids.len())));
                let (ok, no) = foot(ui, "Remove project", true);
                if ok {
                    let r = self
                        .cat
                        .backup(&library_file())
                        .and_then(|_| self.cat.remove_project(name));
                    if self.check(r).is_some() {
                        self.drop_photos(&ids);
                        self.source = Source::All;
                        self.say(format!("Removed {name}. Its files are still on disk."));
                    }
                }
                !(ok || no)
            }
            Dialog::Project { old, new } => {
                title(
                    ui,
                    if old.is_empty() {
                        "New project"
                    } else {
                        "Edit project"
                    },
                );
                field(ui, "Name", |ui| {
                    let t = TextEdit::singleline(&mut new.name);
                    ui.add(t.desired_width(f32::INFINITY).char_limit(80));
                });
                let real = self.project(old).is_some_and(|e| self.at_home(e));
                let text = if old.is_empty() {
                    let root = self.projects_root();
                    let root = root.display();
                    format!(
                        "Tone makes a folder with this name in {root}, with Raw and Edits in it."
                    )
                } else if real && new.name.trim() != old {
                    "The folder on disk gets this name too.".into()
                } else {
                    String::new()
                };
                if !text.is_empty() {
                    field(ui, "", |ui| {
                        ui.label(RichText::new(text).weak().size(11.5));
                    });
                }
                field(ui, "Icon", |ui| {
                    // A country in the name gives its flag, so then a photo is a choice of its own.
                    match marks::country(&new.name) {
                        Some(f) => {
                            let none = (&*f, 0, "The flag of the country in the name");
                            marks::picker(ui, &mut new.mark, &mut new.colour, none);
                            let mut photo = new.mark == "photo";
                            if check(ui, &mut photo, "Use a photo in place of the flag", "") {
                                new.mark = if photo { "photo" } else { "" }.into();
                            }
                        }
                        None => {
                            let none = ("photo", 0, "Use a photo");
                            marks::picker(ui, &mut new.mark, &mut new.colour, none);
                        }
                    }
                });
                field(ui, "Flag", |ui| {
                    let area = ScrollArea::vertical()
                        .max_height(FLAGS_HIGH)
                        .min_scrolled_height(FLAGS_HIGH);
                    area.auto_shrink([false, true]).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                            for (code, name, _) in marks::FLAGS {
                                let id = format!("flag:{code}");
                                let size = vec2(37.0, 28.0);
                                let (r, hit) = marks::choice(ui, size, new.mark == id, name);
                                marks::flag(ui, r.shrink(5.0), code);
                                if hit {
                                    new.mark = id;
                                }
                            }
                        });
                    });
                });
                let ok = if old.is_empty() {
                    "Create project"
                } else {
                    "Save"
                };
                let (ok, no) = foot(ui, ok, !new.name.trim().is_empty());
                let done = |a: &mut App| {
                    if old.is_empty() {
                        a.new_project(new.clone())
                    } else {
                        a.change_project(old, new.clone())
                    }
                };
                !(no || ok && done(self))
            }
            Dialog::Name { what, text } => {
                title(
                    ui,
                    match what {
                        NameFor::Preset => "Save edits as a preset",
                        NameFor::Step => "Name this step",
                        NameFor::Version(_) => "Name this version",
                        NameFor::Mask(_) => "Name this mask",
                    },
                );
                let r = ui.add(
                    TextEdit::singleline(text)
                        .desired_width(f32::INFINITY)
                        .hint_text("Name")
                        .char_limit(40),
                );
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let good = !text.trim().is_empty();
                let (ok, no) = foot(ui, "Save", good);
                if (ok || enter) && good {
                    let n = text.trim().to_string();
                    if let NameFor::Version(i) = *what {
                        self.versions(|h| h.rename_version(i, &n));
                    } else if let NameFor::Mask(i) = *what {
                        let mut e = self.edit();
                        if let Some(m) = e.masks.get_mut(i) {
                            m.name = Some(n);
                            self.set(e, format!("Rename mask {}", i + 1));
                        }
                    } else if *what == NameFor::Preset {
                        let mut e = EditState::default();
                        let from = self.edit();
                        for s in Section::ALL.into_iter().filter(|s| !s.per_photo()) {
                            e.copy_section(&from, s);
                        }
                        let r = self.cat.save_preset(&n, &e);
                        if self.check(r).is_some() {
                            self.presets.retain(|x| x.0 != n);
                            self.presets.push((n.clone(), e));
                            self.say(format!("Saved preset {n}"));
                        }
                    } else {
                        self.name_step(n);
                    }
                    return false;
                }
                !(ok || no)
            }
            Dialog::Keys => {
                title(ui, "Shortcuts");
                let g: [(&str, &[(&str, &str)]); 4] = [
                    (
                        "Views, bottom left",
                        &[
                            ("Cascade", "Z"),
                            ("By day", "X"),
                            ("Project folders", "C"),
                            ("Compare", "V"),
                            ("One photo", "B"),
                            ("Next sort order", "N"),
                            ("Stacked, split", "Alt+Y, Shift+Y"),
                            ("Library, edit", "G, Enter"),
                            ("The same", "mouse back, forward"),
                            ("Next, previous", "Right, Left"),
                            ("Scroll fast", "middle button"),
                        ],
                    ),
                    (
                        "Rate, middle",
                        &[
                            ("Stars", "1 to 5, 0"),
                            ("Colour label", "6 to 9"),
                            ("Pick, reject, clear", "A, S, D"),
                            ("Copy edits", "Ctrl+C"),
                            ("Paste edits", "Ctrl+V"),
                            ("Choose what to paste", "Ctrl+Shift+V"),
                            ("Select all", "Ctrl+A"),
                            ("Select many", "drag a frame"),
                            ("Move to a folder", "drag selected"),
                            ("Copy to a folder", "Ctrl+drag"),
                            ("Remove from the library", "Del"),
                            ("Reset all edits", "Ctrl+Shift+R"),
                        ],
                    ),
                    (
                        "Screen, bottom right",
                        &[
                            ("Fit or 100%", "M, wheel"),
                            ("Filmstrip", ","),
                            ("Show the original", "."),
                            ("Full screen", "/, F"),
                            ("Side panels", "Tab"),
                            ("Clipping", "J"),
                            ("Undo, redo", "Ctrl+Z, Ctrl+Shift+Z"),
                            ("Add photos, export", "Ctrl+I, Ctrl+E"),
                            ("Export again", "Ctrl+Shift+E"),
                        ],
                    ),
                    (
                        "Tools, top right",
                        &[
                            ("Adjust", "Q"),
                            ("Crop", "W"),
                            ("Heal", "E"),
                            ("Mask", "R"),
                            ("Swap crop shape", "T"),
                            ("Next guide, turn it", "O, Shift+O"),
                            ("Show the mask", "O"),
                            ("Brush size", "Ctrl+wheel, [ ]"),
                            ("White balance picker", "I"),
                            ("Auto tone", "Ctrl+U"),
                        ],
                    ),
                ];
                ui.columns(4, |c| {
                    for (u, (t, k)) in c.iter_mut().zip(g) {
                        u.label(RichText::new(t).font(bold(12.5)));
                        u.add_space(4.0);
                        for (l, s) in k {
                            u.horizontal(|ui| {
                                ui.set_height(24.0);
                                ui.label(*l);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.add_space(14.0);
                                    let mut back: Vec<&str> = s.split(", ").collect();
                                    back.reverse();
                                    key_caps(ui, &back.join(", "));
                                });
                            });
                        }
                    }
                });
                ui.add_space(6.0);
                !ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        solid_button(ui, "Close", true).clicked()
                    })
                    .inner
                })
                .inner
            }
        }
    }
}
