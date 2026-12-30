//! Small controls that match the design: rows, sections, icon buttons, colour wheels, curves.
use crate::theme::{Icon, LINE, ROUND, TRAY, bold, icon, pal};
use eframe::egui::*;
use photo_core::{Param, params::format_value};

/// What a control did in this frame. `Done` means the value is final and can become a history step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    None,
    Live,
    Done,
}

/// Draws keys as key caps. ", " stands between two keys.
pub fn key_caps(ui: &mut Ui, keys: &str) {
    let p = pal(ui);
    let keys = crate::system::keys(keys);
    ui.spacing_mut().item_spacing.x = 4.0;
    for k in keys.split(", ") {
        let f = FontId::proportional(11.5);
        let g = ui.painter().layout_no_wrap(k.into(), f, p.ink);
        let size = vec2((g.size().x + 11.0).max(20.0), 19.0);
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        let line = Stroke::new(LINE, p.track);
        ui.painter().rect(r, 5.0, p.raise, line, StrokeKind::Inside);
        ui.painter().galley(r.center() - g.size() / 2.0, g, p.ink);
    }
}
/// Tooltips that show keys as key caps. "Folders (C)" shows "Folders" and a C key.
pub trait Hint {
    fn hint(self, tip: impl AsRef<str>) -> Response;
}
impl Hint for Response {
    fn hint(self, tip: impl AsRef<str>) -> Response {
        let tip = &*crate::system::keys(tip.as_ref());
        if tip.is_empty() {
            return self;
        }
        let split = tip.strip_suffix(')').and_then(|t| t.rsplit_once(" ("));
        let short = |k: &&str| k.chars().count() < 13;
        let (text, keys) = match split {
            Some((t, k)) if k.split(", ").all(|k| short(&k)) => (t, k.split(", ").collect()),
            _ => (tip, vec![]),
        };
        // Keys show at once. An explanation waits a little, because it can cover the next button.
        if keys.is_empty() {
            let id = self.id.with("hint");
            let now = self.ctx.input(|i| i.time);
            let last: Option<(f64, f64)> = self.ctx.data(|d| d.get_temp(id));
            if self.hovered() {
                let since = last.filter(|l| now - l.1 < 0.3).map_or(now, |l| l.0);
                self.ctx.data_mut(|d| d.insert_temp(id, (since, now)));
                let wait = 0.55 - (now - since);
                if wait > 0.0 {
                    let wait = std::time::Duration::from_secs_f64(wait.min(0.1));
                    self.ctx.request_repaint_after(wait);
                    return self;
                }
            }
        }
        self.on_hover_ui(|ui| {
            if keys.is_empty() {
                ui.set_max_width(300.0);
                ui.label(text);
                return;
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(text);
                ui.add_space(3.0);
                key_caps(ui, &keys.join(", "));
            });
        })
    }
}
pub fn icon_button(ui: &mut Ui, i: Icon, text: &str, on: bool, tip: &str) -> Response {
    icon_button_dim(ui, i, text, on, tip, false)
}
pub fn icon_button_dim(
    ui: &mut Ui,
    i: Icon,
    text: &str,
    on: bool,
    tip: &str,
    dim: bool,
) -> Response {
    let p = pal(ui);
    let ink = if dim || !ui.is_enabled() {
        p.dim
    } else {
        p.ink
    };
    let g = ui
        .painter()
        .layout_no_wrap(text.into(), FontId::proportional(12.5), ink);
    let w = 24.0
        + if text.is_empty() {
            0.0
        } else {
            g.size().x + 9.0
        };
    let (r, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    let resp = if tip.is_empty() { resp } else { resp.hint(tip) };
    let name = if text.is_empty() {
        tip.to_string()
    } else {
        text.to_string()
    };
    let en = ui.is_enabled();
    resp.widget_info(|| WidgetInfo::selected(Role::Button, en, on, &name));
    if ui.is_rect_visible(r) {
        let v = ui.style().interact(&resp);
        let fill = if on {
            ui.visuals().widgets.active.weak_bg_fill
        } else {
            v.weak_bg_fill
        };
        ui.painter().rect_filled(r, ROUND, fill);
        if resp.has_focus() {
            ui.painter()
                .rect_stroke(r, ROUND, Stroke::new(1.5, p.ink), StrokeKind::Inside);
        }
        icon(
            ui.painter(),
            Rect::from_min_size(pos2(r.left() + 4.5, r.center().y - 7.5), Vec2::splat(15.0)),
            i,
            ink,
        );
        ui.painter().galley(
            pos2(r.left() + 24.0, r.center().y - g.size().y / 2.0),
            g,
            ink,
        );
    }
    resp
}
pub fn line_button(ui: &mut Ui, text: &str) -> Response {
    let p = pal(ui);
    ui.add(
        Button::new(text)
            .fill(p.raise)
            .stroke(Stroke::new(LINE, p.line)),
    )
}
pub fn solid_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    let p = pal(ui);
    ui.add_enabled(
        enabled,
        Button::new(RichText::new(text).color(p.panel))
            .fill(p.ink)
            .min_size(vec2(64.0, 28.0)),
    )
}
/// Bordered buttons in equal columns, so that their edges always line up.
/// Each item is icon, text, selected, tooltip. Returns the one that was clicked.
pub fn button_grid(
    ui: &mut Ui,
    columns: usize,
    items: &[(Icon, &str, bool, &str)],
) -> Option<usize> {
    let p = pal(ui);
    let (gap, h) = (6.0, 30.0);
    let w = (ui.available_width() - gap * (columns as f32 - 1.0)) / columns as f32;
    let rows = items.len().div_ceil(columns) as f32;
    let (r, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), rows * (h + gap) - gap),
        Sense::hover(),
    );
    let mut hit = None;
    for (n, (i, text, on, tip)) in items.iter().enumerate() {
        let at = r.min
            + vec2(
                (n % columns) as f32 * (w + gap),
                (n / columns) as f32 * (h + gap),
            );
        let q = Rect::from_min_size(at, vec2(w, h));
        let s = ui.interact(q, ui.scope_id().with(("grid", n, text)), Sense::click());
        let (en, on) = (ui.is_enabled(), *on);
        s.widget_info(|| WidgetInfo::selected(Role::Button, en, on, *text));
        let s = if tip.is_empty() { s } else { s.hint(*tip) };
        let fill = if on {
            ui.visuals().selection.bg_fill
        } else {
            p.raise
        };
        ui.painter().rect(
            q,
            ROUND,
            fill,
            Stroke::new(LINE, if on { p.track } else { p.line }),
            StrokeKind::Inside,
        );
        ui.painter()
            .rect_filled(q, ROUND, ui.style().interact(&s).weak_bg_fill);
        let ink = if en { p.ink } else { p.dim };
        let g = ui
            .painter()
            .layout_no_wrap((*text).into(), FontId::proportional(12.5), ink);
        let left = q.center().x - (g.size().x + 20.0) / 2.0;
        icon(
            ui.painter(),
            Rect::from_min_size(pos2(left, q.center().y - 7.0), Vec2::splat(14.0)),
            *i,
            ink,
        );
        ui.painter()
            .galley(pos2(left + 20.0, q.center().y - g.size().y / 2.0), g, ink);
        if s.clicked() {
            hit = Some(n);
        }
    }
    hit
}
/// A check box with soft corners. Returns true when it changed.
pub fn check(ui: &mut Ui, on: &mut bool, text: &str, tip: &str) -> bool {
    let p = pal(ui);
    let g = ui
        .painter()
        .layout_no_wrap(text.into(), FontId::proportional(12.5), p.ink);
    let (r, s) = ui.allocate_exact_size(vec2(g.size().x + 25.0, 26.0), Sense::click());
    let s = if tip.is_empty() { s } else { s.hint(tip) };
    if s.clicked() {
        *on ^= true;
    }
    let (en, v) = (ui.is_enabled(), *on);
    s.widget_info(|| WidgetInfo::selected(Role::CheckBox, en, v, text));
    let b = Rect::from_min_size(pos2(r.left() + 1.0, r.center().y - 8.0), Vec2::splat(16.0));
    let t = ui.ctx().animate_bool_responsive(s.id, v);
    let edge = if s.hovered() || s.has_focus() {
        p.dim
    } else {
        p.track
    };
    ui.painter()
        .rect(b, 5.0, p.raise, Stroke::new(LINE, edge), StrokeKind::Inside);
    if t > 0.0 {
        ui.painter().rect_filled(b, 5.0, p.ink.gamma_multiply(t));
        let q = |x: f32, y: f32| b.min + vec2(x, y);
        let line = Stroke::new(1.7, p.panel.gamma_multiply(t));
        ui.painter()
            .line(vec![q(4.4, 8.2), q(7.0, 10.8), q(11.6, 5.6)], line);
    }
    ui.painter().galley(
        pos2(b.right() + 8.0, r.center().y - g.size().y / 2.0),
        g,
        p.ink,
    );
    s.clicked()
}
/// A slider without label or value.
pub fn plain_slider(ui: &mut Ui, v: &mut f32, min: f32, max: f32, width: f32, tip: &str) {
    let p = pal(ui);
    let (r, s) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click_and_drag());
    if let Some(m) = s.interact_pointer_pos() {
        *v = min + (max - min) * ((m.x - r.left() - 7.0) / (r.width() - 14.0)).clamp(0.0, 1.0);
    }
    let val = *v as f64;
    s.widget_info(|| WidgetInfo::slider(true, val, tip));
    let bar = Rect::from_center_size(r.center(), vec2(r.width() - 14.0, 3.0));
    let c = pos2(
        bar.left() + bar.width() * (*v - min) / (max - min),
        bar.center().y,
    );
    ui.painter().rect_filled(bar, 1.5, p.track);
    ui.painter().rect_filled(bar.with_max_x(c.x), 1.5, p.ink);
    ui.painter().circle(
        c,
        5.8,
        if ui.visuals().dark_mode {
            p.ink
        } else {
            p.raise
        },
        Stroke::new(
            1.4,
            if ui.visuals().dark_mode {
                p.panel
            } else {
                p.dim
            },
        ),
    );
    s.hint(tip);
}
/// A number field of fixed size.
pub fn number<N: emath::Numeric>(
    ui: &mut Ui,
    v: &mut N,
    range: std::ops::RangeInclusive<N>,
    speed: f32,
) -> Response {
    ui.scope(|ui| {
        boxed(ui);
        ui.add_sized(
            [64.0, 26.0],
            DragValue::new(v)
                .range(range)
                .speed(speed)
                .max_decimals(2)
                .update_while_editing(false),
        )
    })
    .inner
}
/// Gives drop-down lists and number fields in this area a visible box.
pub fn boxed(ui: &mut Ui) {
    let p = pal(ui);
    let w = &mut ui.visuals_mut().widgets;
    for (s, line) in [
        (&mut w.inactive, p.line),
        (&mut w.hovered, p.track),
        (&mut w.open, p.track),
        (&mut w.active, p.track),
    ] {
        s.weak_bg_fill = p.raise;
        s.bg_stroke = Stroke::new(LINE, line);
    }
}
pub fn sub_head(ui: &mut Ui, text: &str) {
    let p = pal(ui);
    ui.add_space(11.0);
    let r = ui.available_rect_before_wrap();
    ui.painter()
        .hline(r.x_range(), r.top(), Stroke::new(LINE, p.line));
    ui.add_space(11.0);
    ui.label(RichText::new(text).font(bold(12.0)).color(p.ink));
    ui.add_space(2.0);
}
/// One choice from a few. The mark slides to the new choice.
pub fn segments<T: PartialEq + Copy>(ui: &mut Ui, cur: &mut T, items: &[(T, &str)]) -> bool {
    let w = ui.available_width();
    let hit = segments_sized(ui, cur, items, w);
    ui.add_space(5.0);
    hit
}
pub fn segments_sized<T: PartialEq + Copy>(
    ui: &mut Ui,
    cur: &mut T,
    items: &[(T, &str)],
    width: f32,
) -> bool {
    let p = pal(ui);
    let (r, base) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
    ui.painter().rect(
        r,
        ROUND + 1,
        p.stage,
        Stroke::new(LINE, p.line),
        StrokeKind::Inside,
    );
    let inner = r.shrink(3.0);
    let w = inner.width() / items.len() as f32;
    let cell = |n: f32| Rect::from_min_size(inner.min + vec2(w * n, 0.0), vec2(w, inner.height()));
    if let Some(n) = items.iter().position(|i| i.0 == *cur) {
        let x = ui
            .ctx()
            .animate_value_with_time(base.id.with("mark"), n as f32, 0.12);
        let fill = if ui.visuals().dark_mode {
            p.chosen()
        } else {
            p.raise
        };
        ui.painter().rect(
            cell(x),
            ROUND - 2,
            fill,
            Stroke::new(LINE, p.line),
            StrokeKind::Inside,
        );
    }
    let mut hit = false;
    for (n, (v, l)) in items.iter().enumerate() {
        let q = cell(n as f32);
        let resp = ui.interact(q, base.id.with(("seg", n)), Sense::click());
        let on = *cur == *v;
        let en = ui.is_enabled();
        resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, en, on, *l));
        if resp.clicked() && !on {
            *cur = *v;
            hit = true;
        }
        let ink = if on || resp.hovered() { p.ink } else { p.dim };
        let size = if items.len() > 4 && width < 330.0 {
            11.0
        } else {
            12.0
        };
        ui.painter().text(
            q.center(),
            Align2::CENTER_CENTER,
            l,
            FontId::proportional(size),
            ink,
        );
    }
    hit
}
/// A folder that is chosen with a button: its path in a quiet box. An empty path says that there is none.
pub fn path_box(ui: &mut Ui, path: &str, width: f32) {
    let p = pal(ui);
    let (r, s) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
    ui.painter().rect_filled(r, ROUND, p.stage);
    let q = Rect::from_center_size(r.left_center() + vec2(16.0, 0.0), Vec2::splat(15.0));
    icon(ui.painter(), q, Icon::Folder, p.dim);
    let (t, ink) = if path.is_empty() {
        ("No folder yet", p.dim)
    } else {
        (path, p.ink)
    };
    let (at, f) = (
        r.left_center() + vec2(30.0, 0.0),
        FontId::proportional(12.5),
    );
    crate::projects::line(ui, at, t, f, ink, r.width() - 38.0);
    s.hint(path);
}
/// Light and dark switch: a sun and a moon with a sliding knob. Returns true when clicked.
pub fn sun_moon(ui: &mut Ui) -> bool {
    let p = pal(ui);
    let dark = ui.visuals().dark_mode;
    let (r, s) = ui.allocate_exact_size(vec2(54.0, 28.0), Sense::click());
    let s = s.hint(if dark {
        "Switch to light"
    } else {
        "Switch to dark"
    });
    s.widget_info(|| WidgetInfo::selected(Role::Switch, true, dark, "Dark mode"));
    let t = ui.ctx().animate_bool_responsive(s.id, dark);
    let q = ui.painter();
    let edge = if s.hovered() { p.track } else { p.line };
    q.rect(
        r,
        14.0,
        p.stage,
        Stroke::new(LINE, edge),
        StrokeKind::Inside,
    );
    // Whole pixels, so that both icons are sharp and sit in the middle of the knob.
    let px = ui.ctx().pixels_per_point();
    let snap = |v: f32| (v * px).round() / px;
    let y = snap(r.center().y);
    let (a, b) = (
        pos2(snap(r.left() + 14.0), y),
        pos2(snap(r.right() - 14.0), y),
    );
    let knob = if dark { p.chosen() } else { p.raise };
    q.circle(a.lerp(b, t), 11.0, knob, Stroke::new(LINE, p.line));
    let sun = if dark {
        p.dim
    } else {
        Color32::from_rgb(0xe8, 0x8c, 0x12)
    };
    q.circle_filled(a, 2.9, sun);
    for i in 0..8 {
        let d = Vec2::angled(i as f32 * std::f32::consts::TAU / 8.0);
        q.line_segment([a + d * 4.6, a + d * 6.6], Stroke::new(1.3, sun));
    }
    // The moon is a circle with a second circle cut out of it.
    let moon = if dark {
        Color32::from_rgb(0xf2, 0xea, 0xd0)
    } else {
        p.dim
    };
    let (big, cut, d) = (5.9f32, 5.0f32, 3.1f32);
    let face = -0.62f32;
    let open = ((big * big + d * d - cut * cut) / (2.0 * big * d)).acos();
    let inner = ((cut * cut + d * d - big * big) / (2.0 * cut * d)).acos();
    // What is left of the circle is heavier on one side. Move it back to the middle.
    let at = b + Vec2::angled(face) * 1.1;
    let hole = at + Vec2::angled(face) * d;
    let arc = |c: Pos2, r: f32, from: f32, len: f32| -> Vec<Pos2> {
        (0..=48)
            .map(|i| c + Vec2::angled(from + len * i as f32 / 48.0) * r)
            .collect()
    };
    let out = arc(at, big, face + open, std::f32::consts::TAU - 2.0 * open);
    let cutout = arc(hole, cut, face + std::f32::consts::PI + inner, -2.0 * inner);
    let mut m = Mesh::default();
    for (o, c) in out.iter().zip(cutout.iter().rev()) {
        m.colored_vertex(*o, moon);
        m.colored_vertex(*c, moon);
    }
    for i in 0..48u32 {
        m.add_triangle(i * 2, i * 2 + 1, i * 2 + 2);
        m.add_triangle(i * 2 + 1, i * 2 + 2, i * 2 + 3);
    }
    q.add(m);
    // Soft edges on both sides.
    for side in [out, cutout] {
        q.line(side, Stroke::new(0.7, moon));
    }
    s.clicked()
}
/// A rounded tray with a header that opens and closes it.
/// `extra` draws on the right side of the header.
pub fn tray(
    ui: &mut Ui,
    title: &str,
    open: &mut bool,
    faded: bool,
    extra: impl FnOnce(&mut Ui, Rect),
    body: impl FnOnce(&mut Ui),
) -> Response {
    let p = pal(ui);
    let back = ui.painter().add(Shape::Noop);
    let top = ui.cursor().top();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let hit = ui.interact(r, ui.scope_id().with(("tray", title)), Sense::click());
    let was = *open;
    hit.widget_info(|| WidgetInfo::selected(Role::DisclosureTriangle, true, was, title));
    if hit.clicked() {
        *open ^= true;
    }
    let ink = if hit.hovered() { p.ink } else { p.dim };
    let t = ui.ctx().animate_bool_responsive(hit.id, *open);
    let c = pos2(r.left() + 17.0, r.center().y);
    let turn = |v: Vec2| c + emath::Rot2::from_angle(t * std::f32::consts::FRAC_PI_2) * v;
    let chevron = vec![
        turn(vec2(-2.0, -4.0)),
        turn(vec2(2.0, 0.0)),
        turn(vec2(-2.0, 4.0)),
    ];
    for q in &chevron {
        ui.painter().circle_filled(*q, 0.75, ink);
    }
    ui.painter().line(chevron, Stroke::new(1.5, ink));
    ui.painter().text(
        pos2(r.left() + 31.0, r.center().y),
        Align2::LEFT_CENTER,
        title,
        bold(13.0),
        p.ink,
    );
    extra(ui, r);
    if *open {
        Frame::new()
            .inner_margin(Margin {
                left: 14,
                right: 14,
                top: 2,
                bottom: 14,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if faded {
                    ui.set_opacity(0.4);
                }
                body(ui)
            });
    }
    let a = Rect::from_min_max(pos2(r.left(), top), pos2(r.right(), ui.cursor().top()));
    ui.painter().set(
        back,
        epaint::RectShape::new(
            a,
            TRAY,
            p.head,
            Stroke::new(LINE, p.line),
            StrokeKind::Inside,
        ),
    );
    ui.add_space(8.0);
    hit
}

