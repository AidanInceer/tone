//! The edit screen: photo, compare views, zoom, and the tools drawn on top of the photo.
use crate::{
    app::*,
    heal::Map,
    library::frame,
    theme::{bold, pal},
    work::Level,
};
use eframe::egui::*;
use photo_core::{
    EditState, Param, geometry,
    params::{MAX_MASKS, MAX_POINTS, Mask, MaskShape, PointColour, Rect as Area},
};
use photo_fill::Base;
use photo_render::{GpuImage, View, wgpu};
use std::sync::Arc;

pub const GUIDES: [&str; 8] = [
    "Thirds",
    "Grid",
    "Diagonal",
    "Triangle",
    "Golden ratio",
    "Golden spiral",
    "Centre",
    "None",
];
pub const RATIOS: [(&str, f32); 15] = [
    ("Original", 0.0),
    ("Custom", 0.0),
    ("Free", 0.0),
    ("1 x 1", 1.0),
    ("4 x 5", 0.8),
    ("5 x 7", 5.0 / 7.0),
    ("2 x 3", 2.0 / 3.0),
    ("3 x 4", 0.75),
    ("8.5 x 11", 8.5 / 11.0),
    ("16 x 9", 16.0 / 9.0),
    ("16 x 10", 1.6),
    ("9 x 16", 9.0 / 16.0),
    ("1.91 x 1", 1.91),
    ("2.39 x 1", 2.39),
    ("65 x 24", 65.0 / 24.0),
];
#[derive(Clone)]
struct Held {
    what: &'static str,
    n: usize,
    from: Pos2,
    src: [f32; 2],
    edit: EditState,
}

impl App {
    /// The sharpest loaded copy. It prefers one with the right objects removed.
    pub fn best(&self, id: i64) -> Option<Arc<GpuImage>> {
        self.best_with(id, None).map(|x| x.0)
    }
    /// The same for a chosen set of removals. The second value is false while the fill is not ready.
    fn best_with(&self, id: i64, fill: Option<u64>) -> Option<(Arc<GpuImage>, bool)> {
        let find = |f: Option<u64>| {
            [Level::Full, Level::Half, Level::Fit, Level::Small]
                .iter()
                .find_map(|l| {
                    let mut all = self.images.iter().rev();
                    all.find(|x| x.0 == id && x.1 == *l && f.is_none_or(|f| x.3 == f))
                        .map(|x| x.2.clone())
                })
        };
        fill.and_then(|f| find(Some(f)))
            .map(|i| (i, true))
            .or_else(|| find(None).map(|i| (i, fill.is_none())))
    }
    pub fn sharp(&self, id: i64) -> bool {
        self.images.iter().any(|x| x.0 == id && x.1 != Level::Small)
    }

