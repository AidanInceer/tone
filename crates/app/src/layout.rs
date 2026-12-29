//! Where photos go in the library views. Numbers only, no drawing.
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

/// Columns of equal width. Each photo goes to the shortest column. Returns the places and the height.
pub fn cascade(aspects: &[f32], width: f32, column: f32, gap: f32) -> (Vec<Rect>, f32) {
    let n = (((width + gap) / (column + gap)).round() as usize).max(1);
    let w = (width - gap * (n as f32 - 1.0)) / n as f32;
    let mut ends = vec![0.0f32; n];
    let places = aspects
        .iter()
        .map(|a| {
            let k = (0..n).fold(0, |b, i| if ends[i] < ends[b] - 0.5 { i } else { b });
            let r =
                Rect::from_min_size(pos2(k as f32 * (w + gap), ends[k]), vec2(w, w / a.max(0.1)));
            ends[k] = r.bottom() + gap;
            r
        })
        .collect();
    (places, ends.into_iter().fold(0.0, f32::max))
}

pub struct Group {
    /** Place of the title. */
    pub head: Rect,
    pub photos: Vec<Rect>,
}
/// Groups with a title. Small groups share a row. Large groups fill the full width with even rows.
pub fn groups(
    sets: &[Vec<f32>],
    width: f32,
    height: f32,
    gap: f32,
    head: f32,
) -> (Vec<Group>, f32) {
    const LEAST: f32 = 150.0;
    let between = gap + 17.0;
    let mut out = vec![];
    let mut at = Pos2::ZERO;
    let row = |aspects: &[f32], from: Pos2, h: f32| {
        let mut x = from.x;
        aspects
            .iter()
            .map(|a| {
                let r = Rect::from_min_size(pos2(x, from.y), vec2(h * a, h));
                x = r.right() + gap;
                r
            })
            .collect::<Vec<_>>()
    };
    let long = |v: &[f32]| v.iter().sum::<f32>() * height + gap * (v.len() as f32 - 1.0).max(0.0);
    let line = head + height + gap + 12.0;
    for set in sets {
        let need = long(set).max(LEAST);
        if at.x > 0.0 && at.x + need > width {
            at = pos2(0.0, at.y + line);
        }
        if need <= width {
            out.push(Group {
                head: Rect::from_min_size(at, vec2(need, head)),
                photos: row(set, at + vec2(0.0, head), height),
            });
            at.x += need + between;
            continue;
        }
        let mut photos = vec![];
        let title = Rect::from_min_size(at, vec2(width, head));
        at.y += head;
        let mut from = 0;
        while from < set.len() {
            let mut to = from + 1;
            while to < set.len() && long(&set[from..=to]) <= width {
                to += 1;
            }
            let part = &set[from..to];
            // A full row grows a little, so that both sides are straight.
            let spare = width - gap * (part.len() as f32 - 1.0);
            let full = spare / part.iter().sum::<f32>();
            let h = if to < set.len() || full < height {
                full.min(height * 1.6)
            } else {
                height
            };
            photos.extend(row(part, at, h));
            at.y += h + gap;
            from = to;
        }
        at.y += 12.0;
        out.push(Group {
            head: title,
            photos,
        });
    }
    let end = if at.x > 0.0 { at.y + line } else { at.y };
    (out, end)
}
/// Cards of one size in columns.
pub fn cards(
    n: usize,
    width: f32,
    least: f32,
    gap: f32,
    size: impl Fn(f32) -> f32,
) -> (Vec<Rect>, f32) {
    let columns = (((width + gap) / (least + gap)) as usize).max(1);
    let w = (width - gap * (columns as f32 - 1.0)) / columns as f32;
    let step: Vec2 = vec2(w + gap, size(w) + gap);
    let place = |i: usize| {
        let at = pos2((i % columns) as f32 * step.x, (i / columns) as f32 * step.y);
        Rect::from_min_size(at, step - Vec2::splat(gap))
    };
    (
        (0..n).map(place).collect(),
        n.div_ceil(columns) as f32 * step.y,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sound(v: &[Rect], width: f32) {
        for (i, a) in v.iter().enumerate() {
            assert!(a.left() >= -0.01 && a.right() <= width + 0.1, "{a:?}");
            for b in &v[i + 1..] {
                assert!(!a.shrink(0.1).intersects(b.shrink(0.1)), "{a:?} {b:?}");
            }
        }
    }
    const SHAPES: [f32; 6] = [1.5, 0.67, 1.5, 1.0, 3.5, 0.3];
    #[test]
    fn cascade_fills_the_width() {
        let v: Vec<f32> = (0..60).map(|i| SHAPES[i * 7 % 6]).collect();
        let (r, h) = cascade(&v, 1000.0, 220.0, 7.0);
        sound(&r, 1000.0);
        assert!(r.iter().any(|r| (r.right() - 1000.0).abs() < 0.1));
        assert!(r.iter().all(|r| r.bottom() <= h));
    }
    #[test]
    fn small_days_share_a_row_and_large_days_fill_rows() {
        let many: Vec<f32> = (0..23).map(|i| SHAPES[i * 5 % 6]).collect();
        let sets = [vec![1.5], vec![0.67, 1.5], many, vec![1.0], vec![0.3]];
        let (g, h) = groups(&sets, 1000.0, 170.0, 7.0, 30.0);
        assert_eq!(g[0].head.top(), g[1].head.top());
        assert_eq!(g[2].photos.len(), 23);
        assert_eq!(g[2].photos[0].left(), 0.0);
        let all: Vec<Rect> = g
            .iter()
            .flat_map(|g| g.photos.iter().chain([&g.head]).copied())
            .collect();
        sound(&all, 1000.0);
        assert!(all.iter().all(|r| r.bottom() <= h));
    }
    #[test]
    fn cards_line_up() {
        let (r, h) = cards(7, 1000.0, 230.0, 14.0, |w| w * 0.7 + 50.0);
        sound(&r, 1000.0);
        assert_eq!(r[0].left(), r[4].left());
        assert!(r[6].bottom() <= h);
    }
}