pub struct Row<'a> {
    pub label: &'a str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub default: f32,
    pub track: &'a [Color32],
    pub label_width: f32,
}
impl<'a> Row<'a> {
    pub fn of(p: Param) -> Row<'static> {
        let s = p.spec();
        Row {
            label: s.label,
            min: s.min,
            max: s.max,
            step: s.step,
            default: s.default,
            track: &[],
            label_width: 90.0,
        }
    }
}
/// Label, slider and value on one line. Double-click the label to reset.
pub fn slider(ui: &mut Ui, row: Row, v: &mut f32) -> Act {
    slider_with(ui, row, v, &[])
}
/// How near the handle must come to a mark to snap to it, in points.
const CATCH: f32 = 9.0;
/// A slider with marks on its line. The handle snaps to them, and each has a label below the line.
pub fn slider_with(ui: &mut Ui, row: Row, v: &mut f32, marks: &[(f32, &str)]) -> Act {
    let p = pal(ui);
    let mut act = Act::None;
    let snap = |x: f32| ((x / row.step).round() * row.step).clamp(row.min, row.max);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::hover());
    let id = ui.scope_id().with((row.label, "row", ui.next_auto_id()));
    if row.label_width > 0.0 {
        let q = Rect::from_min_size(r.min, vec2(row.label_width, r.height()));
        let l = ui
            .interact(q, id.with("label"), Sense::click())
            .hint("Double-click to reset");
        ui.painter_at(q).text(
            q.left_center(),
            Align2::LEFT_CENTER,
            row.label,
            FontId::proportional(12.5),
            p.dim.lerp_to_gamma(p.ink, 0.55),
        );
        if l.double_clicked() {
            *v = row.default;
            act = Act::Done;
        }
    }
    let bar = Rect::from_min_max(
        pos2(r.left() + row.label_width + 10.0, r.top()),
        pos2(r.right() - 50.0, r.bottom()),
    );
    let s = ui.interact(
        bar.expand2(vec2(6.0, 0.0)),
        id.with("bar"),
        Sense::click_and_drag(),
    );
    #[cfg(feature = "shots")]
    ui.data_mut(|d| d.insert_temp(Id::unique(("slider", row.label)), bar));
    let (label, val, en) = (row.label, *v as f64, ui.is_enabled());
    s.widget_info(|| WidgetInfo::slider(en, val, label));
    // A click on the knob does not move it, so a double-click there only resets.
    let knob = bar.left() + bar.width() * (*v - row.min) / (row.max - row.min);
    let on_knob = |m: Pos2| s.clicked() && (m.x - knob).abs() < 9.0;
    if s.double_clicked() {
        *v = row.default;
        act = Act::Done;
    } else if let Some(m) = s.interact_pointer_pos()
        && (s.dragged() || s.clicked())
        && !on_knob(m)
    {
        let at = |v: f32| bar.left() + bar.width() * (v - row.min) / (row.max - row.min);
        let near = marks.iter().find(|x| (at(x.0) - m.x).abs() <= CATCH);
        let n = near.map_or_else(
            || {
                let k = ((m.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
                snap(row.min + (row.max - row.min) * k)
            },
            |x| x.0,
        );
        if n != *v {
            *v = n;
            act = Act::Live;
        }
    }
    if s.drag_stopped() || s.clicked() {
        act = Act::Done;
    }
    if s.has_focus() {
        let d = ui.input(|i| {
            i.num_presses(Key::ArrowRight) as f32 - i.num_presses(Key::ArrowLeft) as f32
        });
        if d != 0.0 {
            *v = snap(*v + d * row.step);
            act = Act::Done;
        }
    }
    let x = |val: f32| bar.left() + bar.width() * (val - row.min) / (row.max - row.min);
    let y = r.center().y;
    let pt = ui.painter();
    let (h, thick) = (1.5, 3.0);
    if row.track.is_empty() {
        let c = x(*v);
        // The line stops at the knob, so that it does not show through a quiet one.
        let part = |a: f32, b: f32, colour: Color32| {
            for (a, b) in [(a, b.min(c - 5.0)), (a.max(c + 5.0), b)] {
                if b - a > 0.5 {
                    let r = Rect::from_x_y_ranges(a..=b, y - h..=y + h);
                    pt.rect_filled(r, h, colour);
                }
            }
        };
        part(bar.left(), bar.right(), p.track);
        let zero = x(0f32.clamp(row.min, row.max));
        part(zero.min(c), zero.max(c), p.ink);
    } else {
        // A gradient with round ends.
        let col = |c: Color32| if en { c } else { p.track };
        pt.circle_filled(pos2(bar.left(), y), h, col(row.track[0]));
        pt.circle_filled(pos2(bar.right(), y), h, col(row.track[row.track.len() - 1]));
        let mut m = Mesh::default();
        let n = row.track.len() - 1;
        for (i, c) in row.track.iter().enumerate() {
            let q = bar.left() + bar.width() * i as f32 / n as f32;
            m.colored_vertex(pos2(q, y - thick / 2.0), col(*c));
            m.colored_vertex(pos2(q, y + thick / 2.0), col(*c));
            if i > 0 {
                let k = i as u32 * 2;
                m.add_triangle(k - 2, k - 1, k);
                m.add_triangle(k - 1, k, k + 1);
            }
        }
        pt.add(m);
    }
    for (at, _) in marks {
        let done = *at <= *v;
        let tick = Rect::from_center_size(pos2(x(*at), y), vec2(2.0, 11.0));
        pt.rect_filled(tick, 1.0, if done { p.ink } else { p.dim });
    }
    let grow = ui
        .ctx()
        .animate_bool_responsive(s.id, s.hovered() || s.dragged() || s.has_focus());
    let c = pos2(x(*v), y);
    pt.circle_filled(
        c + vec2(0.0, 0.8),
        7.4 + grow,
        Color32::from_black_alpha(40),
    );
    let knob = if ui.visuals().dark_mode {
        p.ink
    } else {
        p.raise
    };
    let edge = if ui.visuals().dark_mode {
        p.head
    } else {
        p.dim
    };
    pt.circle(c, 5.8 + grow, knob, Stroke::new(1.4, edge));
    if s.has_focus() {
        pt.circle_stroke(c, 9.6, Stroke::new(1.2, p.dim));
    }
    let mut n = *v;
    let (lo, st) = (row.min, row.step);
    let changed = (*v - row.default).abs() > row.step * 0.5;
    let d = ui
        .scope(|ui| {
            // Values that are not changed stay quiet, so the changed ones stand out.
            if !changed {
                ui.visuals_mut().override_text_color = Some(p.dim);
            }
            ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            ui.visuals_mut().widgets.inactive.bg_fill = Color32::TRANSPARENT;
            ui.spacing_mut().button_padding = vec2(2.0, 1.0);
            ui.spacing_mut().interact_size.y = 20.0;
            ui.put(
                Rect::from_min_max(
                    pos2(r.right() - 42.0, r.top()),
                    pos2(r.right(), r.bottom() - 1.0),
                ),
                DragValue::new(&mut n)
                    .speed(row.step * 0.5)
                    .range(row.min..=row.max)
                    .update_while_editing(false)
                    .custom_formatter(move |v, _| format_value(v as f32, lo, st)),
            )
        })
        .inner;
    if d.changed() {
        *v = snap(n);
        act = if d.dragged() { Act::Live } else { Act::Done };
    }
    if d.drag_stopped() {
        act = Act::Done;
    }
    if !marks.is_empty() {
        let (under, _) = ui.allocate_exact_size(vec2(r.width(), 15.0), Sense::hover());
        for (at, text) in marks {
            let c = pos2(x(*at), under.top() + 5.0);
            let b = Rect::from_center_size(c, vec2(38.0, 18.0));
            let l = ui.interact(b, id.with(text), Sense::click());
            l.widget_info(|| WidgetInfo::labeled(Role::Button, en, *text));
            let on = *v == *at;
            let ink = if on || l.hovered() { p.ink } else { p.dim };
            let f = FontId::proportional(11.5);
            ui.painter().text(c, Align2::CENTER_CENTER, *text, f, ink);
            if l.clicked() {
                *v = *at;
                act = Act::Done;
            }
        }
    }
    act
}
pub fn hsl(h: f32, s: f32, l: f32) -> Color32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let q = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (q % 2.0 - 1.0).abs());
    let (r, g, b) = match q as u8 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let f = |v: f32| ((v + m) * 255.0).round() as u8;
    Color32::from_rgb(f(r), f(g), f(b))
}

