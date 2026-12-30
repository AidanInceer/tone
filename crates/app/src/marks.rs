//! Marks for projects: icons with a colour, and simple country flags. All are drawn, so no image files are needed.
use crate::theme::{Icon, icon, pal};
use crate::widgets::Hint;
use eframe::egui::*;

pub const ICONS: [(&str, Icon); 20] = [
    ("camera", Icon::Camera),
    ("heart", Icon::Heart),
    ("star", Icon::Star),
    ("home", Icon::Home),
    ("mountain", Icon::Mountain),
    ("wave", Icon::Wave),
    ("sun", Icon::Luminance),
    ("tree", Icon::Tree),
    ("plane", Icon::Plane),
    ("car", Icon::Car),
    ("city", Icon::City),
    ("person", Icon::Person),
    ("bird", Icon::Bird),
    ("cup", Icon::Cup),
    ("flag", Icon::Flag),
    ("folder", Icon::Folder),
    ("edits", Icon::Sliders),
    ("film", Icon::Film),
    ("spark", Icon::Spark),
    ("picture", Icon::One),
];
/// Colours of project icons. They fit both themes.
pub const COLOURS: [Color32; 8] = [
    Color32::from_rgb(0x6f, 0x76, 0x80),
    Color32::from_rgb(0xd9, 0x4a, 0x4a),
    Color32::from_rgb(0xe0, 0x7a, 0x2c),
    Color32::from_rgb(0xc2, 0x9a, 0x1b),
    Color32::from_rgb(0x3f, 0x9b, 0x58),
    Color32::from_rgb(0x2b, 0x95, 0x9c),
    Color32::from_rgb(0x3e, 0x7b, 0xe0),
    Color32::from_rgb(0x8b, 0x5c, 0xd6),
];
/// Colour labels of photos, from 1.
pub const LABELS: [(&str, Color32); 5] = [
    ("Red", Color32::from_rgb(0xe5, 0x48, 0x4d)),
    ("Yellow", Color32::from_rgb(0xf0, 0xbe, 0x1c)),
    ("Green", Color32::from_rgb(0x46, 0xa7, 0x58)),
    ("Blue", Color32::from_rgb(0x3e, 0x8b, 0xff)),
    ("Purple", Color32::from_rgb(0x94, 0x64, 0xf0)),
];

