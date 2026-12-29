//! The tone curve: a line with points that the user can add, pull and remove.
use crate::{
    theme::{LINE, ROUND, pal},
    widgets::Act,
};
use eframe::egui::*;
use photo_core::{EditState, Param, curve};

/// Region sliders and the place of their handle on the curve.
const REGIONS: [(Param, f32); 4] = [
    (Param::CurveShadows, 0.13),
    (Param::CurveDarks, 0.36),
    (Param::CurveLights, 0.64),
    (Param::CurveHighlights, 0.87),
];
const STRAIGHT: [[f32; 2]; 2] = [[0.0, 0.0], [1.0, 1.0]];
/// Smallest distance between two points.
const GAP: f32 = 0.02;

/// Adds a point, and returns its place in the list. An empty curve is a straight line.
fn add(c: &mut Vec<[f32; 2]>, v: [f32; 2]) -> usize {
    if c.is_empty() {
        *c = STRAIGHT.to_vec();
    }
    let k = c.partition_point(|w| w[0] < v[0]).clamp(1, c.len() - 1);
    c.insert(k, v);
    shift(c, k, v);
    k
}
/// Moves a point, but never past its neighbours.
fn shift(c: &mut [[f32; 2]], i: usize, v: [f32; 2]) {
    let lo = if i > 0 { c[i - 1][0] + GAP } else { 0.0 };
    let hi = c.get(i + 1).map_or(1.0, |n| n[0] - GAP);
    c[i] = [v[0].clamp(lo, hi.max(lo)), v[1].clamp(0.0, 1.0)];
}
/// What the mouse holds: a point, and how far from its middle it was taken.
#[derive(Clone, Copy)]
struct Held(usize, [f32; 2]);

