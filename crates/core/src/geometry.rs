//! Crop and perspective maths. `to_source` must match `geo()` in the shader.
use crate::{EditState, Param, params::Rect};
type P2 = [f32; 2];
/// Width / height of the photo after quarter turns. `src` is width / height of the source.
pub fn frame_aspect(e: &EditState, src: f32) -> f32 {
    if e.turns % 2 == 1 { 1.0 / src } else { src }
}
/// The crop, shrunk about its centre until no corner leaves the rotated photo.
pub fn fit_crop(e: &EditState, src: f32) -> Rect {
    let a = frame_aspect(e, src);
    let (s, c) = e.get(Param::Angle).to_radians().sin_cos();
    let r = e.crop;
    let (mut cx, mut cy) = (r.x + r.w / 2.0 - 0.5, 0.5 - (r.y + r.h / 2.0));
    let ok = |cx: f32, cy: f32, k: f32| {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .iter()
            .all(|(i, j)| {
                let (x, y) = ((cx + i * r.w * k / 2.0) * a, cy + j * r.h * k / 2.0);
                (c * x + s * y).abs() <= a / 2.0 + 1e-5 && (-s * x + c * y).abs() <= 0.5 + 1e-5
            })
    };
    for _ in 0..20 {
        if ok(cx, cy, 0.02) {
            break;
        }
        cx *= 0.8;
        cy *= 0.8;
    }
    let k = if ok(cx, cy, 1.0) {
        1.0
    } else {
        let (mut lo, mut hi) = (0.02, 1.0);
        for _ in 0..18 {
            let m = (lo + hi) / 2.0;
            if ok(cx, cy, m) { lo = m } else { hi = m }
        }
        lo
    };
    let (w, h) = (r.w * k, r.h * k);
    Rect {
        x: cx + 0.5 - w / 2.0,
        y: 0.5 - cy - h / 2.0,
        w,
        h,
    }
}
/// Output position (0..1, y down) to source position (0..1, y down).
pub fn to_source(e: &EditState, src: f32, rect: Rect, uv: P2) -> P2 {
    let g = |p| e.get(p);
    let a = frame_aspect(e, src);
    let (s, c) = (g(Param::Angle) + g(Param::Rotate)).to_radians().sin_cos();
    let (x, y) = (
        (rect.x + uv[0] * rect.w - 0.5) * a,
        0.5 - (rect.y + uv[1] * rect.h),
    );
    let (mut x, mut y) = (c * x + s * y, -s * x + c * y);
    let (tv, th) = (g(Param::Vertical) / 100.0, g(Param::Horizontal) / 100.0);
    if e.fill_frame {
        let k = 1.0 + (tv.abs() + th.abs()) * 0.42;
        x /= k;
        y /= k;
    }
    let z = g(Param::Scale) / 100.0;
    x = x / z - g(Param::OffsetX) / 200.0 * a;
    y = y / z - g(Param::OffsetY) / 200.0;
    x *= 1.0 - g(Param::Aspect) * 0.003;
    let k = 1.0 + tv * 0.6 * y + th * 0.6 * x;
    x /= k;
    y /= k;
    let d = 1.0 + g(Param::Distortion) * 0.002 * ((x * x + y * y) / (0.25 * (a * a + 1.0)) - 1.0);
    let (x, y) = (x * d, y * d);
    let r = x.hypot(y) / (0.5 * (a * a + 1.0).sqrt());
    let d = if e.lens_profile {
        crate::lens::poly(&e.lens_map(src).distortion, r)
    } else {
        1.0
    };
    let (mut u, mut v) = (x * d / a + 0.5, 0.5 - y * d);
    if e.flip_x {
        u = 1.0 - u;
    }
    if e.flip_y {
        v = 1.0 - v;
    }
    match e.turns % 4 {
        1 => [v, 1.0 - u],
        2 => [1.0 - u, 1.0 - v],
        3 => [1.0 - v, u],
        _ => [u, v],
    }
}
/// The reverse of `to_source`, solved by Newton steps.
pub fn from_source(e: &EditState, src: f32, rect: Rect, q: P2) -> P2 {
    let f = |u| to_source(e, src, rect, u);
    let mut u = [0.5f32, 0.5];
    let h = 1e-3;
    for _ in 0..14 {
        let (o, a, b) = (f(u), f([u[0] + h, u[1]]), f([u[0], u[1] + h]));
        let (a, b, c, d) = (
            (a[0] - o[0]) / h,
            (b[0] - o[0]) / h,
            (a[1] - o[1]) / h,
            (b[1] - o[1]) / h,
        );
        let z = a * d - b * c;
        if z.abs() < 1e-9 {
            break;
        }
        let (x, y) = (q[0] - o[0], q[1] - o[1]);
        u = [u[0] + (d * x - b * y) / z, u[1] + (a * y - c * x) / z];
    }
    u
}
/// Turns the photo by a quarter and keeps the same area in the crop.
pub fn quarter_turn(e: &mut EditState, clockwise: bool) {
    let c = e.crop;
    e.crop = if clockwise {
        Rect {
            x: 1.0 - c.y - c.h,
            y: c.x,
            w: c.h,
            h: c.w,
        }
    } else {
        Rect {
            x: c.y,
            y: 1.0 - c.x - c.w,
            w: c.h,
            h: c.w,
        }
    };
    let step = if clockwise ^ (e.flip_x != e.flip_y) {
        1
    } else {
        3
    };
    e.turns = (e.turns + step) % 4;
}
/// The largest centred crop with the given width / height in pixels.
pub fn centred_crop(e: &EditState, src: f32, ratio: f32) -> Rect {
    let a = frame_aspect(e, src);
    let (w, h) = ((ratio / a).min(1.0), (a / ratio).min(1.0));
    Rect {
        x: (1.0 - w) / 2.0,
        y: (1.0 - h) / 2.0,
        w,
        h,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let mut e = EditState::default()
            .with(Param::Angle, 7.0)
            .with(Param::Vertical, 30.0)
            .with(Param::Horizontal, -20.0)
            .with(Param::Distortion, 15.0);
        e.flip_x = true;
        e.turns = 1;
        let r = fit_crop(&e, 1.5);
        for u in [[0.1, 0.2], [0.8, 0.7], [0.5, 0.5]] {
            let b = from_source(&e, 1.5, r, to_source(&e, 1.5, r, u));
            assert!(
                (b[0] - u[0]).abs() < 1e-3 && (b[1] - u[1]).abs() < 1e-3,
                "{u:?} {b:?}"
            );
        }
    }
    #[test]
    fn turned_corner() {
        let mut e = EditState::default();
        quarter_turn(&mut e, true);
        let q = to_source(&e, 1.5, Rect::FULL, [1.0, 0.0]);
        assert!(q[0].abs() < 1e-5 && q[1].abs() < 1e-5, "{q:?}");
    }
    #[test]
    fn rotated_crop_stays_inside() {
        let e = EditState::default().with(Param::Angle, 12.0);
        let r = fit_crop(&e, 1.5);
        for u in [[0., 0.], [1., 0.], [1., 1.], [0., 1.]] {
            let q = to_source(&e, 1.5, r, u);
            assert!(q.iter().all(|v| (-1e-3..=1.001).contains(v)), "{q:?}");
        }
    }
    #[test]
    fn four_turns_return() {
        let mut e = EditState::default();
        e.crop = Rect {
            x: 0.1,
            y: 0.2,
            w: 0.5,
            h: 0.6,
        };
        let c = e.clone();
        for _ in 0..4 {
            quarter_turn(&mut e, true);
        }
        assert_eq!(e.turns, 0);
        assert!((e.crop.x - c.crop.x).abs() < 1e-5 && (e.crop.y - c.crop.y).abs() < 1e-5);
    }
}