/// Code, country and drawing, on a field of 30 x 20. Commands: h and v are bands, b is the ground,
/// r a rectangle, c a disc, p a polygon, l a line, s a star.
pub const FLAGS: &[(&str, &str, &str)] = &[
    (
        "AR",
        "Argentina",
        "h 74acdf ffffff 74acdf;c f6b40e 15 10 2.2",
    ),
    (
        "AU",
        "Australia",
        "b 00008b;r c8102e 6.2 0 2.6 10;r c8102e 0 3.7 15 2.6;s ffffff 7.5 15 2.8;s ffffff 22 4 1.7;s ffffff 22 16 1.7;s ffffff 18 9 1.7;s ffffff 26 8 1.7",
    ),
    ("AT", "Austria", "h ed2939 ffffff ed2939"),
    ("BE", "Belgium", "v 000000 fae042 ed2939"),
    (
        "BW",
        "Botswana",
        "b 75aadb;r ffffff 0 7 30 6;r 000000 0 8 30 4",
    ),
    (
        "BR",
        "Brazil",
        "b 009c3b;p ffdf00 15 2 28 10 15 18 2 10;c 002776 15 10 4.4",
    ),
    (
        "CA",
        "Canada",
        "v ff0000 ffffff ffffff ff0000;p ff0000 15 4 18.5 9.5 15 14 11.5 9.5;l ff0000 1 15 13 15 16.5",
    ),
    (
        "CL",
        "Chile",
        "h ffffff d52b1e;r 0039a6 0 0 10 10;s ffffff 5 5 2.8",
    ),
    (
        "CN",
        "China",
        "b ee1c25;s ffff00 6 6 3.6;s ffff00 12 2.6 1.3;s ffff00 14 5 1.3;s ffff00 14 8.4 1.3;s ffff00 12 11 1.3",
    ),
    (
        "HR",
        "Croatia",
        "h ff0000 ffffff 171796;r ff0000 12.5 6 5 7.500",
    ),
    ("CZ", "Czechia", "h ffffff d7141a;p 11457e 0 0 15 10 0 20"),
    (
        "DK",
        "Denmark",
        "b c8102e;r ffffff 8 0 3.5 20;r ffffff 0 8.2 30 3.5",
    ),
    ("EG", "Egypt", "h ce1126 ffffff 000000;c c09300 15 10 2"),
    (
        "EN",
        "England",
        "b ffffff;r ce1124 13 0 4 20;r ce1124 0 8 30 4",
    ),
    (
        "FI",
        "Finland",
        "b ffffff;r 002f6c 8 0 5 20;r 002f6c 0 7.5 30 5",
    ),
    ("FR", "France", "v 002395 ffffff ed2939"),
    ("DE", "Germany", "h 000000 dd0000 ffce00"),
    (
        "GR",
        "Greece",
        "h 0d5eaf ffffff 0d5eaf ffffff 0d5eaf ffffff 0d5eaf ffffff 0d5eaf;r 0d5eaf 0 0 11.1 11.1;r ffffff 4.4 0 2.2 11.1;r ffffff 0 4.4 11.1 2.2",
    ),
    (
        "HK",
        "Hong Kong",
        "b de2910;c ffffff 15 7.2 2.2;c ffffff 17.7 9.1 2.2;c ffffff 16.6 12.3 2.2;c ffffff 13.4 12.3 2.2;c ffffff 12.3 9.1 2.2",
    ),
    ("HU", "Hungary", "h ce2939 ffffff 477050"),
    (
        "IS",
        "Iceland",
        "b 02529c;r ffffff 8 0 5 20;r ffffff 0 7.5 30 5;r dc1e35 9.3 0 2.4 20;r dc1e35 0 8.8 30 2.4",
    ),
    (
        "IN",
        "India",
        "h ff9933 ffffff 138808;c 000080 15 10 2.4;c ffffff 15 10 1.5",
    ),
    ("ID", "Indonesia", "h ff0000 ffffff"),
    ("IE", "Ireland", "v 169b62 ffffff ff883e"),
    ("IT", "Italy", "v 009246 ffffff ce2b37"),
    ("JP", "Japan", "b ffffff;c bc002d 15 10 5.6"),
    (
        "KE",
        "Kenya",
        "h 000000 bb0000 006600;r ffffff 0 6 30 1.2;r ffffff 0 12.8 30 1.2;c ffffff 15 10 3.8;c bb0000 15 10 2.8",
    ),
    ("MX", "Mexico", "v 006847 ffffff ce1126;c 8c6b2f 15 10 2.2"),
    ("MA", "Morocco", "b c1272d;s 006233 15 10 5"),
    (
        "NA",
        "Namibia",
        "p 003580 0 0 30 0 0 20;p 009543 30 0 30 20 0 20;l ffffff 8 -3 22 33 -2;l d21034 5.5 -3 22 33 -2;c ffce00 6 5.5 2.4",
    ),
    ("NL", "Netherlands", "h ae1c28 ffffff 21468b"),
    (
        "NZ",
        "New Zealand",
        "b 00247d;r cc142b 6.2 0 2.6 10;r cc142b 0 3.7 15 2.6;s cc142b 22.5 4 2;s cc142b 22.5 16 2.2;s cc142b 19 9 2;s cc142b 26 8 1.8",
    ),
    (
        "NO",
        "Norway",
        "b ba0c2f;r ffffff 8 0 5 20;r ffffff 0 7.5 30 5;r 00205b 9.3 0 2.4 20;r 00205b 0 8.8 30 2.4",
    ),
    ("PE", "Peru", "v d91023 ffffff d91023"),
    ("PL", "Poland", "h ffffff dc143c"),
    (
        "PT",
        "Portugal",
        "b ff0000;r 006600 0 0 12 20;c ffcc00 12 10 4;c ff0000 12 10 2.4",
    ),
    ("RO", "Romania", "v 002b7f fcd116 ce1126"),
    (
        "SC",
        "Scotland",
        "b 005eb8;l ffffff 3.4 -2 -1.3 32 21.3;l ffffff 3.4 -2 21.3 32 -1.3",
    ),
    (
        "SG",
        "Singapore",
        "h ed2939 ffffff;c ffffff 6.5 5 3.2;c ed2939 8 5 2.8",
    ),
    (
        "ZA",
        "South Africa",
        "h e03c31 001489;l ffffff 7 -3 -2 13 10;l ffffff 7 -3 22 13 10;r ffffff 11 6.5 19 7;l 007749 4 -3 -2 13 10;l 007749 4 -3 22 13 10;r 007749 11 8 19 4;p ffb81c 0 3.2 9.5 10 0 16.8;p 000000 0 5.2 7 10 0 14.8",
    ),
    (
        "KR",
        "South Korea",
        "b ffffff;c cd2e3a 15 10 4.8;p 0047a0 10.2 10 11.3 13 15 14.8 18.7 13 19.8 10;l 000000 2 5 5.5 7.5 2.5;l 000000 2 22.5 17.5 25 14.5;l 000000 2 22.5 2.5 25 5.5;l 000000 2 5 14.5 7.5 17.5",
    ),
    ("ES", "Spain", "b c60b1e;r ffc400 0 5 30 10"),
    (
        "SE",
        "Sweden",
        "b 006aa7;r fecc00 8 0 4 20;r fecc00 0 8 30 4",
    ),
    (
        "CH",
        "Switzerland",
        "b d52b1e;r ffffff 13 4 4 12;r ffffff 9 8 12 4",
    ),
    (
        "TZ",
        "Tanzania",
        "p 1eb53a 0 0 30 0 0 20;p 00a3dd 30 0 30 20 0 20;l fcd116 8 -3 22 33 -2;l 000000 5.5 -3 22 33 -2",
    ),
    (
        "TH",
        "Thailand",
        "b a51931;r f4f5f8 0 3.3 30 13.4;r 2d2a4a 0 6.7 30 6.600",
    ),
    (
        "TR",
        "Türkiye",
        "b e30a17;c ffffff 11 10 5;c e30a17 12.4 10 4;s ffffff 18.5 10 2.6",
    ),
    ("AE", "UAE", "h 00732f ffffff 000000;r ff0000 0 0 8 20"),
    (
        "GB",
        "United Kingdom",
        "b 012169;l ffffff 4 -2 -1.3 32 21.3;l ffffff 4 -2 21.3 32 -1.3;l c8102e 1.5 -2 -1.3 32 21.3;l c8102e 1.5 -2 21.3 32 -1.3;r ffffff 12 0 6 20;r ffffff 0 7 30 6;r c8102e 13.2 0 3.6 20;r c8102e 0 8.2 30 3.6",
    ),
    (
        "US",
        "United States",
        "h b22234 ffffff b22234 ffffff b22234 ffffff b22234;r 3c3b6e 0 0 13 11.4;c ffffff 3 3 0.9;c ffffff 6.5 3 0.9;c ffffff 10 3 0.9;c ffffff 3 8.2 0.9;c ffffff 6.5 8.2 0.9;c ffffff 10 8.2 0.9;c ffffff 4.7 5.6 0.9;c ffffff 8.3 5.6 0.9",
    ),
    ("VN", "Vietnam", "b da251d;s ffff00 15 10 5.5"),
];

