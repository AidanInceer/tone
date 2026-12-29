//! The library: sidebar, photo grid and action bar.
use crate::{
    app::*,
    bar::{label_list, tool},
    dialogs::Dialog,
    layout,
    marks::{LABELS, star},
    projects::line,
    theme::{Icon, ROUND, bold, icon, logo, pal},
    widgets::*,
};
use eframe::egui::*;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
/// "2026-10-04" to "4 October 2026".
pub fn day_title(d: &str) -> String {
    let p: Vec<usize> = d.split('-').filter_map(|x| x.parse().ok()).collect();
    match p[..] {
        [y, m, d] if (1..=12).contains(&m) => format!("{d} {} {y}", MONTHS[m - 1]),
        _ => "No date".into(),
    }
}
pub fn frame(ui: &Ui, fill: Color32, m: Margin) -> Frame {
    let _ = ui;
    Frame::new().fill(fill).inner_margin(m)
}

impl App {
    pub fn side_row(&mut self, ui: &mut Ui, s: Source, i: Option<Icon>, label: &str, n: usize) {
        let p = pal(ui);
        let on = self.source == s;
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 27.0), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, label));
        let v = ui.style().interact(&resp);
        ui.painter().rect_filled(
            r,
            ROUND,
            if on {
                ui.visuals().widgets.active.weak_bg_fill
            } else {
                v.weak_bg_fill
            },
        );
        if let Some(i) = i {
            icon(
                ui.painter(),
                Rect::from_min_size(pos2(r.left() + 8.0, r.center().y - 7.5), Vec2::splat(15.0)),
                i,
                p.ink,
            );
        }
        ui.painter().text(
            pos2(
                r.left() + if i.is_some() { 31.0 } else { 52.0 },
                r.center().y,
            ),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.5),
            p.ink,
        );
        ui.painter().text(
            pos2(r.right() - 8.0, r.center().y),
            Align2::RIGHT_CENTER,
            n,
            FontId::proportional(12.0),
            p.dim,
        );
        if resp.clicked() {
            self.source = s;
            self.sel.clear();
            self.scroll_to = self.list().first().copied();
        }
    }
    fn sidebar(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        if button_grid(
            ui,
            1,
            &[(
                Icon::Import,
                "Add photos",
                false,
                "Add photos, or drop files on the window (Ctrl+I)",
            )],
        )
        .is_some()
        {
            Dialog::add(self);
        }
        ui.add_space(8.0);
        let count =
            |f: &dyn Fn(&photo_catalog::Photo) -> bool| self.photos.iter().filter(|x| f(x)).count();
        let (all, picks, edited) = (
            self.photos.len(),
            count(&|x| x.flag > 0),
            count(&|x| x.edited),
        );
        let rejected = count(&|x| x.flag < 0);
        let mut open = !self.ui.closed.contains("Library");
        tray(
            ui,
            "Library",
            &mut open,
            false,
            |_, _| {},
            |ui| {
                self.side_row(ui, Source::All, Some(Icon::Grid), "All photos", all);
                self.side_row(ui, Source::Picks, Some(Icon::PickFlag), "Picks", picks);
                // Only there when it has photos, so that they can go in one step.
                if rejected > 0 || self.source == Source::Rejected {
                    let i = Some(Icon::RejectFlag);
                    self.side_row(ui, Source::Rejected, i, "Rejected", rejected);
                }
                self.side_row(ui, Source::Edited, Some(Icon::Sliders), "Edited", edited);
            },
        );
        self.set_open("Library", open);
        self.projects_tray(ui);
    }
    fn no_photos(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            let (mark, _) = ui.allocate_exact_size(Vec2::splat(84.0), Sense::hover());
            logo(ui.painter(), mark, p.ink);
            ui.add_space(12.0);
            ui.label(RichText::new("Welcome to Tone").font(bold(22.0)));
            let text = "Add a folder or a memory card. You can also drop files here.";
            ui.label(RichText::new(text).color(p.dim));
            ui.add_space(10.0);
            if solid_button(ui, "Add photos", true).clicked() {
                Dialog::add(self);
            }
        });
    }
    pub fn library_view(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        self.bar_panel(ui);
        let mut open = self.left;
        Panel::left("side")
            .resizable(false)
            .exact_size(self.widths[0])
            .frame(frame(ui, p.base, Margin::symmetric(10, 10)))
            .show_collapsible(ui, &mut open, |ui| {
                ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| self.sidebar(ui));
            });
        let area = ui.available_rect_before_wrap();
        CentralPanel::default()
            .frame(frame(
                ui,
                p.panel,
                Margin {
                    left: 22,
                    right: 10,
                    top: 18,
                    bottom: 0,
                },
            ))
            .show(ui, |ui| {
                if self.photos.is_empty() && self.projects.is_empty() {
                    return self.no_photos(ui);
                }
                let folders = self.view == View::Folders && self.source == Source::All;
                let title = match &self.source {
                    Source::All if folders => "Projects".into(),
                    Source::All => "All photos".into(),
                    Source::Picks => "Picks".into(),
                    Source::Rejected => "Rejected".into(),
                    Source::Edited => "Edited".into(),
                    Source::Project(t) => t.clone(),
                    Source::Day(t, d) => format!("{t}, {}", day_title(d)),
                };
                ui.horizontal(|ui| {
                    ui.set_height(32.0);
                    if self.view == View::Folders && !folders {
                        let tip = "Back to all projects";
                        if icon_button(ui, Icon::ChevronLeft, "", false, tip).clicked() {
                            self.source = Source::All;
                            self.sel.clear();
                        }
                    }
                    let (r, _) = ui.allocate_exact_size(vec2(0.0, 32.0), Sense::hover());
                    // Inside a project, and when the left panel is closed, the title row has its own buttons.
                    let inside = matches!(self.source, Source::Project(_));
                    let wide = ui.available_width() > 860.0;
                    let own = match (folders, inside, self.left) {
                        (true, ..) => 350.0,
                        (_, true, _) => {
                            if wide {
                                166.0
                            } else {
                                122.0
                            }
                        }
                        (_, _, false) => {
                            if wide {
                                128.0
                            } else {
                                84.0
                            }
                        }
                        _ => 0.0,
                    };
                    let more = if self.source == Source::Rejected {
                        100.0
                    } else {
                        0.0
                    };
                    let filters = own + more + if folders { 0.0 } else { 400.0 };
                    let room = ui.available_width() - filters - 18.0;
                    let w = line(ui, r.left_center(), &title, bold(24.0), p.ink, room);
                    let count = if folders {
                        self.projects.len()
                    } else {
                        self.sel.len()
                    };
                    let sub = match (folders, count) {
                        (true, 1) => "1 project".into(),
                        (true, n) => format!("{n} projects"),
                        (_, 0) => String::new(),
                        (_, n) => format!("{n} selected"),
                    };
                    let at = r.left_center() + vec2(w + 14.0, 3.0);
                    line(
                        ui,
                        at,
                        &sub,
                        FontId::proportional(12.5),
                        p.dim,
                        room - w - 14.0,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(12.0);
                        if let Source::Project(t) = self.source.clone() {
                            self.project_options(ui, &t);
                        }
                        if self.source == Source::Rejected {
                            let ids = self.list();
                            let b = line_button(ui, "Remove all");
                            let tip =
                                "Takes these photos out of the library. The files stay on disk.";
                            if b.hint(tip).clicked() && !ids.is_empty() {
                                self.dialog = Some(Dialog::Remove(ids));
                            }
                            ui.add_space(6.0);
                        }
                        if own > 0.0 {
                            let b = if wide || folders { "Add photos" } else { "+" };
                            if solid_button(ui, b, true)
                                .hint("Add photos (Ctrl+I)")
                                .clicked()
                            {
                                Dialog::add(self);
                            }
                        }
                        if folders {
                            ui.add_space(2.0);
                            let tip = "Show a folder as a project. Its files stay where they are.";
                            if line_button(ui, "Link folder").hint(tip).clicked() {
                                Dialog::link(self);
                            }
                            if line_button(ui, "New project").clicked() {
                                self.ask_new_project();
                            }
                            return;
                        }
                        if own > 0.0 {
                            ui.add_space(6.0);
                        }
                        let (b, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                        let on = self.label_filter;
                        let s = tool(ui, b, Icon::None, false, true, "Show one colour label");
                        if on > 0 {
                            ui.painter()
                                .circle_filled(b.center(), 6.5, LABELS[on as usize - 1].1);
                        } else {
                            let line = Stroke::new(1.5, p.dim);
                            ui.painter().circle_stroke(b.center(), 5.8, line);
                        }
                        Popup::menu(&s).show(|ui| {
                            if let Some(n) = label_list(ui, on, "All labels") {
                                self.label_filter = n;
                            }
                        });
                        ui.add_space(4.0);
                        let items = [
                            (Filter::All, "All"),
                            (Filter::Picks, "Picks"),
                            (Filter::Stars, "3+ stars"),
                            (Filter::Raw, "RAW"),
                            (Filter::Unedited, "Not edited"),
                        ];
                        segments_sized(ui, &mut self.filter, &items, 340.0);
                    });
                });
                ui.add_space(6.0);
                if folders {
                    self.folder_view(ui);
                } else {
                    self.grid(ui);
                }
            });
        self.panel_edge(ui, area, true);
    }
    fn grid(&mut self, ui: &mut Ui) {
        // Lay out everything first (fast, numbers only). Then draw only what is on screen.
        let list = self.list();
        if list.is_empty() {
            let p = pal(ui);
            let text = match &self.source {
                Source::Project(t) if !self.photos.iter().any(|x| x.trip == *t) => {
                    if self.project(t).is_some_and(|e| e.link.is_none()) {
                        ui.vertical_centered(|ui| {
                            ui.add_space(ui.available_height() * 0.3);
                            ui.label(RichText::new("This project is empty").font(bold(16.0)));
                            ui.label(RichText::new("Add photos, or drop them here.").color(p.dim));
                            ui.add_space(8.0);
                            if solid_button(ui, "Add photos", true).clicked() {
                                Dialog::add(self);
                            }
                        });
                        return;
                    }
                    "No photos here yet. Photos in the linked folder appear as Tone reads them."
                }
                _ => "No photos match this filter. Choose All to see every photo here.",
            };
            ui.label(RichText::new(text).color(p.dim));
            return;
        }
        let gap = 7.0;
        let width = ui.available_width() - 14.0;
        let shape = |id: &i64| {
            let t = self.thumbs.get(id).and_then(|t| t.tex.as_ref());
            t.map_or_else(|| self.photo(*id).unwrap().aspect(), |t| t.aspect_ratio())
                .clamp(0.3, 3.5)
        };
        let mut heads: Vec<(Rect, &[i64])> = vec![];
        let (places, height) = if self.view == View::Cascade {
            let shapes: Vec<f32> = list.iter().map(shape).collect();
            layout::cascade(&shapes, width, self.cell * 1.3, gap)
        } else {
            // Days only make sense in the order of time.
            let days = self.sort.0 == Sort::Taken;
            let key = |i: i64| {
                let x = self.photo(i).unwrap();
                (x.day(), x.trip.as_str())
            };
            let sets: Vec<&[i64]> = if days {
                list.chunk_by(|a, b| key(*a) == key(*b)).collect()
            } else {
                vec![&list[..]]
            };
            let shapes: Vec<Vec<f32>> =
                sets.iter().map(|s| s.iter().map(shape).collect()).collect();
            let head = if days { 32.0 } else { 0.0 };
            let (g, h) = layout::groups(&shapes, width, self.cell, gap, head);
            if days {
                heads = g.iter().zip(&sets).map(|(g, s)| (g.head, *s)).collect();
            }
            (g.into_iter().flat_map(|g| g.photos).collect(), h)
        };
        let mut area = ScrollArea::vertical()
            .auto_shrink(false)
            .id_salt(("grid", format!("{:?}{:?}", self.source, self.view)));
        let keep = ui.scope_id().with("top");
        if let Some(id) = self.scroll_to.take()
            && let Some(n) = list.iter().position(|q| *q == id)
        {
            let (r, view) = (places[n], ui.available_height());
            let top: f32 = ui.data(|d| d.get_temp(keep)).unwrap_or(0.0);
            if r.top() < top + 20.0 || r.bottom() > top + view {
                area = area.vertical_scroll_offset((r.top() - view * 0.35).max(0.0));
            }
        }
        #[cfg(feature = "shots")]
        if let Some(k) = self.shots.scroll.take() {
            area = area.vertical_scroll_offset(k * height);
        }
        let out = area.show_viewport(ui, |ui, view| {
            ui.set_height(height + 20.0);
            let o = ui.max_rect().min.to_vec2();
            for (r, ids) in heads.iter().filter(|h| h.0.intersects(view)) {
                self.day_head(ui, r.translate(o), ids);
            }
            for (id, r) in list.iter().zip(&places).filter(|x| x.1.intersects(view)) {
                self.cell(ui, *id, r.translate(o), true);
            }
        });
        ui.data_mut(|d| d.insert_temp(keep, out.state.clamped_offset().y));
    }
    /// The title of a day. A click selects its photos.
    fn day_head(&mut self, ui: &mut Ui, r: Rect, ids: &[i64]) {
        let p = pal(ui);
        let Some(x) = self.photo(ids[0]) else { return };
        let (day, trip) = (day_title(x.day()), x.trip.clone());
        let id = ui.scope_id().with(("day", x.day(), &trip));
        let s = ui.interact(r, id, Sense::click());
        s.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Select {day}")));
        let y = r.center().y + 2.0;
        let w = line(
            ui,
            pos2(r.left() + 1.0, y),
            &day,
            bold(12.5),
            p.ink,
            r.width(),
        );
        let sub = match (s.hovered(), &self.source) {
            (true, _) => format!("Select {}", plural(ids.len())),
            (_, Source::Project(_) | Source::Day(..)) => plural(ids.len()),
            _ => trip,
        };
        let ink = if s.hovered() { p.ink } else { p.dim };
        let left = r.left() + w + 10.0;
        line(
            ui,
            pos2(left, y),
            &sub,
            FontId::proportional(12.5),
            ink,
            r.right() - left,
        );
        if s.clicked() {
            if !ui.input(|i| i.modifiers.command) {
                self.sel.clear();
            }
            self.sel.extend(ids);
            self.anchor = ids.first().copied();
        }
    }
    /// One thumbnail.
    pub fn cell(&mut self, ui: &mut Ui, id: i64, r: Rect, tags: bool) {
        let p = pal(ui);
        let t = self.thumb(id);
        let (name, rating, flag, edited, label, away) = match self.photo(id) {
            Some(x) => (
                x.name(),
                x.rating,
                x.flag,
                x.edited,
                x.label,
                (x.online, x.missing),
            ),
            None => return,
        };
        let on = self.sel.contains(&id);
        let s = ui.interact(r, ui.scope_id().with(("ph", id)), Sense::click());
        s.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &name));
        let q = ui.painter_at(r.expand(3.0));
        let tint = if flag < 0 || away.1 {
            Color32::from_white_alpha(70)
        } else {
            Color32::WHITE
        };
        match t {
            Some((tex, _)) => {
                q.add(
                    epaint::RectShape::filled(r, 6.0, tint)
                        .with_texture(tex, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))),
                );
            }
            None => {
                q.rect_filled(r, 6.0, p.raise);
            }
        }
        if tags {
            if away.0 || away.1 {
                let c = r.right_top() + vec2(-15.0, 15.0);
                q.circle_filled(c, 10.0, Color32::from_black_alpha(130));
                let i = if away.1 { Icon::Close } else { Icon::Cloud };
                icon(
                    &q,
                    Rect::from_center_size(c, Vec2::splat(12.0)),
                    i,
                    Color32::WHITE,
                );
            }
            if rating > 0 || flag != 0 || label > 0 || edited || s.hovered() || on {
                // A soft shade behind the text, inside the rounded corners.
                let shade = Rect::from_min_max(pos2(r.left(), r.bottom() - 22.0), r.max);
                let round = CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 6,
                    se: 6,
                };
                q.rect_filled(shade, round, Color32::from_black_alpha(105));
                let y = r.bottom() - 11.0;
                let mut x = r.left() + 8.0;
                if flag != 0 {
                    let i = if flag > 0 {
                        Icon::PickFlag
                    } else {
                        Icon::RejectFlag
                    };
                    let b = Rect::from_center_size(pos2(x + 5.0, y), Vec2::splat(12.0));
                    icon(&q, b, i, Color32::WHITE);
                    x += 16.0;
                }
                if label > 0 {
                    q.circle_filled(pos2(x + 4.0, y), 4.2, LABELS[label as usize - 1].1);
                    x += 13.0;
                }
                let mut end = r.right() - 8.0;
                if edited {
                    let b = Rect::from_center_size(pos2(end - 6.0, y), Vec2::splat(12.0));
                    icon(&q, b, Icon::Sliders, Color32::WHITE);
                    end -= 18.0;
                }
                if rating > 0 && end - x > rating as f32 * 10.0 {
                    for n in 0..rating {
                        star(
                            &q,
                            pos2(end - 4.0 - n as f32 * 10.0, y),
                            4.8,
                            Color32::WHITE,
                        );
                    }
                    end -= rating as f32 * 10.0 + 4.0;
                }
                // The name gets the room that is left, and never runs into the icons.
                if (s.hovered() || on) && end - x > 24.0 {
                    let f = FontId::proportional(11.0);
                    line(ui, pos2(x, y), &name, f, Color32::WHITE, end - x - 4.0);
                }
            }
            if s.hovered() {
                let why = match away {
                    (_, true) => "The file is not in its folder any more. Edits are kept.",
                    (true, _) => "Only in the cloud. Opening it downloads the file.",
                    _ => "",
                };
                if !why.is_empty() {
                    s.clone().hint(why);
                }
            }
        }
        if on {
            // One thin neutral line in the gap around the photo. It covers no part of the photo.
            let main = self.mode == Mode::Library || self.cur == Some(id);
            let line = Stroke::new(
                1.5,
                if main {
                    p.ink
                } else {
                    p.dim.gamma_multiply(0.6)
                },
            );
            q.rect_stroke(r.expand(1.0), 7.0, line, StrokeKind::Outside);
        }
        if s.double_clicked() {
            self.open(id);
        } else if s.clicked() {
            let m = ui.input(|i| i.modifiers);
            if m.command {
                if !self.sel.remove(&id) {
                    self.sel.insert(id);
                }
                self.anchor = Some(id);
            } else if m.shift
                && let Some(a) = self.anchor
            {
                let l = self.list();
                if let (Some(a), Some(b)) = (
                    l.iter().position(|x| *x == a),
                    l.iter().position(|x| *x == id),
                ) {
                    self.sel = l[a.min(b)..=a.max(b)].iter().copied().collect();
                }
            } else if self.mode == Mode::Edit {
                self.sel = [id].into();
                self.open(id);
            } else {
                self.sel = [id].into();
                self.anchor = Some(id);
            }
        }
    }
    pub fn preset(&mut self, ids: &[i64], name: &str, e: &photo_core::EditState) {
        let s: Vec<_> = photo_core::Section::ALL
            .into_iter()
            .filter(|s| !s.per_photo() && e.is_changed(*s))
            .collect();
        if self.mode == Mode::Edit {
            let mut n = self.edit();
            for x in &s {
                n.copy_section(e, *x);
            }
            if let Some(id) = self.cur.filter(|_| s.contains(&photo_core::Section::Lens)) {
                self.fit_lens(id, &mut n);
            }
            self.set(n, format!("Preset: {name}"));
        } else {
            self.bulk(ids, e, &s, &format!("Preset: {name}"));
        }
    }
}
