//! Themes. A theme is a small JSON file with colours. Files made for VS Code work too.
use crate::theme::Palette;
use anyhow::{Context, Result, bail};
use eframe::egui::Color32;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Skin {
    /// The id in the settings. For the user's own themes, it is the file name.
    pub id: String,
    pub name: String,
    pub dark: bool,
    pub look: Palette,
    /** Only the user's own themes have a file. */
    pub file: Option<PathBuf>,
}
/// The colours in a theme file, in the order of the palette.
const KEYS: [&str; 10] = [
    "window", "page", "section", "photo", "button", "line", "control", "text", "quiet", "accent",
];

fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}
/// How well two colours can be told apart, from 1 to 21, as in the WCAG rules.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let light = |c: Color32| {
        let f = |v: u8| photo_decode::srgb_to_linear(v as f32 / 255.0);
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let (a, b) = (light(a) + 0.05, light(b) + 0.05);
    a.max(b) / a.min(b)
}
/// The themes that come with Tone. The first dark and the first light one are the normal ones.
pub fn built_in() -> Vec<Skin> {
    let list: [(&str, &str, bool, [u32; 10]); 9] = [
        // window, page, section, photo, button, line, control, text, quiet, accent
        (
            "tone-dark",
            "Tone dark",
            true,
            [
                0x181818, 0x1a1a1a, 0x1f1f1f, 0x111111, 0x2a2a2a, 0x2e2e2e, 0x454545, 0xe9e9e9,
                0x9e9e9e, 0xff6d33,
            ],
        ),
        (
            "black",
            "Black",
            true,
            [
                0x000000, 0x050505, 0x0d0d0d, 0x000000, 0x1c1c1c, 0x242424, 0x3d3d3d, 0xf0f0f0,
                0x9a9a9a, 0xff6d33,
            ],
        ),
        (
            "midnight",
            "Midnight",
            true,
            [
                0x10141f, 0x131826, 0x192032, 0x0b0e17, 0x242d45, 0x28324b, 0x43506f, 0xe6eaf5,
                0x98a3bf, 0x6ea8ff,
            ],
        ),
        (
            "forest",
            "Forest",
            true,
            [
                0x121815, 0x151c18, 0x1b2420, 0x0c110e, 0x26332c, 0x2b3932, 0x465a4f, 0xe5ece7,
                0x9aab9f, 0x6fcf8e,
            ],
        ),
        (
            "darkroom",
            "Darkroom",
            true,
            [
                0x170d0d, 0x1b0f0f, 0x231414, 0x0f0808, 0x331d1d, 0x3b2222, 0x5e3838, 0xf3dede,
                0xb89090, 0xff4a3d,
            ],
        ),
        (
            "tone-light",
            "Tone light",
            false,
            [
                0xf5f5f5, 0xf9f9f9, 0xffffff, 0xe4e4e4, 0xffffff, 0xe2e2e2, 0xcccccc, 0x202020,
                0x5c5c5c, 0xec551a,
            ],
        ),
        (
            "paper",
            "Paper",
            false,
            [
                0xf3ede2, 0xf8f3ea, 0xfffcf6, 0xe4ddd0, 0xfffcf6, 0xe0d7c7, 0xcbbfab, 0x2b2620,
                0x665d50, 0xb4541d,
            ],
        ),
        (
            "mist",
            "Mist",
            false,
            [
                0xe9eef4, 0xf1f5f9, 0xffffff, 0xd9e0e8, 0xffffff, 0xd6dee7, 0xb9c5d2, 0x1c2530,
                0x4f5d6d, 0x1f6fd1,
            ],
        ),
        (
            "contrast",
            "High contrast",
            false,
            [
                0xffffff, 0xffffff, 0xffffff, 0xd8d8d8, 0xffffff, 0x767676, 0x767676, 0x000000,
                0x333333, 0xb03000,
            ],
        ),
    ];
    list.into_iter()
        .map(|(id, name, dark, c)| Skin {
            id: id.into(),
            name: name.into(),
            dark,
            look: Palette::from(c.map(rgb)),
            file: None,
        })
        .collect()
}
/// "#rgb", "#rrggbb" or "#rrggbbaa". A see-through colour is put on `ground`.
fn colour(v: &Value, ground: Color32) -> Option<Color32> {
    let h = v.as_str()?.trim().strip_prefix('#')?;
    if !h.is_ascii() {
        return None;
    }
    let long: String = match h.len() {
        3 | 4 => h.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => h.into(),
        _ => return None,
    };
    let n = u32::from_str_radix(&long[..6], 16).ok()?;
    let a = long
        .get(6..8)
        .map_or(Some(255), |a| u8::from_str_radix(a, 16).ok())?;
    Some(mix(ground, rgb(n), a as f32 / 255.0))
}
/// Takes comments and commas at the end of a list out of JSON. VS Code allows both.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut quoted = false;
    while let Some(c) = it.next() {
        if quoted {
            out.push(c);
            match c {
                '\\' => out.extend(it.next()),
                '"' => quoted = false,
                _ => {}
            }
            continue;
        }
        match (c, it.peek()) {
            ('"', _) => {
                quoted = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                while it.peek().is_some_and(|c| *c != '\n') {
                    it.next();
                }
            }
            ('/', Some('*')) => {
                it.next();
                let mut last = ' ';
                for c in it.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            (']' | '}', _) => {
                let end = out.trim_end().len();
                if out[..end].ends_with(',') {
                    out.truncate(end - 1);
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}
/// Reads a theme. `file` gives the name if the theme has none.
pub fn read(text: &str, file: &str) -> Result<Skin> {
    let v: Value = serde_json::from_str(&plain(text)).context("This is not a JSON file")?;
    let colours = v["colors"]
        .as_object()
        .or(v["colours"].as_object())
        .context("There is no \"colors\" in it")?;
    let name = v["name"].as_str().unwrap_or(file).trim();
    let name: String = name.chars().take(40).collect();
    let kind = v["type"].as_str().or(v["base"].as_str()).unwrap_or("");
    let look = if colours.keys().any(|k| k.contains('.')) {
        from_code(colours, kind)?
    } else {
        own(colours)?
    };
    // The page itself says best if a theme is dark.
    let dark = contrast(look.panel, Color32::WHITE) > contrast(look.panel, Color32::BLACK);
    Ok(Skin {
        id: file.into(),
        name,
        dark,
        look: readable(look),
        file: None,
    })
}
/// A theme in Tone's own format. Only the page and the text are needed. The rest follows from these.
fn own(c: &Map<String, Value>) -> Result<Palette> {
    if let Some(k) = c.keys().find(|k| !KEYS.contains(&k.as_str())) {
        bail!(
            "Tone does not know the colour \"{k}\". It knows {}",
            KEYS.join(", ")
        );
    }
    let get = |k: &str| -> Result<Option<Color32>> {
        c.get(k)
            .map(|v| {
                colour(v, Color32::BLACK)
                    .with_context(|| format!("\"{k}\" must look like \"#1a1a1a\""))
            })
            .transpose()
    };
    let page = get("page")?.context("The colour \"page\" is missing")?;
    let text = get("text")?.context("The colour \"text\" is missing")?;
    let mut p = derive(page, text, get("accent")?);
    for (k, slot) in [
        ("window", &mut p.base),
        ("section", &mut p.head),
        ("photo", &mut p.stage),
        ("button", &mut p.raise),
        ("line", &mut p.line),
        ("control", &mut p.track),
        ("quiet", &mut p.dim),
    ] {
        if let Some(c) = get(k)? {
            *slot = c;
        }
    }
    Ok(p)
}
/// A full palette from the page, the text and an accent.
fn derive(page: Color32, text: Color32, accent: Option<Color32>) -> Palette {
    let dark = contrast(page, Color32::WHITE) > contrast(page, Color32::BLACK);
    let (up, down) = if dark {
        (text, Color32::BLACK)
    } else {
        (Color32::WHITE, text)
    };
    Palette {
        base: mix(page, down, if dark { 0.10 } else { 0.03 }),
        panel: page,
        head: mix(page, up, if dark { 0.03 } else { 0.7 }),
        stage: mix(page, down, if dark { 0.35 } else { 0.10 }),
        raise: mix(page, up, if dark { 0.08 } else { 0.8 }),
        line: mix(page, text, 0.10),
        track: mix(page, text, 0.21),
        ink: text,
        dim: mix(text, page, 0.36),
        accent: accent.unwrap_or(if dark { rgb(0xff6d33) } else { rgb(0xec551a) }),
    }
}
/// A theme for VS Code: its parts that look like the parts of Tone.
fn from_code(c: &Map<String, Value>, kind: &str) -> Result<Palette> {
    let light = kind.contains("light") || kind == "vs" || kind == "hcLight";
    let ground = if light { Color32::WHITE } else { rgb(0x1e1e1e) };
    let first = |keys: &[&str], ground| {
        keys.iter()
            .find_map(|k| c.get(*k).and_then(|v| colour(v, ground)))
    };
    let page = first(&["editor.background", "sideBar.background"], ground)
        .context("This VS Code theme has no \"editor.background\"")?;
    let text = first(
        &["foreground", "editor.foreground", "sideBar.foreground"],
        page,
    )
    .unwrap_or(if light { rgb(0x333333) } else { rgb(0xcccccc) });
    let accent = first(
        &[
            "activityBarBadge.background",
            "button.background",
            "focusBorder",
            "textLink.foreground",
        ],
        page,
    );
    let mut p = derive(page, text, accent);
    for (keys, slot) in [
        (
            &["sideBar.background", "activityBar.background"][..],
            &mut p.base,
        ),
        (&["editorWidget.background"][..], &mut p.head),
        (
            &["dropdown.background", "input.background"][..],
            &mut p.raise,
        ),
        (&["descriptionForeground"][..], &mut p.dim),
    ] {
        if let Some(c) = first(keys, page) {
            *slot = c;
        }
    }
    Ok(p)
}
/// Text must be readable on every ground that it can have.
fn readable(mut p: Palette) -> Palette {
    let grounds = [p.panel, p.base, p.head, p.raise];
    let least = |c: Color32| {
        grounds
            .iter()
            .map(|g| contrast(c, *g))
            .fold(f32::MAX, f32::min)
    };
    if least(p.ink) < 4.5 {
        p.ink = if least(Color32::WHITE) > least(Color32::BLACK) {
            Color32::WHITE
        } else {
            Color32::BLACK
        };
    }
    for _ in 0..12 {
        if least(p.dim) >= 4.0 {
            break;
        }
        p.dim = mix(p.dim, p.ink, 0.2);
    }
    p
}
/// The theme as a file that people can change.
pub fn write(name: &str, dark: bool, p: &Palette) -> String {
    let hex = |c: Color32| Value::String(format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()));
    let list = [
        p.base, p.panel, p.head, p.stage, p.raise, p.line, p.track, p.ink, p.dim, p.accent,
    ];
    let lines: Vec<String> = KEYS
        .iter()
        .zip(list)
        .map(|(k, c)| format!("    \"{k}\": {}", hex(c)))
        .collect();
    format!(
        "{{\n  \"name\": {},\n  \"type\": \"{}\",\n  \"colors\": {{\n{}\n  }}\n}}\n",
        Value::String(name.into()),
        if dark { "dark" } else { "light" },
        lines.join(",\n")
    )
}
/// The user's own themes, and what is wrong with files that cannot be used.
pub fn load(folder: &Path) -> (Vec<Skin>, Vec<String>) {
    let (mut good, mut bad) = (vec![], vec![]);
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|f| {
            f.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        })
        .collect();
    files.sort();
    for f in files {
        let n = f
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let text = std::fs::read_to_string(&f).map_err(Into::into);
        match text.and_then(|t| read(&t, &n)) {
            Ok(s) => good.push(Skin {
                id: format!("file:{n}"),
                file: Some(f),
                ..s
            }),
            Err(e) => bad.push(format!("{n}.json: {e:#}")),
        }
    }
    (good, bad)
}
/// Changes when a file in the folder changes.
pub fn stamp(folder: &Path) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut all: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| {
            (
                f.file_name(),
                f.metadata().ok().and_then(|m| m.modified().ok()),
            )
        })
        .collect();
    all.sort();
    let mut h = DefaultHasher::new();
    all.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn built_in_themes_are_readable() {
        for s in built_in() {
            let p = s.look;
            for g in [p.panel, p.base, p.head, p.raise, p.stage] {
                assert!(
                    contrast(p.ink, g) >= 7.0,
                    "{} text {}",
                    s.name,
                    contrast(p.ink, g)
                );
                assert!(
                    contrast(p.dim, g) >= 4.5,
                    "{} quiet {}",
                    s.name,
                    contrast(p.dim, g)
                );
            }
            assert!(contrast(p.accent, p.panel) >= 3.0, "{} accent", s.name);
        }
    }
    #[test]
    fn a_theme_survives_writing_and_reading() {
        for s in built_in() {
            let t = read(&write(&s.name, s.dark, &s.look), "x").unwrap();
            assert_eq!((t.name, t.dark), (s.name, s.dark));
            assert_eq!(t.look, s.look);
        }
    }
    #[test]
    fn two_colours_are_enough() {
        let s = read(r##"{"colors":{"page":"#223","text":"#eee"}}"##, "small").unwrap();
        assert!(s.dark && s.name == "small");
        assert_eq!(s.look.panel, rgb(0x222233));
        let e = read(r##"{"colors":{"page":"#223","txet":"#eee"}}"##, "x").unwrap_err();
        assert!(e.to_string().contains("txet"), "{e}");
        assert!(read("hello", "x").is_err());
        assert!(read(r##"{"colors":{"page":"blue","text":"#eee"}}"##, "x").is_err());
    }
    #[test]
    fn reads_vs_code_themes_with_comments() {
        let t = r##"{
            // A comment with "quotes"
            "name": "Sea /* not a comment */",
            "type": "dark",
            "colors": {
                "editor.background": "#0a2a3a", /* page */
                "foreground": "#0b2b3b",
                "sideBar.background": "#08202c",
                "activityBarBadge.background": "#11aaff80",
            },
            "tokenColors": [],
        }"##;
        let s = read(t, "sea").unwrap();
        assert_eq!(s.name, "Sea /* not a comment */");
        assert!(s.dark && s.look.base == rgb(0x08202c));
        // Text that nobody could read becomes readable.
        assert!(contrast(s.look.ink, s.look.panel) >= 4.5);
    }
}