/// Draws a flag in a box of 3 to 2 in the middle of `r`.
pub fn flag(ui: &Ui, r: Rect, code: &str) -> bool {
    let Some(f) = FLAGS.iter().find(|f| f.0 == code) else {
        return false;
    };
    let k = (r.width() / 30.0).min(r.height() / 20.0);
    let b = Rect::from_center_size(r.center(), vec2(30.0, 20.0) * k);
    let q = ui.painter().with_clip_rect(ui.clip_rect().intersect(b));
    let at = |x: f32, y: f32| b.min + vec2(x, y) * k;
    for part in f.2.split(';') {
        let mut w = part.split(' ');
        let kind = w.next().unwrap_or("");
        let words: Vec<&str> = w.collect();
        let hex = |s: &str| {
            let v = u32::from_str_radix(s, 16).unwrap_or(0);
            Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
        };
        if kind == "h" || kind == "v" {
            let n = words.len() as f32;
            for (i, c) in words.iter().enumerate() {
                let i = i as f32;
                let (p, s) = if kind == "h" {
                    (vec2(0.0, 20.0 / n * i), vec2(30.0, 20.0 / n))
                } else {
                    (vec2(30.0 / n * i, 0.0), vec2(30.0 / n, 20.0))
                };
                q.rect_filled(Rect::from_min_size(at(p.x, p.y), s * k), 0.0, hex(c));
            }
            continue;
        }
        let c = hex(words[0]);
        let v: Vec<f32> = words[1..].iter().filter_map(|x| x.parse().ok()).collect();
        match kind {
            "b" => {
                q.rect_filled(b, 0.0, c);
            }
            "r" => {
                q.rect_filled(
                    Rect::from_min_size(at(v[0], v[1]), vec2(v[2], v[3]) * k),
                    0.0,
                    c,
                );
            }
            "c" => {
                q.circle_filled(at(v[0], v[1]), v[2] * k, c);
            }
            "p" => {
                let line = v.chunks(2).map(|p| at(p[0], p[1])).collect();
                q.add(Shape::convex_polygon(line, c, Stroke::NONE));
            }
            "l" => {
                q.line_segment([at(v[1], v[2]), at(v[3], v[4])], Stroke::new(v[0] * k, c));
            }
            _ => star(&q, at(v[0], v[1]), v[2] * k, c),
        }
    }
    let line = Stroke::new(1.0, ui.visuals().text_color().gamma_multiply(0.18));
    ui.painter().rect_stroke(b, 0.0, line, StrokeKind::Inside);
    true
}
pub fn star(q: &Painter, c: Pos2, r: f32, colour: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(c, colour);
    for i in 0..10 {
        let a = (i as f32 * 36.0 - 90.0).to_radians();
        m.colored_vertex(
            c + Vec2::angled(a) * if i % 2 == 0 { r } else { r * 0.4 },
            colour,
        );
    }
    for i in 0..10 {
        m.add_triangle(0, i + 1, (i + 1) % 10 + 1);
    }
    q.add(m);
}
/// Draws the mark of a project. Returns false if it has none.
pub fn mark(ui: &Ui, r: Rect, mark: &str, colour: u8) -> bool {
    if let Some(code) = mark.strip_prefix("flag:") {
        return flag(ui, r, code);
    }
    let Some((_, i)) = ICONS.iter().find(|i| i.0 == mark) else {
        return false;
    };
    let _ = pal(ui);
    ui.painter().rect_filled(
        r,
        r.width() * 0.22,
        COLOURS[colour as usize % COLOURS.len()],
    );
    let q = Rect::from_center_size(r.center(), r.size() * 0.58);
    icon(ui.painter(), q, *i, Color32::WHITE);
    true
}