    pub fn edit_view(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        self.preview = None;
        let Some(id) = self.cur else { return };
        for i in [Some(id), self.ui.reference].into_iter().flatten() {
            let base = self.plain_base(i);
            let level = self.level_for(i);
            // It can be on its way already as a neighbour. Then a second load would only make both slower.
            let comes = self.asked.contains(&(i, Level::Fit, base.signature()));
            if !self.sharp(i) && !comes {
                self.ask_photo(i, level, &base);
            }
            // The camera's own preview has other tones. Show it only if the real picture takes long.
            if self.best(i).is_none() && self.opened.elapsed().as_millis() > 700 {
                self.ask_photo(i, Level::Small, &base);
            }
        }
        // Load the neighbours too, first in the direction that the user goes. While the user steps
        // quickly, the next photo loads at the same time as this one.
        let ready = self.sharp(id);
        let busy = self
            .asked
            .iter()
            .filter(|x| matches!(x.1, Level::Half | Level::Fit))
            .count();
        if if ready {
            busy == 0
        } else {
            self.heading != 0 && busy == 1
        } {
            let l = self.list();
            if let Some(i) = l.iter().position(|x| *x == id) {
                let d = if self.heading < 0 { -1 } else { 1 };
                let at = |k: isize| i.checked_add_signed(k).and_then(|i| l.get(i)).copied();
                let near = if ready {
                    [at(d), at(-d)]
                } else {
                    [at(d), None]
                };
                for n in near.into_iter().flatten() {
                    // Getting a photo ready must not start a download.
                    if self.sharp(n) || self.photo(n).is_none_or(|p| p.online || p.missing) {
                        continue;
                    }
                    let base = self.plain_base(n);
                    self.ask_photo(n, Level::Fit, &base);
                    break;
                }
            }
        }
        if self.full {
            return self.full_screen(ui);
        }
        self.bar_panel(ui);
        let (mut left, mut right) = (self.left, self.right);
        Panel::left("side")
            .resizable(false)
            .exact_size(self.widths[0])
            .frame(frame(ui, p.base, Margin::symmetric(10, 10)))
            .show_collapsible(ui, &mut left, |ui| {
                ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| self.left_panel(ui));
            });
        Panel::right("adjust")
            .resizable(false)
            .exact_size(self.widths[1])
            .frame(frame(ui, p.base, Margin::ZERO))
            .show_collapsible(ui, &mut right, |ui| self.right_panel(ui));
        if self.strip_open {
            Panel::bottom("strip")
                .exact_size(74.0)
                .frame(frame(ui, p.base, Margin::symmetric(12, 7)))
                .show(ui, |ui| self.strip(ui));
        }
        let mut area = Rect::NOTHING;
        CentralPanel::default()
            .frame(frame(ui, p.stage, Margin::ZERO))
            .show(ui, |ui| {
                let r = ui.max_rect();
                area = r;
                self.stage(ui, r);
            });
        self.panel_edge(ui, area, true);
        self.panel_edge(ui, area, false);
    }
    pub fn bar_panel(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        Panel::bottom("tools")
            .exact_size(44.0)
            .frame(frame(ui, p.base, Margin::symmetric(14, 0)))
            .show(ui, |ui| self.bottom_bar(ui));
    }
    fn full_screen(&mut self, ui: &mut Ui) {
        CentralPanel::default()
            .frame(Frame::new().fill(Color32::BLACK))
            .show(ui, |ui| {
                let r = ui.max_rect();
                self.stage(ui, r);
                let now = ui.input(|i| i.time);
                if ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                    self.ui.full_seen = now;
                }
                let left = 2.0 - (now - self.ui.full_seen);
                if left > 0.0 {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_secs_f64(left));
                    let p = pal(ui);
                    Area_::new(ui.scope_id().with("bar"))
                        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -16.0))
                        .show(ui.ctx(), |ui| {
                            Frame::new()
                                .fill(p.base)
                                .corner_radius(14)
                                .stroke(Stroke::new(1.0, p.track))
                                .inner_margin(Margin::symmetric(8, 4))
                                .show(ui, |ui| {
                                    ui.set_width((r.width() - 60.0).min(1240.0));
                                    ui.set_height(38.0);
                                    self.bottom_bar(ui)
                                });
                        });
                }
            });
    }
    fn strip(&mut self, ui: &mut Ui) {
        let l = self.list();
        let (h, gap) = (58.0, 7.0);
        let mut x = 0.0;
        let xs: Vec<(i64, f32, f32)> = l
            .iter()
            .map(|i| {
                let a = self
                    .thumbs
                    .get(i)
                    .and_then(|t| t.tex.as_ref())
                    .map_or_else(|| self.photo(*i).unwrap().aspect(), |t| t.aspect_ratio())
                    .clamp(0.3, 3.5);
                let r = (*i, x, h * a);
                x += h * a + gap;
                r
            })
            .collect();
        let mut area = ScrollArea::horizontal().auto_shrink(false).id_salt("strip");
        // The mouse wheel moves the strip left and right.
        ui.style_mut().always_scroll_the_only_direction = true;
        if let Some(s) = self.scroll_to.take()
            && let Some(q) = xs.iter().find(|q| q.0 == s)
        {
            area = area
                .horizontal_scroll_offset((q.1 + q.2 / 2.0 - ui.available_width() / 2.0).max(0.0));
        }
        area.show_viewport(ui, |ui, v| {
            ui.set_width(x);
            ui.set_height(h);
            let o = ui.max_rect().min;
            let a = xs.partition_point(|q| q.1 + q.2 < v.left());
            for (i, x, w) in &xs[a..] {
                if *x > v.right() {
                    break;
                }
                self.cell(
                    ui,
                    *i,
                    Rect::from_min_size(o + vec2(*x, 0.0), vec2(*w, h)),
                    false,
                );
            }
        });
    }

    /// Draws a photo in `r` and returns where the whole output would be on screen.
    fn pane(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        n: usize,
        id: i64,
        e: &EditState,
        crop: bool,
    ) -> Option<Rect> {
        let mut base = Base::of(e);
        let task = self.photo(id).map(|p| photo_ai::models::noise_in(&p.path));
        if !task.is_some_and(photo_ai::available) {
            base.noise = 0.0;
        }
        let fill = base.signature();
        // A slider that still moves would start a new run at each step.
        let mut moving = base.noise > 0.0 && ui.input(|i| i.pointer.any_down());
        // The model works for seconds. Do not start it for a photo that the user only passes by.
        let stay = std::time::Duration::from_millis(500);
        if base.noise > 0.0 && self.opened.elapsed() < stay {
            moving = true;
            ui.ctx()
                .request_repaint_after(stay - self.opened.elapsed().min(stay));
        }
        if self.best(id).is_some() && !moving {
            // While the user goes on quickly, the small copy is enough for a first look.
            let level = self.level_for(id);
            let small = |x: &(i64, Level, Arc<GpuImage>, u64)| {
                x.0 == id && x.1 == Level::Fit && x.3 == fill
            };
            let wait = std::time::Duration::from_millis(120);
            let since = self.opened.elapsed();
            if level == Level::Half && since < wait && self.images.iter().any(small) {
                ui.ctx().request_repaint_after(wait - since);
            } else {
                self.ask_photo(id, level, &base);
            }
        }
        let Some((img, ready)) = self.best_with(id, Some(fill)) else {
            let m = self.failed.get(&id).cloned().unwrap_or_else(|| {
                // Most photos are ready sooner than this, so the word would only flash.
                let wait = std::time::Duration::from_millis(350);
                let since = self.opened.elapsed();
                let next = if since < wait { wait - since } else { wait };
                ui.ctx().request_repaint_after(next);
                if since < wait { "" } else { "Opening" }.into()
            });
            let f = FontId::proportional(13.0);
            let mut job = text::LayoutJob::simple(m, f, pal(ui).dim, r.width() * 0.8);
            job.halign = Align::Center;
            let g = ui.painter().layout_job(job);
            let at = r.center() - vec2(0.0, g.size().y / 2.0);
            ui.painter().galley(at, g, pal(ui).dim);
            return None;
        };
        let ppp = ui.ctx().pixels_per_point();
        let px = self.r.output_size(&img, e, crop, None);
        let size = vec2(px.0 as f32, px.1 as f32);
        let pad = if crop {
            46.0
        } else if self.full {
            0.0
        } else {
            16.0
        };
        let room = (r.size() - Vec2::splat(pad * 2.0)).max(Vec2::splat(40.0));
        self.ui.stage = room * ppp;
        let fit = (room / size).min_elem();
        let k = match self.ui.zoom {
            Zoom::Fit => fit,
            Zoom::Fill => (r.size() / size).max_elem(),
            Zoom::Times(t) => t / ppp,
        };
        let s = size * k;
        let pos = |room: f32, s: f32, c: f32| {
            if s <= room {
                (room - s) / 2.0
            } else {
                (room / 2.0 - s * c).clamp(room - s, 0.0)
            }
        };
        let whole = Rect::from_min_size(
            r.min
                + vec2(
                    pos(r.width(), s.x, self.ui.centre[0]),
                    pos(r.height(), s.y, self.ui.centre[1]),
                ),
            s,
        );
        // Full-size pixels are needed only when one half-size pixel would cover more than one screen pixel.
        if k * ppp > 0.6 && self.sharp(id) && !moving {
            self.full_used = std::time::Instant::now();
            self.ask_photo(id, Level::Full, &base);
        }
        let seen = whole.intersect(r);
        if !seen.is_positive() {
            return Some(whole);
        }
        let seen = Rect::from_min_max(
            (seen.min * ppp).round() / ppp,
            (seen.max * ppp).round() / ppp,
        );
        #[cfg(feature = "shots")]
        if n == 0 {
            ui.data_mut(|d| d.insert_temp(Id::unique("seen"), seen));
        }
        let out = (
            ((seen.width() * ppp).round() as u32).max(1),
            ((seen.height() * ppp).round() as u32).max(1),
        );
        let area = Area {
            x: (seen.left() - whole.left()) / s.x,
            y: (seen.top() - whole.top()) / s.y,
            w: seen.width() / s.x,
            h: seen.height() / s.y,
        };
        let mask = (self.ui.tool == Tool::Mask
            && self.ui.show_mask
            && !self.adjusting()
            && n == 0
            && self.ui.mask < e.masks.len())
        .then_some(self.ui.mask);
        let key = PaneKey {
            image: Arc::as_ptr(&img) as usize,
            edit: e.clone(),
            area: [area.x, area.y, area.w, area.h],
            size: out,
            uncropped: crop,
            clip: self.ui.clip,
            mask,
            overlay: self.ui.overlay,
        };
        let pane = &mut self.panes[n];
        if pane.key.as_ref() != Some(&key) {
            let f = wgpu::TextureFormat::Rgba8Unorm;
            let new = pane
                .tex
                .as_ref()
                .is_none_or(|t| (t.0.width(), t.0.height()) != out);
            if new {
                let t = self.r.target(out, f, wgpu::TextureUsages::TEXTURE_BINDING);
                let v = t.create_view(&Default::default());
                let mut g = self.gui.write();
                let tid = match pane.tex.take() {
                    Some((old, tid)) => {
                        g.update_egui_texture_from_wgpu_texture(
                            &self.r.device,
                            &v,
                            wgpu::FilterMode::Linear,
                            tid,
                        );
                        old.destroy();
                        tid
                    }
                    None => g.register_native_texture(&self.r.device, &v, wgpu::FilterMode::Linear),
                };
                pane.tex = Some((t, tid));
            }
            let v = pane
                .tex
                .as_ref()
                .unwrap()
                .0
                .create_view(&Default::default());
            self.r.render(
                &img,
                e,
                &View {
                    area,
                    uncropped: crop,
                    clip: self.ui.clip,
                    mask,
                    overlay: self.ui.overlay,
                },
                &v,
                out,
                f,
            );
            if n == 0 {
                let s = self.r.output_size(&img, e, crop, Some(320));
                self.ui.hist = self
                    .r
                    .render_to_bytes(
                        &img,
                        e,
                        &View {
                            uncropped: crop,
                            ..Default::default()
                        },
                        s,
                        false,
                    )
                    .ok()
                    .map(|b| crate::hist::Hist::of(&b));
            }
            pane.key = Some(key);
        }
        ui.painter_at(r).image(
            pane.tex.as_ref().unwrap().1,
            seen,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        if !ready && self.sharp(id) {
            badge(
                ui,
                r.center_bottom() - vec2(0.0, 24.0),
                Align2::CENTER_BOTTOM,
                if base.noise > 0.0 {
                    "Reducing noise"
                } else {
                    "Filling"
                },
            );
            ui.ctx().request_repaint();
        }
        Some(whole)
    }
    fn stage(&mut self, ui: &mut Ui, r: Rect) {
        let id = self.cur.unwrap();
        let crop = self.ui.tool == Tool::Crop;
        let mut e = self.preview.clone().unwrap_or_else(|| self.edit());
        if self.ui.peek {
            e = e.geometry_only();
        }
        let r1 = |a: f32, b: f32, c: f32, d: f32| {
            Rect::from_min_max(r.lerp_inside(vec2(a, b)), r.lerp_inside(vec2(c, d)))
        };
        let name = |s: &Self, i| s.photo(i).map(|p| p.name()).unwrap_or_default();
        let s = ui.interact(r, ui.scope_id().with("stage"), Sense::click_and_drag());
        if self.ui.compare == Compare::One {
            let w = self.pane(ui, r, 0, id, &e, crop);
            if self.ui.peek {
                badge(
                    ui,
                    r.left_top() + vec2(10.0, 10.0),
                    Align2::LEFT_TOP,
                    "Original",
                );
            }
            if let Some(w) = w {
                self.tools(ui, r, w, &s, e);
            }
            return;
        }
        let (bid, be, bl) = match self.ui.reference {
            Some(o) if self.index.contains_key(&o) => (o, self.edit_of(o), name(self, o)),
            _ => {
                let k = self.ui.before;
                let h = self.history(id);
                let c = &h.commits()[k.min(h.commits().len() - 1)];
                let l = if k == 0 {
                    "Before".into()
                } else {
                    c.name.clone().unwrap_or(c.label.clone())
                };
                let mut b = c.edit.clone();
                if k == 0 {
                    b = e.geometry_only();
                }
                (id, b, l)
            }
        };
        let al = if self.ui.reference.is_some() {
            name(self, id)
        } else {
            "After".into()
        };
        let (a, b) = match self.ui.compare {
            Compare::Side => (r1(0.0, 0.0, 0.4992, 1.0), r1(0.5008, 0.0, 1.0, 1.0)),
            Compare::Top => (r1(0.0, 0.0, 1.0, 0.4990), r1(0.0, 0.5010, 1.0, 1.0)),
            _ => (r, r),
        };
        let split = self.ui.compare == Compare::Split;
        let (first, second) = if self.ui.swap { (1, 0) } else { (0, 1) };
        let x = r.left() + r.width() * self.ui.divider;
        let whole = ui.clip_rect();
        let mut w = None;
        for side in [first, second] {
            let after = side == 1;
            let left = (side == 0) != self.ui.swap;
            let q = if left { a } else { b };
            if split {
                ui.set_clip_rect(
                    if left {
                        Rect::from_min_max(r.min, pos2(x, r.bottom()))
                    } else {
                        Rect::from_min_max(pos2(x, r.top()), r.max)
                    }
                    .intersect(whole),
                );
            }
            let o = if after {
                self.pane(ui, q, 0, id, &e, false)
            } else {
                self.pane(ui, q, 1, bid, &be, false)
            };
            // The names sit on the photos, not in the empty space around them.
            let seen = o.map_or(q, |o| o.intersect(q));
            if after {
                w = o;
            }
            ui.set_clip_rect(whole);
            let l = if after { &al } else { &bl };
            if split && !left {
                badge(
                    ui,
                    seen.right_top() + vec2(-10.0, 10.0),
                    Align2::RIGHT_TOP,
                    l,
                );
            } else {
                badge(ui, seen.left_top() + vec2(10.0, 10.0), Align2::LEFT_TOP, l);
            }
        }
        if split {
            let h = ui
                .interact(
                    Rect::from_center_size(pos2(x, r.center().y), vec2(20.0, r.height())),
                    ui.scope_id().with("divider"),
                    Sense::drag(),
                )
                .on_hover_cursor(CursorIcon::ResizeHorizontal);
            if let Some(m) = h.interact_pointer_pos()
                && h.dragged()
            {
                self.ui.divider = ((m.x - r.left()) / r.width()).clamp(0.02, 0.98);
            }
            let q = ui.painter();
            q.vline(
                x,
                r.y_range(),
                Stroke::new(4.0, Color32::from_black_alpha(90)),
            );
            q.vline(x, r.y_range(), Stroke::new(1.8, Color32::WHITE));
            q.rect(
                Rect::from_center_size(pos2(x, r.center().y), vec2(14.0, 28.0)),
                3.0,
                Color32::WHITE,
                Stroke::new(1.0, Color32::from_black_alpha(120)),
                StrokeKind::Outside,
            );
        }
        if let Some(w) = w {
            self.pan(ui, &s, w);
        }
    }
    /// Click to zoom, drag to move, wheel to change the zoom.
    fn pan(&mut self, ui: &Ui, s: &Response, w: Rect) {
        if s.dragged() && self.ui.zoom != Zoom::Fit {
            self.slide(s, w);
        }
        if s.clicked()
            && let Some(m) = s.interact_pointer_pos()
        {
            if self.ui.zoom == Zoom::Fit {
                let full = self.full_width();
                self.ui.zoom = Zoom::Times(1.0);
                if let Some(full) = full {
                    let k = full / ui.ctx().pixels_per_point() / w.width();
                    self.hold_point(s.rect, w, m, k);
                }
            } else {
                self.ui.zoom = Zoom::Fit;
            }
        }
        self.wheel(ui, s, w);
    }
    /// Moves the photo with the middle button, or with Space held. Returns true while it does.
    fn hand(&mut self, ui: &Ui, s: &Response, w: Rect) -> bool {
        let space = ui.input(|i| i.key_down(Key::Space));
        let on =
            s.dragged_by(PointerButton::Middle) || space && s.dragged_by(PointerButton::Primary);
        if on && self.ui.zoom != Zoom::Fit {
            self.slide(s, w);
        }
        if space && s.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        on || space
    }
    /// The width of the whole output in pixels.
    fn full_width(&mut self) -> Option<f32> {
        let img = self.cur.and_then(|i| self.best(i))?;
        let e = self.edit();
        Some(self.r.output_size(&img, &e, false, None).0 as f32)
    }
    /// Moves the photo with the mouse. `w` is where the whole photo is on screen.
    fn slide(&mut self, s: &Response, w: Rect) {
        self.show_at(s.rect, w.translate(s.drag_delta()));
    }
    /// Keeps the point of the photo below the mouse in its place, while the photo gets `k` times larger.
    fn hold_point(&mut self, room: Rect, w: Rect, m: Pos2, k: f32) {
        // Beside the photo, the nearest point of the photo counts.
        let m = w.clamp(m);
        self.show_at(
            room,
            Rect::from_min_max(m + (w.min - m) * k, m + (w.max - m) * k),
        );
    }
    /// Sets the part of the photo that shows, so that the whole photo would be at `w`.
    fn show_at(&mut self, room: Rect, w: Rect) {
        let one = |a: f32, z: f32, at: f32, size: f32| {
            // No empty space beside a photo that is larger than the room.
            let half = ((z - a) / 2.0 / size).min(0.5);
            (((a + z) / 2.0 - at) / size).clamp(half, 1.0 - half)
        };
        self.ui.centre = [
            one(room.left(), room.right(), w.left(), w.width()),
            one(room.top(), room.bottom(), w.top(), w.height()),
        ];
    }
    /// The wheel with Ctrl or Shift, in steps. Then it changes the size of the brush and not the zoom.
    fn brush_wheel(&mut self, ui: &Ui, s: &Response) {
        if !s.hovered() {
            return;
        }
        let steps: f32 = ui.input(|i| {
            let events = i.events.iter().map(|e| match e {
                Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } if modifiers.command || modifiers.ctrl || modifiers.shift => {
                    // With Shift, some systems turn the wheel into a sideways one.
                    let d = if delta.y != 0.0 { delta.y } else { delta.x };
                    match unit {
                        MouseWheelUnit::Point => d / 50.0,
                        _ => d,
                    }
                }
                _ => 0.0,
            });
            events.sum()
        });
        if steps != 0.0 {
            let heal = self.ui.tool == Tool::Heal;
            let v = if heal {
                &mut self.ui.heal_size
            } else {
                &mut self.ui.brush
            };
            *v = (*v * 1.12f32.powf(steps)).clamp(0.3, 30.0);
        }
    }
    fn wheel(&mut self, ui: &Ui, s: &Response, w: Rect) {
        if matches!(self.ui.tool, Tool::Heal | Tool::Mask) {
            self.brush_wheel(ui, s);
        }
        let (d, held) = ui.input(|i| {
            let m = i.modifiers;
            (i.smooth_scroll_delta().y, m.command || m.ctrl || m.shift)
        });
        let brush = held && self.ui.tool != Tool::Adjust;
        if d == 0.0 || brush || !s.hovered() {
            return;
        }
        let (Some(m), Some(full)) = (s.hover_pos(), self.full_width()) else {
            return;
        };
        let now = w.width() * ui.ctx().pixels_per_point() / full;
        let t = (now * (d * 0.004).exp()).clamp(0.05, 8.0);
        if d < 0.0 && self.ui.zoom == Zoom::Fit {
            return;
        }
        let room = s.rect;
        if d < 0.0
            && w.width() * t / now <= room.width() - 24.0
            && w.height() * t / now <= room.height() - 24.0
        {
            self.ui.zoom = Zoom::Fit;
        } else {
            self.ui.zoom = Zoom::Times(t);
            self.hold_point(room, w, m, t / now);
        }
    }

    fn tools(&mut self, ui: &mut Ui, r: Rect, w: Rect, s: &Response, e: EditState) {
        let img = match self.cur.and_then(|c| self.best(c)) {
            Some(i) => i,
            None => return,
        };
        let asp = img.aspect();
        let eff = e.effective();
        let rect = if self.ui.tool == Tool::Crop {
            Area::FULL
        } else {
            geometry::fit_crop(&eff, asp)
        };
        let uv = |m: Pos2| [(m.x - w.left()) / w.width(), (m.y - w.top()) / w.height()];
        let src = |m: Pos2| geometry::to_source(&eff, asp, rect, uv(m));
        let scr = |q: [f32; 2]| {
            let u = geometry::from_source(&eff, asp, rect, q);
            pos2(w.left() + u[0] * w.width(), w.top() + u[1] * w.height())
        };
        let q = ui.painter_at(r);
        let white = Stroke::new(1.4, Color32::WHITE);
        let shade = Stroke::new(3.2, Color32::from_black_alpha(110));
        let line = |v: Vec<Pos2>| {
            q.line(v.clone(), shade);
            q.line(v, white);
        };
        let ring = |c: Pos2, rad: f32, on: bool| {
            q.circle_stroke(c, rad, shade);
            q.circle_stroke(
                c,
                rad,
                Stroke::new(if on { 2.0 } else { 1.0 }, Color32::WHITE),
            );
        };
        let dot = |c: Pos2| {
            q.circle(c, 5.0, Color32::WHITE, Stroke::new(1.0, Color32::BLACK));
        };
        let hid = ui.scope_id().with("held");
        let mouse = s.interact_pointer_pos();
        let press = ui.input(|i| i.pointer.press_origin());
        if let Some(k) = self.ui.pick {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            if k == Pick::Level {
                if let (true, Some(a), Some(b)) = (s.dragged(), press, mouse) {
                    line(vec![a, b]);
                }
                if s.drag_stopped()
                    && let (Some(a), Some(b)) = (press, mouse)
                {
                    self.ui.pick = None;
                    if a.distance(b) > 10.0 {
                        let f = (a.y - b.y).atan2(b.x - a.x).to_degrees();
                        let f = (f + 45.0).rem_euclid(90.0) - 45.0;
                        let mut n = e;
                        let v = ((n.get(Param::Angle) - f) * 10.0).round() / 10.0;
                        n.set(Param::Angle, v);
                        self.set(n, "Level to line");
                    }
                }
                return;
            }
            if s.clicked()
                && let Some(m) = mouse
            {
                self.pick_at(k, uv(m), e);
            }
            return;
        }
        match self.ui.tool {
            Tool::Adjust => self.pan(ui, s, w),
            Tool::Crop => self.crop_tool(ui, r, w, s, e, asp),
            Tool::Heal => {
                self.wheel(ui, s, w);
                if self.hand(ui, s, w) {
                    return;
                }
                let m = Map {
                    to_photo: &src,
                    to_screen: &scr,
                    aspect: asp,
                };
                self.heal_tool(ui, s, e, m, &img);
            }
            Tool::Mask => {
                self.wheel(ui, s, w);
                if self.hand(ui, s, w) {
                    return;
                }
                if self.adjusting() {
                    return;
                }
                let i = self.ui.mask;
                let k = self.ui.part;
                let Some(m) = e.masks.get(i).and_then(|m| m.parts.get(k)) else {
                    return;
                };
                if let MaskShape::Brush { .. } = m.shape {
                    let unit = scr([0.5, 0.45]).distance(scr([0.5, 0.55])) * 10.0;
                    let rad = self.ui.brush / 200.0;
                    if let Some(h) = s.hover_pos() {
                        ui.ctx().set_cursor_icon(CursorIcon::None);
                        ring(h, rad * unit, true);
                        ring(h, rad * unit * (1.0 - m.feather / 100.0).max(0.05), false);
                    }
                    if (s.is_pointer_button_down_on() || s.clicked())
                        && let Some(o) = mouse
                    {
                        let mut n = e.clone();
                        let erase = self.ui.erase != ui.input(|i| i.modifiers.alt);
                        if let MaskShape::Brush { dabs } = &mut n.masks[i].parts[k].shape {
                            let c = src(o);
                            let sg = if erase { -rad } else { rad };
                            let step = rad * 0.3;
                            let start = ui.input(|i| i.pointer.primary_pressed());
                            match dabs.last().copied().filter(|_| !start) {
                                Some(l) => {
                                    let d = ((c[0] - l[0]) * asp).hypot(c[1] - l[1]);
                                    let k = (d / step).floor() as usize;
                                    for j in 1..=k.min(200) {
                                        let t = j as f32 * step / d;
                                        dabs.push([
                                            l[0] + (c[0] - l[0]) * t,
                                            l[1] + (c[1] - l[1]) * t,
                                            sg,
                                        ]);
                                    }
                                }
                                None => dabs.push([c[0], c[1], sg]),
                            }
                        }
                        self.live(n);
                    }
                    if s.drag_stopped() || s.clicked() {
                        self.save(format!(
                            "Mask {} {}",
                            i + 1,
                            if self.ui.erase { "erase" } else { "paint" }
                        ));
                    }
                    return;
                }
                let mut pts: Vec<(&'static str, Pos2)> = vec![];
                match &m.shape {
                    MaskShape::Linear { a, b } | MaskShape::Mirrored { a, b } => {
                        let (a, b) = (scr(*a), scr(*b));
                        let n = (b - a).rot90().normalized() * 4000.0;
                        let other =
                            matches!(m.shape, MaskShape::Mirrored { .. }).then(|| a - (b - a));
                        for c in [a, b].into_iter().chain(other) {
                            line(vec![c - n, c + n]);
                        }
                        q.extend(Shape::dashed_line(&[a, b], white, 4.0, 4.0));
                        pts = vec![("a", a), ("b", b), ("move", a + (b - a) / 2.0)];
                    }
                    MaskShape::Radial {
                        centre: c,
                        radius: d,
                    }
                    | MaskShape::Rectangle {
                        centre: c,
                        radius: d,
                    } => {
                        let (sin, cos) = m.angle.to_radians().sin_cos();
                        // A place inside the shape, in units of its radius, to a place on screen.
                        let on = |x: f32, y: f32| {
                            let (x, y) = (x * d[0] * asp, y * d[1]);
                            scr([c[0] + (cos * x - sin * y) / asp, c[1] + sin * x + cos * y])
                        };
                        let round = matches!(m.shape, MaskShape::Radial { .. });
                        let edge = (0..=64).map(|k| {
                            let t = k as f32 / 64.0 * std::f32::consts::TAU;
                            let (y, x) = t.sin_cos();
                            let k = if round {
                                1.0
                            } else {
                                1.0 / x.abs().max(y.abs())
                            };
                            on(x * k, y * k)
                        });
                        line(edge.collect());
                        let top = on(0.0, -1.0);
                        let turn = top + (top - scr(*c)).normalized() * 30.0;
                        q.extend(Shape::dashed_line(&[top, turn], white, 3.0, 3.0));
                        pts = vec![
                            ("rx", on(1.0, 0.0)),
                            ("ry", on(0.0, 1.0)),
                            ("turn", turn),
                            ("move", scr(*c)),
                        ];
                        if !round {
                            pts.push(("both", on(1.0, 1.0)));
                        }
                    }
                    _ => {}
                }
                for x in &pts {
                    dot(x.1);
                }
                if s.drag_started()
                    && let Some(o) = press
                {
                    let near = pts
                        .iter()
                        .min_by(|a, b| a.1.distance(o).total_cmp(&b.1.distance(o)));
                    let u = src(o);
                    let inside = match &m.shape {
                        MaskShape::Radial {
                            centre: c,
                            radius: d,
                        }
                        | MaskShape::Rectangle {
                            centre: c,
                            radius: d,
                        } => {
                            let v = own([u[0] - c[0], u[1] - c[1]], m.angle, asp);
                            let (x, y) = (v[0] / d[0], v[1] / d[1]);
                            if matches!(m.shape, MaskShape::Radial { .. }) {
                                x.hypot(y) < 1.0
                            } else {
                                x.abs().max(y.abs()) < 1.0
                            }
                        }
                        _ => false,
                    };
                    let what = near
                        .filter(|x| x.1.distance(o) < 14.0)
                        .map(|x| x.0)
                        .or(inside.then_some("move"));
                    if let Some(what) = what {
                        ui.data_mut(|d| {
                            d.insert_temp(
                                hid,
                                Held {
                                    what,
                                    n: i,
                                    from: o,
                                    src: src(o),
                                    edit: e.clone(),
                                },
                            )
                        });
                    }
                }
                if let Some(h) = ui.data(|d| d.get_temp::<Held>(hid)) {
                    if let Some(o) = mouse
                        && s.dragged()
                    {
                        let c = src(o);
                        let d = [c[0] - h.src[0], c[1] - h.src[1]];
                        let mut n = h.edit.clone();
                        let mv = |p: &mut [f32; 2]| *p = [p[0] + d[0], p[1] + d[1]];
                        let Some(part) = n.masks[h.n].parts.get_mut(k) else {
                            return;
                        };
                        match &mut part.shape {
                            MaskShape::Linear { a, b } | MaskShape::Mirrored { a, b } => {
                                match h.what {
                                    "a" => *a = c,
                                    "b" => *b = c,
                                    _ => {
                                        mv(a);
                                        mv(b);
                                    }
                                }
                            }
                            MaskShape::Radial { centre, radius }
                            | MaskShape::Rectangle { centre, radius } => {
                                let v = [c[0] - centre[0], c[1] - centre[1]];
                                let size = own(v, part.angle, asp);
                                match h.what {
                                    "move" => mv(centre),
                                    "turn" => {
                                        let a = (v[0] * asp).atan2(-v[1]).to_degrees().round();
                                        // Shift turns in steps of 15 degrees.
                                        let step = if ui.input(|i| i.modifiers.shift) {
                                            15.0
                                        } else {
                                            1.0
                                        };
                                        part.angle = (a / step).round() * step;
                                    }
                                    _ => {
                                        if h.what != "ry" {
                                            radius[0] = size[0].abs().max(0.02);
                                        }
                                        if h.what != "rx" {
                                            radius[1] = size[1].abs().max(0.02);
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                        self.live(n);
                    }
                    if s.drag_stopped() {
                        ui.data_mut(|d| d.remove::<Held>(hid));
                        self.save(format!("Move mask {}", h.n + 1));
                    }
                }
            }
        }
    }
    fn crop_tool(&mut self, ui: &mut Ui, r: Rect, w: Rect, s: &Response, e: EditState, asp: f32) {
        let f = geometry::fit_crop(&e, asp);
        let b = Rect::from_min_size(
            w.min + vec2(f.x * w.width(), f.y * w.height()),
            vec2(f.w * w.width(), f.h * w.height()),
        );
        let q = ui.painter_at(r);
        let hid = ui.scope_id().with("held");
        if self.ui.dim {
            let c = Color32::from_black_alpha(150);
            for x in [
                Rect::from_min_max(w.min, pos2(w.right(), b.top())),
                Rect::from_min_max(pos2(w.left(), b.bottom()), w.max),
                Rect::from_min_max(pos2(w.left(), b.top()), b.left_bottom()),
                Rect::from_min_max(b.right_top(), pos2(w.right(), b.bottom())),
            ] {
                q.rect_filled(x, 0.0, c);
            }
        }
        guide(&q, b, self.ui.guide, self.ui.guide_turn);
        q.rect_stroke(b, 0.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Middle);
        const H: [(&str, f32, f32); 8] = [
            ("nw", 0.0, 0.0),
            ("n", 0.5, 0.0),
            ("ne", 1.0, 0.0),
            ("e", 1.0, 0.5),
            ("se", 1.0, 1.0),
            ("s", 0.5, 1.0),
            ("sw", 0.0, 1.0),
            ("w", 0.0, 0.5),
        ];
        for (k, x, y) in H {
            let z = match k {
                "n" | "s" => vec2(24.0, 5.0),
                "e" | "w" => vec2(5.0, 24.0),
                _ => vec2(10.0, 10.0),
            };
            let h = Rect::from_center_size(b.lerp_inside(vec2(x, y)), z);
            q.rect_filled(h.expand(1.0), 4.0, Color32::from_black_alpha(90));
            q.rect_filled(h, 3.0, Color32::WHITE);
        }
        let hit = |m: Pos2| {
            H.iter()
                .find(|h| b.lerp_inside(vec2(h.1, h.2)).distance(m) < 15.0)
                .map(|h| h.0)
                .or_else(|| {
                    if !b.expand(8.0).contains(m) {
                        None
                    } else if (m.x - b.left()).abs() < 8.0 {
                        Some("w")
                    } else if (m.x - b.right()).abs() < 8.0 {
                        Some("e")
                    } else if (m.y - b.top()).abs() < 8.0 {
                        Some("n")
                    } else if (m.y - b.bottom()).abs() < 8.0 {
                        Some("s")
                    } else {
                        Some("move")
                    }
                })
                .unwrap_or("turn")
        };
        let held = ui.data(|d| d.get_temp::<Held>(hid));
        if let Some(m) = s.hover_pos() {
            ui.ctx()
                .set_cursor_icon(match held.as_ref().map_or_else(|| hit(m), |h| h.what) {
                    "nw" | "se" => CursorIcon::ResizeNwSe,
                    "ne" | "sw" => CursorIcon::ResizeNeSw,
                    "n" | "s" => CursorIcon::ResizeVertical,
                    "e" | "w" => CursorIcon::ResizeHorizontal,
                    "move" => CursorIcon::Move,
                    _ => CursorIcon::Alias,
                });
        }
        if s.double_clicked() {
            return self.tool(Tool::Adjust);
        }
        if s.drag_started()
            && let Some(o) = ui.input(|i| i.pointer.press_origin())
        {
            let mut e0 = e.clone();
            e0.crop = f;
            ui.data_mut(|d| {
                d.insert_temp(
                    hid,
                    Held {
                        what: hit(o),
                        n: 0,
                        from: o,
                        src: [0.0; 2],
                        edit: e0,
                    },
                )
            });
        }
        let Some(h) = held else { return };
        if let Some(m) = s.interact_pointer_pos()
            && s.dragged()
        {
            let mut n = h.edit.clone();
            let c0 = n.crop;
            if h.what == "turn" {
                let c = w.min
                    + vec2(
                        (c0.x + c0.w / 2.0) * w.width(),
                        (c0.y + c0.h / 2.0) * w.height(),
                    );
                let a = ((m - c).angle() - (h.from - c).angle()).to_degrees();
                let a = (a + 540.0).rem_euclid(360.0) - 180.0;
                let v = ((n.get(Param::Angle) - a) * 10.0).round() / 10.0;
                n.set(Param::Angle, v);
            } else {
                let d = [(m.x - h.from.x) / w.width(), (m.y - h.from.y) / w.height()];
                let lock = self.ui.lock != ui.input(|i| i.modifiers.shift);
                if !lock && h.what != "move" {
                    self.ui.ratio = 2;
                }
                let a = geometry::frame_aspect(&n, asp);
                let make = |k: f32| resize(c0, h.what, [d[0] * k, d[1] * k], lock, a);
                let ok = |c: Area| {
                    let mut t = n.clone();
                    t.crop = c;
                    let g = geometry::fit_crop(&t, asp);
                    (g.w - c.w).abs() < 2e-3 && (g.x - c.x).abs() < 2e-3 && (g.y - c.y).abs() < 2e-3
                };
                let mut c = make(1.0);
                if !ok(c) {
                    let (mut lo, mut hi) = (0.0, 1.0);
                    for _ in 0..12 {
                        let k = (lo + hi) / 2.0;
                        if ok(make(k)) { lo = k } else { hi = k }
                    }
                    c = make(lo);
                }
                n.crop = c;
            }
            self.live(n);
        }
        if s.drag_stopped() {
            ui.data_mut(|d| d.remove::<Held>(hid));
            let n = self.edit();
            let l = if h.what == "turn" {
                format!("Angle {}", Param::Angle.format(n.get(Param::Angle)))
            } else {
                let z = self.crop_pixels(&n);
                format!("Crop {} x {}", z[2], z[3])
            };
            self.save(l);
        }
    }
    /// Left, top, width and height of the crop, then the size of the frame, in full-size pixels.
    pub fn crop_pixels(&self, e: &EditState) -> [u32; 6] {
        let Some(x) = self.cur.and_then(|c| self.photo(c)) else {
            return [0; 6];
        };
        let (w, h) = if e.turns % 2 == 1 {
            (x.height, x.width)
        } else {
            (x.width, x.height)
        };
        let r = geometry::fit_crop(e, x.aspect());
        let f = |v: f32, n: u32| (v * n as f32).round() as u32;
        [f(r.x, w), f(r.y, h), f(r.w, w), f(r.h, h), w, h]
    }
    pub fn set_ratio(&mut self, i: usize) {
        self.ui.ratio = i;
        self.ui.lock = i != 2;
        if i == 2 {
            return;
        }
        let Some(a) = self.cur.and_then(|c| self.photo(c)).map(|p| p.aspect()) else {
            return;
        };
        let mut e = self.edit();
        let r = match i {
            0 => geometry::frame_aspect(&e, a),
            1 => self.ui.custom[0] / self.ui.custom[1],
            _ => RATIOS[i].1,
        };
        e.crop = geometry::centred_crop(&e, a, r);
        self.set(e, format!("Crop ratio {}", RATIOS[i].0));
    }
    pub fn swap_ratio(&mut self) {
        let e = self.edit();
        let z = self.crop_pixels(&e);
        if z[2] == 0 || z[3] == 0 {
            return;
        }
        self.ui.custom = if self.ui.ratio == 1 {
            [self.ui.custom[1], self.ui.custom[0]]
        } else {
            [z[3] as f32, z[2] as f32]
        };
        let g = {
            let (mut a, mut b) = (z[2], z[3]);
            while b > 0 {
                (a, b) = (b, a % b);
            }
            a.max(1) as f32
        };
        if self.ui.ratio != 1 {
            let c = self.ui.custom;
            let r = c[0] / c[1];
            self.ui.custom = if c[0] / g < 100.0 {
                [c[0] / g, c[1] / g]
            } else if r >= 1.0 {
                [(r * 100.0).round() / 100.0, 1.0]
            } else {
                [1.0, (100.0 / r).round() / 100.0]
            };
        }
        self.set_ratio(1);
    }

    fn pixel(&self, img: &GpuImage, e: &EditState, uv: [f32; 2]) -> [f32; 3] {
        let area = Area {
            x: uv[0] - 0.002,
            y: uv[1] - 0.002,
            w: 0.004,
            h: 0.004,
        };
        let b = self
            .r
            .render_to_bytes(
                img,
                e,
                &View {
                    area,
                    uncropped: self.ui.tool == Tool::Crop,
                    ..Default::default()
                },
                (4, 4),
                false,
            )
            .unwrap_or_default();
        std::array::from_fn(|c| {
            b.as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[c] as f32 / 255.0)
                .sum::<f32>()
                / 16.0
        })
    }
    fn pick_at(&mut self, k: Pick, uv: [f32; 2], mut e: EditState) {
        let Some(img) = self.cur.and_then(|c| self.best(c)) else {
            return;
        };
        self.ui.pick = None;
        let plain = e.geometry_only();
        match k {
            Pick::WhiteBalance => {
                let (t, i) = self.neutral(&img, &plain, |s, e| s.pixel(&img, e, uv));
                e.set(Param::Temp, t);
                e.set(Param::Tint, i);
                self.set(e, "White balance from photo");
            }
            Pick::Point => {
                if e.points.len() >= MAX_POINTS {
                    return self.say(format!("A photo can have {MAX_POINTS} point colours"));
                }
                let [h, s, l] = to_hsl(self.pixel(&img, &plain, uv));
                e.points.push(PointColour {
                    hue: h,
                    sat: s,
                    lum: l,
                    range: 35.0,
                    d_hue: 0.0,
                    d_sat: 0.0,
                    d_lum: 0.0,
                });
                self.set(e, "Add point colour");
            }
            Pick::MaskColour => {
                let c = self.pixel(&img, &plain, uv);
                let (i, k) = (self.ui.mask, self.ui.part);
                if let Some(MaskShape::Colour { rgb, .. }) = e
                    .masks
                    .get_mut(i)
                    .and_then(|m| m.parts.get_mut(k))
                    .map(|p| &mut p.shape)
                {
                    *rgb = c;
                    self.set(e, format!("Mask {} colour", i + 1));
                }
            }
            Pick::Level => {}
        }
    }
    /// Finds the temperature and tint that make a measured colour grey, by measuring again after each step.
    fn neutral(
        &self,
        _img: &GpuImage,
        plain: &EditState,
        measure: impl Fn(&Self, &EditState) -> [f32; 3],
    ) -> (f32, f32) {
        let (mut t, mut i) = (0.0f32, 0.0f32);
        for _ in 0..8 {
            let e = plain.clone().with(Param::Temp, t).with(Param::Tint, i);
            let [r, g, b] = measure(self, &e).map(|v| photo_decode::srgb_to_linear(v) + 1e-4);
            t = (t + 100.0 * (b - r) / (r + b) * 1.3).clamp(-100.0, 100.0);
            let a = (r + b) / 2.0;
            i = (i + 100.0 * (g - a) / (g + a) * 2.2).clamp(-100.0, 100.0);
        }
        (t.round(), i.round())
    }
    /// Levels the photo by its straight lines. With `upright`, it also corrects falling lines.
    pub fn auto_straight(&mut self, upright: bool) {
        let Some(img) = self.cur.and_then(|c| self.best(c)) else {
            return;
        };
        let mut e = self.edit();
        // The photo as it is, with its lens correction, but without turns by hand.
        let mut plain = e.geometry_only();
        for q in [
            Param::Angle,
            Param::Rotate,
            Param::Vertical,
            Param::Horizontal,
            Param::Aspect,
        ] {
            plain.set(q, q.spec().default);
        }
        plain.crop = Area::FULL;
        let size = self.r.output_size(&img, &plain, true, Some(1100));
        let view = View {
            uncropped: true,
            ..Default::default()
        };
        let Ok(b) = self.r.render_to_bytes(&img, &plain, &view, size, false) else {
            return;
        };
        let found = photo_lens::straighten(&b, size.0 as usize, size.1 as usize, upright);
        let Some(s) = found else {
            return self.say("No clear straight lines in this photo. Use \"Draw a level line\".");
        };
        e.set(Param::Angle, s.angle);
        e.set(Param::Rotate, 0.0);
        if upright {
            e.set(Param::Vertical, s.vertical);
            e.fill_frame |= s.vertical != 0.0;
        }
        let name = if upright {
            "Auto upright"
        } else {
            "Auto straighten"
        };
        if e == self.edit() {
            return self.say("This photo is already straight");
        }
        self.set(e, format!("{name} {:+.1}°", s.angle));
    }
    pub fn auto_white(&mut self) {
        let Some(img) = self.cur.and_then(|c| self.best(c)) else {
            return;
        };
        let mut e = self.edit();
        let plain = e.geometry_only();
        let (t, i) = self.neutral(&img, &plain, |s, e| {
            let b =
                s.r.render_to_bytes(&img, e, &View::default(), (96, 64), false)
                    .unwrap_or_default();
            let mut c = [0.0; 3];
            let mut n = 0.0;
            for p in b.as_chunks::<4>().0 {
                let m = *p[..3].iter().max().unwrap();
                if (12..245).contains(&m) {
                    for k in 0..3 {
                        c[k] += p[k] as f32 / 255.0;
                    }
                    n += 1.0;
                }
            }
            c.map(|v| v / f32::max(n, 1.0))
        });
        e.set(Param::Temp, (t * 0.5).round());
        e.set(Param::Tint, (i * 0.5).round());
        self.set(e, "White balance: Auto");
    }
    pub fn auto_tone(&mut self) {
        let Some(img) = self.cur.and_then(|c| self.best(c)) else {
            return;
        };
        let mut e = self.edit();
        let mut t = e.clone();
        t.reset_section(photo_core::Section::Light);
        t.reset_section(photo_core::Section::Effects);
        t.masks.clear();
        let s = self.r.output_size(&img, &t, false, Some(256));
        let Ok(b) = self.r.render_to_bytes(&img, &t, &View::default(), s, false) else {
            return;
        };
        let mut y: Vec<f32> = b
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 0)
            .map(|p| (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / 255.0)
            .collect();
        if y.is_empty() {
            return;
        }
        y.sort_by(f32::total_cmp);
        let q = |f: f32| y[(f * (y.len() - 1) as f32) as usize];
        for (p, v) in [
            (
                Param::Exposure,
                ((0.46 / q(0.5).max(0.04)).log2() * 0.55 * 20.0)
                    .round()
                    .clamp(-30.0, 36.0)
                    / 20.0,
            ),
            (
                Param::Contrast,
                ((0.55 - (q(0.9) - q(0.1))) * 45.0)
                    .clamp(-15.0, 25.0)
                    .round(),
            ),
            (
                Param::Highlights,
                -((q(0.97) - 0.72) * 180.0).clamp(0.0, 60.0).round(),
            ),
            (
                Param::Shadows,
                ((0.24 - q(0.12)) * 170.0).clamp(0.0, 45.0).round(),
            ),
            (
                Param::Whites,
                ((0.97 - q(0.995)) * 60.0).clamp(-10.0, 25.0).round(),
            ),
            (Param::Blacks, -(q(0.01) * 120.0).clamp(0.0, 25.0).round()),
        ] {
            e.set(p, v);
        }
        self.set(e, "Auto tone");
    }
    pub fn add_mask(&mut self, s: MaskShape, name: Option<&str>) {
        let mut e = self.edit();
        if e.masks.len() >= MAX_MASKS {
            return self.say(format!("A photo can have {MAX_MASKS} masks"));
        }
        // A named colour is already picked.
        let pick = matches!(s, MaskShape::Colour { .. }) && name.is_none();
        let l = format!("Add {} mask", name.unwrap_or(s.label()).to_lowercase());
        let mut m = Mask::new(s);
        m.name = name.map(Into::into);
        e.masks.push(m);
        self.ui.mask = e.masks.len() - 1;
        self.ui.part = 0;
        self.ui.show_mask = true;
        self.set(e, l);
        if pick {
            self.pick(Pick::MaskColour);
        }
    }
}
use eframe::egui::Area as Area_;
/// A distance in the photo as seen from inside a turned shape.
fn own(v: [f32; 2], angle: f32, asp: f32) -> [f32; 2] {
    let (s, c) = angle.to_radians().sin_cos();
    let (x, y) = (v[0] * asp, v[1]);
    [(c * x + s * y) / asp, c * y - s * x]
}
fn badge(ui: &Ui, at: Pos2, a: Align2, t: &str) {
    let g = ui
        .painter()
        .layout_no_wrap(t.into(), bold(11.5), Color32::WHITE);
    let r = a.anchor_size(at, g.size() + vec2(14.0, 6.0));
    ui.painter()
        .rect_filled(r, 7.0, Color32::from_black_alpha(150));
    ui.painter()
        .galley(r.min + vec2(7.0, 3.0), g, Color32::WHITE);
}
fn to_hsl([r, g, b]: [f32; 3]) -> [f32; 3] {
    let (a, c) = (r.max(g).max(b), r.min(g).min(b));
    let (d, l) = (a - c, (a + c) / 2.0);
    if d < 1e-5 {
        return [0.0, 0.0, l];
    }
    let h = if a == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if a == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h * 60.0, d / (1.0 - (2.0 * l - 1.0).abs() + 1e-5), l]
}
/// New crop after a handle moved by `d`. `a` is width / height of the frame.
fn resize(c: Area, h: &str, d: [f32; 2], lock: bool, a: f32) -> Area {
    if h == "move" {
        return Area {
            x: c.x + d[0],
            y: c.y + d[1],
            ..c
        };
    }
    let has = |k: char| h.contains(k);
    let mut w = c.w
        + if has('e') {
            d[0]
        } else if has('w') {
            -d[0]
        } else {
            0.0
        };
    let mut t = c.h
        + if has('s') {
            d[1]
        } else if has('n') {
            -d[1]
        } else {
            0.0
        };
    let ratio = c.w * a / c.h;
    if lock {
        if h == "n" || h == "s" {
            w = t * ratio / a;
        } else if h == "e" || h == "w" {
            t = w * a / ratio;
        } else if d[0].abs() * a > d[1].abs() {
            t = w * a / ratio;
        } else {
            w = t * ratio / a;
        }
    }
    let k = if lock {
        (0.03 / w).max(0.03 / t).max(1.0)
    } else {
        1.0
    };
    let (w, t) = if lock {
        (w.max(1e-4) * k, t.max(1e-4) * k)
    } else {
        (w.max(0.03), t.max(0.03))
    };
    Area {
        x: if has('w') {
            c.x + c.w - w
        } else if has('e') {
            c.x
        } else {
            c.x + (c.w - w) / 2.0
        },
        y: if has('n') {
            c.y + c.h - t
        } else if has('s') {
            c.y
        } else {
            c.y + (c.h - t) / 2.0
        },
        w,
        h: t,
    }
}
fn guide(q: &Painter, b: Rect, g: usize, turn: usize) {
    let s = Stroke::new(0.9, Color32::from_white_alpha(190));
    let at = |x: f32, y: f32| b.lerp_inside(vec2(x, y));
    let ln = |x: f32, y: f32, z: f32, w: f32| {
        q.line_segment([at(x, y), at(z, w)], s);
    };
    let cross = |v: &[f32]| {
        for k in v {
            ln(*k, 0.0, *k, 1.0);
            ln(0.0, *k, 1.0, *k);
        }
    };
    let (w, h) = (b.width(), b.height());
    match g {
        0 => cross(&[1.0 / 3.0, 2.0 / 3.0]),
        1 => cross(&[0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875]),
        4 => cross(&[0.382, 0.618]),
        6 => cross(&[0.5]),
        2 => {
            let r = w / h;
            if r > 1.0 {
                let k = 1.0 / r;
                ln(0.0, 0.0, k, 1.0);
                ln(0.0, 1.0, k, 0.0);
                ln(1.0, 0.0, 1.0 - k, 1.0);
                ln(1.0, 1.0, 1.0 - k, 0.0);
            } else {
                ln(0.0, 0.0, 1.0, r);
                ln(1.0, 0.0, 0.0, r);
                ln(0.0, 1.0, 1.0, 1.0 - r);
                ln(1.0, 1.0, 0.0, 1.0 - r);
            }
        }
        3 => {
            let k = w * w / (w * w + h * h);
            let m = |a: f32, b: f32, c: f32, d: f32| {
                if turn % 2 == 1 {
                    ln(1.0 - a, b, 1.0 - c, d)
                } else {
                    ln(a, b, c, d)
                }
            };
            m(0.0, 1.0, 1.0, 0.0);
            m(0.0, 0.0, 1.0 - k, k);
            m(1.0, 1.0, k, 1.0 - k);
        }
        5 => {
            let (mut x0, mut y0, mut x1, mut y1) = (0.0f32, 0.0f32, 1.0f32, 1.0f32);
            let f = 0.618_034;
            let mut v = vec![];
            for i in 0..9 {
                let (dw, dh) = (x1 - x0, y1 - y0);
                let (cx, cy, rx, ry, a0) = match i % 4 {
                    0 => {
                        let r = dw * f;
                        let c = (x0 + r, y1, r, dh, 180.0f32);
                        x0 += r;
                        c
                    }
                    1 => {
                        let r = dh * f;
                        let c = (x0, y0 + r, dw, r, 270.0);
                        y0 += r;
                        c
                    }
                    2 => {
                        let r = dw * f;
                        let c = (x1 - r, y0, r, dh, 0.0);
                        x1 -= r;
                        c
                    }
                    _ => {
                        let r = dh * f;
                        let c = (x1, y1 - r, dw, r, 90.0);
                        y1 -= r;
                        c
                    }
                };
                for k in 0..=14 {
                    let a = (a0 + k as f32 / 14.0 * 90.0).to_radians();
                    let (x, y) = (cx + a.cos() * rx, cy + a.sin() * ry);
                    let x = if turn & 1 == 1 { 1.0 - x } else { x };
                    let y = if turn & 2 == 2 { 1.0 - y } else { y };
                    v.push(at(x, y));
                }
            }
            q.line(v, s);
        }
        _ => {}
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locked_resize_keeps_the_ratio_and_the_opposite_corner() {
        let c = Area {
            x: 0.1,
            y: 0.1,
            w: 0.6,
            h: 0.6,
        };
        let n = resize(c, "se", [-0.2, -0.05], true, 1.5);
        assert!((n.w / n.h - 1.0).abs() < 1e-5 && (n.w - 0.4).abs() < 1e-5 && n.x == 0.1);
        let n = resize(c, "nw", [0.1, 0.3], false, 1.5);
        assert!(
            (n.x + n.w - 0.7).abs() < 1e-5
                && (n.y + n.h - 0.7).abs() < 1e-5
                && (n.h - 0.3).abs() < 1e-5
        );
    }
}
