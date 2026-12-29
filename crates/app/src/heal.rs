//! The Heal tool: remove objects, heal, clone and red eye. Click or drag on the photo.
use crate::{app::*, panels::item, theme::Icon, widgets::*};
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
    /// New spots with one source offset.
    Paint { offset: [f32; 2], id: u32 },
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
        // Selected spots and their source.
        for p in &e.spots {
            let on = self.ui.heal_pick == HealPick::Stroke(p.stroke);
            let (a, r) = ((m.to_screen)(p.at), p.size / 200.0 * unit);
            ring(a, r, if on { 1.8 } else { 0.8 });
            if on && p.kind != SpotKind::RedEye {
                let b = (m.to_screen)(p.from);
                ring(b, r, 0.9);
                let first = e
                    .spots
                    .iter()
                    .find(|o| o.stroke == p.stroke)
                    .is_some_and(|o| o == p);
                if first {
                    let line = eframe::egui::Stroke::new(1.2, Color32::WHITE);
                    q.extend(Shape::dashed_line(&[a, b], line, 4.0, 4.0));
                }
            }
        }
        if let HealPick::Removal(i) = self.ui.heal_pick
            && let Some(r) = e.removals.get(i)
        {
            for d in r.dabs.iter().step_by((r.dabs.len() / 40).max(1)) {
                q.circle_filled(
                    (m.to_screen)([d[0], d[1]]),
                    2.0,
                    Color32::from_white_alpha(170),
                );
            }
            if let Some(c) = r.source {
                ring((m.to_screen)(c), 9.0, 1.5);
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
            self.heal_press(c, &mut e, &m, unit, img);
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
                HealStroke::Paint { offset, id } => {
                    let e = &mut self.wip.clone().unwrap_or(e);
                    let near = |p: &Spot| {
                        ((p.at[0] - at[0]) * m.aspect).hypot(p.at[1] - at[1]) < size / 200.0 * 0.6
                    };
                    if !e.spots.iter().any(|p| p.stroke == *id && near(p))
                        && e.spots.len() < MAX_SPOTS
                    {
                        e.spots.push(self.new_spot(at, *offset, *id));
                        self.live(e.clone());
                    }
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
        if let HealStroke::Remove(dabs) = &stroke {
            let c = Color32::from_rgba_unmultiplied(255, 70, 40, 150);
            let line: Vec<Pos2> = dabs.iter().map(|d| (m.to_screen)([d[0], d[1]])).collect();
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
            HealStroke::Paint { .. } => self.save(self.ui.heal.label()),
            HealStroke::Move { source, .. } => {
                self.save(if source { "Move source" } else { "Move spot" })
            }
        }
    }
    fn heal_press(&mut self, c: Pos2, e: &mut EditState, m: &Map, unit: f32, img: &GpuImage) {
        let at = (m.to_photo)(c);
        if !at.iter().all(|v| (0.0..=1.0).contains(v)) {
            return;
        }
        // Take hold of a spot, or of the source of the selected one.
        let over = |p: [f32; 2], size: f32| (m.to_screen)(p).distance(c) < size / 200.0 * unit;
        let hit = e.spots.iter().rev().find_map(|p| {
            let on = self.ui.heal_pick == HealPick::Stroke(p.stroke) && p.kind != SpotKind::RedEye;
            if on && over(p.from, p.size) {
                Some((p.stroke, true))
            } else {
                over(p.at, p.size).then_some((p.stroke, false))
            }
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
            HealMode::Spot(kind) => {
                let id = strokes(e).into_iter().max().unwrap_or(0) + 1;
                let offset = if kind == SpotKind::RedEye {
                    [0.0; 2]
                } else {
                    self.find_source(img, at, m.aspect)
                };
                e.spots.push(self.new_spot(at, offset, id));
                self.ui.heal_pick = HealPick::Stroke(id);
                self.ui.heal_stroke = Some(HealStroke::Paint { offset, id });
                self.live(e.clone());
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
    /// Looks around a spot for a place with the same edge colour and little detail of its own.
    fn find_source(&self, img: &GpuImage, at: [f32; 2], aspect: f32) -> [f32; 2] {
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
            return [0.1, 0.0];
        };
        let px = |u: f32, v: f32| {
            let i = ((v * h as f32) as u32).min(h - 1) * w + ((u * w as f32) as u32).min(w - 1);
            let p = &b[i as usize * 4..];
            [p[0] as f32, p[1] as f32, p[2] as f32]
        };
        let r = self.ui.heal_size / 200.0;
        let ring = |c: [f32; 2], k: f32| {
            (0..12)
                .map(move |i| Vec2::angled(i as f32 * std::f32::consts::TAU / 12.0))
                .map(move |d| px(c[0] + d.x * r * k / aspect, c[1] + d.y * r * k))
        };
        let gap = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>();
        let mut best = (f32::MAX, [if at[0] > 0.8 { -0.1 } else { 0.1 }, 0.0]);
        for far in [2.3, 3.2, 4.5] {
            for i in 0..16 {
                let d = Vec2::angled(i as f32 * std::f32::consts::TAU / 16.0) * r * far;
                let o = [d.x / aspect, d.y];
                let c = [at[0] + o[0], at[1] + o[1]];
                if c[0] < r / aspect || c[1] < r || c[0] > 1.0 - r / aspect || c[1] > 1.0 - r {
                    continue;
                }
                // The edges must match, and the inside must look like its own edge.
                let edge: f32 = ring(at, 1.15)
                    .zip(ring(c, 1.15))
                    .map(|(a, b)| gap(a, b))
                    .sum();
                let inside: f32 = ring(c, 1.15)
                    .zip(ring(c, 0.45))
                    .map(|(a, b)| gap(a, b))
                    .sum();
                let score = (edge + inside * 0.7) * (1.0 + far * 0.04);
                if score < best.0 {
                    best = (score, o);
                }
            }
        }
        best.1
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
            let text = match a.ui.heal {
                HealMode::Remove => "Paint over an object and let go. Tone fills the area from the rest of the photo. Cover all of the object, with its shadow.",
                HealMode::Spot(SpotKind::RedEye) => "Click on each red eye.",
                _ => "Click or paint over a mark. Tone finds a clean place to copy from. Drag the thin circle to choose another place.",
            };
            ui.label(RichText::new(text).weak().size(11.5));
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
                    segments(ui, &mut r.ai, &[(false, "From the photo"), (true, "AI on this PC")]);
                    let text = if r.ai {
                        "The model makes new content. Good for straight edges and for objects in front of a subject."
                    } else {
                        "Copies real texture from this photo. Good for grass, leaves, sky and water."
                    };
                    ui.label(RichText::new(text).weak().size(11.5));
                    if r.ai {
                        crate::panels::model_head(ui, a, "Model", photo_ai::Task::Remove);
                    }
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
                let source = a.ui.pick == Some(Pick::Source);
                let does = button_grid(
                    ui,
                    2,
                    &[
                        (
                            Icon::Redo,
                            "Try another fill",
                            false,
                            "Makes a different fill each time",
                        ),
                        (
                            Icon::Pick,
                            "Choose source",
                            source,
                            "Click a clean part of the photo to copy from",
                        ),
                    ],
                );
                match does {
                    Some(0) => {
                        r.seed += 1;
                        act = (Act::Done, format!("Object {} fill {}", i + 1, r.seed + 1));
                    }
                    Some(_) => a.pick(Pick::Source),
                    None => {}
                }
                if r.source.is_some() {
                    ui.add_space(4.0);
                    if ui.button("Use the whole surroundings again").clicked() {
                        r.source = None;
                        act = (Act::Done, format!("Object {} automatic source", i + 1));
                    }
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
