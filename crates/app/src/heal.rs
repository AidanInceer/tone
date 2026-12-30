//! The Heal tool: remove objects, heal, clone and red eye. Click or drag on the photo.
use crate::{
    app::*,
    outline::{Dab, holds, outline},
    panels::item,
    theme::Icon,
    widgets::*,
};
use eframe::egui::*;
use photo_core::{
    EditState,
    params::{MAX_REMOVALS, MAX_SPOTS, Removal, Spot, SpotKind},
};
use photo_render::{GpuImage, View};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HealMode {
    Remove,
    Spot(SpotKind),
}
impl HealMode {
    fn label(self) -> &'static str {
        match self {
            Self::Remove => "Remove",
            Self::Spot(SpotKind::Heal) => "Heal",
            Self::Spot(SpotKind::Clone) => "Clone",
            Self::Spot(SpotKind::RedEye) => "Red eye",
        }
    }
}
/// What the mouse does between press and release.
#[derive(Clone)]
pub enum HealStroke {
    /// Dabs over an object that must go.
    Remove(Vec<[f32; 3]>),
    /// New spots. They get their source when the user lets go, because it must fit all of them.
    Paint { id: u32, spots: Vec<Spot> },
    /// Moves the place that a removed object is filled from.
    Source {
        i: usize,
        from: [f32; 2],
        start: [f32; 2],
    },
    /// Moves a stroke, or only its source.
    Move {
        id: u32,
        source: bool,
        from: [f32; 2],
        edit: Box<EditState>,
    },
}
/// Which list entry is selected.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HealPick {
    None,
    Removal(usize),
    Stroke(u32),
}
/// Places on screen and in the photo, for one frame.
pub struct Map<'a> {
    pub to_photo: &'a dyn Fn(Pos2) -> [f32; 2],
    pub to_screen: &'a dyn Fn([f32; 2]) -> Pos2,
    pub aspect: f32,
}

/// Edits from the first versions have spots without a stroke number. Each gets its own.
fn number_strokes(e: &mut EditState) {
    let mut next = e.spots.iter().map(|s| s.stroke).max().unwrap_or(0);
    for s in e.spots.iter_mut().filter(|s| s.stroke == 0) {
        next += 1;
        s.stroke = next;
    }
}
fn dab(at: [f32; 2], size: f32, aspect: f32) -> Dab {
    [at[0] * aspect, at[1], size / 200.0]
}
fn middle(v: &[&Spot], at: impl Fn(&Spot) -> [f32; 2]) -> [f32; 2] {
    // The dab halfway along the stroke, so that the point lies on it, also on a curved one.
    at(v[v.len() / 2])
}
/// The middle of the box around the painted area. The fill counts its source from there.
fn centre(dabs: &[[f32; 3]]) -> [f32; 2] {
    [0, 1].map(|k| {
        let low = dabs.iter().map(|d| d[k]).fold(f32::MAX, f32::min);
        let high = dabs.iter().map(|d| d[k]).fold(f32::MIN, f32::max);
        (low + high) / 2.0
    })
}
fn hover_in(ui: &Ui, s: &Response, m: &Map, v: &[Dab]) -> bool {
    let at = ui.input(|i| i.pointer.latest_pos());
    let Some(p) = at.filter(|_| s.hovered()) else {
        return false;
    };
    let u = (m.to_photo)(p);
    holds([u[0] * m.aspect, u[1]], v)
}
/// Gives all dabs of a stroke the same way to their source.
fn move_source(e: &mut EditState, id: u32, by: [f32; 2]) {
    for p in e.spots.iter_mut().filter(|p| p.stroke == id) {
        p.from = [p.at[0] + by[0], p.at[1] + by[1]];
    }
}
fn strokes(e: &EditState) -> Vec<u32> {
    let mut v: Vec<u32> = vec![];
    for s in &e.spots {
        if !v.contains(&s.stroke) {
            v.push(s.stroke);
        }
    }
    v
}

