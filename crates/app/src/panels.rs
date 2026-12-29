//! The left panel (presets and history) and the right panel (histogram, tools, adjustments).
use crate::{
    app::*,
    curve_view::curve_editor,
    dialogs::{Dialog, NameFor},
    edit::*,
    theme::{Icon, LINE, ROUND, bold, icon, pal},
    widgets::*,
};
use eframe::egui::*;
use photo_ai::Task;
use photo_core::{
    EditState, Param, Section, geometry,
    params::{
        Combine, LOCAL, MAX_MASKS, MAX_PARTS, Mask, MaskPart, MaskShape, Profile, VignetteStyle,
    },
};

const BANDS: [f32; 8] = [0.0, 30.0, 58.0, 120.0, 180.0, 222.0, 275.0, 320.0];
fn temp() -> [Color32; 3] {
    [
        Color32::from_rgb(63, 127, 224),
        Color32::from_gray(185),
        Color32::from_rgb(232, 161, 44),
    ]
}
fn tint() -> [Color32; 3] {
    [
        Color32::from_rgb(70, 176, 78),
        Color32::from_gray(185),
        Color32::from_rgb(204, 75, 196),
    ]
}
/// Slider for one parameter. It records what happened and the text for the history.
pub struct Edit<'a> {
    pub e: &'a mut EditState,
    act: Act,
    label: String,
}
impl Edit<'_> {
    pub fn note(&mut self, a: Act, l: impl FnOnce(&EditState) -> String) {
        if a != Act::None {
            self.act = a;
            self.label = l(self.e);
        }
    }
    fn row(&mut self, ui: &mut Ui, p: Param, group: &str, track: &[Color32]) {
        let mut v = self.e.get(p);
        let a = slider(
            ui,
            Row {
                track,
                ..Row::of(p)
            },
            &mut v,
        );
        if a != Act::None {
            self.e.set(p, v);
        }
        let l = p.spec().label;
        self.note(a, |_| {
            format!(
                "{} {}",
                if group.is_empty() {
                    l.to_string()
                } else {
                    format!("{group} {}", l.to_lowercase())
                },
                p.format(v)
            )
        });
    }
    /// An amount, and the sliders that only shape it. These are quiet while the amount is 0.
    pub fn amount(&mut self, ui: &mut Ui, main: Param, rest: &[Param], group: &str) {
        self.row(ui, main, group, &[]);
        let idle = self.e.get(main) == 0.0;
        ui.scope(|ui| {
            if idle {
                ui.multiply_opacity(0.45);
            }
            self.rows(ui, rest, group);
        });
    }
    pub fn rows(&mut self, ui: &mut Ui, ps: &[Param], group: &str) {
        for p in ps {
            self.row(ui, *p, group, &[]);
        }
    }
}