/// Hue as angle, strength as distance from the centre.
pub fn wheel(ui: &mut Ui, hue: &mut f32, sat: &mut f32, size: f32) -> Act {
    let (r, s) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
    let (c, rad) = (r.center(), size / 2.0 - 2.0);
    let mut act = Act::None;
    if s.double_clicked() {
        (*hue, *sat) = (0.0, 0.0);
        act = Act::Done;
    } else if let Some(p) = s.interact_pointer_pos()
        && s.dragged()
    {
        let d = p - c;
        *hue = d.y.atan2(d.x).to_degrees().rem_euclid(360.0).round();
        *sat = (d.length() / rad * 100.0).min(100.0).round();
        act = Act::Live;
    }
    if s.drag_stopped() {
        act = Act::Done;
    }
    let q = ui.painter();
    let mut m = Mesh::default();
    m.colored_vertex(c, Color32::from_gray(140));
    let n = 128;
    // The last ring is clear and one screen pixel wide, so that the edge is smooth.
    let soft = 1.0 + 1.0 / (ui.ctx().pixels_per_point() * rad);
    for (ring, k) in [(0u32, 0.55), (1, 1.0), (2, soft)] {
        for i in 0..=n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            m.colored_vertex(
                c + vec2(a.cos(), a.sin()) * rad * k,
                if ring == 2 {
                    Color32::TRANSPARENT
                } else {
                    hsl(a.to_degrees(), 0.5 * k, 0.55)
                },
            );
            if i > 0 {
                let (o, w) = (1 + ring * (n + 1) + i, n + 1);
                if ring == 0 {
                    m.add_triangle(0, o - 1, o);
                } else {
                    m.add_triangle(o - 1, o, o - w);
                    m.add_triangle(o - 1, o - w, o - 1 - w);
                }
            }
        }
    }
    q.add(m);
    let a = hue.to_radians();
    let k = c + vec2(a.cos(), a.sin()) * rad * *sat / 100.0;
    q.circle_filled(k + vec2(0.0, 0.8), 7.6, Color32::from_black_alpha(60));
    let here = if *sat > 0.0 {
        hsl(*hue, 0.2 + *sat * 0.006, 0.55)
    } else {
        Color32::from_gray(150)
    };
    q.circle(k, 6.0, here, Stroke::new(1.8, Color32::WHITE));
    act
}
