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
    /// AI models: what they do, and where to get them.
    Models,
    Project {
        old: String,
        new: Project,
    },
    Name {
        what: NameFor,
        text: String,
    },
    Keys,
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
            long_edge: get("export.edge").and_then(|q| q.parse().ok()),
            folder: PathBuf::new(),
            template: get("export.name").unwrap_or_else(|| "{date}_{name}".into()),
            camera_data: get("export.exif").is_none_or(|v| v == "1"),
        };
        a.dialog = Some(Self::Export {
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
fn field(ui: &mut Ui, l: &str, body: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.allocate_ui_with_layout(
            vec2(104.0, 24.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_width(104.0);
                ui.label(RichText::new(l).color(p.dim));
            },
        );
        ui.vertical(body);
    });
    ui.add_space(3.0);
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
fn folder_row(ui: &mut Ui, v: &mut String) {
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
    fn start_export(&mut self, list: &[(i64, Option<String>, usize)], set: &Settings) {
        let mut items = vec![];
        for (id, version, tip) in list {
            let Some(x) = self.photo(*id).cloned() else {
                continue;
            };
            let name = with_version(x.name(), version);
            items.push(ExportItem {
                edit: self.history(*id).commits()[*tip].edit.clone(),
                stem: photo_export::file_stem(&set.template, &name, &x.taken, &x.trip),
                path: x.path,
            });
        }
        self.work.export(items, set.clone());
    }
    /// Exports with the settings of the last export, without asking.
    pub fn export_again(&mut self) {
        Dialog::export(self);
        let Some(Dialog::Export {
            ids, set, folder, ..
        }) = &mut self.dialog
        else {
            return;
        };
        if self.cat.setting("export.folder").ok().flatten().is_none() {
            // Nothing was exported yet, so the user has to choose first.
            return;
        }
        let (ids, mut set, folder) = (ids.clone(), set.clone(), folder.clone());
        self.dialog = None;
        set.folder = PathBuf::from(folder.trim());
        let list: Vec<_> = ids
            .iter()
            .map(|i| (*i, None, self.history(*i).head()))
            .collect();
        self.start_export(&list, &set);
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
        let dark = ctx.theme() == Theme::Dark;
        let (f, c) = if dark {
            (Color32::from_gray(0xf0), Color32::from_gray(0x14))
        } else {
            (Color32::from_gray(0x14), Color32::from_gray(0xfc))
        };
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
    pub fn add_models(&mut self, files: &[PathBuf]) {
        let mut added = vec![];
        for f in files {
            match photo_ai::models::add(f) {
                Ok(i) => added.push(i.name),
                Err(e) => return self.say(format!("{e:#}")),
            }
        }
        // The open photo can now show edits that needed the model.
        self.images.clear();
        self.say(format!("Added {}", added.join(", ")));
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
            Dialog::Name { .. } | Dialog::Remove(_) | Dialog::RemoveProject(_) => 400.0,
            _ => 540.0,
        };
        let p = if ctx.theme() == Theme::Dark {
            0x17
        } else {
            0xfc
        };
        let out = Modal::new(Id::unique("dialog"))
            .frame(
                Frame::new()
                    .fill(Color32::from_gray(p))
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
                        segments(ui, which, &items);
                    });
                }
                field(ui, "Format", |ui| {
                    segments(ui, &mut set.format, &Format::ALL.map(|f| (f, f.label())));
                });
                if set.format == Format::Jpeg {
                    field(ui, "Quality", |ui| {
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
                    });
                }
                field(ui, "Size", |ui| {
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
                field(ui, "Folder", |ui| folder_row(ui, folder));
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
                    !folder.trim().is_empty() && !set.template.trim().is_empty(),
                );
                if ok {
                    for (k, v) in [
                        ("export.folder", folder.clone()),
                        ("export.format", set.format.label().into()),
                        ("export.quality", set.quality.to_string()),
                        (
                            "export.edge",
                            set.long_edge.map_or(String::new(), |v| v.to_string()),
                        ),
                        ("export.name", set.template.clone()),
                        (
                            "export.exif",
                            if set.camera_data { "1" } else { "0" }.into(),
                        ),
                    ] {
                        let _ = self.cat.set_setting(k, &v);
                    }
                    set.folder = PathBuf::from(folder.trim());
                    self.start_export(&list, set);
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
            Dialog::Settings => {
                title(ui, "Settings");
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
                    let tip = "Adds the lens corrections and keeps all other edits. Ctrl+Z in Library undoes it.";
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
                ui.label(RichText::new("Appearance").font(bold(12.5)));
                ui.add_space(6.0);
                let now = self.ctx.options(|o| o.theme_preference);
                let mut t = now;
                let same = format!("Same as {}", crate::system::NAME);
                let items = [
                    (ThemePreference::System, same.as_str()),
                    (ThemePreference::Light, "Light"),
                    (ThemePreference::Dark, "Dark"),
                ];
                if segments(ui, &mut t, &items) {
                    self.ctx.set_theme(t);
                    let name =
                        ["system", "light", "dark"][items.iter().position(|i| i.0 == t).unwrap()];
                    let r = self.cat.set_setting("theme", name);
                    self.check(r);
                }
                ui.add_space(10.0);
                ui.label(RichText::new("Folder for added photos").font(bold(12.5)));
                ui.add_space(6.0);
                let saved = self.cat.setting("import.folder").ok().flatten();
                let old =
                    saved.unwrap_or_else(|| crate::add::tone_folder().to_string_lossy().into());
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
                ui.add_space(12.0);
                !ui.horizontal(|ui| {
                    let mut keys = line_button(ui, "Shortcuts").clicked();
                    if keys {
                        self.dialog = Some(Dialog::Keys);
                    }
                    if line_button(ui, "AI models").clicked() {
                        self.dialog = Some(Dialog::Models);
                        keys = true;
                    }
                    let right = Layout::right_to_left(Align::Center);
                    keys || ui
                        .with_layout(right, |ui| solid_button(ui, "Done", true).clicked())
                        .inner
                })
                .inner
            }
            Dialog::Models => {
                use photo_ai::models;
                title(ui, "AI models");
                ui.label("These free add-ons run on this computer, and your photos stay here. They are tested with Tone on Windows.");
                ui.add_space(10.0);
                let p = pal(ui);
                for i in &models::ITEMS {
                    let here = models::file(i.kind).is_some();
                    ui.horizontal(|ui| {
                        ui.set_height(44.0);
                        ui.vertical(|ui| {
                            ui.add_space(3.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(i.name).font(bold(12.5)));
                                let t = format!("{} MB, {}", i.megabytes, i.licence);
                                ui.label(RichText::new(t).weak().size(11.5));
                            });
                            ui.label(RichText::new(i.what).size(11.5).color(p.dim));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut open = None;
                            if here {
                                ui.label("Added");
                            } else if line_button(ui, "Download")
                                .hint("Opens your browser")
                                .clicked()
                            {
                                open = Some(i.url);
                            }
                            ui.add_space(4.0);
                            let about =
                                Button::new(RichText::new("About").color(p.dim)).frame(false);
                            if ui.add(about).hint(i.page).clicked() {
                                open = Some(i.page);
                            }
                            if let Some(u) = open
                                && let Err(e) = crate::system::open_link(u)
                            {
                                self.say(format!("Cannot open the browser: {e}"));
                            }
                        });
                    });
                }
                ui.add_space(8.0);
                let text = "Download a file, then choose it with \"Add downloaded files\". Tone checks it and puts it in the right place. You can delete the download after that.";
                ui.label(RichText::new(text).weak().size(11.5));
                ui.add_space(12.0);
                !ui.horizontal(|ui| {
                    if solid_button(ui, "Add downloaded files", true).clicked()
                        && let Some(v) = rfd::FileDialog::new()
                            .set_directory(crate::system::home().join("Downloads"))
                            .pick_files()
                    {
                        self.add_models(&v);
                    }
                    let right = Layout::right_to_left(Align::Center);
                    ui.with_layout(right, |ui| line_button(ui, "Done").clicked())
                        .inner
                })
                .inner
            }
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
                let p = pal(ui);
                // Choices in a row. Each has a box, a drawing and a name for screen readers.
                let pick = |ui: &mut Ui, size: Vec2, on: bool, t: &str| {
                    let (r, s) = ui.allocate_exact_size(size, Sense::click());
                    s.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, t));
                    if on || s.hovered() {
                        let c = if on { p.ink } else { p.track };
                        let line = Stroke::new(1.5, c);
                        ui.painter().rect_stroke(r, 7.0, line, StrokeKind::Inside);
                    }
                    (r, s.hint(t).clicked())
                };
                field(ui, "Icon", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                        let (r, hit) =
                            pick(ui, Vec2::splat(34.0), new.mark.is_empty(), "Use a photo");
                        icon(ui.painter(), r.shrink(9.0), Icon::One, p.dim);
                        if hit {
                            new.mark.clear();
                        }
                        for (name, _) in marks::ICONS {
                            let (r, hit) = pick(ui, Vec2::splat(34.0), new.mark == name, name);
                            marks::mark(ui, r.shrink(4.0), name, new.colour);
                            if hit {
                                new.mark = name.into();
                            }
                        }
                    });
                });
                let has_icon = !new.mark.is_empty() && !new.mark.starts_with("flag:");
                field(ui, "Colour", |ui| {
                    ui.add_enabled_ui(has_icon, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (i, c) in marks::COLOURS.into_iter().enumerate() {
                                let on = has_icon && new.colour as usize == i;
                                let (r, hit) =
                                    pick(ui, Vec2::splat(28.0), on, &format!("Colour {}", i + 1));
                                let c = if has_icon { c } else { c.gamma_multiply(0.35) };
                                ui.painter().circle_filled(r.center(), 8.5, c);
                                if hit {
                                    new.colour = i as u8;
                                }
                            }
                        });
                    });
                });
                field(ui, "Flag", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                        for (code, name, _) in marks::FLAGS {
                            let id = format!("flag:{code}");
                            let (r, hit) = pick(ui, vec2(37.0, 28.0), new.mark == id, name);
                            marks::flag(ui, r.shrink(5.0), code);
                            if hit {
                                new.mark = id;
                            }
                        }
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
                            ("Brush size", "[ ]"),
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
