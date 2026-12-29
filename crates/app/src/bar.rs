//! The bar at the bottom of both screens: views on the left, rating and edits in the middle, zoom on the right.
use crate::{
    app::*,
    dialogs::Dialog,
    marks::{LABELS, star},
    theme::{Icon, LINE, ROUND, bold, faint, icon, pal},
    widgets::*,
};
use eframe::egui::*;

const H: f32 = 28.0;

/// A square icon button. The active one is filled light, so the current view is clear at a glance.
pub fn tool(ui: &Ui, r: Rect, i: Icon, on: bool, enabled: bool, tip: &str) -> Response {
    let p = pal(ui);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let s = ui.interact(r, ui.scope_id().with(("tool", tip)), sense);
    s.widget_info(|| WidgetInfo::selected(Role::Button, enabled, on, tip));
    let ink = if on {
        ui.painter().rect_filled(r, 7.0, p.ink);
        p.panel
    } else {
        if s.hovered() && enabled {
            let hover = ui.visuals().widgets.hovered.weak_bg_fill;
            ui.painter().rect_filled(r, 7.0, hover);
        }
        if enabled { p.ink } else { faint(ui) }
    };
    icon(
        ui.painter(),
        Rect::from_center_size(r.center(), Vec2::splat(16.0)),
        i,
        ink,
    );
    s.hint(tip)
}
/// A ring with all colours: the sign for colour labels. With a label, it is a dot in that colour.
pub fn wheel(q: &Painter, c: Pos2, label: u8, strength: f32) {
    if label > 0 {
        q.circle_filled(c, 6.5, LABELS[label as usize - 1].1);
        return;
    }
    // Red, yellow, green, blue and purple, and smooth steps between them.
    // The clear rings inside and outside are one screen pixel wide, for smooth edges.
    let px = 1.0 / q.ctx().pixels_per_point();
    let (n, inner, outer) = (60u32, 3.4, 7.2);
    let rings = [
        (inner - px, false),
        (inner, true),
        (outer - px, true),
        (outer, false),
    ];
    let mut m = Mesh::default();
    for i in 0..=n {
        let part = i as f32 / n as f32;
        let a = (part - 0.25) * std::f32::consts::TAU;
        let t = part * LABELS.len() as f32;
        let at = |k: usize| LABELS[k % LABELS.len()].1;
        let colour = at(t as usize).lerp_to_gamma(at(t as usize + 1), t.fract());
        for (r, solid) in rings {
            let c2 = if solid {
                colour.gamma_multiply(strength)
            } else {
                Color32::TRANSPARENT
            };
            m.colored_vertex(c + r * vec2(a.cos(), a.sin()), c2);
        }
        if i > 0 {
            for k in 0..3 {
                let (new, old) = (i * 4 + k, i * 4 + k - 4);
                m.add_triangle(old, old + 1, new);
                m.add_triangle(new, old + 1, new + 1);
            }
        }
    }
    q.add(m);
}
/// A button of the same height as the filter, with the same edge. For one icon.
pub fn square(ui: &mut Ui, i: Icon, tip: &str) -> Response {
    let p = pal(ui);
    let (r, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
    let line = Stroke::new(LINE, p.line);
    ui.painter()
        .rect(r, ROUND, p.raise, line, StrokeKind::Inside);
    tool(ui, r, i, false, true, tip)
}
/// The rounded ground behind a group of controls.
fn pill(ui: &Ui, r: Rect) {
    let p = pal(ui);
    let line = Stroke::new(LINE, p.line);
    ui.painter().rect(r, 9.0, p.stage, line, StrokeKind::Inside);
}
fn divider(ui: &Ui, x: f32, y: f32) {
    let line = Stroke::new(LINE, pal(ui).track);
    ui.painter().vline(x, (y - 9.0)..=(y + 9.0), line);
}
/// Places controls from left to right.
struct Row {
    x: f32,
    y: f32,
}
impl Row {
    fn next(&mut self, w: f32, gap: f32) -> Rect {
        let r = Rect::from_min_size(pos2(self.x, self.y - H / 2.0), vec2(w, H));
        self.x += w + gap;
        r
    }
}

impl App {
    pub fn bottom_bar(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let words = r.width() > 1180.0;
        let mid = if words { 462.0 } else { 322.0 };
        // In a narrow window the middle moves over to leave room for the compare controls.
        let comparing = self.mode == Mode::Edit && self.ui.compare != Compare::One;
        let left_needs = if comparing { 414.0 } else { 234.0 };
        let right_needs = if self.mode == Mode::Edit {
            236.0
        } else {
            150.0
        };
        let x = (r.center().x - mid / 2.0)
            .max(r.left() + left_needs)
            .min(r.right() - right_needs - mid);
        self.view_group(ui, r, x - 10.0);
        self.edit_group(ui, pos2(x, r.center().y), words);
        self.zoom_group(ui, r);
    }
    fn view_group(&mut self, ui: &mut Ui, r: Rect, end: f32) {
        let ed = self.mode == Mode::Edit;
        let mut row = Row {
            x: r.left(),
            y: r.center().y,
        };
        for (v, i, tip) in [
            (View::Cascade, Icon::Mosaic, "Cascade (Z)"),
            (View::Days, Icon::Grid, "By day (X)"),
            (View::Folders, Icon::Folder, "Project folders (C)"),
        ] {
            let on = !ed && self.view == v;
            if tool(ui, row.next(H, 4.0), i, on, true, tip).clicked() {
                if ed {
                    self.library();
                }
                self.set_view(v);
            }
        }
        // Left of the line: many photos. Right of it: one photo to edit.
        row.x += 5.0;
        divider(ui, row.x, row.y);
        row.x += 9.0;
        let some = !self.photos.is_empty();
        let on = ed && self.ui.compare != Compare::One;
        let tip = "Compare with the original, or two selected photos (V)";
        if tool(ui, row.next(H, 4.0), Icon::Side, on, some, tip).clicked() {
            self.compare_key();
        }
        let on = ed && self.ui.compare == Compare::One;
        if tool(ui, row.next(H, 9.0), Icon::One, on, some, "One photo (B)").clicked() {
            self.one_photo();
        }
        divider(ui, row.x, row.y);
        row.x += 9.0;
        if ed && self.ui.compare != Compare::One {
            for (c, i, tip) in [
                (Compare::Side, Icon::Side, "Left and right (Y)"),
                (Compare::Top, Icon::Stack, "Top and bottom (Alt+Y)"),
                (Compare::Split, Icon::Split, "Split (Shift+Y)"),
            ] {
                let on = self.ui.compare == c;
                if tool(ui, row.next(26.0, 2.0), i, on, true, tip).clicked() && !on {
                    self.compare(c);
                }
            }
            if tool(
                ui,
                row.next(26.0, 4.0),
                Icon::Swap,
                false,
                true,
                "Swap sides",
            )
            .clicked()
            {
                self.ui.swap ^= true;
            }
            let room = Rect::from_min_max(pos2(row.x, r.top()), pos2(end, r.bottom()));
            let layout = Layout::left_to_right(Align::Center);
            ui.scope_builder(UiBuilder::new().max_rect(room).layout(layout), |ui| {
                self.compare_with(ui, (room.width() - 10.0).clamp(60.0, 150.0));
            });
            return;
        }
        let b = row.next(40.0, 0.0);
        let p = pal(ui);
        let s = ui.interact(b, ui.scope_id().with("sort"), Sense::click());
        s.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Sort"));
        if s.hovered() {
            let hover = ui.visuals().widgets.hovered.weak_bg_fill;
            ui.painter().rect_filled(b, 7.0, hover);
        }
        let q = |x: f32, w: f32| {
            Rect::from_center_size(pos2(b.left() + x, b.center().y), Vec2::splat(w))
        };
        icon(ui.painter(), q(14.0, 16.0), Icon::Sort, p.ink);
        icon(ui.painter(), q(31.0, 12.0), Icon::ChevronDown, p.ink);
        let s = s.hint(format!(
            "Sorted by {} (N)",
            self.sort.0.label().to_lowercase()
        ));
        Popup::menu(&s).show(|ui| {
            ui.set_min_width(150.0);
            for k in [Sort::Taken, Sort::Name, Sort::Rating, Sort::Added] {
                if ui.radio(self.sort.0 == k, k.label()).clicked() {
                    self.set_sort(k, self.sort.1);
                }
            }
            ui.separator();
            for (down, t) in [
                (false, "Low to high, old to new"),
                (true, "High to low, new to old"),
            ] {
                if ui.radio(self.sort.1 == down, t).clicked() {
                    self.set_sort(self.sort.0, down);
                }
            }
        });
    }
    /// The step or the photo on the other side of a comparison.
    fn compare_with(&mut self, ui: &mut Ui, width: f32) {
        let Some(id) = self.cur else { return };
        let steps: Vec<String> = self
            .history(id)
            .commits()
            .iter()
            .map(|c| match &c.name {
                Some(n) => format!("{n}: {}", c.label),
                None => c.label.clone(),
            })
            .collect();
        self.ui.before = self.ui.before.min(steps.len() - 1);
        let other = self.ui.reference.and_then(|r| self.photo(r));
        let text = other.map_or_else(|| steps[self.ui.before].clone(), |x| x.name());
        boxed(ui);
        ComboBox::from_id_salt("before")
            .width(width)
            .selected_text(text)
            .truncate()
            .show_ui(ui, |ui| {
                let versions: Vec<_> = self.history(id).versions().to_vec();
                if versions.len() > 1 {
                    ui.label(RichText::new("Versions").weak());
                    for v in &versions {
                        let on = self.ui.reference.is_none() && self.ui.before == v.tip();
                        if ui.selectable_label(on, &v.name).clicked() {
                            self.ui.before = v.tip();
                            self.ui.reference = None;
                        }
                    }
                }
                ui.label(RichText::new("Steps of this photo").weak());
                for (i, s) in steps.iter().enumerate() {
                    let on = self.ui.reference.is_none() && self.ui.before == i;
                    if ui.selectable_label(on, s).clicked() {
                        self.ui.before = i;
                        self.ui.reference = None;
                    }
                }
                ui.label(RichText::new("Another photo").weak());
                let l = self.list();
                let at = l.iter().position(|x| *x == id).unwrap_or(0);
                let near = l.iter().skip(at.saturating_sub(15)).take(31);
                for o in near.filter(|x| **x != id) {
                    let n = self.photo(*o).map(|p| p.name()).unwrap_or_default();
                    if ui
                        .selectable_label(self.ui.reference == Some(*o), n)
                        .clicked()
                    {
                        self.ui.reference = Some(*o);
                    }
                }
            })
            .response
            .hint("Compare with");
    }
    fn edit_group(&mut self, ui: &mut Ui, from: Pos2, words: bool) {
        let p = pal(ui);
        let on = !self.targets().is_empty();
        let first = if self.mode == Mode::Edit {
            self.cur
        } else {
            self.anchor
                .filter(|a| self.sel.contains(a))
                .or(self.sel.first().copied())
        };
        let (rating, flag, label) = first
            .filter(|_| on)
            .and_then(|i| self.photo(i))
            .map_or((0, 0, 0), |x| (x.rating, x.flag, x.label));

        // Stars, label and flags.
        let a = Rect::from_min_size(pos2(from.x, from.y - 15.0), vec2(214.0, 30.0));
        pill(ui, a);
        // Stars that can be used must look different from stars that wait for a photo.
        let empty = if on {
            p.dim.gamma_multiply(0.62)
        } else {
            p.track.gamma_multiply(0.7)
        };
        let stars = Rect::from_min_size(a.min + vec2(8.0, 0.0), vec2(100.0, 30.0));
        let mouse = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|m| on && stars.contains(*m));
        let over = mouse.map(|m| ((m.x - stars.left()) / 20.0) as u8 + 1);
        for n in 1..=5u8 {
            let q = Rect::from_min_size(
                stars.min + vec2((n - 1) as f32 * 20.0, 0.0),
                vec2(20.0, 30.0),
            );
            let sense = if on { Sense::click() } else { Sense::hover() };
            let s = ui.interact(q, ui.scope_id().with(("star", n)), sense);
            s.widget_info(|| {
                WidgetInfo::selected(Role::Button, on, n <= rating, format!("{n} stars"))
            });
            let lit = n <= over.unwrap_or(rating);
            star(
                ui.painter(),
                q.center() + vec2(0.0, 0.8),
                7.2,
                if lit { p.ink } else { empty },
            );
            if s.hint(format!("{n} star{} ({n})", if n == 1 { "" } else { "s" }))
                .clicked()
            {
                self.rate(if n == rating { 0 } else { n });
            }
        }
        let mut row = Row {
            x: stars.right() + 6.0,
            y: from.y,
        };
        divider(ui, row.x, row.y);
        row.x += 3.0;
        let b = row.next(H, 3.0);
        let s = tool(ui, b, Icon::None, false, on, "Colour label (6, 7, 8, 9)");
        let at = b.center();
        wheel(ui.painter(), at, label, if on { 1.0 } else { 0.35 });
        Popup::menu(&s).show(|ui| {
            if let Some(n) = label_list(ui, label, "No label") {
                self.set_label(n);
            }
        });
        divider(ui, row.x, row.y);
        row.x += 3.0;
        for (f, i, tip) in [
            (1, Icon::PickFlag, "Pick (A)"),
            (-1, Icon::RejectFlag, "Reject (S)"),
        ] {
            if tool(ui, row.next(H, 2.0), i, flag == f, on, tip).clicked() {
                self.flag(if flag == f { 0 } else { f });
            }
        }

        // Copy, paste and more.
        let w = if words { 240.0 } else { 100.0 + 34.0 - 34.0 };
        let b = Rect::from_min_size(pos2(a.right() + 8.0, a.top()), vec2(w, 30.0));
        pill(ui, b);
        let mut row = Row {
            x: b.left() + 1.0,
            y: from.y,
        };
        let ready = self.clip.is_some() && on;
        let wide = if words { 84.0 } else { H - 4.0 };
        if word(
            ui,
            row.next(wide, 0.0),
            Icon::Copy,
            "Copy edits",
            words,
            on,
            "Ctrl+C",
        ) {
            self.copy();
        }
        if word(
            ui,
            row.next(wide, 1.0),
            Icon::Paste,
            "Paste edits",
            words,
            ready,
            "Ctrl+V",
        ) {
            self.paste();
        }
        divider(ui, row.x, row.y);
        row.x += 2.0;
        let small = if words { H + 4.0 } else { H - 4.0 };
        let tip = "Choose what to paste (Ctrl+Shift+V)";
        if tool(ui, row.next(small, 1.0), Icon::PasteSome, false, ready, tip).clicked() {
            Dialog::paste(self);
        }
        let s = tool(ui, row.next(small, 0.0), Icon::More, false, on, "More");
        Popup::menu(&s).show(|ui| {
            ui.set_min_width(230.0);
            ui.menu_button("Apply preset", |ui| {
                for (n, e) in self.presets.clone() {
                    if ui.button(&n).clicked() {
                        let ids = self.targets();
                        self.preset(&ids, &n, &e);
                        ui.close();
                    }
                }
            });
            let keys = |ui: &mut Ui, t: &str, k: &str| {
                let k = crate::system::keys(k);
                ui.add(Button::new(t).shortcut_text(RichText::new(k).weak()))
                    .clicked()
            };
            if keys(ui, "Export", "Ctrl+E") {
                Dialog::export(self);
            }
            if keys(ui, "Export again", "Ctrl+Shift+E") {
                self.export_again();
            }
            ui.separator();
            if keys(ui, "Reset all edits", "Ctrl+Shift+R") {
                self.reset_all();
            }
            ui.separator();
            if keys(
                ui,
                "Remove from the library",
                if self.mode == Mode::Library {
                    "Del"
                } else {
                    ""
                },
            ) {
                self.dialog = Some(Dialog::Remove(self.targets()));
            }
        });
    }
    fn zoom_group(&mut self, ui: &mut Ui, r: Rect) {
        let p = pal(ui);
        let y = r.center().y;
        if self.mode == Mode::Library {
            let layout = Layout::right_to_left(Align::Center);
            ui.scope_builder(UiBuilder::new().max_rect(r).layout(layout), |ui| {
                plain_slider(ui, &mut self.cell, 90.0, 340.0, 120.0, "Photo size");
            });
            return;
        }
        let mut row = Row {
            x: r.right() - 226.0,
            y,
        };
        let a = Rect::from_min_size(pos2(row.x, y - 15.0), vec2(118.0, 30.0));
        pill(ui, a);
        row.x += 1.0;
        let z = self.ui.zoom;
        let last = match z {
            Zoom::Times(t) => t,
            _ => 1.0,
        };
        let name = |z: Zoom| match z {
            Zoom::Fit => "Fit".to_string(),
            Zoom::Fill => "Fill".into(),
            Zoom::Times(t) => format!("{:.0}%", t * 100.0),
        };
        let first = if z == Zoom::Fill {
            Zoom::Fill
        } else {
            Zoom::Fit
        };
        for (v, w) in [(first, 38.0), (Zoom::Times(last), 50.0)] {
            let q = row.next(w, 0.0);
            let s = ui.interact(q, ui.scope_id().with(("zoom", w as i32)), Sense::click());
            let on = z == v;
            s.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name(v)));
            if on {
                ui.painter().rect_filled(q, 8.0, p.ink);
            }
            let c = if on { p.panel } else { p.ink };
            let f = if on {
                bold(12.0)
            } else {
                FontId::proportional(12.0)
            };
            ui.painter()
                .text(q.center(), Align2::CENTER_CENTER, name(v), f, c);
            if s.hint("Fit or 100% (M)").clicked() {
                self.ui.zoom = v;
            }
        }
        let s = tool(ui, row.next(H, 9.0), Icon::ChevronDown, false, true, "Zoom");
        Popup::menu(&s).show(|ui| {
            ui.set_min_width(90.0);
            let times = [0.25, 0.5, 1.0, 2.0, 4.0].map(Zoom::Times);
            for v in [Zoom::Fit, Zoom::Fill].into_iter().chain(times) {
                if ui.radio(z == v, name(v)).clicked() {
                    self.ui.zoom = v;
                }
            }
        });
        divider(ui, row.x, y);
        row.x += 8.0;
        let strip = self.strip_open;
        if tool(
            ui,
            row.next(H, 3.0),
            Icon::Film,
            strip,
            !self.full,
            "Filmstrip (,)",
        )
        .clicked()
        {
            self.toggle_strip();
        }
        let on = self.ui.peek;
        if tool(
            ui,
            row.next(H, 3.0),
            Icon::Before,
            on,
            true,
            "Show the original (.)",
        )
        .clicked()
        {
            self.ui.compare = Compare::One;
            self.ui.peek ^= true;
        }
        let tip = if self.full {
            "Exit full screen (/)"
        } else {
            "Full screen (/)"
        };
        if tool(ui, row.next(H, 0.0), Icon::Full, false, true, tip).clicked() {
            self.set_full(!self.full);
        }
    }
}
/// A button with an icon and, if there is room, its name.
fn word(ui: &Ui, r: Rect, i: Icon, t: &str, words: bool, on: bool, tip: &str) -> bool {
    let p = pal(ui);
    let sense = if on { Sense::click() } else { Sense::hover() };
    let s = ui.interact(r, ui.scope_id().with(("word", t)), sense);
    s.widget_info(|| WidgetInfo::labeled(Role::Button, on, t));
    if s.hovered() && on {
        let hover = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(r.shrink(2.0), 7.0, hover);
    }
    let c = if on { p.ink } else { faint(ui) };
    if words {
        let f = FontId::proportional(12.5);
        ui.painter()
            .text(r.center(), Align2::CENTER_CENTER, t, f, c);
    } else {
        icon(
            ui.painter(),
            Rect::from_center_size(r.center(), Vec2::splat(15.0)),
            i,
            c,
        );
    }
    s.hint(format!("{t} ({tip})")).clicked()
}
/// The colour labels as a menu. Returns the choice, with 0 for the first line.
pub fn label_list(ui: &mut Ui, now: u8, none: &str) -> Option<u8> {
    let p = pal(ui);
    let mut hit = None;
    ui.set_min_width(120.0);
    for n in 0..=5u8 {
        let (r, s) =
            ui.allocate_exact_size(vec2(ui.available_width().max(120.0), 25.0), Sense::click());
        let name = if n == 0 {
            none
        } else {
            LABELS[n as usize - 1].0
        };
        s.widget_info(|| WidgetInfo::selected(Role::Button, true, n == now, name));
        let fill = if n == now {
            ui.visuals().selection.bg_fill
        } else {
            ui.style().interact(&s).weak_bg_fill
        };
        ui.painter().rect_filled(r, 6.0, fill);
        let at = pos2(r.left() + 14.0, r.center().y);
        if n == 0 {
            ui.painter().circle_stroke(at, 5.0, Stroke::new(1.3, p.dim));
        } else {
            ui.painter()
                .circle_filled(at, 5.7, LABELS[n as usize - 1].1);
        }
        let f = FontId::proportional(12.5);
        ui.painter().text(
            pos2(r.left() + 28.0, at.y),
            Align2::LEFT_CENTER,
            name,
            f,
            p.ink,
        );
        if (1..5).contains(&n) {
            let f = FontId::proportional(11.5);
            let at = pos2(r.right() - 10.0, at.y);
            let key = (n + 5).to_string();
            ui.painter().text(at, Align2::RIGHT_CENTER, key, f, p.dim);
        }
        if s.clicked() {
            hit = Some(n);
            ui.close();
        }
    }
    hit
}