/// The icon of a folder that the user did not change: a camera where a project starts, and sliders for the
/// finished photos.
pub fn usual(name: &str) -> Option<(&'static str, u8)> {
    match photo_catalog::role(name) {
        photo_catalog::Role::Start => Some(("camera", 6)),
        photo_catalog::Role::End => Some(("edits", 2)),
        photo_catalog::Role::Other => None,
    }
}
/// Lets the user choose an icon and its colour. `none` is the choice for no icon.
pub fn picker(ui: &mut Ui, mark: &mut String, colour: &mut u8, none: (Icon, &str)) {
    let p = pal(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        let (r, hit) = choice(ui, Vec2::splat(34.0), mark.is_empty(), none.1);
        icon(ui.painter(), r.shrink(9.0), none.0, p.dim);
        if hit {
            mark.clear();
        }
        for (name, _) in ICONS {
            let (r, hit) = choice(ui, Vec2::splat(34.0), *mark == name, name);
            self::mark(ui, r.shrink(4.0), name, *colour);
            if hit {
                *mark = name.into();
            }
        }
    });
    ui.add_space(6.0);
    let on = !mark.is_empty() && !mark.starts_with("flag:");
    ui.add_enabled_ui(on, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, c) in COLOURS.into_iter().enumerate() {
                let now = on && *colour as usize == i;
                let (r, hit) = choice(ui, Vec2::splat(28.0), now, &format!("Colour {}", i + 1));
                let c = if on { c } else { c.gamma_multiply(0.35) };
                ui.painter().circle_filled(r.center(), 8.5, c);
                if hit {
                    *colour = i as u8;
                }
            }
        });
    });
}
/// One choice in a row: a box, room for a drawing and a name for screen readers.
pub fn choice(ui: &mut Ui, size: Vec2, on: bool, t: &str) -> (Rect, bool) {
    let p = pal(ui);
    let (r, s) = ui.allocate_exact_size(size, Sense::click());
    s.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, t));
    if on || s.hovered() {
        let line = Stroke::new(1.5, if on { p.ink } else { p.track });
        ui.painter().rect_stroke(r, 7.0, line, StrokeKind::Inside);
    }
    (r, s.hint(t).clicked())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_flags_are_well_formed() {
        for (i, (code, name, draw)) in FLAGS.iter().enumerate() {
            assert!(!FLAGS[..i].iter().any(|f| f.0 == *code), "{code} twice");
            for part in draw.split(';') {
                let w: Vec<&str> = part.split(' ').collect();
                let n = match w[0] {
                    "h" | "v" => {
                        assert!(w[1..].iter().all(|c| u32::from_str_radix(c, 16).is_ok()));
                        continue;
                    }
                    "b" => 0,
                    "r" => 4,
                    "c" | "s" => 3,
                    "l" => 5,
                    "p" => w.len() - 2,
                    x => panic!("{name}: {x}"),
                };
                assert!(u32::from_str_radix(w[1], 16).is_ok(), "{name}: {part}");
                let v = w[2..].iter().filter(|x| x.parse::<f32>().is_ok()).count();
                assert_eq!((v, w.len() - 2), (n, n), "{name}: {part}");
            }
        }
    }
}