impl App {
    pub fn heal_tool(&mut self, ui: &Ui, s: &Response, mut e: EditState, m: Map, img: &GpuImage) {
        number_strokes(&mut e);
        let unit = (m.to_screen)([0.5, 0.45]).distance((m.to_screen)([0.5, 0.55])) * 10.0;
        let size = self.ui.heal_size;
        let q = ui.painter_at(s.rect);
        let ring = |c: Pos2, r: f32, w: f32| {
            q.circle_stroke(
                c,
                r,
                eframe::egui::Stroke::new(w + 1.8, Color32::from_black_alpha(120)),
            );
            q.circle_stroke(c, r, eframe::egui::Stroke::new(w, Color32::WHITE));
        };
        // The selected stroke gets one line around it, and one around the place that it copies from. The
        // others only get a small dot, so that the photo stays easy to see.
        let line = |v: &[Dab], w: f32| {
            for l in self.outline_of(v).iter() {
                let l: Vec<Pos2> = l
                    .iter()
                    .map(|p| (m.to_screen)([p[0] / m.aspect, p[1]]))
                    .collect();
                let dark = Color32::from_black_alpha(130);
                q.add(Shape::closed_line(l.clone(), Stroke::new(w + 1.8, dark)));
                q.add(Shape::closed_line(l, Stroke::new(w, Color32::WHITE)));
            }
        };
        // From the source to the stroke, with an arrow at the stroke.
        let link = |from: [f32; 2], to: [f32; 2]| {
            let (a, b) = ((m.to_screen)(from), (m.to_screen)(to));
            if a.distance(b) < 12.0 {
                return;
            }
            let d = (b - a).normalized();
            let side = d.rot90() * 4.0;
            let tip = vec![b - d * 7.0 + side, b, b - d * 7.0 - side];
            for (w, c) in [(3.0, Color32::from_black_alpha(130)), (1.3, Color32::WHITE)] {
                q.line_segment([a, b], Stroke::new(w, c));
                q.add(Shape::line(tip.clone(), Stroke::new(w, c)));
            }
        };
        let busy = self.ui.heal_stroke.is_some();
        for id in strokes(&e) {
            let own: Vec<&Spot> = e.spots.iter().filter(|p| p.stroke == id).collect();
            let v: Vec<Dab> = own.iter().map(|p| dab(p.at, p.size, m.aspect)).collect();
            let on = self.ui.heal_pick == HealPick::Stroke(id);
            if on {
                line(&v, 1.8);
                if own[0].kind != SpotKind::RedEye {
                    let s: Vec<Dab> = own.iter().map(|p| dab(p.from, p.size, m.aspect)).collect();
                    line(&s, 1.2);
                    link(middle(&own, |p| p.from), middle(&own, |p| p.at));
                }
            } else {
                let c = (m.to_screen)(middle(&own, |p| p.at));
                let over = !busy && hover_in(ui, s, &m, &v);
                if over {
                    line(&v, 1.2);
                }
                q.circle(
                    c,
                    if over { 5.0 } else { 4.0 },
                    Color32::WHITE,
                    Stroke::new(1.4, Color32::from_black_alpha(170)),
                );
            }
        }
        if let HealPick::Removal(i) = self.ui.heal_pick
            && let Some(r) = e.removals.get(i)
        {
            let v: Vec<Dab> = r
                .dabs
                .iter()
                .map(|d| [d[0] * m.aspect, d[1], d[2]])
                .collect();
            line(&v, 1.8);
            if let Some(c) = r.source.filter(|_| !r.ai) {
                let mid = centre(&r.dabs);
                let to: Vec<Dab> = v
                    .iter()
                    .map(|d| {
                        let x = d[0] + (c[0] - mid[0]) * m.aspect;
                        [x, d[1] + c[1] - mid[1], d[2]]
                    })
                    .collect();
                line(&to, 1.2);
                link(c, mid);
            }
        }
        // The brush. It also shows where a click will work.
        let mouse = ui
            .input(|i| i.pointer.latest_pos())
            .filter(|p| s.rect.contains(*p));
        if let Some(c) = mouse.filter(|_| s.hovered() || self.ui.heal_stroke.is_some()) {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            ring(c, size / 200.0 * unit, 1.5);
        }
        let (down, press) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_pressed()));
        if press
            && s.contains_pointer()
            && self.ui.heal_stroke.is_none()
            && let Some(c) = mouse
        {
            self.heal_press(c, &e, &m);
        }
        let Some(mut stroke) = self.ui.heal_stroke.take() else {
            return;
        };
        if let (true, Some(c)) = (down, mouse) {
            let at = (m.to_photo)(c);
            match &mut stroke {
                HealStroke::Remove(dabs) => {
                    let r = size / 200.0;
                    if let Some(l) = dabs.last().copied() {
                        let d = ((at[0] - l[0]) * m.aspect).hypot(at[1] - l[1]);
                        let n = (d / (r * 0.35)).floor() as usize;
                        for j in 1..=n.min(300) {
                            let t = j as f32 * r * 0.35 / d;
                            dabs.push([l[0] + (at[0] - l[0]) * t, l[1] + (at[1] - l[1]) * t, r]);
                        }
                    }
                }
                HealStroke::Paint { id, spots } => {
                    let near = |p: &Spot| {
                        ((p.at[0] - at[0]) * m.aspect).hypot(p.at[1] - at[1]) < size / 200.0 * 0.5
                    };
                    if !spots.iter().any(near) && e.spots.len() + spots.len() < MAX_SPOTS {
                        spots.push(self.new_spot(at, [0.0; 2], *id));
                    }
                }
                HealStroke::Source { i, from, start } => {
                    let mut n = self.edit();
                    if let Some(r) = n.removals.get_mut(*i) {
                        let to = [start[0] + at[0] - from[0], start[1] + at[1] - from[1]];
                        r.source = Some(to.map(|v| v.clamp(0.0, 1.0)));
                    }
                    self.ui.heal_ghost = n.removals.get(*i).and_then(|r| r.source);
                }
                HealStroke::Move {
                    id,
                    source,
                    from,
                    edit,
                } => {
                    let (dx, dy) = (at[0] - from[0], at[1] - from[1]);
                    let mut n = (**edit).clone();
                    for p in n.spots.iter_mut().filter(|p| p.stroke == *id) {
                        p.from = [p.from[0] + dx, p.from[1] + dy];
                        if !*source {
                            p.at = [p.at[0] + dx, p.at[1] + dy];
                        }
                    }
                    self.live(n);
                }
            }
        }
        let painted: Option<Vec<[f32; 2]>> = match &stroke {
            HealStroke::Remove(d) => Some(d.iter().map(|d| [d[0], d[1]]).collect()),
            HealStroke::Paint { spots, .. } => Some(spots.iter().map(|p| p.at).collect()),
            _ => None,
        };
        if let Some(dabs) = painted {
            let c = Color32::from_rgba_unmultiplied(255, 255, 255, 110);
            let line: Vec<Pos2> = dabs.iter().map(|d| (m.to_screen)(*d)).collect();
            let r = size / 200.0 * unit;
            if line.len() > 1 {
                q.line(line, eframe::egui::Stroke::new(r * 2.0, c));
            } else if let Some(p) = line.first() {
                q.circle_filled(*p, r, c);
            }
        }
        if down {
            self.ui.heal_stroke = Some(stroke);
            return;
        }
        match stroke {
            HealStroke::Remove(dabs) => {
                let mut n = self.edit();
                n.removals.push(Removal {
                    dabs,
                    ai: self.ui.heal_ai && photo_ai::available(photo_ai::Task::Remove),
                    ..Default::default()
                });
                self.ui.heal_pick = HealPick::Removal(n.removals.len() - 1);
                self.set(n, "Remove object");
            }
            HealStroke::Paint { id, spots } => {
                let mut n = self.edit();
                number_strokes(&mut n);
                n.spots.extend(spots);
                if self.ui.heal != HealMode::Spot(SpotKind::RedEye) {
                    let best = self.sources(img, &n, id, m.aspect).first().copied();
                    move_source(&mut n, id, best.unwrap_or([0.1, 0.0]));
                }
                self.set(n, self.ui.heal.label());
            }
            HealStroke::Source { i, .. } => {
                let mut n = self.edit();
                if let (Some(r), Some(c)) = (n.removals.get_mut(i), self.ui.heal_ghost.take()) {
                    r.source = Some(c);
                    self.set(n, format!("Object {} source", i + 1));
                }
            }
            HealStroke::Move { source, .. } => {
                self.save(if source { "Move source" } else { "Move spot" })
            }
        }
    }
    fn heal_press(&mut self, c: Pos2, e: &EditState, m: &Map) {
        let at = (m.to_photo)(c);
        if !at.iter().all(|v| (0.0..=1.0).contains(v)) {
            return;
        }
        // Take hold of a stroke, or of the source of the selected one. The source goes first, because it can
        // lie over a stroke.
        let here = [at[0] * m.aspect, at[1]];
        if let HealPick::Removal(i) = self.ui.heal_pick
            && let Some(r) = e.removals.get(i).filter(|r| !r.ai)
            && let Some(c) = r.source
        {
            let mid = centre(&r.dabs);
            let back = [
                here[0] - (c[0] - mid[0]) * m.aspect,
                here[1] - c[1] + mid[1],
            ];
            let v: Vec<Dab> = r
                .dabs
                .iter()
                .map(|d| [d[0] * m.aspect, d[1], d[2]])
                .collect();
            if holds(back, &v) {
                self.ui.heal_stroke = Some(HealStroke::Source {
                    i,
                    from: at,
                    start: c,
                });
                return;
            }
        }
        let over = |id: u32, source: bool| {
            let own = e.spots.iter().filter(|p| p.stroke == id);
            let v: Vec<Dab> = own
                .map(|p| dab(if source { p.from } else { p.at }, p.size, m.aspect))
                .collect();
            holds(here, &v)
        };
        let ids = strokes(e);
        let chosen = ids
            .iter()
            .copied()
            .find(|id| self.ui.heal_pick == HealPick::Stroke(*id));
        let eye = |id: u32| {
            let mut own = e.spots.iter().filter(|p| p.stroke == id);
            own.any(|p| p.kind == SpotKind::RedEye)
        };
        let hit = chosen
            .filter(|id| !eye(*id) && over(*id, true))
            .map(|id| (id, true))
            .or_else(|| {
                ids.iter()
                    .rev()
                    .find(|id| over(**id, false))
                    .map(|id| (*id, false))
            });
        if let Some((id, source)) = hit {
            self.ui.heal_pick = HealPick::Stroke(id);
            self.ui.heal_stroke = Some(HealStroke::Move {
                id,
                source,
                from: at,
                edit: Box::new(e.clone()),
            });
            return;
        }
        match self.ui.heal {
            HealMode::Remove if e.removals.len() >= MAX_REMOVALS => {
                self.say(format!("A photo can have {MAX_REMOVALS} removals"));
            }
            HealMode::Remove => {
                self.ui.heal_stroke = Some(HealStroke::Remove(vec![[
                    at[0],
                    at[1],
                    self.ui.heal_size / 200.0,
                ]]));
            }
            HealMode::Spot(_) if e.spots.len() >= MAX_SPOTS => {
                self.say(format!(
                    "A photo can have {MAX_SPOTS} spots. Remove has no such limit."
                ));
            }
            HealMode::Spot(_) => {
                let id = strokes(e).into_iter().max().unwrap_or(0) + 1;
                let spots = vec![self.new_spot(at, [0.0; 2], id)];
                self.ui.heal_pick = HealPick::Stroke(id);
                self.ui.heal_stroke = Some(HealStroke::Paint { id, spots });
            }
        }
    }
    fn new_spot(&self, at: [f32; 2], offset: [f32; 2], stroke: u32) -> Spot {
        let kind = match self.ui.heal {
            HealMode::Spot(k) => k,
            HealMode::Remove => SpotKind::Heal,
        };
        Spot {
            kind,
            at,
            from: [at[0] + offset[0], at[1] + offset[1]],
            size: self.ui.heal_size,
            feather: 50.0,
            opacity: 100.0,
            stroke,
        }
    }
    /// Places to copy a whole stroke from, as offsets. The best one is first. Each has the same colours at its
    /// edge as the stroke, little detail of its own, and does not lie over the stroke.
    fn sources(&self, img: &GpuImage, e: &EditState, id: u32, aspect: f32) -> Vec<[f32; 2]> {
        let own: Vec<Dab> = e
            .spots
            .iter()
            .filter(|p| p.stroke == id)
            .map(|p| dab(p.at, p.size, aspect))
            .collect();
        let Some(px) = self.small_copy(img, aspect) else {
            return vec![];
        };
        let r = own.iter().map(|d| d[2]).fold(0.0, f32::max);
        // Points just outside the line around the stroke, and points along its middle.
        let wide: Vec<Dab> = own.iter().map(|d| [d[0], d[1], d[2] * 1.15]).collect();
        let every = |v: Vec<[f32; 2]>, n: usize| {
            let step = (v.len() / n).max(1);
            v.into_iter().step_by(step).collect::<Vec<_>>()
        };
        let edge = every(outline(&wide).concat(), 48);
        let inside = every(own.iter().map(|d| [d[0], d[1]]).collect(), 24);
        if edge.is_empty() {
            return vec![];
        }
        let gap = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>();
        let look = |p: [f32; 2]| px(p[0] / aspect, p[1]);
        let mut found: Vec<(f32, [f32; 2])> = vec![];
        for far in [2.2, 2.8, 3.6, 4.6, 6.0, 8.0] {
            for i in 0..24 {
                let d = Vec2::angled(i as f32 * std::f32::consts::TAU / 24.0) * r * far;
                let to = |p: &[f32; 2]| [p[0] + d.x, p[1] + d.y];
                let out = |p: [f32; 2]| p[0] < 0.0 || p[1] < 0.0 || p[0] > aspect || p[1] > 1.0;
                if edge.iter().any(|p| out(to(p))) {
                    continue;
                }
                // How much of the source lies on the stroke itself.
                let on = inside.iter().filter(|p| holds(to(p), &own)).count();
                let same: f32 = edge.iter().map(|p| gap(look(*p), look(to(p)))).sum::<f32>()
                    / edge.len() as f32;
                let mean = edge.iter().map(|p| look(to(p))).fold([0.0; 3], |a, b| {
                    [0, 1, 2].map(|k| a[k] + b[k] / edge.len() as f32)
                });
                let busy: f32 = inside.iter().map(|p| gap(look(to(p)), mean)).sum::<f32>()
                    / inside.len() as f32;
                let cover = on as f32 / inside.len() as f32;
                let score = (same + busy * 0.6 + 4.0) * (1.0 + far * 0.04) + cover * 6000.0;
                found.push((score, [d.x / aspect, d.y]));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Places next to each other look the same, so keep only one of them.
        let mut best: Vec<[f32; 2]> = vec![];
        for (_, o) in found {
            let near = |b: &[f32; 2]| ((b[0] - o[0]) * aspect).hypot(b[1] - o[1]) < r * 1.5;
            if !best.iter().any(near) {
                best.push(o);
            }
            if best.len() == 8 {
                break;
            }
        }
        best
    }
    /// The line around a stroke. It stays ready while nothing changes.
    fn outline_of(&self, v: &[Dab]) -> std::rc::Rc<Vec<Vec<[f32; 2]>>> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for d in v {
            d.map(f32::to_bits).hash(&mut h);
        }
        let key = h.finish();
        let mut all = self.ui.outlines.borrow_mut();
        if all.len() > 24 {
            all.clear();
        }
        all.entry(key)
            .or_insert_with(|| std::rc::Rc::new(outline(v)))
            .clone()
    }
    /// Reads colours from a small copy of the photo.
    fn small_copy(
        &self,
        img: &GpuImage,
        aspect: f32,
    ) -> Option<impl Fn(f32, f32) -> [f32; 3] + use<>> {
        let (w, h) = if aspect >= 1.0 {
            (384, (384.0 / aspect) as u32)
        } else {
            ((384.0 * aspect) as u32, 384)
        };
        let view = View {
            uncropped: true,
            ..Default::default()
        };
        let Ok(b) = self
            .r
            .render_to_bytes(img, &EditState::default(), &view, (w, h), false)
        else {
            return None;
        };
        Some(move |u: f32, v: f32| {
            let i = ((v * h as f32) as u32).min(h - 1) * w + ((u * w as f32) as u32).min(w - 1);
            let p = &b[i as usize * 4..];
            [p[0] as f32, p[1] as f32, p[2] as f32]
        })
    }
    /// How Remove fills the area: with texture from the photo, or with a model.
    fn fill_choice(&mut self, ui: &mut Ui) {
        let has = photo_ai::available(photo_ai::Task::Remove);
        let mut ai = self.ui.heal_ai && has;
        segments(
            ui,
            &mut ai,
            &[(false, "Copy from photo"), (true, "Create with AI")],
        );
        let small = |ui: &mut Ui, t: &str| {
            ui.label(RichText::new(t).weak().size(11.5));
        };
        if ai && !has {
            small(ui, "This needs a free model that runs on this computer.");
            if line_button(ui, "Add an AI model").clicked() {
                self.open_models();
            }
            return;
        }
        self.ui.heal_ai = ai;
        if ai {
            crate::panels::model_head(ui, self, "Model", photo_ai::Task::Remove);
            small(
                ui,
                "Paint over the object and its shadow. The model looks at the area around it and makes new content that fits. Best for straight lines, buildings and objects in front of a subject.",
            );
        } else {
            small(
                ui,
                "Paint over the object and its shadow. Tone fills it with small pieces from the rest of this photo. Best for grass, leaves, sky and water. No AI.",
            );
        }
    }
    pub fn heal_panel(&mut self, ui: &mut Ui) {
        let mut e = self.edit();
        number_strokes(&mut e);
        let mut act = (Act::None, String::new());
        let slim = |label, min, max, step, default| Row {
            label,
            min,
            max,
            step,
            default,
            track: &[],
            label_width: 90.0,
        };
        self.section(ui, "Tool", None, |a, ui, _| {
            let all = [HealMode::Remove, HealMode::Spot(SpotKind::Heal), HealMode::Spot(SpotKind::Clone), HealMode::Spot(SpotKind::RedEye)];
            let old = a.ui.heal;
            segments(ui, &mut a.ui.heal, &all.map(|m| (m, m.label())));
            if a.ui.heal != old {
                a.ui.heal_pick = HealPick::None;
            }
            slider(ui, slim("Brush size", 0.5, 30.0, 0.5, 4.0), &mut a.ui.heal_size);
            ui.add_space(4.0);
            if a.ui.heal == HealMode::Remove {
                a.fill_choice(ui);
            } else {
                let text = match a.ui.heal {
                    HealMode::Spot(SpotKind::RedEye) => "Click on each red eye.",
                    HealMode::Spot(SpotKind::Clone) => {
                        "Paint over a mark. Tone copies another place over it as it is. Drag the second outline to choose the place."
                    }
                    _ => {
                        "Paint over a mark. Tone copies texture from another place and fits its colour to the edge. Drag the second outline to choose the place."
                    }
                };
                ui.label(RichText::new(text).weak().size(11.5));
            }
        });
        self.section(ui, "Removed objects", None, |a, ui, _| {
            if e.removals.is_empty() {
                ui.label(RichText::new("Nothing removed yet.").weak());
                return;
            }
            let mut gone = None;
            for i in 0..e.removals.len() {
                let (o, x, _) = item(
                    ui,
                    i,
                    &format!("Object {}", i + 1),
                    a.ui.heal_pick == HealPick::Removal(i),
                    None,
                );
                if o {
                    a.ui.heal_pick = HealPick::Removal(i);
                }
                if x {
                    gone = Some(i);
                }
            }
            if let HealPick::Removal(i) = a.ui.heal_pick
                && let Some(r) = e.removals.get_mut(i)
            {
                ui.add_space(6.0);
                if photo_ai::available(photo_ai::Task::Remove) {
                    let old = r.ai;
                    segments(ui, &mut r.ai, &[(false, "Copy from photo"), (true, "Create with AI")]);
                    let text = if r.ai {
                        "Made new by the AI model. It does not copy from a place, so there is no source to move."
                    } else if r.source.is_some() {
                        "Copied from this photo. Drag the second outline to another place."
                    } else {
                        "Copied from all around the object. Choose a source to copy from one place."
                    };
                    ui.label(RichText::new(text).weak().size(11.5));
                    ui.add_space(6.0);
                    if r.ai != old {
                        a.ui.heal_ai = r.ai;
                        let how = if r.ai { "AI fill" } else { "fill from the photo" };
                        act = (Act::Done, format!("Object {} {how}", i + 1));
                    }
                }
                if r.ai {
                    return;
                }
                let own = r.source.is_some();
                let second = if own {
                    let tip = "Copies from all around the object again";
                    (Icon::Undo, "Automatic source", false, tip)
                } else {
                    let tip = "Shows an outline that you drag to a clean part of the photo";
                    (Icon::Pick, "Choose source", false, tip)
                };
                let again = "Makes a different fill each time";
                let first = (Icon::Redo, "Try another fill", false, again);
                match button_grid(ui, 2, &[first, second]) {
                    Some(0) => {
                        r.seed += 1;
                        act = (Act::Done, format!("Object {} fill {}", i + 1, r.seed + 1));
                    }
                    Some(_) if own => {
                        r.source = None;
                        act = (Act::Done, format!("Object {} automatic source", i + 1));
                    }
                    Some(_) => {
                        // Beside the object, on the side with more room.
                        let c = centre(&r.dabs);
                        let left = r.dabs.iter().map(|d| d[0]).fold(1.0, f32::min);
                        let right = r.dabs.iter().map(|d| d[0]).fold(0.0, f32::max);
                        let big = r.dabs.iter().map(|d| d[2]).fold(0.0, f32::max);
                        let step = right - left + big * 1.6;
                        let x = if c[0] < 0.5 { c[0] + step } else { c[0] - step };
                        r.source = Some([x.clamp(0.03, 0.97), c[1]]);
                        act = (Act::Done, format!("Object {} source", i + 1));
                    }
                    None => {}
                }
            }
            if let Some(i) = gone {
                e.removals.remove(i);
                a.ui.heal_pick = HealPick::None;
                act = (Act::Done, "Bring object back".into());
            }
        });
        self.section(ui, "Spots", None, |a, ui, _| {
            let list = strokes(&e);
            if list.is_empty() {
                ui.label(RichText::new("No spots yet.").weak());
                return;
            }
            let mut gone = None;
            for (n, id) in list.iter().enumerate() {
                let kind = e.spots.iter().find(|p| p.stroke == *id).unwrap().kind;
                let name = format!("{} {}", HealMode::Spot(kind).label(), n + 1);
                let (o, x, _) = item(
                    ui,
                    1000 + n,
                    &name,
                    a.ui.heal_pick == HealPick::Stroke(*id),
                    None,
                );
                if o {
                    a.ui.heal_pick = HealPick::Stroke(*id);
                    a.ui.heal = HealMode::Spot(kind);
                }
                if x {
                    gone = Some(*id);
                }
            }
            if let HealPick::Stroke(id) = a.ui.heal_pick
                && let Some(mut p) = e.spots.iter().find(|p| p.stroke == id).copied()
            {
                sub_head(ui, "Selected spot");
                if p.kind != SpotKind::RedEye {
                    let tip =
                        "Goes to the next place that fits. You can also drag the second outline.";
                    if button_grid(ui, 1, &[(Icon::Redo, "Try another source", false, tip)])
                        .is_some()
                        && let Some(img) = a.cur.and_then(|c| a.best(c))
                    {
                        let aspect = img.aspect();
                        let all = a.sources(&img, &e, id, aspect);
                        let now = [p.from[0] - p.at[0], p.from[1] - p.at[1]];
                        let near = |o: &[f32; 2]| {
                            ((o[0] - now[0]) * aspect).hypot(o[1] - now[1]) < p.size / 200.0
                        };
                        let k = all.iter().position(near).map_or(0, |k| k + 1);
                        if let Some(o) = all.get(k % all.len().max(1)) {
                            move_source(&mut e, id, *o);
                            act = (Act::Done, "Another source".into());
                        }
                    }
                    ui.add_space(4.0);
                }
                let mut x = Act::None;
                for (row, v) in [
                    (slim("Size", 0.5, 30.0, 0.5, 4.0), &mut p.size),
                    (slim("Feather", 0.0, 100.0, 1.0, 50.0), &mut p.feather),
                    (slim("Opacity", 0.0, 100.0, 1.0, 100.0), &mut p.opacity),
                ] {
                    let y = slider(ui, row, v);
                    if y != Act::None {
                        x = y;
                    }
                }
                if x != Act::None {
                    for o in e.spots.iter_mut().filter(|o| o.stroke == id) {
                        (o.size, o.feather, o.opacity) = (p.size, p.feather, p.opacity);
                    }
                    act = (x, "Spot settings".into());
                }
            }
            if let Some(id) = gone {
                e.spots.retain(|p| p.stroke != id);
                a.ui.heal_pick = HealPick::None;
                act = (Act::Done, "Remove spot".into());
            }
        });
        self.apply(act.0, e, act.1);
    }
}