/// `tab` 0 is the regions, then RGB, red, green and blue. `bars` is a histogram for the background.
pub fn curve_editor(ui: &mut Ui, tab: usize, e: &mut EditState, bars: Option<&[[u32; 3]]>) -> Act {
    let p = pal(ui);
    let w = ui.available_width();
    // In a wide panel the curve gets wider, but not so high that the sliders leave the screen.
    let h = (w * 0.82).min(290.0);
    let (all, s) = ui.allocate_exact_size(vec2(w, h), Sense::click_and_drag());
    // Points on the edge need room to show.
    let r = all.shrink(8.0);
    #[cfg(feature = "shots")]
    ui.data_mut(|d| d.insert_temp(Id::unique("curve"), r));
    let to = |v: [f32; 2]| pos2(r.left() + v[0] * r.width(), r.bottom() - v[1] * r.height());
    let at = |q: Pos2| {
        [
            (q.x - r.left()) / r.width(),
            (r.bottom() - q.y) / r.height(),
        ]
    };
    let key = s.id.with("held");
    let held: Option<Held> = ui.data(|d| d.get_temp(key));
    let mouse = ui.input(|i| i.pointer.latest_pos());
    let (pressed, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    let mut act = Act::None;

    let points = |e: &EditState| -> Vec<[f32; 2]> {
        if tab == 0 {
            return REGIONS
                .iter()
                .map(|q| [q.1, curve::parametric(e, q.1)])
                .collect();
        }
        let c = &e.curves[tab - 1];
        if c.is_empty() {
            STRAIGHT.to_vec()
        } else {
            c.clone()
        }
    };
    let near = |v: &[[f32; 2]], q: Pos2| {
        let d = |i: &usize| to(v[*i]).distance(q);
        (0..v.len())
            .min_by(|a, b| d(a).total_cmp(&d(b)))
            .filter(|i| d(i) < 13.0)
    };
    let now = points(e);
    let hover = mouse
        .filter(|m| s.hovered() && all.contains(*m))
        .and_then(|m| near(&now, m));
    let removable = |i: usize| tab > 0 && i > 0 && i + 1 < now.len();

    if (s.double_clicked() || s.secondary_clicked())
        && let Some(i) = hover.filter(|i| removable(*i))
    {
        let c = &mut e.curves[tab - 1];
        c.remove(i);
        if *c == STRAIGHT {
            c.clear();
        }
        ui.data_mut(|d| d.remove::<Held>(key));
        act = Act::Done;
    } else if s.double_clicked() && tab == 0 {
        if let Some(i) = hover {
            e.set(REGIONS[i].0, 0.0);
            act = Act::Done;
        }
    } else if pressed
        && s.contains_pointer()
        && let Some(m) = mouse
    {
        let v = at(m);
        let (i, off) = match near(&now, m) {
            Some(i) => (i, [now[i][0] - v[0], now[i][1] - v[1]]),
            // In the regions, the closest handle answers from anywhere.
            None if tab == 0 => {
                let d = |i: &usize| (now[*i][0] - v[0]).abs();
                let i = (0..4).min_by(|a, b| d(a).total_cmp(&d(b))).unwrap();
                (i, [0.0, now[i][1] - v[1]])
            }
            None => {
                let x = v[0].clamp(0.0, 1.0);
                let on = curve::Spline::new(&e.curves[tab - 1]).at(x);
                // On the line, the point starts exactly there. Elsewhere, the line comes to the mouse.
                let close = (to([x, on]).y - m.y).abs() < 16.0;
                let y = if close { on } else { v[1] };
                let i = add(&mut e.curves[tab - 1], [x, y]);
                // This must be kept at once. The next frame starts from the saved curve.
                act = Act::Live;
                (i, [0.0, y - v[1]])
            }
        };
        ui.data_mut(|d| d.insert_temp(key, Held(i, off)));
    } else if let Some(Held(i, off)) = held {
        if down && let Some(m) = mouse {
            let v = at(m);
            let v = [v[0] + off[0], v[1] + off[1]];
            if tab == 0 {
                let (q, x) = REGIONS[i];
                // How far the line moves here for one step of the slider.
                let mut one = EditState::default();
                one.set(q, 50.0);
                let step = (curve::parametric(&one, x) - x) / 50.0;
                let others = curve::parametric(&e.clone().with(q, 0.0), x);
                let new = ((v[1] - others) / step.max(1e-4))
                    .clamp(-100.0, 100.0)
                    .round();
                if new != e.get(q) {
                    e.set(q, new);
                    act = Act::Live;
                }
            } else if let Some(old) = e.curves[tab - 1].get(i).copied() {
                shift(&mut e.curves[tab - 1], i, v);
                if e.curves[tab - 1][i] != old {
                    act = Act::Live;
                }
            }
        }
        if !down {
            // A point that was pulled out of the box goes away.
            if tab > 0 && removable(i) && mouse.is_some_and(|m| !all.expand(26.0).contains(m)) {
                e.curves[tab - 1].remove(i);
            }
            if tab > 0 && e.curves[tab - 1] == STRAIGHT {
                e.curves[tab - 1].clear();
            }
            ui.data_mut(|d| d.remove::<Held>(key));
            act = Act::Done;
        }
    }

    let pt = ui.painter_at(all);
    let edge = Stroke::new(LINE, p.line);
    pt.rect(all, ROUND, p.stage, edge, StrokeKind::Inside);
    if let Some(b) = bars.filter(|b| b.len() > 8) {
        let sum = |v: &[u32; 3]| v.iter().sum::<u32>() as f32;
        let top = b[1..b.len() - 1].iter().map(sum).fold(1.0, f32::max);
        let w = r.width() / b.len() as f32;
        for (i, v) in b.iter().enumerate() {
            let h = (sum(v) / top).min(1.0).sqrt() * r.height() * 0.75;
            let x = r.left() + i as f32 * w;
            let bar = Rect::from_min_max(pos2(x, r.bottom() - h), pos2(x + w + 0.5, r.bottom()));
            pt.rect_filled(bar, 0.0, p.ink.gamma_multiply(0.07));
        }
    }
    let thin = Stroke::new(1.0, p.line);
    for i in 0..=4 {
        let k = i as f32 / 4.0;
        pt.vline(r.left() + r.width() * k, r.y_range(), thin);
        pt.hline(r.x_range(), r.top() + r.height() * k, thin);
    }
    pt.extend(Shape::dashed_line(
        &[r.left_bottom(), r.right_top()],
        Stroke::new(1.0, p.track),
        4.0,
        4.0,
    ));
    let col = [
        p.ink,
        p.ink,
        Color32::from_rgb(224, 80, 80),
        Color32::from_rgb(70, 176, 90),
        Color32::from_rgb(92, 128, 240),
    ][tab];
    let spline = (tab > 0).then(|| curve::Spline::new(&e.curves[tab - 1]));
    let f = |x: f32| {
        spline
            .as_ref()
            .map_or_else(|| curve::parametric(e, x), |s| s.at(x))
    };
    let path = (0..=140).map(|i| i as f32 / 140.0).map(|x| to([x, f(x)]));
    pt.line(path.collect(), Stroke::new(2.0, col));

    let held: Option<Held> = ui.data(|d| d.get_temp(key));
    let live = held.map(|h| h.0).or(hover);
    let dots = points(e);
    for (i, v) in dots.iter().enumerate() {
        let big = if live == Some(i) { 1.8 } else { 0.0 };
        pt.circle(to(*v), 5.2 + big, col, Stroke::new(2.0, p.stage));
    }
    // Where a click would add a point.
    if let (None, true, Some(m)) = (live, tab > 0 && s.hovered(), mouse) {
        let x = at(m)[0].clamp(0.0, 1.0);
        let c = to([x, f(x)]);
        if (c.y - m.y).abs() < 16.0 {
            pt.circle_stroke(c, 5.2, Stroke::new(1.6, col));
        }
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
    } else if live.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    if let Some(v) = live.and_then(|i| dots.get(i)) {
        let t = match tab {
            0 => format!("{:+.0}", e.get(REGIONS[live.unwrap()].0)),
            _ => format!("In {:.0}   Out {:.0}", v[0] * 255.0, v[1] * 255.0),
        };
        let f = FontId::proportional(11.5);
        pt.text(
            all.left_top() + vec2(14.0, 13.0),
            Align2::LEFT_TOP,
            t,
            f,
            p.dim,
        );
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_new_point_goes_between_the_ends() {
        let mut c = vec![];
        assert_eq!(add(&mut c, [0.5, 0.7]), 1);
        assert_eq!(c, [[0.0, 0.0], [0.5, 0.7], [1.0, 1.0]]);
        assert_eq!(add(&mut c, [0.25, 0.3]), 1);
        assert_eq!(add(&mut c, [1.0, 0.9]), 3);
        assert!(c.windows(2).all(|w| w[0][0] < w[1][0]), "{c:?}");
    }
    #[test]
    fn points_stay_in_order_and_in_the_box() {
        let mut c = vec![[0.0, 0.0], [0.4, 0.4], [0.6, 0.6], [1.0, 1.0]];
        shift(&mut c, 1, [0.9, 1.4]);
        assert_eq!(c[1], [0.6 - GAP, 1.0]);
        shift(&mut c, 0, [-0.3, 0.1]);
        assert_eq!(c[0], [0.0, 0.1]);
    }
}
