//! Finds which settings differ between two states. History uses it to keep one step for each setting.
use crate::{
    EditState, SPECS,
    params::{Mask, MaskShape},
};
use std::collections::BTreeSet;

/// The settings that differ, by name. `None` if the change is something that always gets its own step,
/// such as a brush stroke, a new mask or a removed object.
pub fn settings(a: &EditState, b: &EditState) -> Option<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    let mut add = |differs: bool, name: &str| {
        if differs {
            out.insert(name.to_string());
        }
    };
    for (s, (x, y)) in SPECS.iter().zip(a.uniforms().zip(b.uniforms())) {
        let k = s.key;
        let name = match k {
            // A colour wheel sets hue and strength together.
            "gsh" | "gss" => "wheel shadows",
            "gmh" | "gms" => "wheel midtones",
            "ghh" | "ghs" => "wheel highlights",
            "ggh" | "ggs" => "wheel global",
            "ang" => "crop",
            _ => k,
        };
        add(x != y, name);
    }
    add(a.monochrome != b.monochrome, "monochrome");
    add(a.profile != b.profile, "profile");
    add(a.vignette_style != b.vignette_style, "vignette style");
    add(a.fill_frame != b.fill_frame, "fill frame");
    let flags = a.lens_profile != b.lens_profile || a.lens_ca != b.lens_ca;
    add(a.lens_profile != b.lens_profile, "lens profile");
    add(a.lens_ca != b.lens_ca, "aberration");
    add(!flags && a.lens != b.lens, "lens");
    add(
        (a.crop, a.turns, a.flip_x, a.flip_y) != (b.crop, b.turns, b.flip_x, b.flip_y),
        "crop",
    );
    add(a.off != b.off, "sections");
    for (i, (x, y)) in a.curves.iter().zip(&b.curves).enumerate() {
        add(x != y, &format!("curve {i}"));
    }
    if a.spots != b.spots
        || a.removals != b.removals
        || a.points.len() != b.points.len()
        || a.masks.len() != b.masks.len()
    {
        return None;
    }
    for (i, (x, y)) in a.points.iter().zip(&b.points).enumerate() {
        add(x != y, &format!("point {i}"));
    }
    for (i, (x, y)) in a.masks.iter().zip(&b.masks).enumerate() {
        out.extend(mask(x, y)?.into_iter().map(|s| format!("mask {i} {s}")));
    }
    Some(out)
}
fn mask(a: &Mask, b: &Mask) -> Option<Vec<String>> {
    if a.name != b.name || a.parts.len() != b.parts.len() {
        return None;
    }
    let mut out = vec![];
    for (i, (x, y)) in a.parts.iter().zip(&b.parts).enumerate() {
        if let (MaskShape::Brush { dabs: p }, MaskShape::Brush { dabs: q }) = (&x.shape, &y.shape)
            && p != q
        {
            return None;
        }
        for (differs, name) in [
            (x.shape != y.shape, "shape"),
            (x.feather != y.feather, "feather"),
            (x.angle != y.angle, "angle"),
            (x.edges != y.edges, "edges"),
            (x.invert != y.invert, "invert"),
            (x.combine != y.combine, "combine"),
        ] {
            if differs {
                out.push(format!("{name} {i}"));
            }
        }
    }
    for (i, (x, y)) in a.adjust.iter().zip(&b.adjust).enumerate() {
        if x != y {
            out.push(format!("adjust {i}"));
        }
    }
    for (i, (x, y)) in a.tones.iter().zip(&b.tones).enumerate() {
        if x[..2] != y[..2] {
            out.push(format!("tone {i}"));
        }
        if x[2] != y[2] {
            out.push(format!("tone brightness {i}"));
        }
    }
    for (differs, name) in [
        (a.amount != b.amount, "amount"),
        (a.invert != b.invert, "invert"),
        (a.hidden != b.hidden, "hidden"),
        (a.hue != b.hue, "hue"),
        (a.wash != b.wash, "wash"),
    ] {
        if differs {
            out.push(name.into());
        }
    }
    Some(out)
}
/// True if both changes, from `a` to `b` and from `b` to `c`, are to exactly the same settings.
pub fn same_setting(a: &EditState, b: &EditState, c: &EditState) -> bool {
    let Some(first) = settings(a, b).filter(|s| !s.is_empty()) else {
        return false;
    };
    settings(b, c).is_some_and(|s| s == first)
}