enum RowHit {
    Open,
    Remove,
    Eye,
    /** True when the mouse button goes up. */
    Drag(bool),
}
/// One mask in the stack: its type, its name, an eye and a cross. Drag it to move it.
fn mask_row(ui: &mut Ui, i: usize, m: &Mask, on: bool) -> (Option<RowHit>, Rect) {
    let p = pal(ui);
    let (r, s) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click_and_drag());
    let name = m.title();
    s.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &name));
    let fill = if on {
        ui.visuals().widgets.active.weak_bg_fill
    } else {
        ui.style().interact(&s).weak_bg_fill
    };
    ui.painter().rect_filled(r, ROUND, fill);
    let ink = if m.hidden { p.track } else { p.ink };
    let y = r.center().y;
    let spot = |x: f32| Rect::from_center_size(pos2(x, y), Vec2::splat(15.0));
    if let Some(q) = m.parts.first() {
        icon(
            ui.painter(),
            spot(r.left() + 16.0),
            shape_icon(&q.shape),
            ink,
        );
    }
    let f = FontId::proportional(12.5);
    crate::projects::line(
        ui,
        pos2(r.left() + 32.0, y),
        &name,
        f,
        ink,
        r.width() - 92.0,
    );
    let mut hit = None;
    for (k, x, ic, tip) in [
        (
            0,
            r.right() - 42.0,
            Icon::Eye,
            if m.hidden { "Show" } else { "Hide" },
        ),
        (1, r.right() - 16.0, Icon::Close, "Remove"),
    ] {
        let id = ui.scope_id().with(("mask", i, k));
        let b = ui.interact(spot(x).expand(5.0), id, Sense::click());
        b.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{tip} {name}")));
        let c = if b.hovered() { p.ink } else { p.dim };
        icon(
            ui.painter(),
            spot(x),
            ic,
            if k == 0 && m.hidden { p.track } else { c },
        );
        if b.hint(tip).clicked() {
            hit = Some(if k == 0 { RowHit::Eye } else { RowHit::Remove });
        }
    }
    if hit.is_none() {
        if s.clicked() {
            hit = Some(RowHit::Open);
        } else if s.dragged() || s.drag_stopped() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            hit = Some(RowHit::Drag(s.drag_stopped()));
        }
    }
    (hit, r)
}
/// The parts of the first tray, from top to bottom.
const BASIC: [Section; 4] = [
    Section::WhiteBalance,
    Section::Light,
    Section::ToneCurve,
    Section::Presence,
];
/// The header of a part inside a tray. Returns (open or close, reset).
fn part_head(
    ui: &mut Ui,
    title: &str,
    open: bool,
    changed: bool,
    line: bool,
    auto: Option<&str>,
) -> (bool, bool, bool) {
    let p = pal(ui);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    if line {
        ui.painter()
            .hline(r.x_range(), r.top() + 1.0, Stroke::new(LINE, p.line));
    }
    let s = ui.interact(r, ui.scope_id().with(("part", title)), Sense::click());
    s.widget_info(|| WidgetInfo::selected(Role::DisclosureTriangle, true, open, title));
    let c = Rect::from_center_size(pos2(r.right() - 7.0, r.center().y + 1.0), Vec2::splat(13.0));
    let ink = if s.hovered() { p.ink } else { p.dim };
    icon(
        ui.painter(),
        c,
        if open {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        },
        ink,
    );
    let at = pos2(r.left(), r.center().y + 1.0);
    ui.painter()
        .text(at, Align2::LEFT_CENTER, title, bold(12.0), p.ink);
    let clear = changed && head_button(ui, r, 24.0, "Reset", "");
    let set = auto.is_some_and(|tip| head_button(ui, r, 68.0, "Auto", tip));
    (s.clicked() && !clear && !set, clear, set)
}
/// One colour with its hue, saturation and luminance together.
fn mixer_by_colour(ui: &mut Ui, band: &mut usize, d: &mut Edit) {
    let p = pal(ui);
    let kinds = [Param::HueRed, Param::SatRed, Param::LumRed];
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let w = r.width() / 8.0;
    for (i, h) in BANDS.iter().enumerate() {
        let q = Rect::from_min_size(r.min + vec2(i as f32 * w, 0.0), vec2(w, r.height()));
        let name = Param::HueRed.nth(i).spec().label;
        let s = ui.interact(q, ui.scope_id().with(("band", i)), Sense::click());
        s.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, *band == i, name));
        let c = q.center() - vec2(0.0, 2.0);
        ui.painter().circle_filled(c, 9.0, hsl(*h, 0.75, 0.52));
        if *band == i || s.hovered() {
            let line = Stroke::new(1.8, if *band == i { p.ink } else { p.track });
            ui.painter().circle_stroke(c, 12.0, line);
        }
        // A small mark below each colour that has edits.
        if kinds.iter().any(|k| d.e.get(k.nth(i)) != 0.0) {
            ui.painter()
                .circle_filled(c + vec2(0.0, 18.0), 1.8, p.accent);
        }
        if s.hint(name).clicked() {
            *band = i;
        }
    }
    ui.add_space(4.0);
    let (i, h) = (*band, BANDS[*band]);
    let name = Param::HueRed.nth(i).spec().label;
    sub_head(ui, name);
    let tracks = [
        vec![
            hsl(h - 32.0, 0.7, 0.5),
            hsl(h, 0.7, 0.5),
            hsl(h + 32.0, 0.7, 0.5),
        ],
        vec![hsl(h, 0.0, 0.5), hsl(h, 0.45, 0.5), hsl(h, 0.9, 0.5)],
        vec![hsl(h, 0.6, 0.15), hsl(h, 0.65, 0.5), hsl(h, 0.7, 0.85)],
    ];
    for ((k, label), track) in kinds
        .into_iter()
        .zip(["Hue", "Saturation", "Luminance"])
        .zip(tracks)
    {
        let q = k.nth(i);
        let mut v = d.e.get(q);
        let x = slider(
            ui,
            Row {
                label,
                track: &track,
                ..Row::of(q)
            },
            &mut v,
        );
        if x != Act::None {
            d.e.set(q, v);
        }
        d.note(x, |_| {
            format!("{label} {} {}", name.to_lowercase(), q.format(v))
        });
    }
}
impl App {
    pub fn left_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut name = None;
        let mut open = !self.ui.closed.contains("Presets");
        let (mut hit, mut gone, mut over) = (None, None, None);
        let mut hide = false;
        let presets = &self.presets;
        tray(
            ui,
            "Presets",
            &mut open,
            false,
            |ui, r| {
                if head_button(ui, r, 38.0, "Save current", "Save these edits as a preset") {
                    name = Some(NameFor::Preset)
                }
                let tip = "Hide the left panel. Tab changes both.";
                hide = head_icon(ui, r, 9.0, Icon::PanelLeft, tip, false);
            },
            |ui| {
                for (i, (n, _)) in presets.iter().enumerate() {
                    let s = list_row(ui, n);
                    if s.clicked() {
                        hit = Some(i);
                    } else if s.hovered() {
                        over = Some(i);
                    }
                    // The first ones come with Tone and always stay.
                    if i >= OWN_PRESETS {
                        s.context_menu(|ui| {
                            if ui.button("Remove preset").clicked() {
                                gone = Some(i);
                                ui.close();
                            }
                        });
                    }
                }
            },
        );
        self.set_open("Presets", open);
        if hide {
            self.toggle_left();
        }
        // The photo shows a preset while the mouse is over its name.
        self.preview = over.filter(|_| hit.is_none()).map(|i| {
            let from = self.presets[i].1.clone();
            let mut e = self.edit();
            for s in Section::ALL {
                if !s.per_photo() && from.is_changed(s) {
                    e.copy_section(&from, s);
                }
            }
            e
        });
        if let Some(i) = gone {
            let (n, _) = self.presets.remove(i);
            let r = self.cat.remove_preset(&n);
            self.check(r);
            self.say(format!("Removed preset {n}"));
        }
        if let Some(i) = hit {
            let (n, e) = self.presets[i].clone();
            self.preset(&[], &n, &e);
        }
        let mut open = !self.ui.closed.contains("History");
        let mut prune = false;
        let others = self.cur.is_some_and(|c| {
            let h = self.history(c);
            (0..h.commits().len()).any(|i| !h.is_in(h.version(), i))
        });
        tray(
            ui,
            "History",
            &mut open,
            false,
            |ui, r| {
                let tip = "Keep only the version that you are on. Ctrl+Z brings the others back.";
                prune = others && head_button(ui, r, 12.0, "Prune others", tip);
            },
            |ui| {
                // A long history scrolls by itself, so that Versions stays in view below it.
                let room = (ui.ctx().content_rect().height() - 600.0).max(150.0);
                let scroll = ScrollArea::vertical()
                    .id_salt(("steps", self.cur))
                    .max_height(room);
                scroll
                    .stick_to_bottom(true)
                    .show(ui, |ui| self.history_list(ui));
            },
        );
        self.set_open("History", open);
        if prune {
            self.ask_prune_others();
        }
        if let Some(what) = name {
            self.dialog = Some(Dialog::Name {
                what,
                text: String::new(),
            });
        }
        self.versions_tray(ui);
    }
    pub fn set_open(&mut self, tray: &'static str, open: bool) {
        if open {
            self.ui.closed.remove(tray);
        } else {
            self.ui.closed.insert(tray);
        }
    }
    fn history_list(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let id = self.cur.unwrap();
        let h = self.history(id).clone();
        let (lanes, path) = (h.lanes(), h.on_path());
        // Each version has a colour. Steps that versions share take the colour of the current one.
        let of = |i: usize| {
            let all = std::iter::once(h.version()).chain(0..h.versions().len());
            all.into_iter().find(|v| h.is_in(*v, i))
        };
        let owner: Vec<Option<usize>> = (0..h.commits().len()).map(of).collect();
        let many = h.versions().len() > 1;
        let colour = |i: usize| match owner[i] {
            Some(v) if many => crate::versions::colour(v),
            Some(_) => p.ink,
            None => p.track,
        };
        let n = h.commits().len();
        let max = lanes.iter().max().copied().unwrap_or(0).min(8);
        let row = 25.0;
        let (r, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), row * n as f32), Sense::hover());
        let x = |l: usize| r.left() + 12.0 + l.min(8) as f32 * 11.0;
        let y = |i: usize| r.top() + i as f32 * row + row / 2.0;
        let mut go = None;
        let mut more = None;
        for (i, c) in h.commits().iter().enumerate() {
            let q = Rect::from_min_size(pos2(r.left(), y(i) - row / 2.0), vec2(r.width(), row));
            if !ui.is_rect_visible(q) {
                continue;
            }
            let s = ui.interact(q, ui.scope_id().with(("step", i)), Sense::click());
            let on = i == h.head();
            s.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &c.label));
            if on {
                ui.painter()
                    .rect_filled(q, 4.0, ui.visuals().widgets.active.weak_bg_fill);
            } else if s.hovered() {
                ui.painter()
                    .rect_filled(q, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
            }
            if s.clicked() {
                go = Some(i);
            }
            s.context_menu(|ui| {
                ui.set_min_width(190.0);
                let branch = h.branch_start(i).is_some();
                let items = [
                    (0, "Start a version here", true),
                    (1, "Name this step", true),
                    (2, "Prune this branch", branch),
                ];
                for (k, t, can) in items {
                    let b = ui.add_enabled(can, Button::new(t));
                    let tip = match (k, can) {
                        (2, true) => "Removes its steps back to the last fork",
                        (2, false) => "This step is part of the version that you are on",
                        _ => "",
                    };
                    if b.clicked() {
                        more = Some((k, i));
                        ui.close();
                    }
                    b.on_disabled_hover_text(tip).hint(tip);
                }
            });
            let when = c.at.map(|t| format!("\n{}", self.cat.local_time(t)));
            let s = s.hint(format!("{}{}", c.label, when.unwrap_or_default()));
            let _ = s;
            let mut right = q.right() - 6.0;
            // The latest step of a version carries its name.
            let tip = h
                .versions()
                .iter()
                .find(|v| many && v.tip() == i)
                .map(|v| v.name.clone());
            if let Some(t) = &c.name.clone().or(tip) {
                let g = ui
                    .painter()
                    .layout(t.clone(), FontId::proportional(11.0), p.ink, 90.0);
                let step =
                    ui.painter()
                        .layout_no_wrap(c.label.clone(), FontId::proportional(12.5), p.ink);
                let room = right - g.size().x - 14.0 - (x(max) + 14.0);
                // The name of the step matters more. Versions are also in the list below.
                if c.name.is_some() || step.size().x <= room {
                    let b = Rect::from_min_size(
                        pos2(right - g.size().x - 10.0, q.center().y - 8.5),
                        vec2(g.size().x + 10.0, 17.0),
                    );
                    ui.painter()
                        .rect_stroke(b, 3.0, Stroke::new(1.0, p.track), StrokeKind::Inside);
                    ui.painter_at(b).galley(b.min + vec2(5.0, 1.0), g, p.ink);
                    right = b.left() - 4.0;
                }
            }
            let left = x(max) + 14.0;
            let ink = if path[i] { p.ink } else { p.dim };
            let f = FontId::proportional(12.5);
            crate::projects::line(ui, pos2(left, q.center().y), &c.label, f, ink, right - left);
        }
        let q = ui.painter();
        for (i, c) in h.commits().iter().enumerate() {
            if let Some(o) = c.parent {
                let o = o as usize;
                let s = Stroke::new(if path[i] { 1.8 } else { 1.2 }, colour(i));
                let (a, b) = (pos2(x(lanes[i]), y(i)), pos2(x(lanes[o]), y(o)));
                if a.x == b.x {
                    q.line_segment([a, b], s);
                } else {
                    // Leaves its parent, bends, and runs down to the child.
                    q.line_segment([a, pos2(a.x, b.y + 9.0)], s);
                    q.add(epaint::QuadraticBezierShape::from_points_stroke(
                        [pos2(a.x, b.y + 9.0), pos2(a.x, b.y), b],
                        false,
                        Color32::TRANSPARENT,
                        s,
                    ));
                }
            }
        }
        for i in 0..n {
            let c = pos2(x(lanes[i]), y(i));
            if i == h.head() {
                q.circle_filled(c, 5.2, if many { colour(i) } else { p.accent });
            } else {
                q.circle(c, 3.4, p.base, Stroke::new(1.4, colour(i)));
            }
        }
        if let Some(i) = go {
            self.checkout(i);
        }
        match more {
            Some((0, i)) => self.versions(|h| {
                h.checkout(i);
                h.add_version();
            }),
            Some((1, i)) => {
                self.checkout(i);
                let text = h.commits()[i].name.clone().unwrap_or_default();
                let what = NameFor::Step;
                self.dialog = Some(Dialog::Name { what, text });
            }
            Some((_, i)) => self.prune(|h| h.prune(i)),
            None => {}
        }
    }
    pub fn right_panel(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        Frame::new()
            .inner_margin(Margin {
                left: 14,
                right: 14,
                top: 12,
                bottom: 0,
            })
            .show(ui, |ui| {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 78.0), Sense::hover());
                self.histogram(ui, r);
                ui.add_space(3.0);
                let t = self
                    .cur
                    .and_then(|c| self.photo(c))
                    .map(|x| {
                        [
                            x.iso.map(|v| format!("ISO {v}")),
                            x.focal.map(|v| format!("{v:.0} mm")),
                            x.aperture.map(|v| format!("f/{v}")),
                            x.shutter.map(|(n, d)| {
                                if n >= d {
                                    format!("{:.1} s", n as f32 / d as f32)
                                } else {
                                    format!("1/{:.0} s", d as f32 / n as f32)
                                }
                            }),
                        ]
                    })
                    .unwrap_or_default();
                let v: Vec<String> = t.into_iter().flatten().collect();
                let v = if v.is_empty() {
                    vec!["No camera data".into()]
                } else {
                    v
                };
                let (r, s) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 17.0), Sense::hover());
                if let Some(x) = self.cur.and_then(|c| self.photo(c)) {
                    let named = |t: &str| (!t.is_empty()).then(|| t.to_string());
                    let taken = (!x.taken.is_empty()).then(|| format!("Taken {}", x.taken));
                    let file = x.path.to_string_lossy().to_string();
                    let all = [named(&x.camera), named(&x.lens), taken, Some(file)];
                    let all: Vec<String> = all.into_iter().flatten().collect();
                    s.on_hover_text(all.join("\n"));
                }
                for (i, s) in v.iter().enumerate() {
                    let k = if v.len() > 1 {
                        i as f32 / (v.len() - 1) as f32
                    } else {
                        0.0
                    };
                    let g =
                        ui.painter()
                            .layout_no_wrap(s.clone(), FontId::proportional(11.5), p.dim);
                    ui.painter().galley(
                        pos2(r.left() + (r.width() - g.size().x) * k, r.top()),
                        g,
                        p.dim,
                    );
                }
            });
        ui.add_space(4.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
        let r = r.shrink2(vec2(14.0, 0.0));
        ui.painter().rect(
            r,
            11.0,
            p.stage,
            Stroke::new(LINE, p.line),
            StrokeKind::Inside,
        );
        let inner = r.shrink(4.0);
        let tools = [
            (Tool::Adjust, Icon::Sliders, "Adjust", "Q"),
            (Tool::Crop, Icon::Crop, "Crop", "W"),
            (Tool::Heal, Icon::Heal, "Heal", "E"),
            (Tool::Mask, Icon::Mask, "Mask", "R"),
        ];
        let cell = |n: f32| {
            let w = inner.width() / 4.0;
            Rect::from_min_size(inner.min + vec2(w * n, 0.0), vec2(w, inner.height()))
        };
        let now = tools.iter().position(|t| t.0 == self.ui.tool).unwrap() as f32;
        let mark = cell(ui.ctx().animate_value_with_time(
            ui.scope_id().with("tool mark"),
            now,
            0.14,
        ));
        let fill = if ui.visuals().dark_mode {
            crate::skins::mix(p.panel, p.ink, 0.10)
        } else {
            p.raise
        };
        ui.painter().rect(
            mark,
            8.0,
            fill,
            Stroke::new(LINE, p.line),
            StrokeKind::Inside,
        );
        let bar =
            Rect::from_center_size(pos2(mark.center().x, mark.bottom() - 2.5), vec2(18.0, 2.5));
        ui.painter().rect_filled(bar, 1.25, p.accent);
        for (i, (t, ic, l, k)) in tools.into_iter().enumerate() {
            let q = cell(i as f32);
            let on = self.ui.tool == t;
            let s = ui
                .interact(q, ui.scope_id().with(("tool", i)), Sense::click())
                .hint(format!("{l} ({k})"));
            s.widget_info(|| WidgetInfo::selected(Role::Button, true, on, l));
            let c = if on || s.hovered() { p.ink } else { p.dim };
            icon(
                ui.painter(),
                Rect::from_center_size(q.center() - vec2(0.0, 8.5), Vec2::splat(16.0)),
                ic,
                c,
            );
            ui.painter().text(
                q.center() + vec2(0.0, 9.0),
                Align2::CENTER_CENTER,
                l,
                FontId::proportional(11.5),
                c,
            );
            if s.clicked() && !on {
                self.tool(t);
            }
        }
        ui.add_space(4.0);
        ScrollArea::vertical()
            .auto_shrink(false)
            .id_salt(("right", self.ui.tool as u8))
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin {
                        left: 14,
                        right: 14,
                        top: 6,
                        bottom: 30,
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        match self.ui.tool {
                            Tool::Adjust => self.adjust(ui),
                            Tool::Crop => self.crop_panel(ui),
                            Tool::Heal => self.heal_panel(ui),
                            Tool::Mask => self.mask_panel(ui),
                        }
                    });
            });
    }
    fn histogram(&mut self, ui: &mut Ui, r: Rect) {
        let p = pal(ui);
        let q = ui.painter_at(r);
        q.rect(
            r,
            ROUND,
            p.stage,
            Stroke::new(LINE, p.line),
            StrokeKind::Inside,
        );
        let r = r.shrink2(vec2(5.0, 4.0));
        if let Some(h) = &self.ui.hist {
            let mut all: Vec<u32> = h.iter().flatten().copied().collect();
            all.sort_unstable();
            let top = all[all.len() - 6].max(1) as f32;
            let dark = ui.visuals().dark_mode;
            let y = |v: u32| r.bottom() - (v as f32 / top).min(1.0) * (r.height() - 4.0);
            let w = r.width() / 127.0;
            for (i, v) in h.iter().enumerate() {
                let x = r.left() + i as f32 * w;
                let mut e: Vec<(f32, usize)> = (0..3).map(|c| (y(v[c]), c)).collect();
                e.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut on = [false; 3];
                for k in 0..3 {
                    on[e[k].1] = true;
                    let to = if k < 2 { e[k + 1].0 } else { r.bottom() };
                    if to - e[k].0 < 0.2 {
                        continue;
                    }
                    let f = |c: usize| {
                        if dark {
                            if on[c] { [190u8, 160, 200][c] } else { 45 }
                        } else if on[c] {
                            235
                        } else {
                            [120u8, 130, 110][c]
                        }
                    };
                    let all = on == [true; 3];
                    let col = if all {
                        Color32::from_gray(if dark { 170 } else { 130 })
                    } else {
                        Color32::from_rgb(f(0), f(1), f(2))
                    };
                    q.rect_filled(
                        Rect::from_min_max(pos2(x, e[k].0), pos2(x + w + 0.4, to)),
                        0.0,
                        col,
                    );
                }
            }
        }
        for (bit, x, t) in [
            (2, r.left() + 12.0, "Show clipped shadows (J)"),
            (1, r.right() - 12.0, "Show clipped highlights (J)"),
        ] {
            let b = Rect::from_center_size(pos2(x, r.top() + 11.0), Vec2::splat(18.0));
            let on = self.ui.clip & bit != 0;
            let s = ui
                .interact(b, ui.scope_id().with(("clip", bit)), Sense::click())
                .hint(t);
            s.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, t));
            if s.clicked() {
                self.ui.clip ^= bit;
            }
            icon(
                &q,
                b.shrink(3.0),
                Icon::Clip,
                if on {
                    p.accent
                } else if s.hovered() {
                    p.ink
                } else {
                    p.dim
                },
            );
        }
    }
    /// A tray for one group of edits. It shows Reset and an eye when something in it changed.
    pub fn section(
        &mut self,
        ui: &mut Ui,
        title: &'static str,
        sec: Option<(Section, &mut Edit)>,
        body: impl FnOnce(&mut Self, &mut Ui, Option<&mut Edit>),
    ) {
        let Some((s, e)) = sec else {
            let mut open = !self.ui.closed.contains(title);
            tray(
                ui,
                title,
                &mut open,
                false,
                |_, _| {},
                |ui| body(self, ui, None),
            );
            return self.set_open(title, open);
        };
        let mut open = self.ui.open.contains(&s);
        let off = e.e.off.contains(&s);
        let changed = e.e.is_changed(s) || off;
        let (mut reset, mut eye) = (false, false);
        let hit = tray(
            ui,
            title,
            &mut open,
            off,
            |ui, r| {
                if changed {
                    let tip = if off {
                        "Turn this section on"
                    } else {
                        "Turn this section off"
                    };
                    eye = head_icon(ui, r, 12.0, Icon::Eye, tip, off);
                    reset = head_button(ui, r, 40.0, "Reset", "");
                }
            },
            |ui| body(self, ui, Some(&mut *e)),
        );
        if hit.clicked() && ui.input(|i| i.modifiers.alt) {
            self.ui.open.clear();
            open = true;
        }
        if open {
            self.ui.open.insert(s);
        } else {
            self.ui.open.remove(&s);
        }
        if eye {
            e.e.toggle_section(s);
            e.note(Act::Done, |_| {
                format!("{title} {}", if off { "on" } else { "off" })
            });
        }
        if reset {
            e.e.reset_section(s);
            e.note(Act::Done, |_| format!("Reset {}", title.to_lowercase()));
        }
    }
    /// White balance, light, the tone curve and presence in one tray. Each part opens and resets by itself.
    fn basic(&mut self, ui: &mut Ui, d: &mut Edit, later: &mut Option<fn(&mut Self)>) {
        let mut open = !self.ui.closed.contains("Basic");
        let off = BASIC.iter().all(|s| d.e.off.contains(s));
        let changed = off || BASIC.iter().any(|s| d.e.is_changed(*s));
        let (mut reset, mut eye) = (false, false);
        tray(
            ui,
            "Basic",
            &mut open,
            off,
            |ui, r| {
                if changed {
                    let tip = if off {
                        "Turn this section on"
                    } else {
                        "Turn this section off"
                    };
                    eye = head_icon(ui, r, 12.0, Icon::Eye, tip, off);
                    reset = head_button(ui, r, 40.0, "Reset", "Reset all four parts");
                }
            },
            |ui| {
                for (n, s) in BASIC.into_iter().enumerate() {
                    let shown = self.ui.open.contains(&s);
                    let auto = match s {
                        Section::Light => Some("Set the light by itself (Ctrl+U)"),
                        Section::WhiteBalance => Some("Set the white balance by itself"),
                        _ => None,
                    };
                    let changed = d.e.is_changed(s);
                    let (flip, clear, set) = part_head(ui, s.label(), shown, changed, n > 0, auto);
                    if set {
                        *later = Some(match s {
                            Section::Light => App::auto_tone,
                            _ => App::auto_white,
                        });
                    }
                    if flip && !self.ui.open.remove(&s) {
                        self.ui.open.insert(s);
                    }
                    if clear {
                        d.e.reset_section(s);
                        d.note(Act::Done, |_| format!("Reset {}", s.label().to_lowercase()));
                    }
                    if self.ui.open.contains(&s) {
                        self.section_body(ui, s, d, later);
                        ui.add_space(4.0);
                    }
                }
            },
        );
        self.set_open("Basic", open);
        if eye {
            d.e.off.retain(|s| !BASIC.contains(s));
            if !off {
                d.e.off.extend(BASIC);
            }
            d.note(Act::Done, |_| {
                format!("Basic {}", if off { "on" } else { "off" })
            });
        }
        if reset {
            BASIC.into_iter().for_each(|s| d.e.reset_section(s));
            d.note(Act::Done, |_| "Reset basic".into());
        }
    }
    fn section_body(
        &mut self,
        ui: &mut Ui,
        s: Section,
        d: &mut Edit,
        later: &mut Option<fn(&mut Self)>,
    ) {
        let a = self;
        match s {
            Section::Profile => {
                let mut m = d.e.monochrome;
                if segments(ui, &mut m, &[(false, "Colour"), (true, "Black and white")]) {
                    d.e.monochrome = m;
                    d.note(Act::Done, |_| {
                        if m {
                            "Black and white".into()
                        } else {
                            "Colour".into()
                        }
                    });
                }
                combo(ui, "Profile", d.e.profile.label(), |ui| {
                    for x in Profile::ALL {
                        if ui.selectable_label(d.e.profile == x, x.label()).clicked() {
                            d.e.profile = x;
                            d.note(Act::Done, |_| format!("Profile: {}", x.label()));
                        }
                    }
                });
                d.row(ui, Param::ProfileAmount, "Profile", &[]);
            }
            Section::WhiteBalance => {
                const W: [(&str, f32, f32); 7] = [
                    ("As shot", 0.0, 0.0),
                    ("Daylight", 6.0, 2.0),
                    ("Cloudy", 16.0, 3.0),
                    ("Shade", 28.0, 5.0),
                    ("Tungsten", -55.0, 0.0),
                    ("Fluorescent", -28.0, 18.0),
                    ("Flash", 10.0, 0.0),
                ];
                let v = (d.e.get(Param::Temp), d.e.get(Param::Tint));
                let now = W.iter().find(|w| (w.1, w.2) == v).map_or("Custom", |w| w.0);
                ui.horizontal(|ui| {
                    ui.set_height(28.0);
                    let w = ui.available_width();
                    ui.allocate_ui(vec2(w - 30.0, 28.0), |ui| {
                        combo(ui, "Preset", now, |ui| {
                            if ui.selectable_label(false, "Auto").clicked() {
                                *later = Some(App::auto_white);
                            }
                            for x in W {
                                if ui.selectable_label(now == x.0, x.0).clicked() {
                                    d.e.set(Param::Temp, x.1);
                                    d.e.set(Param::Tint, x.2);
                                    d.note(Act::Done, |_| format!("White balance: {}", x.0));
                                }
                            }
                        })
                    });
                    if icon_button(
                        ui,
                        Icon::Pick,
                        "",
                        a.ui.pick == Some(Pick::WhiteBalance),
                        "Click a neutral grey in the photo (I)",
                    )
                    .clicked()
                    {
                        a.pick(Pick::WhiteBalance);
                    }
                });
                d.row(ui, Param::Temp, "", &temp());
                d.row(ui, Param::Tint, "", &tint());
            }
            Section::Light => {
                d.rows(
                    ui,
                    &[
                        Param::Exposure,
                        Param::Contrast,
                        Param::Highlights,
                        Param::Shadows,
                        Param::Whites,
                        Param::Blacks,
                    ],
                    "",
                );
            }
            Section::Presence => {
                d.rows(ui, &[Param::Texture, Param::Clarity, Param::Dehaze], "");
                sub_head(ui, "Colour");
                d.row(
                    ui,
                    Param::Vibrance,
                    "",
                    &[hsl(210.0, 0.08, 0.5), hsl(210.0, 0.8, 0.5)],
                );
                d.row(
                    ui,
                    Param::Saturation,
                    "",
                    &[hsl(10.0, 0.0, 0.5), hsl(10.0, 0.9, 0.5)],
                );
            }
            Section::ToneCurve => {
                segments(
                    ui,
                    &mut a.ui.curve,
                    &[
                        (1, "RGB"),
                        (2, "Red"),
                        (3, "Green"),
                        (4, "Blue"),
                        (0, "Regions"),
                    ],
                );
                let t = a.ui.curve;
                let x = curve_editor(ui, t, d.e, a.ui.hist.as_deref());
                d.note(x, |e| {
                    if t == 0 {
                        return "Curve regions".into();
                    }
                    let n = e.curves[t - 1].len().saturating_sub(2);
                    let name = ["RGB", "Red", "Green", "Blue"][t - 1];
                    let s = if n == 1 { "" } else { "s" };
                    format!("{name} curve, {n} point{s}")
                });
                ui.add_space(4.0);
                if t == 0 {
                    d.rows(
                        ui,
                        &[
                            Param::CurveHighlights,
                            Param::CurveLights,
                            Param::CurveDarks,
                            Param::CurveShadows,
                        ],
                        "Curve",
                    );
                } else {
                    ui.label(
                                RichText::new("Click the line to add a point, and drag to pull it. Double-click a point to remove it.")
                                    .weak()
                                    .size(11.5),
                            );
                }
                sub_head(ui, "After the curve");
                d.row(ui, Param::CurveSaturation, "Curve", &[]);
            }
            Section::ColourMixer => {
                if d.e.monochrome {
                    ui.label(RichText::new("Black and white mix").font(bold(11.5)).weak());
                    for (i, h) in BANDS.iter().enumerate() {
                        d.row(
                            ui,
                            Param::GreyRed.nth(i),
                            "Grey mix",
                            &[hsl(*h, 0.6, 0.15), hsl(*h, 0.65, 0.5), hsl(*h, 0.7, 0.88)],
                        );
                    }
                    return;
                }
                let views = [(0, "By type"), (1, "By colour"), (2, "Point")];
                segments(ui, &mut a.ui.mixer_view, &views);
                if a.ui.mixer_view == 1 {
                    return mixer_by_colour(ui, &mut a.ui.band, d);
                }
                if a.ui.mixer_view == 0 {
                    let kinds = [(0, "Hue"), (1, "Saturation"), (2, "Luminance")];
                    segments(ui, &mut a.ui.mixer, &kinds);
                }
                let t = if a.ui.mixer_view == 0 {
                    a.ui.mixer.min(2)
                } else {
                    3
                };
                if t < 3 {
                    for (i, h) in BANDS.iter().enumerate() {
                        let k = match t {
                            0 => [
                                hsl(h - 32.0, 0.7, 0.5),
                                hsl(*h, 0.7, 0.5),
                                hsl(h + 32.0, 0.7, 0.5),
                            ],
                            1 => [hsl(*h, 0.0, 0.5), hsl(*h, 0.45, 0.5), hsl(*h, 0.9, 0.5)],
                            _ => [hsl(*h, 0.6, 0.15), hsl(*h, 0.65, 0.5), hsl(*h, 0.7, 0.85)],
                        };
                        d.row(
                            ui,
                            [Param::HueRed, Param::SatRed, Param::LumRed][t].nth(i),
                            ["Hue", "Saturation", "Luminance"][t],
                            &k,
                        );
                    }
                } else {
                    if icon_button(
                        ui,
                        Icon::Pick,
                        "Pick a colour from the photo",
                        a.ui.pick == Some(Pick::Point),
                        "",
                    )
                    .clicked()
                    {
                        a.pick(Pick::Point);
                    }
                    let mut gone = None;
                    for i in 0..d.e.points.len() {
                        let c = d.e.points[i];
                        ui.push_id(i, |ui| {
                            sub_head(ui, &format!("Colour {}", i + 1));
                            ui.horizontal(|ui| {
                                let (r, _) =
                                    ui.allocate_exact_size(vec2(34.0, 18.0), Sense::hover());
                                ui.painter().rect_filled(r, 2.0, hsl(c.hue, c.sat, c.lum));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("Remove").clicked() {
                                        gone = Some(i);
                                    }
                                });
                            });
                            let q = &mut d.e.points[i];
                            let mut act = (Act::None, String::new());
                            for (l, v, lo, def) in [
                                ("Hue shift", &mut q.d_hue, -100.0, 0.0),
                                ("Saturation", &mut q.d_sat, -100.0, 0.0),
                                ("Luminance", &mut q.d_lum, -100.0, 0.0),
                                ("Range", &mut q.range, 5.0, 35.0),
                            ] {
                                let x = slider(
                                    ui,
                                    Row {
                                        label: l,
                                        min: lo,
                                        max: 100.0,
                                        step: 1.0,
                                        default: def,
                                        track: &[],
                                        label_width: 90.0,
                                    },
                                    v,
                                );
                                if x != Act::None {
                                    act = (
                                        x,
                                        format!("Colour {} {} {v:.0}", i + 1, l.to_lowercase()),
                                    );
                                }
                            }
                            d.note(act.0, |_| act.1);
                        });
                    }
                    if let Some(i) = gone {
                        d.e.points.remove(i);
                        d.note(Act::Done, |_| "Remove point colour".into());
                    }
                }
            }
            Section::ColourGrading => {
                let w = (ui.available_width() - 16.0) / 2.0;
                for pair in [[0, 1], [2, 3]] {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.0;
                        for k in pair {
                            ui.allocate_ui_with_layout(
                                vec2(w, 170.0),
                                Layout::top_down(Align::Center),
                                |ui| {
                                    ui.set_width(w);
                                    let n = ["Shadows", "Midtones", "Highlights", "Global"][k];
                                    let b = Param::ShadowHue.nth(k * 3);
                                    let (mut h, mut s, mut l) =
                                        (d.e.get(b), d.e.get(b.nth(1)), d.e.get(b.nth(2)));
                                    ui.label(if s > 0.0 {
                                        format!("{n}  {h:.0}°, {s:.0}")
                                    } else {
                                        n.into()
                                    });
                                    ui.add_space(3.0);
                                    let x = wheel(ui, &mut h, &mut s, 104.0);
                                    if x != Act::None {
                                        d.e.set(b, h);
                                        d.e.set(b.nth(1), s);
                                    }
                                    d.note(x, |_| format!("{n} grade {h:.0}°, {s:.0}"));
                                    let x = slider(
                                        ui,
                                        Row {
                                            label: n,
                                            min: -100.0,
                                            max: 100.0,
                                            step: 1.0,
                                            default: 0.0,
                                            track: &[
                                                Color32::from_gray(20),
                                                Color32::from_gray(235),
                                            ],
                                            label_width: 0.0,
                                        },
                                        &mut l,
                                    );
                                    if x != Act::None {
                                        d.e.set(b.nth(2), l);
                                    }
                                    d.note(x, |_| format!("{n} luminance {l:+.0}"));
                                },
                            );
                        }
                    });
                }
                sub_head(ui, "Range");
                d.rows(ui, &[Param::GradeBlend, Param::GradeBalance], "Grading");
            }
            Section::Detail => {
                let path = a.cur.and_then(|c| a.photo(c)).map(|p| p.path.clone());
                let task = path.map_or(Task::RawNoise, |p| photo_ai::models::noise_in(&p));
                model_head(ui, a, "AI noise reduction", task);
                if photo_ai::available(task) {
                    let row = ui.scope(|ui| d.rows(ui, &[Param::AiNoise], "AI noise"));
                    // The model needs most of a second to start. Do that while the mouse comes closer.
                    let near = ui.rect_contains_pointer(row.response.rect);
                    if near
                        && !std::mem::replace(&mut a.ui.near_noise, near)
                        && let Some(p) = a.cur.and_then(|c| a.photo(c)).filter(|p| !p.online)
                    {
                        photo_ai::warm(&p.path);
                    }
                    a.ui.near_noise = near;
                } else {
                    let tip = "Free models that run on this computer. Your photos stay here.";
                    if line_button(ui, "Add an AI model").hint(tip).clicked() {
                        a.open_models();
                    }
                }
                sub_head(ui, "Sharpening");
                d.amount(
                    ui,
                    Param::Sharpen,
                    &[
                        Param::SharpenRadius,
                        Param::SharpenDetail,
                        Param::SharpenMask,
                    ],
                    "Sharpening",
                );
                sub_head(ui, "Luminance noise");
                d.amount(
                    ui,
                    Param::Noise,
                    &[Param::NoiseDetail, Param::NoiseContrast],
                    "Noise",
                );
                sub_head(ui, "Colour noise");
                d.amount(
                    ui,
                    Param::ColourNoise,
                    &[Param::ColourNoiseDetail, Param::ColourNoiseSmooth],
                    "Colour noise",
                );
            }
            Section::Lens => a.lens_body(ui, d),
            Section::Transform => {
                d.rows(
                    ui,
                    &[
                        Param::Vertical,
                        Param::Horizontal,
                        Param::Rotate,
                        Param::Aspect,
                        Param::Scale,
                        Param::OffsetX,
                        Param::OffsetY,
                    ],
                    "Transform",
                );
                ui.add_space(4.0);
                let mut f = d.e.fill_frame;
                if check(ui, &mut f, "Fill the frame", "") {
                    d.e.fill_frame = f;
                    d.note(Act::Done, |_| {
                        format!("Fill the frame {}", if f { "on" } else { "off" })
                    });
                }
            }
            Section::Effects => {
                sub(ui, "Vignette");
                const V: [(VignetteStyle, &str); 3] = [
                    (VignetteStyle::HighlightPriority, "Highlight priority"),
                    (VignetteStyle::ColourPriority, "Colour priority"),
                    (VignetteStyle::PaintOverlay, "Paint overlay"),
                ];
                let now = V.iter().find(|v| v.0 == d.e.vignette_style).unwrap().1;
                combo(ui, "Style", now, |ui| {
                    for v in V {
                        if ui
                            .selectable_label(d.e.vignette_style == v.0, v.1)
                            .clicked()
                        {
                            d.e.vignette_style = v.0;
                            d.note(Act::Done, |_| format!("Vignette style: {}", v.1));
                        }
                    }
                });
                d.amount(
                    ui,
                    Param::Vignette,
                    &[
                        Param::VignetteMid,
                        Param::VignetteRound,
                        Param::VignetteFeather,
                        Param::VignetteHighlights,
                    ],
                    "Vignette",
                );
                sub_head(ui, "Grain");
                d.amount(
                    ui,
                    Param::Grain,
                    &[Param::GrainSize, Param::GrainRough],
                    "Grain",
                );
            }
            Section::Calibration => {
                d.row(ui, Param::ShadowTint, "", &tint());
                for (i, (n, h)) in [
                    ("Red primary", 0.0),
                    ("Green primary", 120.0),
                    ("Blue primary", 230.0),
                ]
                .into_iter()
                .enumerate()
                {
                    sub_head(ui, n);
                    let b = Param::RedHue.nth(i * 2);
                    d.row(
                        ui,
                        b,
                        "Calibration",
                        &[
                            hsl(h - 40.0, 0.7, 0.5),
                            hsl(h, 0.7, 0.5),
                            hsl(h + 40.0, 0.7, 0.5),
                        ],
                    );
                    d.row(
                        ui,
                        b.nth(1),
                        "Calibration",
                        &[hsl(h, 0.0, 0.5), hsl(h, 0.9, 0.5)],
                    );
                }
            }
            _ => {}
        }
    }
    fn adjust(&mut self, ui: &mut Ui) {
        let mut state = self.edit();
        let mut d = Edit {
            e: &mut state,
            act: Act::None,
            label: String::new(),
        };
        let mut later: Option<fn(&mut Self)> = None;
        // The profile is the base of all other edits, so it comes first.
        for s in Section::ALL
            .into_iter()
            .filter(|s| !s.per_photo() && !BASIC.contains(s))
        {
            self.section(ui, s.label(), Some((s, &mut d)), |a, ui, d| {
                a.section_body(ui, s, d.unwrap(), &mut later);
            });
            if s == Section::Profile {
                self.basic(ui, &mut d, &mut later);
            }
        }
        let (act, label) = (d.act, d.label);
        self.apply(act, state, label);
        if let Some(f) = later {
            f(self);
        }
    }
    fn crop_panel(&mut self, ui: &mut Ui) {
        let mut e = self.edit();
        let asp = self
            .cur
            .and_then(|c| self.photo(c))
            .map_or(1.5, |p| p.aspect());
        let mut done: Option<String> = None;
        let mut straight = None;
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 8.0) / 2.0;
            ui.spacing_mut().item_spacing.x = 8.0;
            let changed = e.is_changed(Section::Crop);
            boxed(ui);
            let reset = Button::new("Reset crop").min_size(vec2(w, 30.0));
            if ui.add_enabled(changed, reset).clicked() {
                e.reset_section(Section::Crop);
                self.ui.ratio = 0;
                self.ui.lock = true;
                done = Some("Reset crop".into());
            }
            let ok = Button::new(RichText::new("Done").color(pal(ui).panel));
            let ok = ok.fill(pal(ui).ink).min_size(vec2(w, 30.0));
            if ui.add(ok).hint("Keep the crop (Enter)").clicked() {
                self.tool(Tool::Adjust);
            }
        });
        ui.add_space(8.0);
        self.section(ui, "Aspect ratio", None, |a, ui, _| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let now = a.ui.ratio;
            combo(ui, "Ratio", RATIOS[now].0, |ui| {
                for (i, r) in RATIOS.iter().enumerate() {
                    if ui.selectable_label(i == now, r.0).clicked() {
                        a.set_ratio(i);
                    }
                }
            });
            ui.horizontal(|ui| {
                lab(ui, "Custom");
                let [w, h] = &mut a.ui.custom;
                number(ui, w, 0.1..=10000.0, 0.05);
                ui.label("x");
                number(ui, h, 0.1..=10000.0, 0.05);
                if line_button(ui, "Use").clicked() {
                    a.set_ratio(1);
                }
            });
            check(
                ui,
                &mut a.ui.lock,
                "Lock the ratio",
                "Hold Shift while you drag to change this for one drag",
            );
            if button_grid(
                ui,
                1,
                &[(Icon::Swap, "Swap portrait and landscape", false, "X")],
            )
            .is_some()
            {
                a.swap_ratio();
            }
        });
        self.section(ui, "Straighten and rotate", None, |a, ui, _| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let mut v = e.get(Param::Angle);
            let act = slider(ui, Row::of(Param::Angle), &mut v);
            if act != Act::None {
                e.set(Param::Angle, v);
                a.apply(act, e.clone(), format!("Angle {}", Param::Angle.format(v)));
            }
            let auto = [
                (
                    Icon::Straight,
                    "Straighten",
                    false,
                    "Finds the horizon and other level lines",
                ),
                (
                    Icon::City,
                    "Upright",
                    false,
                    "Also corrects buildings that lean back",
                ),
            ];
            if let Some(i) = button_grid(ui, 2, &auto) {
                straight = Some(i == 1);
            }
            let on = a.ui.pick == Some(Pick::Level);
            if button_grid(
                ui,
                1,
                &[(
                    Icon::Pick,
                    "Draw a level line",
                    on,
                    "Drag along a line that must be level",
                )],
            )
            .is_some()
            {
                a.pick(Pick::Level);
            }
            let turns = [
                (Icon::TurnLeft, "Rotate left", false, ""),
                (Icon::TurnRight, "Rotate right", false, ""),
                (Icon::FlipH, "Flip sideways", false, ""),
                (Icon::FlipV, "Flip upside down", false, ""),
            ];
            if let Some(i) = button_grid(ui, 2, &turns) {
                match i {
                    0 | 1 => geometry::quarter_turn(&mut e, i == 1),
                    _ => flip(&mut e, i == 2),
                }
                done = Some(turns[i].1.into());
            }
        });
        self.section(ui, "Guides", None, |a, ui, _| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let g = a.ui.guide;
            combo(ui, "Overlay", GUIDES[g], |ui| {
                for (i, n) in GUIDES.iter().enumerate() {
                    if ui.selectable_label(i == g, *n).clicked() {
                        a.ui.guide = i;
                    }
                }
            });
            check(ui, &mut a.ui.dim, "Dim the area outside the crop", "");
            if matches!(a.ui.guide, 3 | 5)
                && button_grid(
                    ui,
                    1,
                    &[(Icon::TurnRight, "Turn the overlay", false, "Shift+O")],
                )
                .is_some()
            {
                a.ui.guide_turn = (a.ui.guide_turn + 1) % 4;
            }
        });
        self.section(ui, "Position and size", None, |a, ui, _| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let z = a.crop_pixels(&e);
            ui.horizontal(|ui| {
                lab(ui, "Output");
                ui.label(format!(
                    "{} x {} px, {:.1} MP",
                    z[2],
                    z[3],
                    z[2] as f32 * z[3] as f32 / 1e6
                ));
            });
            let mut v = z;
            let mut act = Act::None;
            for (l, i) in [("Width, height", 2), ("Left, top", 0)] {
                ui.horizontal(|ui| {
                    lab(ui, l);
                    for k in [i, i + 1] {
                        let m = z[4 + k % 2];
                        let r = number(ui, &mut v[k], if k > 1 { 16 } else { 0 }..=m, 4.0);
                        if r.changed() {
                            act = if r.dragged() { Act::Live } else { Act::Done };
                            if a.ui.lock && k > 1 {
                                let o = 5 - k;
                                v[o] = (v[k] as f32 * z[o] as f32 / z[k] as f32).round() as u32;
                            }
                        }
                        if r.drag_stopped() {
                            act = Act::Done;
                        }
                    }
                });
            }
            if act != Act::None {
                let (w, h) = (z[4] as f32, z[5] as f32);
                let mut c = photo_core::params::Rect {
                    x: v[0] as f32 / w,
                    y: v[1] as f32 / h,
                    w: (v[2] as f32 / w).min(1.0),
                    h: (v[3] as f32 / h).min(1.0),
                };
                c.x = c.x.min(1.0 - c.w);
                c.y = c.y.min(1.0 - c.h);
                e.crop = c;
                e.crop = geometry::fit_crop(&e, asp);
                a.apply(act, e.clone(), format!("Crop {} x {}", v[2], v[3]));
            }
        });
        if let Some(l) = done {
            self.set(e, l);
        }
        if let Some(upright) = straight {
            self.auto_straight(upright);
        }
    }
    fn mask_panel(&mut self, ui: &mut Ui) {
        let mut e = self.edit();
        let mut act = (Act::None, String::new());
        if !e.masks.is_empty() {
            self.ui.mask = self.ui.mask.min(e.masks.len() - 1);
            self.ui.part = self
                .ui
                .part
                .min(e.masks[self.ui.mask].parts.len().saturating_sub(1));
        }
        let mut add = None;
        self.section(ui, "New mask", None, |a, ui, _| {
            ui.add_enabled_ui(e.masks.len() < MAX_MASKS, |ui| {
                let all = MaskShape::all();
                let of = |s: &MaskShape| (shape_icon(s), s.label(), false, shape_tip(s));
                let main = |s: &MaskShape| {
                    matches!(
                        s,
                        MaskShape::Brush { .. }
                            | MaskShape::Linear { .. }
                            | MaskShape::Radial { .. }
                    )
                };
                let (first, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(main);
                let items: Vec<_> = first.iter().map(of).collect();
                if let Some(i) = button_grid(ui, 3, &items) {
                    add = Some((first[i].clone(), None));
                }
                let more = a.ui.more_masks;
                let (flip, ..) = part_head(ui, "More types", more, false, false, None);
                a.ui.more_masks ^= flip;
                if !more {
                    return;
                }
                let items: Vec<_> = rest.iter().map(of).collect();
                if let Some(i) = button_grid(ui, 2, &items) {
                    add = Some((rest[i].clone(), None));
                }
                sub_head(ui, "Quick colours");
                const QUICK: [(&str, [f32; 3], f32); 3] = [
                    ("Blue sky", [0.42, 0.62, 0.85], 38.0),
                    ("Greenery", [0.30, 0.42, 0.18], 45.0),
                    ("Skin", [0.80, 0.58, 0.46], 24.0),
                ];
                let tip = "Selects by colour only. Refine it with a second shape.";
                let items = QUICK.map(|q| (Icon::Drop, q.0, false, tip));
                if let Some(i) = button_grid(ui, 3, &items) {
                    let (name, rgb, range) = QUICK[i];
                    add = Some((MaskShape::Colour { rgb, range }, Some(name)));
                }
            });
        });
        if let Some((s, n)) = add {
            return self.add_mask(s, n);
        }
        self.section(ui, "Masks", None, |a, ui, _| {
            if e.masks.is_empty() {
                ui.label(RichText::new("No masks yet. Add one to edit part of the photo.").weak());
                return;
            }
            let mut gone = None;
            let mut rows = vec![];
            let mut drag = None;
            for i in 0..e.masks.len() {
                let (hit, r) = mask_row(ui, i, &e.masks[i], a.ui.mask == i);
                rows.push(r);
                match hit {
                    Some(RowHit::Open) => (a.ui.mask, a.ui.part) = (i, 0),
                    Some(RowHit::Remove) => gone = Some(i),
                    Some(RowHit::Eye) => {
                        e.masks[i].hidden ^= true;
                        let how = if e.masks[i].hidden { "hidden" } else { "shown" };
                        act = (Act::Done, format!("Mask {} {how}", i + 1));
                    }
                    Some(RowHit::Drag(done)) => drag = Some((i, done)),
                    None => {}
                }
                // The shapes of the open mask, below its name.
                if a.ui.mask == i && e.masks[i].parts.len() > 1 {
                    let mut out = None;
                    for k in 0..e.masks[i].parts.len() {
                        let q = &e.masks[i].parts[k];
                        let sign = if k == 0 {
                            ""
                        } else {
                            ["+  ", "−  ", "∩  "][q.combine as usize]
                        };
                        let name = format!("{sign}{}", q.shape.label());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.add_space(26.0);
                            ui.vertical(|ui| {
                                let (o, x, _) = item(ui, 100 + k, &name, a.ui.part == k, None);
                                if o {
                                    a.ui.part = k;
                                }
                                if x {
                                    out = Some(k);
                                }
                            });
                        });
                    }
                    if let Some(k) = out {
                        e.masks[i].parts.remove(k);
                        a.ui.part = a.ui.part.min(e.masks[i].parts.len() - 1);
                        act = (Act::Done, format!("Mask {} remove shape", i + 1));
                    }
                }
            }
            if let (Some((from, done)), Some(m)) = (drag, ui.input(|i| i.pointer.latest_pos())) {
                let to = rows.iter().filter(|r| r.center().y < m.y).count();
                let y = rows
                    .get(to)
                    .map_or_else(|| rows[rows.len() - 1].bottom(), |r| r.top());
                let c = pal(ui).accent;
                ui.painter()
                    .hline(rows[0].x_range(), y, Stroke::new(2.0, c));
                let to = if to > from { to - 1 } else { to };
                if done && to != from {
                    let m = e.masks.remove(from);
                    e.masks.insert(to, m);
                    a.ui.mask = to;
                    act = (Act::Done, format!("Move mask {} to {}", from + 1, to + 1));
                }
            }
            ui.add_space(6.0);
            let i = a.ui.mask;
            let room = e.masks.len() < MAX_MASKS;
            let does = button_grid(
                ui,
                3,
                &[
                    (
                        Icon::Copy,
                        "Duplicate",
                        false,
                        "Copy this mask and its adjustments",
                    ),
                    (
                        Icon::Swap,
                        "Opposite",
                        false,
                        "Copy this mask and invert the copy",
                    ),
                    (Icon::Pick, "Rename", false, ""),
                ],
            );
            match does {
                Some(2) => {
                    a.dialog = Some(Dialog::Name {
                        what: NameFor::Mask(i),
                        text: e.masks[i].name.clone().unwrap_or_default(),
                    })
                }
                Some(k) if room => {
                    let mut m = e.masks[i].clone();
                    if k == 1 {
                        m.invert ^= true;
                        m.name = Some(format!("{}, opposite", m.title()));
                        (m.adjust, m.hue, m.wash) = (Default::default(), 0.0, [0.0; 2]);
                    }
                    e.masks.insert(i + 1, m);
                    a.ui.mask = i + 1;
                    act = (
                        Act::Done,
                        if k == 1 {
                            "Add opposite mask"
                        } else {
                            "Duplicate mask"
                        }
                        .into(),
                    );
                }
                Some(_) => a.say(format!("A photo can have {MAX_MASKS} masks")),
                None => {}
            }
            sub_head(ui, "Show the mask as");
            let mut v = if a.ui.show_mask { a.ui.overlay + 1 } else { 0 };
            if segments(
                ui,
                &mut v,
                &[
                    (0, "Off"),
                    (1, "Red"),
                    (2, "Green"),
                    (3, "Blue"),
                    (4, "B&W"),
                ],
            ) {
                a.ui.show_mask = v > 0;
                if v > 0 {
                    a.ui.overlay = v - 1;
                }
            }
            if let Some(i) = gone {
                e.masks.remove(i);
                a.ui.part = 0;
                act = (Act::Done, "Remove mask".into());
            }
        });
        let i = self.ui.mask;
        if act.0 != Act::None || i >= e.masks.len() {
            return self.apply(act.0, e, act.1);
        }
        let mut join = None;
        let parts: usize = e.masks.iter().map(|m| m.parts.len()).sum();
        let mut note = |x: Act, l: String| {
            if x != Act::None {
                act = (x, format!("Mask {} {l}", i + 1));
            }
        };
        self.section(ui, "Shape", None, |a, ui, _| {
            let m = &mut e.masks[i];
            ui.label(RichText::new("Combine with another shape").font(bold(11.5)).weak());
            ui.add_space(4.0);
            ui.add_enabled_ui(parts < MAX_PARTS, |ui| {
                let w = (ui.available_width() - 12.0) / 3.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    boxed(ui);
                    for (c, l, tip) in [
                        (Combine::Add, "Add", "Add another area to this mask"),
                        (
                            Combine::Subtract,
                            "Subtract",
                            "Take an area away from this mask",
                        ),
                        (
                            Combine::Intersect,
                            "Intersect",
                            "Keep only where both areas meet",
                        ),
                    ] {
                        let button = Button::new(l).min_size(vec2(w, 30.0));
                        let (s, _) =
                            containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
                                for s in MaskShape::all() {
                                    if ui.button(s.label()).clicked() {
                                        join = Some((s, c));
                                        ui.close();
                                    }
                                }
                            });
                        s.hint(tip);
                    }
                });
            });
            let k = a.ui.part;
            sub_head(ui, &format!("{} settings", m.parts[k].shape.label()));
            if k > 0 {
                let c = &mut m.parts[k].combine;
                if segments(
                    ui,
                    c,
                    &[
                        (Combine::Add, "Add"),
                        (Combine::Subtract, "Subtract"),
                        (Combine::Intersect, "Intersect"),
                    ],
                ) {
                    note(Act::Done, "shape order".into());
                }
            }
            let q = &mut m.parts[k];
            if q.shape.has_feather() {
                let x = slider(ui, plain("Feather", 0.0, 50.0), &mut q.feather);
                note(x, format!("feather {}", q.feather));
            }
            match &q.shape {
                MaskShape::Radial { .. } | MaskShape::Rectangle { .. } => {
                    let row = Row { max: 180.0, ..plain("Rotation", -180.0, 0.0) };
                    let x = slider(ui, row, &mut q.angle);
                    note(x, format!("rotation {:+.0}°", q.angle));
                }
                MaskShape::Linear { a: f, b: t } | MaskShape::Mirrored { a: f, b: t } => {
                    // These have no angle of their own. Turn the second point around the middle.
                    let asp = a.cur.and_then(|c| a.photo(c)).map_or(1.5, |p| p.aspect());
                    let (dx, dy) = ((t[0] - f[0]) * asp, t[1] - f[1]);
                    let mut v = (-dx).atan2(dy).to_degrees().round();
                    let row = Row { max: 180.0, ..plain("Rotation", -180.0, 0.0) };
                    let x = slider(ui, row, &mut v);
                    if x != Act::None {
                        let mirrored = matches!(q.shape, MaskShape::Mirrored { .. });
                        let mid = if mirrored { *f } else { [(f[0] + t[0]) / 2.0, (f[1] + t[1]) / 2.0] };
                        let len = dx.hypot(dy) * if mirrored { 1.0 } else { 0.5 };
                        let (s, c) = v.to_radians().sin_cos();
                        let d = [-s * len / asp, c * len];
                        let b = [mid[0] + d[0], mid[1] + d[1]];
                        q.shape = if mirrored { MaskShape::Mirrored { a: mid, b } } else { MaskShape::Linear { a: [mid[0] - d[0], mid[1] - d[1]], b } };
                    }
                    note(x, format!("rotation {v:+.0}°"));
                }
                _ => {}
            }
            match &mut q.shape {
                MaskShape::Luminance { from, to }
                | MaskShape::Saturation { from, to }
                | MaskShape::Detail { from, to } => {
                    let x = slider(ui, plain("From", 0.0, 40.0), from);
                    *to = to.max(*from);
                    note(x, format!("from {from}"));
                    let x = slider(ui, plain("To", 0.0, 100.0), to);
                    *from = from.min(*to);
                    note(x, format!("to {to}"));
                }
                MaskShape::Colour { rgb, range } => {
                    let x = slider(ui, plain("Range", 5.0, 35.0), range);
                    note(x, format!("range {range}"));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                        let c = rgb.map(|v| (v * 255.0) as u8);
                        ui.painter().rect(
                            r,
                            ROUND,
                            Color32::from_rgb(c[0], c[1], c[2]),
                            Stroke::new(LINE, pal(ui).line),
                            StrokeKind::Inside,
                        );
                        if button_grid(
                            ui,
                            1,
                            &[(
                                Icon::Pick,
                                "Pick a colour from the photo",
                                a.ui.pick == Some(Pick::MaskColour),
                                "",
                            )],
                        )
                        .is_some()
                        {
                            a.pick(Pick::MaskColour);
                        }
                    });
                }
                MaskShape::Brush { dabs } => {
                    slider(
                        ui,
                        Row {
                            min: 0.3, max: 30.0, step: 0.1, ..plain("Brush size", 0.3, 8.0)
                        },
                        &mut a.ui.brush,
                    );
                    ui.add_space(4.0);
                    let row = plain("Follow edges", 0.0, 60.0);
                    let x = slider(ui, row, &mut q.edges);
                    note(x, format!("follow edges {}", q.edges));
                    ui.add_space(4.0);
                    segments(ui, &mut a.ui.erase, &[(false, "Paint"), (true, "Erase")]);
                    if !dabs.is_empty()
                        && button_grid(ui, 1, &[(Icon::Close, "Clear the brush", false, "")])
                            .is_some()
                    {
                        dabs.clear();
                        note(Act::Done, "clear brush".into());
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Hold Alt to switch between paint and erase. [ and ] change the size. Hold Space to move the photo. For fine detail, zoom in and keep the middle of the brush on the subject.",
                        )
                        .weak()
                        .size(11.5),
                    );
                }
                _ => {}
            }
            ui.add_space(4.0);
            if check(ui, &mut q.invert, "Invert this shape", "") {
                note(
                    Act::Done,
                    format!("invert shape {}", if q.invert { "on" } else { "off" }),
                );
            }
            sub_head(ui, "Complete mask");
            let x = slider(ui, plain("Strength", 0.0, 100.0), &mut m.amount);
            note(x, format!("strength {}", m.amount));
            if check(ui, &mut m.invert, "Invert the mask", "") {
                note(
                    Act::Done,
                    format!("invert {}", if m.invert { "on" } else { "off" }),
                );
            }
        });
        use Param::*;
        const GROUPS: [(&str, &[Param]); 4] = [
            (
                "Mask light",
                &[Exposure, Contrast, Highlights, Shadows, Whites, Blacks],
            ),
            ("Mask colour", &[Temp, Tint, Vibrance, Saturation]),
            ("Mask presence", &[Texture, Clarity, Dehaze, Grain]),
            ("Mask detail", &[Sharpen, Noise]),
        ];
        for (t, list) in GROUPS {
            self.section(ui, t, None, |a, ui, _| {
                let a_ui = &mut a.ui;
                let m = &mut e.masks[i];
                for q in list {
                    let k = LOCAL.iter().position(|l| l == q).unwrap();
                    let (a, b) = (temp(), tint());
                    let track: &[Color32] = match q {
                        Temp => &a,
                        Tint => &b,
                        _ => &[],
                    };
                    let label = match q {
                        Sharpen => "Sharpness",
                        Noise => "Noise reduction",
                        Grain => "Grain",
                        _ => q.spec().label,
                    };
                    // Sharpness, noise and grain can also go below the setting of the photo.
                    let min = if matches!(q, Sharpen | Noise | Grain) {
                        -100.0
                    } else {
                        q.spec().min
                    };
                    let max = q.spec().max.min(100.0);
                    let v = &mut m.adjust[k];
                    let x = slider(
                        ui,
                        Row {
                            track,
                            label,
                            min,
                            max,
                            ..Row::of(*q)
                        },
                        v,
                    );
                    note(
                        x,
                        format!(
                            "{} {}",
                            label.to_lowercase(),
                            photo_core::params::format_value(*v, min, q.spec().step)
                        ),
                    );
                }
                if t == "Mask colour" {
                    let bow: Vec<Color32> = (0..=12)
                        .map(|k| hsl(k as f32 * 30.0 + 180.0, 0.6, 0.55))
                        .collect();
                    let x = slider(
                        ui,
                        Row {
                            track: &bow,
                            min: -180.0,
                            max: 180.0,
                            ..plain("Hue shift", 0.0, 0.0)
                        },
                        &mut m.hue,
                    );
                    note(x, format!("hue {:+.0}", m.hue));
                    sub_head(ui, "Colour wash");
                    let names = [
                        (3, "All"),
                        (0, "Shadows"),
                        (1, "Midtones"),
                        (2, "Highlights"),
                    ];
                    segments(ui, &mut a_ui.wash, &names);
                    let k = a_ui.wash;
                    ui.vertical_centered(|ui| {
                        let [h, s] = match k {
                            3 => &mut m.wash,
                            _ => m.tones[k].first_chunk_mut::<2>().unwrap(),
                        };
                        let x = wheel(ui, h, s, 112.0);
                        let name = ["shadows ", "midtones ", "highlights ", ""][k];
                        note(x, format!("wash {name}{h:.0}°, {s:.0}"));
                    });
                    if k < 3 {
                        let v = &mut m.tones[k][2];
                        let x = slider(ui, plain("Brightness", -100.0, 0.0), v);
                        note(x, format!("wash brightness {v:+.0}"));
                    }
                }
            });
        }
        // While an adjustment moves, the photo shows without the overlay and the outline.
        let area = [
            "feather", "rotation", "from ", "to ", "range", "follow", "invert", "shape", "remove",
            "clear",
        ];
        let word = act
            .1
            .split_once(' ')
            .and_then(|x| x.1.split_once(' '))
            .map_or("", |x| x.1);
        if act.0 != Act::None && !area.iter().any(|w| word.starts_with(w)) {
            self.ui.adjusted = ui.input(|i| i.time);
        }
        if let Some((s, c)) = join {
            let colour = matches!(s, MaskShape::Colour { .. });
            e.masks[i].parts.push(MaskPart::new(s.clone(), c));
            self.ui.part = e.masks[i].parts.len() - 1;
            act = (
                Act::Done,
                format!(
                    "Mask {} {} {}",
                    i + 1,
                    ["add", "subtract", "intersect"][c as usize],
                    s.label().to_lowercase()
                ),
            );
            self.ui.show_mask = true;
            if colour {
                self.pick(Pick::MaskColour);
            }
        }
        self.apply(act.0, e, act.1);
    }
}
fn plain(label: &str, min: f32, default: f32) -> Row<'_> {
    Row {
        label,
        min,
        max: 100.0,
        step: 1.0,
        default,
        track: &[],
        label_width: 90.0,
    }
}
fn shape_icon(s: &MaskShape) -> Icon {
    match s {
        MaskShape::Linear { .. } => Icon::Linear,
        MaskShape::Mirrored { .. } => Icon::Mirrored,
        MaskShape::Radial { .. } => Icon::Radial,
        MaskShape::Rectangle { .. } => Icon::Square,
        MaskShape::Luminance { .. } => Icon::Luminance,
        MaskShape::Saturation { .. } => Icon::Saturation,
        MaskShape::Detail { .. } => Icon::Detail,
        MaskShape::Colour { .. } => Icon::Drop,
        MaskShape::Brush { .. } => Icon::Brush,
        MaskShape::Whole => Icon::One,
    }
}
fn shape_tip(s: &MaskShape) -> &'static str {
    match s {
        MaskShape::Linear { .. } => "Fades from one side to the other",
        MaskShape::Mirrored { .. } => "A band that fades out on both sides",
        MaskShape::Radial { .. } => "An ellipse",
        MaskShape::Rectangle { .. } => "A box",
        MaskShape::Luminance { .. } => "By brightness, for example only highlights",
        MaskShape::Saturation { .. } => "By colour strength, from grey to vivid",
        MaskShape::Detail { .. } => "By texture, from smooth to detailed",
        MaskShape::Colour { .. } => "By a colour that you pick in the photo",
        MaskShape::Brush { .. } => "Paint it by hand",
        MaskShape::Whole => "Everything. Subtract shapes to protect areas.",
    }
}
fn flip(e: &mut EditState, h: bool) {
    let c = e.crop;
    if h {
        e.flip_x ^= true;
        e.crop.x = 1.0 - c.x - c.w;
    } else {
        e.flip_y ^= true;
        e.crop.y = 1.0 - c.y - c.h;
    }
    let a = -e.get(Param::Angle);
    e.set(Param::Angle, a);
}
fn lab(ui: &mut Ui, l: &str) {
    ui.allocate_ui_with_layout(
        vec2(96.0, 26.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_width(96.0);
            ui.label(l);
        },
    );
}
fn combo(ui: &mut Ui, l: &str, now: &str, body: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_height(30.0);
        lab(ui, l);
        boxed(ui);
        ComboBox::from_id_salt(l)
            .width(ui.available_width())
            .selected_text(now)
            .show_ui(ui, body);
    });
}
/// A heading with the name of the model that does this job. A click on the name opens the settings.
pub fn model_head(ui: &mut Ui, a: &mut App, t: &str, task: Task) {
    ui.horizontal(|ui| {
        ui.set_height(18.0);
        ui.spacing_mut().interact_size.y = 18.0;
        ui.spacing_mut().button_padding = vec2(4.0, 0.0);
        ui.label(RichText::new(t).font(bold(12.0)));
        let Some(m) = photo_ai::models::chosen(task).filter(|_| photo_ai::available(task)) else {
            return;
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let b = Button::new(RichText::new(m.name).size(11.5).weak()).frame(false);
            if ui
                .add(b)
                .hint("The model for this job. Click to change it.")
                .clicked()
            {
                a.open_models();
            }
        });
    });
    ui.add_space(2.0);
}
fn sub(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).font(bold(12.0)));
    ui.add_space(2.0);
}
/// A text button on the right of a tray header, `x` points from the edge.
pub fn head_button(ui: &Ui, r: Rect, x: f32, text: &str, tip: &str) -> bool {
    let p = pal(ui);
    let g = ui
        .painter()
        .layout_no_wrap(text.into(), FontId::proportional(12.0), p.dim);
    let b = Rect::from_min_max(
        pos2(r.right() - x - g.size().x - 6.0, r.top() + 7.0),
        pos2(r.right() - x + 2.0, r.bottom() - 7.0),
    );
    let s = ui.interact(
        b,
        ui.scope_id().with((r.top() as i32, text)),
        Sense::click(),
    );
    let s = if tip.is_empty() { s } else { s.hint(tip) };
    s.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    ui.painter().text(
        b.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(12.0),
        if s.hovered() { p.ink } else { p.dim },
    );
    s.clicked()
}
fn head_icon(ui: &Ui, r: Rect, x: f32, i: Icon, tip: &str, faint: bool) -> bool {
    let p = pal(ui);
    let b = Rect::from_center_size(pos2(r.right() - x - 9.0, r.center().y), Vec2::splat(24.0));
    let s = ui
        .interact(b, ui.scope_id().with((r.top() as i32, tip)), Sense::click())
        .hint(tip);
    s.widget_info(|| WidgetInfo::labeled(Role::Button, true, tip));
    icon(
        ui.painter(),
        b.shrink(4.5),
        i,
        if faint {
            p.track
        } else if s.hovered() {
            p.ink
        } else {
            p.dim
        },
    );
    s.clicked()
}
/// A plain clickable line in a list.
fn list_row(ui: &mut Ui, text: &str) -> Response {
    let p = pal(ui);
    let (r, s) = ui.allocate_exact_size(vec2(ui.available_width(), 27.0), Sense::click());
    s.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    ui.painter().rect_filled(
        r.expand2(vec2(6.0, 0.0)),
        ROUND,
        ui.style().interact(&s).weak_bg_fill,
    );
    ui.painter_at(r).text(
        r.left_center() + vec2(3.0, 0.0),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(12.5),
        p.ink,
    );
    s
}
/// A row in the spot or mask list. Returns (selected, removed, eye clicked).
pub fn item(ui: &mut Ui, i: usize, l: &str, on: bool, eye: Option<bool>) -> (bool, bool, bool) {
    let p = pal(ui);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 27.0), Sense::hover());
    if on {
        ui.painter()
            .rect_filled(r, ROUND, ui.visuals().widgets.active.weak_bg_fill);
    }
    let s = ui.interact(
        Rect::from_min_max(r.min, pos2(r.right() - 56.0, r.bottom())),
        ui.scope_id().with(("item", i)),
        Sense::click(),
    );
    s.widget_info(|| WidgetInfo::selected(Role::Button, true, on, l));
    ui.painter().text(
        r.left_center() + vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        l,
        FontId::proportional(12.5),
        p.ink,
    );
    let b = |ui: &Ui, x: f32, k: &str, ic: Icon, c: Color32, t: &str| {
        let q = Rect::from_center_size(pos2(r.right() - x, r.center().y), Vec2::splat(22.0));
        let s = ui
            .interact(q, ui.scope_id().with((k, i)), Sense::click())
            .hint(t);
        s.widget_info(|| WidgetInfo::labeled(Role::Button, true, t));
        icon(
            ui.painter(),
            q.shrink(4.0),
            ic,
            if s.hovered() { p.ink } else { c },
        );
        s.clicked()
    };
    let x = b(ui, 14.0, "x", Icon::Close, p.dim, "Remove");
    let h = eye.is_some_and(|v| {
        b(
            ui,
            40.0,
            "eye",
            Icon::Eye,
            if v { p.dim } else { p.track },
            "Show or hide the effect",
        )
    });
    (s.clicked(), x, h)
}
