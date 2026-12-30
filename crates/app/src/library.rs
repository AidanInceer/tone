//! The library: sidebar, photo grid and action bar.
use crate::{
    app::*,
    bar::{label_list, square, wheel},
    dialogs::Dialog,
    folders::is_in,
    layout,
    marks::{LABELS, star},
    projects::line,
    theme::{Icon, ROUND, bold, icon, logo, pal},
    widgets::*,
};
use eframe::egui::*;
use std::collections::BTreeSet;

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
/// "2026-10-04" to "4 Oct 2026".
pub fn short_day(d: &str) -> String {
    let t = day_title(d);
    match t.split(' ').collect::<Vec<_>>()[..] {
        [d, m, y] => format!("{d} {} {y}", &m[..3]),
        _ => t,
    }
}
/// Scrolling with the middle mouse button, as in a browser.
#[derive(Clone, Copy)]
pub struct Glide {
    from: Pos2,
    /// The button was only clicked, so scrolling goes on until the next click.
    free: bool,
}
/// Points per second for this distance from the start. Slow near it, and quickly faster further away.
fn glide_speed(d: f32) -> f32 {
    let far = (d.abs() - 10.0).max(0.0);
    d.signum() * far.powf(1.5) * 1.8
}
/// A frame that the user draws around photos.
pub struct Lasso {
    /// Where it starts in the list.
    from: Pos2,
    /// What was chosen before.
    before: BTreeSet<i64>,
    /// The photo below the start. If the user goes on to the left panel, this one is dragged there.
    on: Option<i64>,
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
        let count = ui.painter().text(
            pos2(r.right() - 8.0, r.center().y),
            Align2::RIGHT_CENTER,
            n,
            FontId::proportional(12.0),
            p.dim,
        );
        let left = r.left() + if i.is_some() { 31.0 } else { 62.0 };
        let room = count.left() - 8.0 - left;
        let f = FontId::proportional(12.5);
        line(ui, pos2(left, r.center().y), label, f, p.ink, room);
        if resp.clicked() {
            self.source = s;
            self.sel.clear();
            self.scroll_to = self.list().first().copied();
        }
    }
    fn sidebar(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let w = ui.available_width() - 34.0;
            let add = ui.allocate_ui(vec2(w, 30.0), |ui| {
                ui.set_width(w);
                let tip = "Add photos, or drop files on the window (Ctrl+I)";
                button_grid(ui, 1, &[(Icon::Import, "Add photos", false, tip)]).is_some()
            });
            if add.inner {
                Dialog::add(self);
            }
            if square(
                ui,
                Icon::PanelLeft,
                "Hide the left panel. Tab changes both.",
            )
            .clicked()
            {
                self.toggle_left();
            }
        });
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
    /// The name of what is shown on the left, the filter in the middle and the buttons on the right.
    fn title_row(&mut self, ui: &mut Ui, title: &str, folders: bool) {
        let p = pal(ui);
        let size = vec2(ui.available_width() - 12.0, 32.0);
        let (all, _) = ui.allocate_exact_size(size, Sense::hover());
        let part = |a: f32, b: f32| Rect::from_x_y_ranges(a..=b.max(a), all.y_range());
        // The buttons come first, because the rest gets the room that they leave.
        let right = Layout::right_to_left(Align::Center);
        let ui_right = UiBuilder::new().max_rect(all).layout(right);
        let right = ui.scope_builder(ui_right, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if let Source::Project(t) = self.source.clone() {
                self.project_options(ui, &t);
            }
            if let Source::Folder(t, f) = self.source.clone() {
                self.folder_options(ui, &t, &f);
            }
            if self.source == Source::Rejected {
                let ids = self.list();
                let tip = "Takes these photos out of the library. The files stay on disk.";
                if line_button(ui, "Remove all").hint(tip).clicked() && !ids.is_empty() {
                    self.dialog = Some(Dialog::Remove(ids));
                }
            }
            // When the left panel is open, it has this button already.
            if (folders || !self.left)
                && solid_button(ui, "Add photos", true)
                    .hint("Add photos (Ctrl+I)")
                    .clicked()
            {
                Dialog::add(self);
            }
            if folders {
                let tip = "Show a folder as a project. Its files stay where they are.";
                if line_button(ui, "Link folder").hint(tip).clicked() {
                    Dialog::link(self);
                }
                if line_button(ui, "New project").clicked() {
                    self.ask_new_project();
                }
            }
            ui.min_rect().left()
        });
        let end = right.inner - 14.0;
        // The filter sits in the middle of the row, or as near to it as the buttons allow.
        let mut room = end;
        if !folders {
            let wide = all.width() > 760.0;
            let w = if wide { 340.0 } else { 290.0 } + 34.0;
            let x = (all.center().x - w / 2.0)
                .min(end - w)
                .max(all.left() + 90.0);
            room = x - 14.0;
            let middle = Layout::left_to_right(Align::Center);
            let area = UiBuilder::new().max_rect(part(x, x + w)).layout(middle);
            ui.scope_builder(area, |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let items = [
                    (Filter::All, "All"),
                    (Filter::Picks, "Picks"),
                    (Filter::Stars, "3+ stars"),
                    (Filter::Raw, "RAW"),
                    (Filter::Unedited, "Not edited"),
                ];
                segments_sized(ui, &mut self.filter, &items, w - 34.0);
                let on = self.label_filter;
                let s = square(ui, Icon::None, "Show one colour label");
                wheel(ui.painter(), s.rect.center(), on, 1.0);
                if on > 0 {
                    let ring = Stroke::new(1.5, p.ink);
                    ui.painter()
                        .rect_stroke(s.rect, ROUND, ring, StrokeKind::Inside);
                }
                Popup::menu(&s).show(|ui| {
                    if let Some(n) = label_list(ui, on, "All labels") {
                        self.label_filter = n;
                    }
                });
            });
        }
        let mut left = all.left();
        if self.view == View::Folders && !folders {
            let area = UiBuilder::new().max_rect(part(left, left + 32.0));
            let tip = "Back to all projects";
            let area = area.layout(Layout::left_to_right(Align::Center));
            let back = ui.scope_builder(area, |ui| {
                icon_button(ui, Icon::ChevronLeft, "", false, tip).clicked()
            });
            if back.inner {
                self.source = Source::All;
                self.sel.clear();
            }
            left += 34.0;
        }
        let y = all.center().y;
        // A long name gets a smaller size before it is cut.
        let full = |z: f32| {
            let g = ui.painter().layout_no_wrap(title.into(), bold(z), p.ink);
            g.size().x
        };
        let z = [24.0, 20.0, 17.0]
            .into_iter()
            .find(|z| full(*z) <= room - left)
            .unwrap_or(17.0);
        let w = line(ui, pos2(left, y), title, bold(z), p.ink, room - left);
        if full(z) > room - left {
            let r = Rect::from_min_max(pos2(left, all.top()), pos2(left + w, all.bottom()));
            ui.interact(r, ui.scope_id().with("title"), Sense::hover())
                .hint(title);
        }
        let sub = match (folders, self.projects.len(), self.sel.len()) {
            (true, 1, _) => "1 project".into(),
            (true, n, _) => format!("{n} projects"),
            (_, _, 0) => plural(self.list().len()),
            (_, _, n) => format!("{n} selected"),
        };
        let x = left + w + 14.0;
        // Half a word says nothing.
        if room - x > 66.0 {
            let f = FontId::proportional(12.5);
            line(ui, pos2(x, y + 3.0), &sub, f, p.dim, room - x);
        }
    }
    fn no_photos(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            let (mark, _) = ui.allocate_exact_size(Vec2::splat(84.0), Sense::hover());
            logo(ui.painter(), mark, p.ink, p.panel);
            ui.add_space(12.0);
            ui.label(RichText::new("Welcome to Tone").font(bold(22.0)));
            let text = "Add a folder or a memory card. You can also drop files here.";
            ui.label(RichText::new(text).color(p.dim));
            ui.add_space(10.0);
            if solid_button(ui, "Add photos", true).clicked() {
                Dialog::add(self);
            }
            ui.add_space(8.0);
            let tip =
                "For photos that are already sorted into folders. Each folder becomes a project.";
            if line_button(ui, "Choose photos folder").hint(tip).clicked() {
                self.ask_home();
            }
        });
    }
    pub fn library_view(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        self.bar_panel(ui);
        self.before_carry();
        let mut open = self.left;
        Panel::left("side")
            .resizable(false)
            .exact_size(self.widths[0])
            .frame(frame(
                ui,
                p.base,
                Margin {
                    left: 10,
                    right: 2,
                    top: 10,
                    bottom: 10,
                },
            ))
            .show_collapsible(ui, &mut open, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    self.carry_scroll(ui);
                    // The scroll bar has a lane of its own at the edge.
                    ui.set_max_width(ui.available_width() - 8.0);
                    self.sidebar(ui)
                });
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
                    Source::Folder(t, f) => {
                        let n = f.file_name().unwrap_or_default().to_string_lossy();
                        format!("{t}, {n}")
                    }
                };
                self.title_row(ui, &title, folders);
                ui.add_space(6.0);
                if folders {
                    self.folder_view(ui);
                } else {
                    self.grid(ui);
                }
            });
        self.panel_edge(ui, area, true);
        self.end_carry(ui);
    }
    /// Fast scrolling: hold the middle button and move the mouse, or click it once and move.
    /// `top` is the place of the list now. It returns the new place while the user scrolls.
    pub fn glide(&mut self, ui: &Ui, area: Rect, top: f32) -> Option<f32> {
        let (pos, down, pressed, released, stop, dt) = ui.input(|i| {
            let p = &i.pointer;
            (
                p.latest_pos(),
                p.middle_down(),
                p.button_pressed(PointerButton::Middle),
                p.button_released(PointerButton::Middle),
                i.key_pressed(Key::Escape)
                    || i.smooth_scroll_delta().y != 0.0
                    || p.primary_released()
                    || p.secondary_released()
                    || !i.focused,
                i.stable_dt.min(0.05),
            )
        });
        let pos = pos?;
        match &mut self.gliding {
            None => {
                let here = area.contains(pos) && ui.ctx().layer_id_at(pos) == Some(ui.layer_id());
                if pressed && here && self.dialog.is_none() {
                    let free = false;
                    self.gliding = Some(Glide { from: pos, free });
                }
            }
            // The click that stops it must not also select a photo, so the grid still sees it now.
            Some(_) if stop => self.glide_ends = true,
            Some(g) if g.free => self.glide_ends = pressed,
            Some(g) if released => {
                g.free = (pos.y - g.from.y).abs() < 10.0;
                self.glide_ends = !g.free;
            }
            Some(_) => self.glide_ends = !down,
        }
        let g = self.gliding?;
        let v = glide_speed(pos.y - g.from.y);
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        ui.ctx().request_repaint();
        // The mark at the place where it started.
        let p = pal(ui);
        let q = ui
            .ctx()
            .layer_painter(LayerId::new(Order::Foreground, ui.scope_id().with("glide")));
        q.circle(
            g.from,
            15.0,
            p.raise.gamma_multiply(0.92),
            Stroke::new(1.0, p.track),
        );
        q.circle_filled(g.from, 1.8, p.ink);
        for (y, up) in [(-7.5, true), (7.5, false)] {
            let c = g.from + vec2(0.0, y);
            let t = if up { -2.5 } else { 2.5 };
            let on = v != 0.0 && (v < 0.0) == up;
            let ink = if on { p.accent } else { p.ink };
            let points = vec![
                c + vec2(-3.5, 0.0),
                c + vec2(0.0, t * 1.4),
                c + vec2(3.5, 0.0),
            ];
            q.add(epaint::PathShape::line(points, Stroke::new(1.6, ink)));
        }
        (v != 0.0).then_some((top + v * dt).max(0.0))
    }
    /// Runs after the list is drawn.
    pub fn glide_done(&mut self) {
        if std::mem::take(&mut self.glide_ends) {
            self.gliding = None;
        }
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
                Source::Folder(_, f) if !self.photos.iter().any(|x| is_in(&x.path, f)) => {
                    "This folder is empty. Drag photos to it, or export photos to it."
                }
                _ => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() * 0.3);
                        ui.label(RichText::new("No photos match").font(bold(16.0)));
                        let text = "No photo here fits the filter or the colour label.";
                        ui.label(RichText::new(text).color(p.dim));
                        ui.add_space(8.0);
                        let on = self.filter != Filter::All || self.label_filter > 0;
                        if on && line_button(ui, "Show all photos").clicked() {
                            self.filter = Filter::All;
                            self.label_filter = 0;
                        }
                    });
                    return;
                }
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
        let top: f32 = ui.data(|d| d.get_temp(keep)).unwrap_or(0.0);
        if let Some(y) = self.glide(ui, ui.available_rect_before_wrap(), top) {
            let most = (height + 20.0 - ui.available_height()).max(0.0);
            area = area.vertical_scroll_offset(y.min(most));
        }
        #[cfg(feature = "shots")]
        if let Some(k) = self.shots.scroll.take() {
            area = area.vertical_scroll_offset(k * height);
        }
        let out = area.show_viewport(ui, |ui, view| {
            ui.set_height(height + 20.0);
            let o = ui.max_rect().min.to_vec2();
            self.choose_by_frame(ui, o, &list, &places);
            for (r, ids) in heads.iter().filter(|h| h.0.intersects(view)) {
                self.day_head(ui, r.translate(o), ids);
            }
            for (id, r) in list.iter().zip(&places).filter(|x| x.1.intersects(view)) {
                self.cell(ui, *id, r.translate(o), true);
            }
        });
        let top = out.state.clamped_offset().y;
        #[cfg(feature = "shots")]
        {
            self.shots.first = top;
        }
        ui.data_mut(|d| d.insert_temp(keep, top));
        self.glide_done();
    }
    /// Drag with the left button to choose all photos that the frame touches.
    fn choose_by_frame(&mut self, ui: &mut Ui, o: Vec2, list: &[i64], places: &[Rect]) {
        let seen = ui.clip_rect();
        let id = ui.scope_id().with("frame");
        let s = ui.interact(seen, id, Sense::click_and_drag());
        // A click next to the photos lets go of all of them.
        if s.clicked() && self.gliding.is_none() {
            self.sel.clear();
        }
        if s.drag_started_by(PointerButton::Primary)
            && self.gliding.is_none()
            && let Some(at) = ui.input(|i| i.pointer.press_origin())
        {
            // With Ctrl or Shift, the frame adds to the photos that are chosen now.
            let more = ui.input(|i| i.modifiers.command || i.modifiers.shift);
            let before = if more {
                self.sel.clone()
            } else {
                BTreeSet::new()
            };
            let from = at - o;
            let on = list.iter().zip(places).find(|x| x.1.contains(from));
            self.frame_from = Some(Lasso {
                from,
                before,
                on: on.map(|x| *x.0),
            });
        }
        let Some(Lasso { from, before, on }) = &self.frame_from else {
            return;
        };
        let away = ui
            .input(|i| i.pointer.latest_pos())
            .is_some_and(|q| q.x < seen.left() - 40.0);
        if let Some(id) = on.filter(|_| away && self.left) {
            self.frame_from = None;
            self.sel = [id].into();
            self.anchor = Some(id);
            return self.start_carry(vec![id]);
        }
        if let Some(to) = ui.input(|i| i.pointer.latest_pos()) {
            let r = Rect::from_two_pos(*from, to - o);
            self.sel = before.clone();
            let hit = list.iter().zip(places).filter(|x| x.1.intersects(r));
            self.sel.extend(hit.map(|x| *x.0));
            // At the edge of the list, it scrolls.
            let past = (to.y - seen.bottom()).max(0.0) + (to.y - seen.top()).min(0.0);
            if past != 0.0 {
                let dt = ui.input(|i| i.stable_dt.min(0.05));
                let step = -past.signum() * (300.0 + past.abs() * 12.0) * dt;
                ui.scroll_with_delta_animation(vec2(0.0, step), style::ScrollAnimation::none());
                ui.ctx().request_repaint();
            }
            let p = pal(ui);
            let layer = LayerId::new(Order::Foreground, ui.scope_id().with("frame"));
            let q = ui.ctx().layer_painter(layer).with_clip_rect(seen);
            let line = Stroke::new(1.0, p.ink);
            q.rect(
                r.translate(o),
                3.0,
                p.ink.gamma_multiply(0.10),
                line,
                StrokeKind::Inside,
            );
        }
        if ui.input(|i| !i.pointer.primary_down()) {
            self.frame_from = None;
        }
    }
    /// The right-click menu. It works on all chosen photos.
    fn photo_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(210.0);
        let ids = self.targets();
        if ids.len() > 1 {
            // In line with the text of the buttons below it.
            ui.horizontal(|ui| {
                ui.add_space(ui.spacing().button_padding.x);
                ui.label(RichText::new(plural(ids.len())).weak().size(11.5));
            });
        }
        let row = |ui: &mut Ui, on: bool, t: &str, k: &str| {
            let k = RichText::new(crate::system::keys(k)).weak();
            let hit = ui.add(Button::selectable(on, t).shortcut_text(k)).clicked();
            if hit {
                ui.close();
            }
            hit
        };
        for (f, t, k) in [(1, "Pick", "A"), (-1, "Reject", "S")] {
            let on = self.all_chosen(|p| p.flag == f);
            if row(ui, on, t, k) {
                self.flag_key(f);
            }
        }
        if row(ui, false, "Clear pick or reject", "D") {
            self.flag(0);
        }
        ui.separator();
        ui.menu_button("Stars", |ui| {
            for n in (0..=5u8).rev() {
                let t = match n {
                    0 => "No stars".into(),
                    1 => "1 star".into(),
                    n => format!("{n} stars"),
                };
                let on = self.all_chosen(|p| p.rating == n);
                if row(ui, on, &t, &n.to_string()) {
                    self.rate(n);
                }
            }
        });
        ui.menu_button("Colour label", |ui| {
            let all = (1..=5).find(|n| self.all_chosen(|p| p.label == *n));
            if let Some(n) = label_list(ui, all.unwrap_or(0), "No label") {
                self.set_label(n);
                ui.close();
            }
        });
        ui.separator();
        if row(ui, false, "Copy edits", "Ctrl+C") {
            self.copy();
        }
        ui.add_enabled_ui(self.clip.is_some(), |ui| {
            if row(ui, false, "Paste edits", "Ctrl+V") {
                self.paste();
            }
        });
        if row(ui, false, "Export", "Ctrl+E") {
            Dialog::export(self);
        }
        ui.separator();
        for (copy, t) in [(false, "Move to folder"), (true, "Copy to folder")] {
            if row(ui, false, t, "") {
                self.ask_send(ids.clone(), copy);
            }
        }
        ui.separator();
        if row(ui, false, "Remove from the library", "") {
            self.dialog = Some(Dialog::Remove(ids));
        }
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
            (_, s) if s.trip().is_some() => plural(ids.len()),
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
        if s.clicked() && self.gliding.is_none() {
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
        // Dragging a selected photo takes all selected photos along. On other photos it draws a frame.
        let drags = on && tags && self.mode == Mode::Library;
        let sense = if drags {
            Sense::click_and_drag()
        } else {
            Sense::click()
        };
        let s = ui.interact(r, ui.scope_id().with(("ph", id)), sense);
        if drags && s.drag_started_by(PointerButton::Primary) && self.gliding.is_none() {
            let mut ids = vec![id];
            ids.extend(self.sel.iter().filter(|i| **i != id));
            self.start_carry(ids);
        }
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
        // A right click on a photo that is not chosen chooses only that one.
        if s.secondary_clicked() && !self.sel.contains(&id) {
            if self.mode == Mode::Edit {
                self.open(id);
            }
            self.sel = [id].into();
            self.anchor = Some(id);
        }
        s.context_menu(|ui| self.photo_menu(ui));
        if self.gliding.is_some() {
            // This click only stops the scrolling.
        } else if s.double_clicked() {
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_dates() {
        assert_eq!(short_day("2021-12-06"), "6 Dec 2021");
        assert_eq!(short_day("2024-05-13"), "13 May 2024");
        assert_eq!(short_day(""), "No date");
    }
    #[test]
    fn scrolls_faster_further_away() {
        assert_eq!(glide_speed(8.0), 0.0);
        assert!(glide_speed(60.0) > 0.0 && glide_speed(-60.0) < 0.0);
        assert!(glide_speed(300.0) > 8.0 * glide_speed(60.0));
    }
}
