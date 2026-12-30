//! Development only: drives the real app with input events and saves screenshots.
//! PHOTO_SHOTS = output folder, PHOTO_SAMPLES = folder with photos to import.
use crate::work::Level;
use crate::{app::*, dialogs::Dialog};
use eframe::egui::{self, *};
use photo_core::{EditState, Param, Section};
use std::{path::PathBuf, time::Instant};

enum Do {
    Call(&'static str, fn(&mut App)),
    /** Drag from one point to another. */
    Drag(Pos2, Pos2),
    Click(Pos2),
    /// Presses at one point, moves to another and keeps holding.
    Hold(Pos2, Pos2),
    Release(Pos2),
    /// A click with the right button.
    Right(Pos2),
    /// Holds the middle button and moves from one point to another. Then it stays there for this many frames.
    Middle(Pos2, Pos2, usize),
    /// Clicks a button at the side of the mouse: forward or back.
    Side(bool),
    /// Turns the wheel at a point by this many steps, with these keys held.
    Turn(Pos2, f32, Modifiers),
    /// Turns the mouse wheel towards the user.
    Wheel(Pos2),
    /// Drags the slider with this label to a place from 0 to 1.
    Slide(&'static str, f32),
    /// Drags on the tone curve, in curve units, from one place to another.
    Curve(f32, f32, f32, f32),
    Hover(Pos2),
    /// Scrolls to the end of the library in this many frames.
    Scroll(usize),
    /// Waits until the open photo is sharp and on screen.
    Sharp,
    /// Lets this many frames pass.
    Wait(usize),
    /// Double-clicks the slider with this label, away from its knob.
    Twice(&'static str),
    Key(Key, Modifiers),
    Shot(&'static str),
    Settle,
    /// Changes a slider on each frame for 200 frames.
    Frames,
    Quit,
}
#[derive(Default)]
pub struct Shots {
    steps: Option<Vec<Do>>,
    at: usize,
    sub: usize,
    quiet: usize,
    started: Option<Instant>,
    log: Vec<String>,
    mark: Option<Instant>,
    frames: Option<(u64, Instant)>,
    /** Time that each frame took. */
    pub times: Vec<f32>,
    /** Place in the list, from 0 to 1, while the script scrolls. */
    pub scroll: Option<f32>,
    /** The top of the grid that is on screen. */
    pub first: f32,
    image: std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<ColorImage>>>>,
}
fn only_raw(v: Vec<PathBuf>) -> Vec<PathBuf> {
    v.into_iter().filter(|p| photo_decode::is_raw(p)).collect()
}
fn at(x: f32, y: f32) -> Pos2 {
    pos2(x, y)
}
fn script() -> Vec<Do> {
    use Do::*;
    use photo_core::params::{Combine, MaskPart, MaskShape};
    let (cmd, no) = (Modifiers::COMMAND, Modifiers::NONE);
    fn log_exposure(a: &mut App) {
        let v = a.edit().get(Param::Exposure);
        a.shots.log.push(format!("exposure {v}"));
    }
    vec![
        Shot("00-empty"),
        Call("import", |a| {
            let s = PathBuf::from(std::env::var_os("PHOTO_SAMPLES").unwrap());
            let all = vec![("Japan".into(), only_raw(photo_catalog::scan(&s)))];
            a.work.import(all, photo_catalog::Placement::InPlace);
        }),
        Settle,
        Call("select", |a| a.sel = a.list().into_iter().take(3).collect()),
        Settle,
        Shot("01-library-dark"),
        Call("link", |a| {
            let f = PathBuf::from(std::env::var_os("PHOTO_LINK").unwrap());
            a.link_folder(&f, "24-08 - Istanbul");
        }),
        Settle,
        Shot("01a-linked"),
        Call("rate and label", |a| {
            a.source = Source::All;
            a.sel = a.list().into_iter().take(2).collect();
            a.rate(4);
            a.label(3);
            a.flag(1);
            a.toast = None;
            let ok = a.change_project(
                "Japan",
                photo_catalog::Project {
                    name: "Japan 2026".into(),
                    mark: "flag:JP".into(),
                    colour: 0,
                },
            );
            let names: Vec<_> = a.projects.iter().map(|p| p.look.name.clone()).collect();
            a.shots
                .log
                .push(format!("renamed {ok}, projects {names:?}"));
        }),
        // Drag the first project below the second one.
        Drag(at(100.0, 283.0), at(100.0, 345.0)),
        Settle,
        Call("order", |a| {
            let names: Vec<_> = a.projects.iter().map(|p| p.look.name.clone()).collect();
            a.shots.log.push(format!("after drag {names:?}"));
        }),
        Shot("01b-days"),
        Click(at(28.0, 918.0)),
        Settle,
        Shot("01c-cascade"),
        Click(at(92.0, 918.0)),
        Settle,
        Shot("01d-folders"),
        Call("new project", |a| {
            let ok = a.new_project(photo_catalog::Project {
                name: "Walks".into(),
                mark: "mountain".into(),
                colour: 4,
            });
            a.shots.log.push(format!("new project {ok}"));
        }),
        Settle,
        Shot("01f-empty-project"),
        Call("add", |a| {
            let f = PathBuf::from(std::env::var_os("PHOTO_LINK").unwrap());
            Dialog::add(a);
            a.shots.mark = None;
            let _ = f;
        }),
        Settle,
        Shot("01g-add-empty"),
        Call("add from", |a| {
            let f = PathBuf::from(std::env::var_os("PHOTO_SAMPLES").unwrap());
            Dialog::add_from(a, vec![f]);
        }),
        Settle,
        Settle,
        Settle,
        Settle,
        Shot("01h-add"),
        Call("two folders", |a| {
            let f = PathBuf::from(std::env::var_os("PHOTO_LINK").unwrap());
            a.dialog = None;
            a.source = Source::All;
            let f = f
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .with_file_name("extra");
            let to = f.with_file_name("tone").to_string_lossy().to_string();
            a.cat.set_setting("import.folder", &to).unwrap();
            Dialog::add_from(a, vec![f]);
        }),
        Settle,
        Settle,
        Settle,
        Shot("01i-add-folder"),
        // Choose "Copy into Tone", then one project for each folder, then "Add", by mouse.
        Click(at(884.0, 489.0)),
        Settle,
        Click(at(928.0, 525.0)),
        Settle,
        Shot("01j-split"),
        Click(at(972.0, 716.0)),
        Settle,
        Settle,
        Call("added", |a| {
            let v: Vec<_> = a
                .projects
                .iter()
                .map(|p| format!("{} {}", p.look.name, p.count))
                .collect();
            let at = a.photos.iter().find(|p| p.trip == "Oslo");
            let at = at.map(|p| p.path.display().to_string());
            a.shots
                .log
                .push(format!("projects {v:?}, first file {at:?}"));
        }),
        Shot("01k-added"),
        Call("dialog", |a| {
            let e = a.projects[0].look.clone();
            a.dialog = Some(Dialog::Project {
                old: e.name.clone(),
                new: e,
            });
        }),
        Settle,
        Shot("01e-project"),
        Call("back", |a| {
            a.dialog = None;
            a.set_view(View::Days);
            a.source = Source::Project("Japan 2026".into());
        }),
        Call("open", |a| {
            let id = a.list()[4];
            a.sel.clear();
            a.open(id);
        }),
        Settle,
        Slide("Exposure", 0.55),
        Settle,
        Call("after drag", log_exposure),
        // The same slider again must not add a step.
        Slide("Exposure", 0.7),
        Slide("Exposure", 0.55),
        Settle,
        Call("steps", |a| {
            let c = a.cur.unwrap();
            let v: Vec<_> = a
                .history(c)
                .commits()
                .iter()
                .map(|c| c.label.clone())
                .collect();
            a.shots.log.push(format!("steps {v:?}"));
        }),
        Shot("02-edit-dark"),
        Key(egui::Key::Z, cmd),
        Settle,
        Call("after undo", log_exposure),
        Key(egui::Key::Z, cmd | Modifiers::SHIFT),
        Settle,
        Call("after redo", log_exposure),
        Call("sections", |a| {
            a.ui.open = [
                Section::ColourMixer,
                Section::ColourGrading,
                Section::Effects,
            ]
            .into()
        }),
        Key(egui::Key::Y, no),
        Settle,
        Shot("03-side-by-side"),
        Key(egui::Key::Y, Modifiers::SHIFT),
        Call("curve", |a| a.ui.open = [Section::ToneCurve].into()),
        Settle,
        Shot("04-split-curve"),
        // Click the line of each curve, then pull a second point up.
        Curve(0.5, 0.5, 0.5, 0.5),
        Curve(0.25, 0.27, 0.25, 0.10),
        Settle,
        Call("curve points", |a| {
            let c = a.edit().curves;
            a.shots.log.push(format!("RGB curve {:?}", c[0]));
            a.ui.curve = 4;
        }),
        Settle,
        Curve(0.7, 0.68, 0.7, 0.85),
        Settle,
        Call("blue points", |a| {
            let c = a.edit().curves;
            a.shots.log.push(format!("blue curve {:?}", c[3]));
        }),
        Shot("04a-curve-points"),
        Call("regions", |a| a.ui.curve = 0),
        Settle,
        Curve(0.36, 0.36, 0.36, 0.42),
        Settle,
        Call("region value", |a| {
            let v = a.edit().get(Param::CurveDarks);
            a.shots.log.push(format!("darks {v}"));
            a.ui.curve = 1;
            a.ui.open = [
                Section::WhiteBalance,
                Section::Light,
                Section::Presence,
                Section::ColourMixer,
            ]
            .into();
            a.ui.mixer_view = 1;
            a.ui.band = 5;
            let e = a.edit().with(Param::HueBlue, -30.0);
            a.set(e, "Blue hue");
        }),
        Settle,
        Shot("04c-basic-mixer"),
        Call("clear curves", |a| {
            let mut e = a.edit();
            e.reset_section(Section::ToneCurve);
            e.reset_section(Section::ColourMixer);
            a.set(e, "Reset");
        }),
        Key(egui::Key::Y, Modifiers::SHIFT),
        Call("lens", |a| {
            a.ui.open = [Section::Lens].into();
            let mut e = a.edit();
            (e.lens_profile, e.lens_ca) = (true, true);
            a.fit_lens(a.cur.unwrap(), &mut e);
            let t = format!("lens {:?}", e.lens);
            a.shots.log.push(t);
            a.set(e, "Lens profile on");
        }),
        Settle,
        Shot("04b-lens"),
        Call("measure", |a| {
            let p = a.photo(a.cur.unwrap()).unwrap().clone();
            a.measuring = Some(p.id);
            let edit = Box::new(a.edit());
            a.work.push(crate::work::Job::Fringe {
                id: p.id,
                path: p.path,
                edit,
            });
        }),
        Settle,
        Call("measured", |a| {
            let e = a.edit();
            let t = [Param::FringeRed, Param::FringeBlue].map(|p| e.get(p));
            a.shots.log.push(format!("measured {t:?}"));
        }),
        Key(egui::Key::W, no),
        Settle,
        Shot("05-crop"),
        Key(egui::Key::E, no),
        Settle,
        // A drag over the sign must remove it. A second drag in Heal mode must add a stroke.
        Drag(at(925.0, 200.0), at(935.0, 640.0)),
        Settle,
        Shot("06-remove"),
        Call("ai", |a| {
            let mut e = a.edit();
            e.removals[0].ai = true;
            a.set(e, "Object 1 AI fill");
        }),
        Settle,
        Settle,
        Shot("06a-ai"),
        Call("heal", |a| {
            a.ui.heal = crate::heal::HealMode::Spot(photo_core::params::SpotKind::Clone);
            let n = a.edit().removals.len();
            a.shots.log.push(format!("removals {n}"));
        }),
        Drag(at(560.0, 690.0), at(640.0, 700.0)),
        Settle,
        Click(at(700.0, 120.0)),
        Settle,
        Call("count", |a| {
            let e = a.edit();
            let n = e.spots.iter().map(|s| s.stroke).max().unwrap_or(0);
            a.shots
                .log
                .push(format!("spots {}, strokes {n}", e.spots.len()));
        }),
        Shot("06b-heal"),
        Key(egui::Key::R, no),
        Settle,
        Shot("07-mask-new"),
        Call("sky mask", |a| {
            a.add_mask(
                MaskShape::Colour {
                    rgb: [0.42, 0.62, 0.85],
                    range: 38.0,
                },
                Some("Blue sky"),
            );
            let mut e = a.edit();
            let shape = MaskShape::Rectangle {
                centre: [0.6, 0.45],
                radius: [0.2, 0.2],
            };
            let part = MaskPart::new(shape, Combine::Subtract);
            e.masks[0].parts.push(MaskPart {
                angle: 25.0,
                ..part
            });
            a.ui.part = 1;
            a.set(e, "Subtract rectangle");
            a.ui.closed.insert("New mask");
        }),
        Settle,
        Shot("08-mask-sky"),
        Call("only the light sliders", |a| {
            a.ui.closed.extend(["New mask", "Masks", "Shape"]);
        }),
        Settle,
        Settle,
        // While this slider moves, the mask must not show. A moment later it is back.
        Slide("Exposure", 0.7),
        Call("moved", |a| {
            let v = a.edit().masks[0].adjust[0];
            a.shots.log.push(format!("mask exposure after a drag {v}"));
        }),
        Shot("08a-adjusting"),
        Wait(260),
        Shot("08b-after"),
        Twice("Exposure"),
        Settle,
        Call("reset", |a| {
            let v = a.edit().masks[0].adjust[0];
            a.shots
                .log
                .push(format!("mask exposure after double-click {v}"));
            a.ui.closed.clear();
            a.ui.closed.insert("New mask");
            let mut e = a.edit();
            e.masks[0].tones[0] = [220.0, 90.0, 0.0];
            e.masks[0].tones[2] = [40.0, 90.0, 20.0];
            a.ui.wash = 0;
            a.set(e, "Tones");
        }),
        Call("wash", |a| {
            let mut e = a.edit();
            e.masks[0].wash = [280.0, 80.0];
            e.masks[0].adjust[0] = -1.0;
            a.set(e, "Wash");
            a.ui.show_mask = false;
            a.ui.closed.extend(["Masks", "Shape", "Mask light"]);
        }),
        Settle,
        Shot("09-mask-wash"),
        Call("greens", |a| {
            a.add_mask(
                MaskShape::Colour {
                    rgb: [0.30, 0.42, 0.18],
                    range: 45.0,
                },
                Some("Greenery"),
            );
            a.ui.overlay = 3;
            a.ui.closed.clear();
        }),
        Settle,
        Shot("10-mask-greens"),
        Call("detail", |a| {
            a.add_mask(MaskShape::all()[8].clone(), None);
            a.ui.closed.insert("New mask");
        }),
        Settle,
        Shot("11-mask-detail"),
        Call("brush", |a| {
            a.add_mask(MaskShape::all()[0].clone(), None);
            a.ui.overlay = 1;
        }),
        Settle,
        Drag(at(600.0, 600.0), at(780.0, 500.0)),
        Settle,
        Shot("12-mask-brush"),
        Call("top of masks", |a| {
            a.ui.closed.clear();
            a.ui.mask = 0;
            a.ui.more_masks = false;
        }),
        Settle,
        Shot("12a-mask-stack"),
        Key(egui::Key::Q, no),
        Key(egui::Key::Tab, no),
        Settle,
        Shot("13-panels-closed"),
        Key(egui::Key::Tab, no),
        Call("versions", |a| {
            a.versions(|h| {
                h.add_version();
            });
            let e = EditState::default().with(Param::Temp, 60.0);
            a.set(e, "Temperature +60");
            a.versions(|h| {
                h.add_version();
            });
            let mut e = EditState::default().with(Param::Contrast, 40.0);
            e.monochrome = true;
            a.set(e, "Monochrome");
            a.versions(|h| {
                h.rename_version(0, "Clean");
                h.rename_version(1, "Warm");
                h.switch(1);
            });
        }),
        Settle,
        Settle,
        // Drag the left panel wider, then rest on a button for its hint.
        Drag(at(250.0, 500.0), at(330.0, 500.0)),
        Hover(at(92.0, 918.0)),
        Wait(40),
        Shot("13a-versions"),
        Call("width", |a| {
            let t = format!("panel widths {:?}", a.widths);
            a.shots.log.push(t);
            a.widths[0] = 250.0;
        }),
        Call("prune", |a| {
            let n = |a: &mut App| {
                let c = a.cur.unwrap();
                let h = a.history(c);
                (h.commits().len(), h.versions().len())
            };
            let before = n(a);
            a.prune(|h| h.prune_others());
            let after = n(a);
            a.undo(false);
            let back = n(a);
            a.shots.log.push(format!(
                "prune: {before:?} to {after:?}, after undo {back:?}"
            ));
            a.dialog = Some(Dialog::Settings);
        }),
        Settle,
        Settle,
        Settle,
        Shot("13c-settings"),
        Call("export versions", |a| {
            Dialog::export(a);
            if let Some(Dialog::Export {
                which,
                folder,
                elsewhere,
                ..
            }) = &mut a.dialog
            {
                *elsewhere = true;
                *which = crate::dialogs::Which::All;
                *folder = "C:/dev/photoeditor/target/check/tone/export".into();
            }
        }),
        Settle,
        Shot("13b-export-versions"),
        Call("no dialog", |a| {
            a.dialog = None;
            a.versions(|h| h.switch(0));
        }),
        Settle,
        Call("copy, library, paste", |a| {
            a.copy();
            a.library();
            a.sel = a.list().into_iter().collect();
            Dialog::paste(a);
        }),
        Settle,
        Shot("14-paste"),
        Call("export", |a| {
            a.dialog = None;
            Dialog::export(a);
        }),
        Settle,
        Shot("15-export"),
        Call("light", |a| {
            a.dialog = None;
            a.ctx.set_theme(Theme::Light);
        }),
        Settle,
        Shot("16-library-light"),
        Call("edit light", |a| {
            a.sel.clear();
            let id = a.list()[4];
            a.open(id);
            a.ui.closed.clear();
            a.ui.open = [
                Section::WhiteBalance,
                Section::Light,
                Section::ColourGrading,
            ]
            .into();
        }),
        Settle,
        Shot("17-edit-light"),
        Call("detail", |a| {
            a.ui.closed.insert("Basic");
            a.ui.open = [Section::Detail, Section::Effects].into();
            let e = a
                .edit()
                .with(Param::Sharpen, 60.0)
                .with(Param::Vignette, -30.0);
            a.set(e, "Sharpening 60");
        }),
        Settle,
        Wait(40),
        Shot("17a-detail-light"),
        Call("dark", |a| a.ctx.set_theme(Theme::Dark)),
        Wait(40),
        Shot("17b-detail-dark"),
        Call("grading", |a| {
            a.ui.open = [Section::ColourGrading, Section::Profile].into()
        }),
        Wait(40),
        Shot("17c-grading-dark"),
        Call("back", |a| {
            a.ctx.set_theme(Theme::Light);
            a.ui.closed.remove("Basic");
        }),
        Wait(20),
        Key(egui::Key::W, no),
        Settle,
        Shot("18-crop-light"),
        Key(egui::Key::R, no),
        Settle,
        Shot("19-mask-light"),
        Key(egui::Key::Q, no),
        // The maximise button, by mouse. It sits 69 px from the right edge.
        Click(at(1431.0, 23.0)),
        Settle,
        Settle,
        Call("maximised", |a| {
            let v = a.ctx.input(|i| {
                format!(
                    "maximised {:?} {:?}",
                    i.viewport().maximized,
                    i.viewport().outer_rect
                )
            });
            a.shots.log.push(v);
            a.ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        }),
        Settle,
        Settle,
        Call("restored", |a| {
            let v = a.ctx.input(|i| {
                format!(
                    "restored {:?} {:?}",
                    i.viewport().maximized,
                    i.viewport().outer_rect
                )
            });
            a.shots.log.push(v);
        }),
        Call("small window", |a| {
            a.ctx
                .send_viewport_cmd(ViewportCommand::InnerSize(vec2(980.0, 620.0)))
        }),
        Settle,
        Settle,
        Shot("20-small"),
        // The mouse wheel must move the filmstrip.
        Wheel(at(500.0, 540.0)),
        Settle,
        Settle,
        Shot("21-wheel"),
        Quit,
    ]
}
/// Screens that are easy to forget: light mode, a small window, long names, empty lists, missing files.
fn details() -> Vec<Do> {
    use Do::*;
    fn size(a: &mut App, w: f32, h: f32) {
        a.ctx
            .send_viewport_cmd(ViewportCommand::InnerSize(vec2(w, h)));
    }
    let no = Modifiers::NONE;
    vec![
        Call("light", |a| a.ctx.set_theme(Theme::Light)),
        Settle,
        Shot("a-first-start"),
        Call("import", |a| {
            let s = PathBuf::from(std::env::var_os("PHOTO_SAMPLES").unwrap());
            let l = PathBuf::from(std::env::var_os("PHOTO_LINK").unwrap());
            let name = "A long journey through Italy, Austria and Slovenia in autumn 2026";
            let all = vec![
                (name.into(), only_raw(photo_catalog::scan(&s))),
                ("Istanbul".into(), photo_catalog::scan(&l)),
            ];
            a.work.import(all, photo_catalog::Placement::InPlace);
        }),
        Settle,
        Shot("b-folders"),
        Call("project", |a| {
            a.set_view(View::Days);
            a.source = a
                .projects
                .iter()
                .find(|p| p.count == 5)
                .map(|p| Source::Project(p.look.name.clone()))
                .unwrap();
        }),
        Settle,
        Shot("c-long-name"),
        Call("small", |a| size(a, 980.0, 620.0)),
        Settle,
        Wait(30),
        Shot("d-small-library"),
        Call("filter", |a| a.filter = Filter::Picks),
        Settle,
        Shot("e-no-match"),
        Call("edit", |a| {
            a.filter = Filter::All;
            let id = a.list()[4];
            a.open(id);
        }),
        Settle,
        Key(egui::Key::V, no),
        Settle,
        Shot("f-small-compare"),
        Key(egui::Key::B, no),
        Call("settings", |a| a.dialog = Some(Dialog::Settings)),
        Settle,
        Settle,
        Settle,
        Shot("g-small-settings"),
        Call("keys", |a| a.dialog = Some(Dialog::Keys)),
        Settle,
        Settle,
        Settle,
        Shot("h-small-keys"),
        Call("add", |a| {
            a.dialog = None;
            size(a, 1500.0, 940.0);
            let f = PathBuf::from(std::env::var_os("PHOTO_LINK").unwrap());
            Dialog::add_from(a, vec![f]);
        }),
        Settle,
        Wait(60),
        Shot("i-add-light"),
        Call("missing", |a| {
            a.dialog = None;
            let i = a
                .photos
                .iter()
                .position(|p| p.ext().eq_ignore_ascii_case("jpg"))
                .unwrap();
            a.photos[i].path = "C:/gone/IMG_0001.jpg".into();
            a.photos[i].missing = true;
            let id = a.photos[i].id;
            a.source = Source::All;
            a.open(id);
        }),
        Settle,
        Wait(60),
        Shot("j-missing"),
        Quit,
    ]
}
/// A normal session with the keyboard and the mouse: sort, edit, copy, export.
fn flow() -> Vec<Do> {
    use Do::*;
    let (cmd, no) = (Modifiers::COMMAND, Modifiers::NONE);
    fn note(a: &mut App, what: &str) {
        let v: Vec<_> = a
            .photos
            .iter()
            .map(|p| (p.rating, p.flag, p.edited))
            .collect();
        let at = a
            .cur
            .or(a.anchor)
            .and_then(|c| a.list().iter().position(|x| *x == c));
        a.shots.log.push(format!("{what}: at {at:?}, photos {v:?}"));
    }
    vec![
        Call("import", |a| {
            let s = PathBuf::from(std::env::var_os("PHOTO_SAMPLES").unwrap());
            let all = vec![("Japan".into(), only_raw(photo_catalog::scan(&s)))];
            a.work.import(all, photo_catalog::Placement::InPlace);
        }),
        Settle,
        Call("first", |a| {
            a.advance = true;
            a.widths = [264.0, 560.0];
            let id = a.list()[0];
            a.open(id);
        }),
        Settle,
        // Sort: four stars, a pick, a reject. Each goes on to the next photo.
        Key(egui::Key::Num4, no),
        Settle,
        Key(egui::Key::A, no),
        Settle,
        Key(egui::Key::S, no),
        Settle,
        Call("sorted", |a| note(a, "after 4, A, S")),
        // A slider, and then the arrow key must still change the photo.
        Slide("Exposure", 0.6),
        Settle,
        Key(egui::Key::ArrowLeft, no),
        Settle,
        Call("arrow", |a| note(a, "after a slider and Left")),
        Key(egui::Key::ArrowRight, no),
        Settle,
        Shot("a-wide-panel"),
        Call("curve", |a| a.ui.open = [Section::ToneCurve].into()),
        Settle,
        Shot("b-wide-curve"),
        // The mouse over a preset shows it on the photo.
        Hover(at(70.0, 191.0)),
        Wait(20),
        Settle,
        Shot("c-preset-preview"),
        Hover(at(700.0, 400.0)),
        Wait(5),
        Call("no preview", |a| note(a, "after the preset preview")),
        // Copy to all others, then take it back in the library.
        Key(egui::Key::C, cmd),
        Key(egui::Key::G, no),
        Settle,
        Key(egui::Key::A, cmd),
        Key(egui::Key::V, cmd),
        Settle,
        Call("pasted", |a| note(a, "after paste to all")),
        Key(egui::Key::Z, cmd),
        Settle,
        Call("undone", |a| note(a, "after undo")),
        Shot("d-library"),
        Call("rejected", |a| {
            a.source = Source::Rejected;
            a.sel.clear();
        }),
        Settle,
        Shot("e-rejected"),
        Call("export", |a| {
            a.source = Source::All;
            let id = a.list()[3];
            a.sel = [id].into();
            let f = "C:/dev/photoeditor/target/check/tone/flow";
            a.cat.set_setting("export.folder", f).unwrap();
        }),
        Key(egui::Key::E, cmd | Modifiers::SHIFT),
        Settle,
        Wait(10),
        Shot("f-exported"),
        Key(egui::Key::R, cmd | Modifiers::SHIFT),
        Settle,
        Call("reset", |a| note(a, "after reset")),
        // The village: a photo with clear lines, turned by hand first.
        Call("village", |a| {
            a.advance = false;
            let id = a.list()[3];
            a.open(id);
        }),
        Settle,
        Call("lean", |a| {
            let e = a.edit().with(Param::Angle, 6.0);
            a.set(e, "Angle 6");
            a.auto_straight(false);
            let v = a.edit().get(Param::Angle);
            a.shots.log.push(format!("angle after straighten: {v}"));
            a.tool(Tool::Crop);
        }),
        Settle,
        Wait(150),
        Shot("g-straight"),
        Wait(200),
        Settle,
        Call("files", |a| {
            let d = a.work.edits.lock().unwrap().clone();
            let n = |p: &std::path::Path| std::fs::read_dir(p).map_or(0, |d| d.count());
            let all = std::fs::read_dir(&d).into_iter().flatten().flatten();
            let t: Vec<_> = all.map(|p| (p.file_name(), n(&p.path()))).collect();
            a.shots
                .log
                .push(format!("edit files after 2 seconds: {t:?}"));
            a.dialog = Some(Dialog::Settings);
        }),
        Wait(60),
        Shot("h-settings"),
        Quit,
    ]
}
/// Opens photos from the library, and takes a picture at once and again later. Both must be equal.
fn first() -> Vec<Do> {
    use Do::*;
    fn pick(a: &mut App, n: usize) {
        a.library();
        let id = a.list()[n];
        a.sel = [id].into();
        a.anchor = Some(id);
    }
    fn open(a: &mut App) {
        let id = a.sel.first().copied().unwrap();
        let ready = a.images.iter().any(|x| x.0 == id && x.1 == Level::Half);
        a.shots
            .log
            .push(format!("ready before Edit opens: {ready}"));
        a.open(id);
    }
    vec![
        Call("import", |a| {
            let s = PathBuf::from(std::env::var_os("PHOTO_SAMPLES").unwrap());
            let all = vec![("Japan".into(), only_raw(photo_catalog::scan(&s)))];
            a.work.import(all, photo_catalog::Placement::InPlace);
        }),
        Settle,
        // After a look at the photo in the library, as people do.
        Call("pick", |a| pick(a, 1)),
        Wait(120),
        Settle,
        Call("open", open),
        Wait(3),
        Shot("a1"),
        Settle,
        Wait(120),
        Shot("a2"),
        // Straight away, before it can load.
        Call("pick and open", |a| {
            pick(a, 3);
            open(a);
        }),
        Wait(3),
        Shot("b1"),
        Wait(10),
        Shot("b2"),
        Settle,
        Wait(120),
        Shot("b3"),
        // Back to the library and into Edit again.
        Call("library", |a| a.library()),
        Settle,
        Call("again", open),
        Wait(3),
        Shot("c1"),
        Quit,
    ]
}
/// A drawn landscape, so that the screenshots need no photos of a person.
fn landscape(n: u32) -> image::RgbImage {
    let (w, h) = if n % 3 == 2 {
        (1200, 1800)
    } else {
        (1800, 1200)
    };
    let sky = [
        [[38.0, 52.0, 110.0], [250.0, 150.0, 90.0]],
        [[70.0, 130.0, 200.0], [225.0, 235.0, 240.0]],
        [[60.0, 40.0, 90.0], [240.0, 120.0, 120.0]],
        [[20.0, 60.0, 90.0], [190.0, 220.0, 200.0]],
    ][n as usize % 4];
    let s = n as f32 * 1.7;
    let sun = (0.25 + 0.17 * (n % 4) as f32, 0.42);
    image::RgbImage::from_fn(w, h, |x, y| {
        let (u, v) = (x as f32 / h as f32, y as f32 / h as f32);
        let k = (v / 0.65).min(1.0);
        let mut c: [f32; 3] = std::array::from_fn(|i| sky[0][i] * (1.0 - k) + sky[1][i] * k);
        let d = (u - sun.0 * w as f32 / h as f32).hypot(v - sun.1);
        let glow = (0.055 / (d + 0.03)).min(1.0).powi(2) * 0.9;
        c = std::array::from_fn(|i| c[i] + (255.0 - c[i]) * glow);
        for l in 0..5 {
            let f = l as f32;
            let top = 0.52 + 0.09 * f
                - 0.05 * (u * (2.1 + f) + s + f * 2.0).sin()
                - 0.022 * (u * (6.3 + 2.0 * f) + s * 2.0).sin()
                - 0.004 * (u * 43.0 + f * 9.0).sin();
            if v > top {
                let far = 1.0 - (f + 1.0) / 5.5;
                c = std::array::from_fn(|i| {
                    sky[1][i] * far * 0.8 + [16.0, 34.0, 38.0][i] * (1.0 - far)
                });
            }
        }
        image::Rgb(c.map(|c| c as u8))
    })
}
/// The pages of Settings, a theme from a file, and models that change jobs.
fn settings() -> Vec<Do> {
    use crate::settings::Page;
    use Do::*;
    fn page(a: &mut App, p: Page) {
        a.settings.page = p;
        a.dialog = Some(Dialog::Settings);
        a.toast = None;
    }
    fn wear(a: &mut App, name: &str) {
        let p =
            PathBuf::from(std::env::var_os("PHOTO_SHOTS").unwrap()).join(format!("{name}.json"));
        let s = crate::skins::built_in();
        let s = s.iter().find(|s| s.id == name).unwrap();
        std::fs::write(&p, crate::skins::write(&s.name, s.dark, &s.look)).unwrap();
        a.add_themes(&[p]);
        a.toast = None;
    }
    fn jobs(a: &mut App, what: &str) {
        let t = photo_ai::Task::ALL.map(|t| photo_ai::models::chosen(t).map(|m| m.name));
        a.shots.log.push(format!(
            "{what}: {t:?}, {:?}",
            a.toast.as_ref().map(|t| &t.0)
        ));
    }
    vec![
        Call("import", |a| {
            let s = PathBuf::from(std::env::var_os("PHOTO_SAMPLES").unwrap());
            let all = vec![("Noise".into(), photo_catalog::scan(&s))];
            a.work.import(all, photo_catalog::Placement::InPlace);
        }),
        Settle,
        Call("general", |a| page(a, Page::General)),
        Wait(50),
        Shot("a-general"),
        Call("themes", |a| page(a, Page::Themes)),
        Wait(50),
        Shot("b-themes"),
        Call("files", |a| page(a, Page::Files)),
        Wait(30),
        Shot("c-files"),
        Call("models", |a| {
            page(a, Page::Models);
            jobs(a, "start");
        }),
        Wait(50),
        Shot("d-models"),
        // Drag the second model onto the first job. The places come from the window size of 1500 x 940.
        Hold(at(1000.0, 444.0), at(607.0, 307.0)),
        Shot("e-dragging"),
        Release(at(607.0, 307.0)),
        Wait(8),
        Shot("f-dropped"),
        Call("after the drag", |a| jobs(a, "after the drag")),
        Click(at(607.0, 307.0)),
        Wait(50),
        Shot("g-menu"),
        Key(egui::Key::Escape, Modifiers::NONE),
        Wait(10),
        Call("a wrong job", |a| {
            a.use_model(photo_ai::Task::Remove, "nafnet");
            jobs(a, "a wrong job");
            a.use_model(photo_ai::Task::RawNoise, "nafnet");
        }),
        Call("open", |a| {
            a.dialog = None;
            let id = a.list()[0];
            a.open(id);
            a.ui.closed.extend(["Basic"]);
            a.ui.open = [Section::Detail].into();
        }),
        Settle,
        Sharp,
        Call("reduce", |a| {
            let e = a.edit().with(Param::AiNoise, 90.0);
            a.set(e, "AI noise 90");
        }),
        Wait(5),
        Settle,
        Wait(30),
        Settle,
        Shot("h-detail"),
        Call("midnight", |a| wear(a, "midnight")),
        Wait(40),
        Shot("i-midnight"),
        Call("forest", |a| {
            wear(a, "forest");
            a.library();
        }),
        Wait(40),
        Shot("j-forest"),
        Call("paper", |a| wear(a, "paper")),
        Wait(40),
        Shot("k-paper"),
        Call("themes again", |a| page(a, Page::Themes)),
        Wait(50),
        Shot("l-themes-paper"),
        Call("contrast", |a| {
            a.dialog = None;
            wear(a, "contrast");
            let id = a.list()[0];
            a.open(id);
        }),
        Settle,
        Wait(60),
        Shot("m-contrast"),
        Quit,
    ]
}
/// Before and after of the photos named in PHOTO_COMPARE, for the README.
fn compare() -> Vec<Do> {
    use Do::*;
    let mut v = vec![
        Call("library", |a| {
            a.set_view(View::Days);
            a.source = Source::All;
        }),
        Settle,
        Wait(30),
        Shot("library"),
    ];
    let n = std::env::var("PHOTO_COMPARE").unwrap().split(',').count();
    const NAMES: [&str; 8] = ["0", "1", "2", "3", "4", "5", "6", "7"];
    for name in &NAMES[..n.min(8)] {
        v.extend([
            Call("next", |a| {
                let all = std::env::var("PHOTO_COMPARE").unwrap();
                let k = a.shots.log.iter().filter(|l| *l == "step: next").count() - 1;
                let name = all.split(',').nth(k).unwrap().to_string();
                let id = a.photos.iter().find(|p| p.name() == name).unwrap().id;
                a.open(id);
                a.ui.compare = Compare::Split;
            }),
            Settle,
            Sharp,
            Settle,
            Wait(150),
            Shot(name),
        ]);
    }
    v.extend([
        Call("edit", |a| {
            let id = a.photos.iter().find(|p| p.name() == "IMG_4478");
            let id = id.map_or(a.photos[0].id, |p| p.id);
            a.open(id);
            a.ui.compare = Compare::One;
        }),
        Settle,
        Sharp,
        Settle,
        Wait(150),
        Shot("edit"),
        Call("mask", |a| {
            let id = a.photos.iter().find(|p| p.name() == "IMG_3560");
            let id = id.map_or(a.photos[0].id, |p| p.id);
            a.open(id);
            a.tool(Tool::Mask);
            a.ui.mask = 1;
            a.ui.show_mask = true;
        }),
        Settle,
        Sharp,
        Settle,
        Wait(150),
        Shot("masks"),
        Call("models", |a| {
            a.library();
            a.open_models();
        }),
        Settle,
        Wait(60),
        Shot("models"),
        Call("themes", |a| {
            a.settings.page = crate::settings::Page::Themes
        }),
        Wait(60),
        Shot("themes"),
        Quit,
    ]);
    v
}
/// Speed with a photos folder of the size that a real one has.
fn big() -> Vec<Do> {
    use Do::*;
    fn start(a: &mut App) {
        a.shots.times.clear();
        a.shots.mark = Some(Instant::now());
    }
    fn time(a: &mut App, what: &str) {
        let s = a.shots.mark.unwrap().elapsed().as_secs_f32();
        let mut v = a.shots.times.clone();
        v.sort_by(f32::total_cmp);
        let at = |k: f32| {
            v.get(((v.len() as f32 - 1.0) * k) as usize)
                .copied()
                .unwrap_or(0.0)
                * 1e3
        };
        let t = format!(
            "{what}: {s:.2} s, {} photos, frame {:.2} ms, slowest 1 in 100 {:.2} ms, slowest {:.0} ms",
            a.photos.len(),
            at(0.5),
            at(0.99),
            at(1.0)
        );
        a.shots.log.push(t);
    }
    vec![
        Call("use", |a| {
            let d: PathBuf = std::env::var_os("PHOTO_HOME").map(PathBuf::from).unwrap();
            a.set_view(View::Days);
            if a.home().is_none() {
                a.cat.set_home(&d).unwrap();
                a.set_project_order(ProjectOrder::Newest);
            }
            start(a);
            a.follow_now();
        }),
        Settle,
        Call("read", |a| time(a, "check of the whole folder")),
        Call("all", |a| {
            a.source = Source::All;
            start(a);
        }),
        Wait(120),
        Call("still", |a| {
            time(a, "all photos, standing still");
            start(a);
        }),
        Scroll(200),
        Call("scrolled", |a| {
            time(a, "all photos, scrolling");
            let t = Instant::now();
            a.reload().unwrap();
            let t = t.elapsed().as_secs_f32() * 1e3;
            a.shots
                .log
                .push(format!("load the library again: {t:.0} ms"));
            let p = a
                .projects
                .iter()
                .find(|e| e.tree.len() > 1)
                .unwrap()
                .clone();
            let q = a
                .projects
                .iter()
                .find(|e| e.look.name != p.look.name && e.tree.len() > 1)
                .unwrap()
                .clone();
            a.source = Source::Folder(p.look.name.clone(), p.tree[1].path.clone());
            a.sel = a.list().into_iter().take(500).collect();
            let to = crate::folders::Place {
                folder: q.tree[0].path.clone(),
                trip: q.look.name.clone(),
                name: "there".into(),
                mark: String::new(),
            };
            let ids = a.targets();
            a.shots.log.push(format!("sends {}", ids.len()));
            start(a);
            a.send(ids, to, false);
        }),
        Settle,
        Call("moved", |a| {
            time(a, "move 500 photos, with 0.1 s of waiting");
            start(a);
            a.undo(false);
        }),
        Settle,
        Call("back", |a| time(a, "undo that")),
        Shot("big"),
        Quit,
    ]
}
/// Heal, zoom with the wheel, and the size of the brush (PHOTO_HEAL).
fn heal() -> Vec<Do> {
    use crate::heal::HealMode;
    use Do::*;
    use photo_core::params::SpotKind;
    /// The point of the photo that is at this place of the screen.
    fn point(a: &mut App, at: Pos2, what: &str) {
        let k = a.panes[0].key.as_ref().unwrap().area;
        // The part that shows fills the stage in the directions in which the photo is larger than it.
        let r = a
            .ctx
            .data(|d| d.get_temp::<Rect>(Id::unique("seen")))
            .unwrap();
        let u = (at - r.min) / r.size();
        let (x, y) = (k[0] + u.x * k[2], k[1] + u.y * k[3]);
        let t = format!(
            "{what}: {:?}, the photo at the mouse {x:.4} {y:.4}",
            a.ui.zoom
        );
        a.shots.log.push(t);
    }
    fn spots(a: &mut App, what: &str) {
        let e = a.edit();
        let o = e
            .spots
            .last()
            .map(|p| [p.from[0] - p.at[0], p.from[1] - p.at[1]]);
        let r = e.removals.last().map(|r| (r.dabs.len(), r.ai, r.source));
        let t = format!(
            "{what}: {} spots, source {o:.3?}, removals {} {r:.3?}, brush {:.2}",
            e.spots.len(),
            e.removals.len(),
            a.ui.heal_size
        );
        a.shots.log.push(t);
    }
    let (low, high) = (at(760.0, 560.0), at(560.0, 230.0));
    let no = Modifiers::NONE;
    vec![
        Call("import", |a| {
            let s = PathBuf::from(std::env::var_os("PHOTO_SAMPLES").unwrap());
            let all = vec![("Japan".into(), only_raw(photo_catalog::scan(&s)))];
            a.work.import(all, photo_catalog::Placement::InPlace);
        }),
        Settle,
        Call("open", |a| {
            let l = a.list();
            a.open(l[l.len() - 2]);
        }),
        Sharp,
        Settle,
        Turn(low, 3.0, no),
        Call("z", |a| point(a, at(760.0, 560.0), "zoomed in low")),
        Turn(low, 3.0, no),
        Call("z", |a| point(a, at(760.0, 560.0), "again")),
        Hover(high),
        Wait(3),
        Call("z", |a| point(a, at(560.0, 230.0), "the mouse goes up")),
        Turn(high, 3.0, no),
        Call("z", |a| point(a, at(560.0, 230.0), "zoomed in there")),
        Turn(high, -4.0, no),
        Call("z", |a| point(a, at(560.0, 230.0), "zoomed out there")),
        Shot("a-zoom"),
        Call("heal", |a| {
            a.ui.zoom = Zoom::Fit;
            a.tool(Tool::Heal);
            a.ui.heal = HealMode::Spot(SpotKind::Heal);
            spots(a, "start");
        }),
        Settle,
        Turn(low, 2.0, Modifiers::CTRL),
        Call("s", |a| spots(a, "Ctrl and wheel up")),
        Turn(low, -4.0, Modifiers::SHIFT),
        Call("s", |a| {
            spots(a, "Shift and wheel down");
            let t = format!("zoom is still {:?}", a.ui.zoom);
            a.shots.log.push(t);
        }),
        Hold(at(560.0, 520.0), at(780.0, 470.0)),
        Shot("b-painting"),
        Release(at(780.0, 470.0)),
        Settle,
        Call("s", |a| spots(a, "painted")),
        Shot("c-healed"),
        Hold(at(665.0, 516.0), at(700.0, 640.0)),
        Release(at(700.0, 640.0)),
        Settle,
        Call("s", |a| spots(a, "source dragged 35 right and 124 down")),
        Shot("c1-dragged"),
        // Along the edge of the hill, as over a cable against the sky. Then the source moves with the mouse.
        Hold(at(600.0, 385.0), at(700.0, 240.0)),
        Release(at(700.0, 240.0)),
        Settle,
        Call("s", |a| {
            spots(a, "along the edge");
            let e = a.edit();
            let id = e.spots.last().unwrap().stroke;
            let own: Vec<_> = e.spots.iter().filter(|p| p.stroke == id).collect();
            let t = format!(
                "middle {:.3?} from {:.3?}",
                own[own.len() / 2].at,
                own[own.len() / 2].from
            );
            a.shots.log.push(t);
        }),
        Hover(at(300.0, 700.0)),
        Wait(5),
        Shot("c2-edge"),
        Call("other", |a| {
            let id = a.edit().spots.last().unwrap().stroke;
            let mut e = a.edit();
            for p in e.spots.iter_mut().filter(|p| p.stroke == id) {
                p.from = [p.at[0] + 0.15, p.at[1] + 0.25];
            }
            a.set(e, "Move source");
        }),
        Settle,
        Shot("c3-other"),
        Call("next", |a| {
            a.ui.heal = HealMode::Remove;
            a.ui.heal_ai = false;
        }),
        Hold(at(900.0, 300.0), at(960.0, 380.0)),
        Release(at(960.0, 380.0)),
        Settle,
        Call("s", |a| spots(a, "removed")),
        Shot("d-removed"),
        Call("source", |a| {
            let mut e = a.edit();
            let r = e.removals.last_mut().unwrap();
            let c = r.dabs[r.dabs.len() / 2];
            r.source = Some([c[0] - 0.12, c[1]]);
            a.set(e, "Object 1 source");
        }),
        Settle,
        Shot("e-source"),
        Call("ai", |a| {
            let mut e = a.edit();
            e.removals.last_mut().unwrap().ai = true;
            a.ui.heal_ai = true;
            a.set(e, "AI");
        }),
        Settle,
        Shot("f-ai"),
        Call("detail", |a| {
            a.tool(Tool::Adjust);
            a.ui.open = [Section::Detail].into();
        }),
        Wait(20),
        Shot("g-detail"),
        Quit,
    ]
}
fn size_note(a: &mut App) {
    if let Some(Dialog::Export { set, .. }) = &a.dialog {
        let t = format!("size limit {:?}", set.limit);
        a.shots.log.push(t);
    }
}
/// The photos folder: the tree, dragging photos to folders, undo and the dialogs. PHOTO_HOME is the folder.
fn home() -> Vec<Do> {
    use Do::*;
    fn note(a: &mut App, what: &str) {
        let root = a.home().unwrap_or_default();
        let mut t = format!("{what}: selected {}", a.sel.len());
        for e in a
            .projects
            .iter()
            .filter(|e| e.look.name.contains("Japan") || e.look.name.contains("Spain"))
        {
            t += &format!("; {} {}", e.look.name, e.count);
            for n in &e.tree {
                let on_disk = photo_catalog::scan(&n.path).len();
                t += &format!(", {} {}/{on_disk}", n.name, n.count);
            }
        }
        let missing = a.photos.iter().filter(|p| !p.path.is_file()).count();
        t += &format!(
            "; files gone {missing}, all {}",
            photo_catalog::scan(&root).len()
        );
        a.shots.log.push(t);
    }
    vec![
        Call("welcome", |_| {}),
        Wait(10),
        Shot("a-welcome"),
        Call("first add", |a| Dialog::add(a)),
        Wait(40),
        Shot("a2-add-first"),
        Call("ask", |a| {
            a.dialog = None;
            a.ask_home();
            if let Some(Dialog::Home(f)) = &mut a.dialog {
                let d = std::env::var_os("PHOTO_HOME").unwrap();
                let ctx = a.ctx.clone();
                f.look(PathBuf::from(d).components().collect(), &ctx);
            }
        }),
        Wait(30),
        Shot("b-choose"),
        Call("use", |a| {
            let d: PathBuf = std::env::var_os("PHOTO_HOME").map(PathBuf::from).unwrap();
            a.cat.set_home(&d).unwrap();
            a.dialog = None;
            a.widths[0] = 250.0;
            a.set_view(View::Days);
            a.set_project_order(ProjectOrder::Newest);
            a.follow_now();
        }),
        Wait(30),
        Settle,
        Call("raw", |a| {
            let f = a.home().unwrap().join("26-10 - Japan").join("raw");
            a.source = Source::Folder("26-10 - Japan".into(), f);
            note(a, "start");
            let v: Vec<_> = a
                .list()
                .iter()
                .map(|i| a.photo(*i).unwrap().taken.clone())
                .collect();
            let t = format!(
                "in order of date: {}, {} to {}",
                v.is_sorted(),
                v[0],
                v[v.len() - 1]
            );
            a.shots.log.push(t);
        }),
        Settle,
        Shot("c-tree"),
        Call("rate", |a| {
            a.sel = a.list().into_iter().take(3).collect();
            a.rate(4);
        }),
        Wait(10),
        // Three selected photos to "people", in the same project.
        Hold(at(330.0, 170.0), at(120.0, 433.0)),
        Shot("d-dragging"),
        Release(at(120.0, 433.0)),
        Settle,
        Call("moved", |a| note(a, "moved 3 to people")),
        Shot("e-moved"),
        Call("undo", |a| a.undo(false)),
        Settle,
        Call("undone", |a| note(a, "undone")),
        Call("redo", |a| a.undo(true)),
        Settle,
        Call("redone", |a| note(a, "redone")),
        Call("undo", |a| a.undo(false)),
        Settle,
        // One photo that is not selected: a frame that becomes a drag in the left panel.
        Call("none", |a| a.sel.clear()),
        Wait(3),
        Hold(at(440.0, 420.0), at(1000.0, 600.0)),
        Shot("f-frame"),
        Release(at(1000.0, 600.0)),
        Wait(3),
        Call("framed", |a| note(a, "after a frame")),
        Call("none", |a| a.sel.clear()),
        Hold(at(440.0, 400.0), at(120.0, 654.0)),
        Wait(60),
        Shot("g-spring"),
        Release(at(120.0, 654.0)),
        Settle,
        Call("one", |a| note(a, "one photo to the project below")),
        Shot("h-one"),
        Call("undo", |a| a.undo(false)),
        Settle,
        Call("send", |a| {
            a.sel = a.list().into_iter().take(5).collect();
            let ids = a.targets();
            a.ask_send(ids, true);
        }),
        Wait(40),
        Shot("i-send"),
        Call("copy", |a| {
            a.dialog = None;
            let d = a.home().unwrap().join("26-08 - Spain").join("EDITS");
            let to = crate::folders::Place {
                folder: d,
                trip: "26-08 - Spain".into(),
                name: "EDITS".into(),
                mark: String::new(),
            };
            let ids = a.targets();
            a.send(ids, to, true);
        }),
        Settle,
        Call("copied", |a| note(a, "copied 5 to Spain, EDITS")),
        Call("folder", |a| {
            let d = a.home().unwrap().join("26-10 - Japan");
            a.folder_act(Some(crate::folders::FolderAct::New(d)));
        }),
        Wait(10),
        Shot("j-new-folder"),
        Call("rename", |a| {
            a.dialog = None;
            let d = a.home().unwrap().join("26-10 - Japan");
            a.cat.create_folder(&d, "For Mum").unwrap();
            a.rename_folder(&d.join("raw"), "RAW files").unwrap();
            let mut p = a.project("26-10 - Japan").unwrap().look.clone();
            p.name = "26-10 - Japan and Korea".into();
            assert!(a.change_project("26-10 - Japan", p));
            a.follow_now();
        }),
        Wait(10),
        Settle,
        Call("renamed", |a| note(a, "renamed folder and project")),
        Shot("k-renamed"),
        Call("empty", |a| {
            let d = a.home().unwrap().join("26-10 - Japan and Korea");
            a.source = Source::Folder("26-10 - Japan and Korea".into(), d.join("For Mum"));
            a.widths[0] = 210.0;
            a.sel.clear();
        }),
        Wait(12),
        Shot("l-empty-narrow"),
        Call("light", |a| {
            a.ctx.set_theme(Theme::Light);
            a.source = Source::Project("21-12 - Barcelona".into());
            a.widths[0] = 280.0;
            let d = a
                .home()
                .unwrap()
                .join("21-12 - Barcelona")
                .join("RAW Photos");
            a.unfolded.insert(d);
        }),
        Settle,
        Shot("m-light"),
        Call("menu", |a| a.source = Source::All),
        Wait(3),
        Click(at(247.0, 257.0)),
        Wait(10),
        Shot("n-menu"),
        Key(egui::Key::Escape, Modifiers::NONE),
        Call("files", |a| {
            a.dialog = Some(Dialog::Settings);
            a.settings.page = crate::settings::Page::Files;
        }),
        Wait(40),
        Shot("o-settings"),
        Call("add", |a| {
            a.dialog = None;
            a.source = Source::Project("22-07 - Istanbul".into());
            Dialog::add(a);
        }),
        Wait(40),
        Shot("p-add"),
        Call("right", |a| {
            a.dialog = None;
            a.ctx.set_theme(Theme::Dark);
        }),
        Wait(10),
        Right(at(120.0, 385.0)),
        Wait(30),
        Shot("q-project-menu"),
        Key(egui::Key::Escape, Modifiers::NONE),
        Call("new project", |a| {
            let ok = a.new_project(photo_catalog::Project {
                name: "27-01 - Norway".into(),
                ..Default::default()
            });
            let v = photo_catalog::walk(&a.home().unwrap().join("27-01 - Norway")).1;
            a.shots.log.push(format!("new project {ok}: {v:?}"));
            a.add_basics("22-07 - Istanbul");
            let f = a
                .home()
                .unwrap()
                .join("26-10 - Japan and Korea")
                .join("people");
            a.cat.set_folder_mark(&f, "person").unwrap();
            a.source = Source::Project("26-10 - Japan and Korea".into());
            let d = a.home().unwrap().join("26-08-29 - Aldgate");
            a.unfolded.insert(d.join("edits"));
            a.reload().unwrap();
        }),
        Wait(10),
        Settle,
        Hover(at(120.0, 340.0)),
        Wait(40),
        Shot("r-roles"),
        Hover(at(33.0, 387.0)),
        Wait(15),
        Shot("r2-arrow"),
        Call("in raw", |a| {
            let f = a
                .home()
                .unwrap()
                .join("26-10 - Japan and Korea")
                .join("RAW files");
            a.source = Source::Folder("26-10 - Japan and Korea".into(), f);
        }),
        Hover(at(120.0, 500.0)),
        Wait(15),
        Shot("r3-chosen"),
        Call("project", |a| {
            a.source = Source::Project("26-10 - Japan and Korea".into())
        }),
        Call("edit folder", |a| {
            let f = a
                .home()
                .unwrap()
                .join("26-10 - Japan and Korea")
                .join("people");
            a.folder_act(Some(crate::folders::FolderAct::Rename(f)));
        }),
        Wait(40),
        Shot("s-edit-folder"),
        Call("ask project", |a| {
            a.dialog = None;
            a.ask_new_project();
            if let Some(Dialog::Project { new, .. }) = &mut a.dialog {
                new.name = "24-10 Jordan".into();
            }
        }),
        Wait(40),
        Shot("t-new-project"),
        Call("export", |a| {
            a.dialog = None;
            a.sel = a.list().into_iter().take(2).collect();
            Dialog::export(a);
        }),
        Wait(40),
        Shot("u-export"),
        Call("by size", |a| {
            if let Some(Dialog::Export { set, .. }) = &mut a.dialog {
                set.limit = Some(8.0);
            }
        }),
        Wait(10),
        Shot("v-export-size"),
        Slide("Megabytes", 0.50),
        Call("size", size_note),
        Slide("Megabytes", 0.265),
        Call("size", size_note),
        Shot("v2-snapped"),
        Slide("Megabytes", 0.30),
        Call("size", size_note),
        // Photos from three projects. One of them has no folder for finished photos.
        Call("many", |a| {
            a.dialog = None;
            a.source = Source::All;
            let want = [
                "26-08 - Spain",
                "Framed",
                "26-10 - Japan and Korea",
                "24-05 Africa",
                "25-07 - Italy",
            ];
            let first = |t: &str| a.photos.iter().find(|p| p.trip == t).map(|p| p.id);
            a.sel = want.into_iter().filter_map(first).collect();
            Dialog::export(a);
        }),
        Wait(40),
        Shot("w-many"),
        Call("one new", |a| {
            a.dialog = None;
            let f = a
                .photos
                .iter()
                .find(|p| p.trip == "24-05 Africa")
                .unwrap()
                .id;
            let s = a
                .photos
                .iter()
                .find(|p| p.trip == "26-08 - Spain")
                .unwrap()
                .id;
            a.sel = [f, s].into();
            Dialog::export(a);
        }),
        Wait(40),
        Shot("w2-new-folder"),
        Call("go", |a| {
            a.dialog = None;
            a.cat.set_setting("export.format", "JPEG").unwrap();
            a.export_again();
        }),
        Wait(5),
        Settle,
        Shot("w3-exported"),
        Call("exported", |a| {
            note(a, "exported");
            let v = photo_catalog::scan(&a.home().unwrap());
            let v: Vec<_> = v
                .iter()
                .filter(|p| {
                    p.to_string_lossy().contains("20")
                        && p.components()
                            .any(|c| c.as_os_str().eq_ignore_ascii_case("edits"))
                })
                .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("20"))
                .map(|p| p.display().to_string())
                .collect();
            a.shots
                .log
                .push(format!("new files: {v:?}, dialog {}", a.dialog.is_some()));
        }),
        Call("somewhere", |a| {
            Dialog::export(a);
            if let Some(Dialog::Export { elsewhere, .. }) = &mut a.dialog {
                *elsewhere = true;
            }
        }),
        Wait(40),
        Shot("w4-elsewhere"),
        Call("cards", |a| {
            a.dialog = None;
            a.sel.clear();
            a.set_view(View::Folders);
        }),
        Wait(30),
        Shot("x-cards"),
        Call("days", |a| {
            a.set_view(View::Days);
            a.source = Source::Project("26-10 - Japan and Korea".into());
            a.sel = a.list().into_iter().take(2).collect();
        }),
        Call("sides", |a| {
            a.dialog = None;
            a.shots.log.push(format!("sides, start {:?}", a.mode));
        }),
        Side(true),
        Settle,
        Call("on", |a| {
            let t = format!(
                "after forward {:?} {:?}",
                a.mode,
                a.cur == a.sel.first().copied()
            );
            a.shots.log.push(t);
        }),
        Side(false),
        Wait(3),
        Call("back", |a| {
            a.shots.log.push(format!("after back {:?}", a.mode))
        }),
        Call("import", |a| {
            a.dialog = None;
            a.sel.clear();
            let s = PathBuf::from(std::env::var_os("PHOTO_HOME").unwrap()).join("../card");
            let sets = vec![
                ("28-01 - Alps".to_string(), vec![s.join("x1.jpg")]),
                ("26-08 - Spain".to_string(), vec![s.join("x2.jpg")]),
            ];
            let root = a.projects_root();
            a.work.import(sets, photo_catalog::Placement::CopyTo(root));
        }),
        Wait(10),
        Settle,
        Call("imported", |a| {
            note(a, "imported");
            let v = a.photos.iter().filter(|p| p.name().starts_with('x'));
            let v: Vec<_> = v
                .map(|p| format!("{} in {}", p.path.display(), p.trip))
                .collect();
            a.shots.log.push(v.join("; "));
        }),
        Quit,
    ]
}
/// The left panel and scrolling, with a copy of a real library.
fn lists() -> Vec<Do> {
    use Do::*;
    fn top(a: &mut App, what: &str) {
        let (g, s) = (a.gliding.is_some(), a.sel.len());
        let first = a.shots.first;
        a.shots
            .log
            .push(format!("{what}: top {first:.0}, gliding {g}, selected {s}"));
    }
    vec![
        Call("open", |a| {
            a.set_view(View::Days);
            a.widths[0] = 250.0;
            a.source = Source::Project("Framed".into());
        }),
        Settle,
        Wait(20),
        Shot("a-wide"),
        Call("narrow", |a| a.widths[0] = 210.0),
        Wait(20),
        Shot("b-narrow"),
        Call("all", |a| a.source = Source::All),
        Wait(20),
        Call("start", |a| top(a, "start")),
        Middle(at(900.0, 300.0), at(900.0, 520.0), 60),
        Call("held", |a| top(a, "after holding for 60 frames")),
        Wait(5),
        Call("still", |a| top(a, "after letting go")),
        // A click of the middle button, and then only the mouse moves.
        Middle(at(900.0, 500.0), at(900.0, 500.0), 1),
        Hover(at(900.0, 380.0)),
        Wait(20),
        Call("free", |a| top(a, "after a click and a move up")),
        Shot("c-gliding"),
        Click(at(900.0, 380.0)),
        Wait(5),
        Call("end", |a| top(a, "after a click to stop")),
        Click(at(900.0, 380.0)),
        Wait(3),
        Call("select", |a| top(a, "after the next click")),
        Call("fold", |a| {
            a.source = Source::Project("Framed".into());
            a.folded.insert("Framed".into());
        }),
        Wait(20),
        Shot("d-folded"),
        // A frame around the first photos, then the right-click menu on one of them.
        Drag(at(700.0, 330.0), at(290.0, 200.0)),
        Wait(5),
        Call("framed", |a| top(a, "after drawing a frame")),
        Right(at(400.0, 230.0)),
        Wait(60),
        Shot("e-menu"),
        Click(at(440.0, 262.0)),
        Wait(5),
        // The menu of the project, and the list of labels.
        Click(at(1467.0, 80.0)),
        Wait(60),
        Shot("g-project-menu"),
        Key(egui::Key::Escape, Modifiers::NONE),
        Wait(10),
        Call("frame again", |a| {
            let l = a.list();
            a.sel = l[..2].iter().copied().collect();
        }),
        Wait(10),
        Call("picked", |a| {
            let n = a.photos.iter().filter(|p| p.flag > 0).count();
            top(a, &format!("{n} picks after the menu"));
        }),
        Shot("f-picked"),
        Key(egui::Key::A, Modifiers::NONE),
        Wait(5),
        Call("unpicked", |a| {
            let n = a.photos.iter().filter(|p| p.flag > 0).count();
            top(a, &format!("{n} picks after A"));
        }),
        Key(egui::Key::A, Modifiers::NONE),
        Wait(5),
        Call("again", |a| {
            let n = a.photos.iter().filter(|p| p.flag > 0).count();
            top(a, &format!("{n} picks after A again"));
        }),
        Quit,
    ]
}
/// AI noise reduction and the page with the models. The samples hold one noisy RAW file.
fn noise() -> Vec<Do> {
    use Do::*;
    fn say(a: &mut App, what: &str) {
        let n = a.images.iter().map(|x| (x.1, x.3 != 0)).collect::<Vec<_>>();
        let t = a.opened.elapsed().as_millis();
        a.shots.log.push(format!("{what}: {t} ms, loaded {n:?}"));
    }
    vec![
        Call("import", |a| {
            let s = PathBuf::from(std::env::var_os("PHOTO_SAMPLES").unwrap());
            let all = vec![("Noise".into(), only_raw(photo_catalog::scan(&s)))];
            a.work.import(all, photo_catalog::Placement::InPlace);
        }),
        Settle,
        Call("open", |a| a.open(a.list()[0])),
        Settle,
        Sharp,
        Call("zoom", |a| {
            a.ui.zoom = Zoom::Times(2.0);
            a.ui.centre = [0.75, 0.88];
            a.toast = None;
            a.ui.closed
                .extend(["Basic", "Profile", "Colour mixer", "Colour grading"]);
            a.ui.open = [Section::Detail].into();
        }),
        Settle,
        Wait(30),
        Shot("a-noisy"),
        Call("reduce", |a| {
            a.opened = Instant::now();
            let e = a.edit().with(Param::AiNoise, 80.0);
            a.set(e, "AI noise 80");
        }),
        Wait(3),
        Shot("b-working"),
        Settle,
        Call("done", |a| say(a, "clean")),
        Wait(30),
        Settle,
        Shot("c-clean"),
        Call("strength", |a| {
            a.opened = Instant::now();
            let e = a.edit().with(Param::AiNoise, 40.0);
            a.set(e, "AI noise 40");
        }),
        Wait(3),
        Settle,
        Call("done", |a| say(a, "another strength")),
        Call("models", |a| a.open_models()),
        Wait(40),
        Shot("d-models"),
        // Adds real downloads, if there are any to test with.
        Call("add", |a| {
            let Some(d) = std::env::var_os("PHOTO_DOWNLOADS") else {
                return;
            };
            let all = std::fs::read_dir(d).unwrap().flatten();
            let all: Vec<PathBuf> = all.map(|f| f.path()).collect();
            for f in all {
                a.add_models(&[f]);
                let t = a.toast.as_ref().map(|t| t.0.clone());
                a.shots.log.push(format!("{t:?}"));
            }
            a.opened = Instant::now();
        }),
        Wait(5),
        Settle,
        Sharp,
        Wait(20),
        Settle,
        Call("after", |a| say(a, "after adding")),
        Shot("e-added"),
        Quit,
    ]
}
/// The main screens on any system, with drawn photos. The checks on GitHub use it.
fn tour() -> Vec<Do> {
    use Do::*;
    vec![
        Call("import", |a| {
            let s = PathBuf::from(std::env::var_os("PHOTO_SAMPLES").unwrap());
            std::fs::create_dir_all(&s).unwrap();
            for n in 0..11 {
                landscape(n)
                    .save(s.join(format!("Hills {:02}.jpg", n + 1)))
                    .unwrap();
            }
            let all = vec![("Hills".into(), photo_catalog::scan(&s))];
            a.work.import(all, photo_catalog::Placement::InPlace);
        }),
        Settle,
        Wait(40),
        Call("quiet", |a| a.toast = None),
        Wait(3),
        Shot("1-library"),
        Call("open", |a| a.open(a.list()[0])),
        Settle,
        Sharp,
        Call("edit", |a| {
            let e = a
                .edit()
                .with(Param::Exposure, 0.35)
                .with(Param::Contrast, 20.0);
            a.set(e, "Exposure +0.35");
        }),
        Settle,
        Wait(150),
        Shot("2-edit"),
        Call("tool", |a| {
            let e = a.edit().with(Param::Angle, 2.0);
            a.set(e, "Angle +2.0");
            a.tool(Tool::Crop);
        }),
        Settle,
        Wait(30),
        Shot("3-crop"),
        Call("mask", |a| {
            use photo_core::params::MaskShape;
            a.tool(Tool::Mask);
            let (a1, b1) = ([0.5, 0.05], [0.5, 0.5]);
            a.add_mask(MaskShape::Linear { a: a1, b: b1 }, Some("Sky"));
            let (centre, radius) = ([0.25, 0.42], [0.16, 0.22]);
            a.add_mask(MaskShape::Radial { centre, radius }, Some("Sun"));
        }),
        Settle,
        Wait(60),
        Shot("6-mask"),
        Call("keys", |a| {
            a.tool(Tool::Adjust);
            a.dialog = Some(Dialog::Keys);
        }),
        Wait(30),
        Shot("4-keys"),
        Call("add", |a| {
            a.dialog = None;
            a.library();
            Dialog::add(a);
        }),
        Wait(60),
        Shot("5-add"),
        Call("models", |a| a.open_models()),
        Wait(40),
        Shot("8-models"),
        Call("light", |a| {
            a.dialog = None;
            a.ctx.set_theme(Theme::Light);
        }),
        Wait(40),
        Shot("7-light"),
        Quit,
    ]
}
/// When the program started.
pub static BORN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
fn log(a: &mut App, t: String) {
    a.shots.log.push(t);
}
/// Time since the last mark.
fn lap(a: &mut App, what: &str) {
    let now = Instant::now();
    let d = now - a.shots.mark.replace(now).unwrap_or(now);
    log(a, format!("{what}: {:.0} ms", d.as_secs_f64() * 1e3));
}
/// Stands still, so that a program outside can read the memory use.
fn hold(a: &mut App, what: &str) {
    let f = std::env::var_os("PHOTO_SHOTS").unwrap();
    let _ = std::fs::write(PathBuf::from(f).join("phase.txt"), what);
    let mut t = format!("  {what}: images");
    for l in [Level::Full, Level::Half, Level::Fit, Level::Small] {
        t += &format!(" {l:?} {}", a.images.iter().filter(|x| x.1 == l).count());
    }
    t += &format!(", thumbs {}, histories {}", a.thumbs.len(), a.hist.len());
    t += &format!(", noise: {}", photo_ai::state());
    if let Some(r) = a.r.device.generate_allocator_report() {
        let mb = |b: u64| b / 1_000_000;
        t += &format!(
            ", used {} of {} MB:",
            mb(r.total_allocated_bytes),
            mb(r.total_reserved_bytes)
        );
        let mut by: std::collections::BTreeMap<&str, (u64, usize)> = Default::default();
        for x in &r.allocations {
            let e = by.entry(&x.name).or_default();
            *e = (e.0 + x.size, e.1 + 1);
        }
        let mut by: Vec<_> = by.into_iter().collect();
        by.sort_by_key(|x| std::cmp::Reverse(x.1.0));
        let gui: u64 = r
            .allocations
            .iter()
            .filter(|x| x.name.starts_with("egui"))
            .map(|x| x.size)
            .sum();
        let mut each: Vec<u64> = r
            .allocations
            .iter()
            .filter(|x| x.name.starts_with("egui"))
            .map(|x| x.size / 1000)
            .collect();
        each.sort_unstable();
        t += &format!(
            " [all egui {} MB, {} of them, middle {} kB]",
            mb(gui),
            each.len(),
            each.get(each.len() / 2).unwrap_or(&0)
        );
        for (n, (b, k)) in by.into_iter().filter(|x| !x.0.starts_with("egui")).take(6) {
            t += &format!(" [{n} {k}x {} MB]", mb(b));
        }
    }
    log(a, t);
    std::thread::sleep(std::time::Duration::from_millis(2600));
    a.shots.mark = Some(Instant::now());
    a.shots.times.clear();
}
/// The slowest frames since the last hold.
fn frames(a: &mut App, what: &str) {
    let mut v = std::mem::take(&mut a.shots.times);
    v.sort_by(f32::total_cmp);
    if let Some(top) = v.last().copied() {
        let at = |k: f32| v[((v.len() - 1) as f32 * k) as usize] * 1e3;
        let (n, mid, slow, top) = (v.len(), at(0.5), at(0.95), top * 1e3);
        log(
            a,
            format!(
                "{what}: {n} frames, middle {mid:.2} ms, slow {slow:.2} ms, slowest {top:.1} ms"
            ),
        );
    }
}
/// Many photos one after the other, and edits on many photos (PHOTO_BENCH3).
fn bench_many() -> Vec<Do> {
    use Do::*;
    fn large(a: &mut App) {
        if std::env::var_os("PHOTO_MAX").is_some() {
            a.ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
    }
    fn go(a: &mut App, d: isize) {
        a.shots.mark = Some(Instant::now());
        a.step(d);
    }
    fn first(a: &mut App, trip: &str) {
        a.view = View::Days;
        a.source = Source::Project(trip.into());
        // Only photos that are on this PC, so that the test downloads nothing.
        let l = a.list();
        let id = l
            .into_iter()
            .find(|i| a.photo(*i).is_some_and(|p| photo_decode::is_raw(&p.path)));
        a.open(id.unwrap());
    }
    let mut v = vec![
        Call("large", large),
        Wait(20),
        Settle,
        Call("start", |a| {
            hold(a, "library");
            first(a, "26-10 - Japan");
        }),
        Sharp,
        Settle,
        Call("one", |a| {
            hold(a, "edit, 1 photo");
            go(a, 1);
        }),
    ];
    for n in [20, 60] {
        for _ in 0..if n == 20 { 19 } else { 40 } {
            v.push(Sharp);
            v.push(Call("next", |a| {
                lap(a, "next photo, quickly");
                // Each photo gets an edit of its own.
                let e = a
                    .edit()
                    .with(Param::Exposure, 0.3)
                    .with(Param::Clarity, 15.0);
                a.set(e, "Test");
                go(a, 1);
            }));
        }
        v.push(Sharp);
        v.push(Settle);
        v.push(Call(
            "hold",
            if n == 20 {
                |a| {
                    hold(a, "edit, 20 photos");
                    go(a, 1);
                }
            } else {
                |a| {
                    hold(a, "edit, 60 photos");
                    go(a, -1);
                }
            },
        ));
    }
    for _ in 0..7 {
        v.push(Sharp);
        v.push(Wait(12));
        v.push(Call("back", |a| {
            a.shots.mark = Some(Instant::now());
            a.step(-1);
        }));
        v.push(Sharp);
        v.push(Call("was", |a| lap(a, "back to a photo from before")));
    }
    for _ in 0..12 {
        v.push(Call("turn", |a| {
            go(a, if a.frame % 2 == 0 { 3 } else { -3 })
        }));
        v.push(Sharp);
        v.push(Call("was", |a| lap(a, "between photos, three apart")));
    }
    v.extend([Settle, Call("framed", |a| first(a, "Framed")), Sharp]);
    for _ in 0..20 {
        v.push(Call("next", |a| go(a, 1)));
        v.push(Sharp);
        v.push(Call("was", |a| lap(a, "next photo with many edits")));
    }
    v.extend([
        Settle,
        Call("hold", |a| {
            hold(a, "edit, 80 photos");
            a.library();
            a.source = Source::Project("26-10 - Japan".into());
        }),
        Settle,
        Call("preset", |a| {
            hold(a, "library, after 80 photos");
            let ids = a.list();
            let e = a
                .edit_of(ids[0])
                .with(Param::Contrast, 20.0)
                .with(Param::Vibrance, 15.0);
            a.shots.times.clear();
            a.shots.mark = Some(Instant::now());
            a.preset(&ids, "Test", &e);
            lap(a, &format!("a preset on {} photos", ids.len()));
        }),
        Settle,
        Call("shown", |a| {
            lap(a, "until the pictures on screen are new");
            hold(a, "after the preset");
        }),
        Scroll(300),
        Settle,
        Call("scrolled", |a| {
            lap(a, "scroll through all of them");
            hold(a, "after scrolling");
            a.shots.mark = Some(Instant::now());
            a.undo(false);
            lap(a, "undo the preset");
        }),
        Settle,
        Call("end", |a| hold(a, "at the end")),
        Quit,
    ]);
    v
}
/// The same for the tools, AI, export and Settings (PHOTO_BENCH2).
fn bench_tools() -> Vec<Do> {
    use Do::*;
    use photo_core::params::{MaskShape, Removal};
    fn start(a: &mut App) {
        a.shots.mark = Some(Instant::now());
        a.shots.times.clear();
    }
    fn run(a: &mut App) {
        start(a);
        a.shots.frames = Some((a.frame, Instant::now()));
    }
    fn timed(a: &mut App, what: &str, f: impl FnOnce(&mut App)) {
        let t = Instant::now();
        f(a);
        log(
            a,
            format!("{what}: {:.1} ms", t.elapsed().as_secs_f64() * 1e3),
        );
    }
    fn page(a: &mut App, p: crate::settings::Page) {
        a.settings.page = p;
        a.dialog = Some(Dialog::Settings);
        start(a);
    }
    use crate::settings::Page;
    vec![
        Settle,
        Call("library", |a| {
            a.view = View::Days;
            a.source = Source::All;
            timed(a, "make the list of all photos", |a| drop(a.list()));
            timed(a, "arrange the projects", |a| a.arrange().unwrap());
            a.source = Source::Project("Framed".into());
            a.sel = a.list().into_iter().collect();
            start(a);
        }),
        Wait(100),
        Call("project", |a| {
            frames(a, "library, a project with 35 chosen photos");
            a.source = Source::All;
            a.sel = a.list().into_iter().collect();
            start(a);
        }),
        Wait(100),
        Call("all", |a| {
            frames(a, "library, all photos chosen");
            a.sel.clear();
            a.filter = Filter::Stars;
            start(a);
        }),
        Wait(60),
        Call("filter", |a| {
            frames(a, "library, a filter");
            a.filter = Filter::All;
            a.view = View::Folders;
            start(a);
        }),
        Wait(60),
        Call("folders", |a| {
            frames(a, "projects page");
            a.view = View::Days;
            a.source = Source::Project("Framed".into());
            let ids = a.list();
            let e = a.edit_of(ids[0]).with(Param::Exposure, 0.2);
            start(a);
            timed(a, "a preset on 35 photos", |a| {
                a.preset(&ids, "Test", &e);
            });
        }),
        Settle,
        Call("bulk", |a| {
            lap(a, "until all 35 pictures are new");
            a.undo(false);
        }),
        Settle,
        Call("open", |a| {
            let id = a.photos.iter().find(|p| p.name() == "IMG_2039").unwrap().id;
            a.open(id);
        }),
        Sharp,
        Settle,
        Wait(20),
        Call("adjust", |a| {
            a.ui.open = Section::ALL.into_iter().collect();
            start(a);
        }),
        Wait(100),
        Call("panels", |a| {
            frames(a, "edit, all sections open, standing still");
            a.ui.open = [Section::Light].into();
            a.tool(Tool::Crop);
            start(a);
        }),
        Wait(100),
        Call("crop", |a| {
            frames(a, "crop");
            timed(a, "straighten", |a| a.auto_straight(true));
            a.tool(Tool::Mask);
            for (y, r) in [(0.3, 0.2), (0.5, 0.3), (0.7, 0.25)] {
                let (centre, radius) = ([0.5, y], [r, r]);
                a.add_mask(MaskShape::Radial { centre, radius }, Some("Test"));
            }
            let dabs = (0..400)
                .map(|i| [0.2 + i as f32 * 0.0015, 0.5, 0.04])
                .collect();
            a.add_mask(MaskShape::Brush { dabs }, Some("Brush"));
        }),
        Wait(10),
        Call("run", run),
        Frames,
        Call("mask", |a| {
            frames(a, "slider with 4 masks and a brush");
            a.wip = None;
            a.ui.compare = Compare::Split;
            run(a);
        }),
        Frames,
        Call("split", |a| {
            frames(a, "slider, before and after");
            a.wip = None;
            a.ui.compare = Compare::One;
            a.tool(Tool::Adjust);
            hold(a, "edit, with masks");
            let e = a.edit().with(Param::AiNoise, 80.0);
            start(a);
            a.set(e, "AI noise 80");
        }),
        Wait(2),
        Settle,
        Call("noise", |a| {
            lap(a, "AI noise reduction, first time");
            let e = a.edit().with(Param::AiNoise, 50.0);
            a.set(e, "AI noise 50");
        }),
        Wait(2),
        Settle,
        Call("strength", |a| {
            lap(a, "AI noise reduction, another strength");
            hold(a, "edit, with AI noise reduction");
            let mut e = a.edit().with(Param::AiNoise, 0.0);
            e.removals.push(Removal {
                dabs: vec![[0.3, 0.8, 0.03]],
                ..Default::default()
            });
            start(a);
            a.set(e, "Remove");
        }),
        Wait(2),
        Settle,
        Call("remove", |a| {
            lap(a, "remove an object, from the photo");
            let mut e = a.edit();
            e.removals[0].ai = true;
            a.set(e, "Remove with AI");
        }),
        Wait(2),
        Settle,
        Call("remove ai", |a| {
            lap(a, "remove an object, with AI");
            let ids: Vec<i64> = a
                .photos
                .iter()
                .filter(|p| p.trip == "Framed")
                .map(|p| p.id)
                .take(6)
                .collect();
            let set = photo_export::Settings {
                folder: PathBuf::from(std::env::var_os("PHOTO_SHOTS").unwrap()).join("out"),
                format: photo_export::Format::Jpeg,
                quality: 90,
                limit: None,
                long_edge: None,
                template: "{name}".into(),
                camera_data: true,
            };
            let items = ids
                .iter()
                .map(|i| crate::work::ExportItem {
                    path: a.photo(*i).unwrap().path.clone(),
                    edit: a.edit_of(*i),
                    stem: format!("p{i}"),
                    folder: set.folder.clone(),
                    taken: String::new(),
                })
                .collect();
            start(a);
            a.work.export(items, set);
        }),
        Settle,
        Call("export", |a| {
            lap(a, "export 6 full-size photos");
            hold(a, "after the export");
        }),
        Wait(5),
        Call("open settings", |a| page(a, Page::General)),
        Wait(80),
        Call("general", |a| {
            frames(a, "settings, general");
            page(a, Page::Themes);
        }),
        Wait(80),
        Call("themes", |a| {
            frames(a, "settings, themes");
            page(a, Page::Models);
        }),
        Wait(80),
        Call("models", |a| {
            frames(a, "settings, AI models");
            a.dialog = None;
            timed(a, "change the theme", |a| a.toggle_theme());
            start(a);
            a.library();
        }),
        Settle,
        Call("end", |a| {
            hold(a, "library, at the end");
            a.shots.times.clear();
        }),
        Quit,
    ]
}
/// Speed and memory with a copy of a real library (PHOTO_BENCH). The log gets the results.
fn bench() -> Vec<Do> {
    use Do::*;
    fn go(a: &mut App, d: isize) {
        a.shots.mark = Some(Instant::now());
        a.step(d);
    }
    let mut v = vec![
        Call("first frame", |a| {
            let t = BORN.get().map_or(0.0, |b| b.elapsed().as_secs_f64() * 1e3);
            log(a, format!("start to first frame: {t:.0} ms"));
            a.view = View::Days;
            a.source = Source::All;
        }),
        Settle,
        Call("thumbs", |a| {
            let t = BORN.get().map_or(0.0, |b| b.elapsed().as_secs_f64() * 1e3);
            let n = a.photos.len();
            log(
                a,
                format!("start to all pictures on screen, {n} photos: {t:.0} ms"),
            );
            hold(a, "library, after the start");
        }),
        Scroll(400),
        Call("scrolled", |a| frames(a, "scroll by day")),
        Settle,
        Call("jump", |a| {
            lap(a, "scroll until the pictures are there");
            a.view = View::Cascade;
            a.shots.times.clear();
        }),
        Scroll(400),
        Call("scrolled 2", |a| frames(a, "scroll cascade")),
        Settle,
        Call("hold", |a| {
            hold(a, "library, after scrolling");
            a.view = View::Days;
            let l = a.list();
            let id = l[l.len() / 2];
            a.sel = [id].into();
            a.shots.mark = Some(Instant::now());
            a.open(id);
        }),
        Sharp,
        Call("open", |a| lap(a, "open a RAW file, nothing ready")),
        Settle,
        Call("hold", |a| {
            hold(a, "edit, one photo");
            go(a, 1);
        }),
    ];
    for _ in 0..6 {
        v.push(Sharp);
        v.push(Call("next", |a| lap(a, "next photo, after a short look")));
        v.push(Settle);
        v.push(Call("go", |a| go(a, 1)));
    }
    for _ in 0..6 {
        v.push(Sharp);
        v.push(Call("next at once", |a| {
            lap(a, "next photo, at once");
            go(a, 1);
        }));
    }
    v.extend([
        Settle,
        Call("hold", |a| {
            hold(a, "edit, after 13 photos");
            let e = a
                .edit()
                .with(Param::Clarity, 20.0)
                .with(Param::Sharpen, 40.0);
            a.live(e);
            a.shots.frames = Some((a.frame, Instant::now()));
        }),
        Frames,
        Call("fps", |a| {
            frames(a, "slider, whole photo");
            a.shots.mark = Some(Instant::now());
            a.ui.zoom = Zoom::Times(1.0);
        }),
        Wait(4),
        Settle,
        Call("full", |a| {
            lap(a, "100% view ready");
            hold(a, "edit, at 100%");
            a.shots.frames = Some((a.frame, Instant::now()));
        }),
        Frames,
        Call("fps", |a| {
            frames(a, "slider at 100%");
            a.wip = None;
            a.ui.zoom = Zoom::Fit;
            a.shots.mark = Some(Instant::now());
            a.library();
        }),
        Wait(2),
        Call("back", |a| lap(a, "back to the library")),
        Settle,
        Call("hold", |a| {
            hold(a, "library, after editing");
            a.shots.times.clear();
        }),
        Wait(120),
        Call("idle", |a| {
            frames(a, "library, standing still");
            let t = Instant::now();
            let r = a.reload();
            a.check(r);
            let t = t.elapsed().as_secs_f64() * 1e3;
            log(a, format!("read the photo list again: {t:.0} ms"));
        }),
        Quit,
    ]);
    v
}
/// Speed and memory with a large library. The log gets the results.
fn stress() -> Vec<Do> {
    use Do::*;
    fn mark(a: &mut App, what: &str) {
        let now = Instant::now();
        let last = a.shots.mark.replace(now).unwrap_or(now);
        let t = format!("{what}: {:.2?}", now - last);
        a.shots.log.push(t);
    }
    fn hold(a: &mut App, what: &str) {
        mark(a, what);
        let f = std::env::var_os("PHOTO_SHOTS").unwrap();
        let _ = std::fs::write(PathBuf::from(f).join("phase.txt"), what);
        std::thread::sleep(std::time::Duration::from_millis(1500));
        a.shots.mark = Some(Instant::now());
    }
    vec![
        Call("start", |a| {
            hold(a, "empty");
            let s = PathBuf::from(std::env::var_os("PHOTO_SAMPLES").unwrap());
            let f = only_raw(photo_catalog::scan(&s));
            a.work
                .import(vec![("Many".into(), f)], photo_catalog::Placement::InPlace);
        }),
        Settle,
        Call("imported", |a| {
            let n = a.photos.len();
            hold(a, &format!("import of {n} photos"));
            let v = a.list();
            a.scroll_to = Some(v[v.len() / 2]);
        }),
        Settle,
        Call("scrolled", |a| {
            hold(a, "library after a jump to the middle");
            let v = a.list();
            let e = EditState::default()
                .with(Param::Exposure, 0.3)
                .with(Param::Clarity, 20.0);
            a.bulk(&v, &e, &[Section::Light, Section::Presence], "Bulk");
            mark(a, "bulk edit saved");
        }),
        Settle,
        Call("redrawn", |a| {
            mark(a, "visible thumbnails redrawn");
            a.undo(false);
            mark(a, "bulk undo saved");
            let v = a.list();
            a.open(v[10]);
        }),
        Settle,
        Call("opened", |a| {
            hold(a, "photo open and next one ready");
            a.ui.zoom = Zoom::Times(1.0);
        }),
        Settle,
        Call("zoomed", |a| {
            hold(a, "full size at 100%");
            a.shots.frames = Some((a.frame, Instant::now()));
        }),
        Frames,
        Quit,
    ]
}
/// Adds the scripted input to this frame.
pub fn input(a: &mut App, raw: &mut RawInput) {
    // The real mouse must not take part in a measurement.
    raw.events.retain(|e| {
        !matches!(
            e,
            Event::PointerMoved(_) | Event::PointerButton { .. } | Event::MouseWheel { .. }
        )
    });
    let now = a.shots.at;
    if let Some(Do::Slide(label, to)) = a.shots.steps.as_ref().and_then(|s| s.get(now)) {
        let (label, to) = (*label, *to);
        let bar: Option<Rect> = a.ctx.data(|d| d.get_temp(Id::unique(("slider", label))));
        let Some(b) = bar else {
            a.shots.log.push(format!("no slider {label}"));
            a.shots.at += 1;
            return;
        };
        let q = pos2(b.left() + b.width() * to, b.center().y);
        a.shots.steps.as_mut().unwrap()[now] = Do::Drag(b.center(), q);
    }
    if let Some(Do::Curve(x, y, u, v)) = a.shots.steps.as_ref().and_then(|s| s.get(now)) {
        let (x, y, u, v) = (*x, *y, *u, *v);
        let r: Rect = a
            .ctx
            .data(|d| d.get_temp(Id::unique("curve")))
            .expect("a curve");
        let to = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.bottom() - y * r.height());
        a.shots.steps.as_mut().unwrap()[now] = Do::Drag(to(x, y), to(u, v));
    }
    let Some(steps) = &a.shots.steps else { return };
    let Some(s) = steps.get(a.shots.at) else {
        return;
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let n = a.shots.sub;
    let mut next = false;
    raw.focused = true;
    match s {
        Do::Drag(p, q) => {
            raw.events
                .retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerGone));
            match n {
                0 => raw.events.push(Event::PointerMoved(*p)),
                1 => raw.events.push(button(*p, true)),
                2..=13 => raw
                    .events
                    .push(Event::PointerMoved(p.lerp(*q, (n - 1) as f32 / 12.0))),
                14 => raw.events.push(button(*q, false)),
                _ => next = true,
            }
        }
        Do::Hold(p, q) => {
            raw.events
                .retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerGone));
            match n {
                0 => raw.events.push(Event::PointerMoved(*p)),
                1 => raw.events.push(button(*p, true)),
                2..=20 => raw
                    .events
                    .push(Event::PointerMoved(p.lerp(*q, (n - 1) as f32 / 19.0))),
                21..=40 => {}
                _ => next = true,
            }
        }
        Do::Turn(p, d, m) => match n {
            0 => {
                raw.events.push(Event::ModifiersChanged(*m));
                raw.events.push(Event::PointerMoved(*p));
            }
            1..=4 => raw.events.push(Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0.0, *d / 4.0),
                modifiers: *m,
                phase: TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            }),
            40 => raw.events.push(Event::ModifiersChanged(Modifiers::NONE)),
            5..=39 | 41 => {}
            _ => next = true,
        },
        Do::Side(on) => {
            let press = |pressed| Event::PointerButton {
                pos: pos2(700.0, 500.0),
                button: if *on {
                    PointerButton::Extra2
                } else {
                    PointerButton::Extra1
                },
                pressed,
                modifiers: Modifiers::NONE,
            };
            match n {
                0 => raw.events.push(Event::PointerMoved(pos2(700.0, 500.0))),
                1 => raw.events.push(press(true)),
                2 => raw.events.push(press(false)),
                _ => next = true,
            }
        }
        Do::Release(p) => match n {
            0 => raw.events.push(button(*p, false)),
            _ => next = true,
        },
        Do::Right(p) => {
            let press = |pressed| Event::PointerButton {
                pos: *p,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            match n {
                0 => raw.events.push(Event::PointerMoved(*p)),
                1 => raw.events.push(press(true)),
                2 => raw.events.push(press(false)),
                _ => next = true,
            }
        }
        Do::Middle(p, q, stay) => {
            raw.events
                .retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerGone));
            let press = |pressed| Event::PointerButton {
                pos: if pressed { *p } else { *q },
                button: PointerButton::Middle,
                pressed,
                modifiers: Modifiers::NONE,
            };
            match n {
                0 => raw.events.push(Event::PointerMoved(*p)),
                1 => raw.events.push(press(true)),
                2 => raw.events.push(Event::PointerMoved(*q)),
                n if n < 3 + stay => {}
                n if n == 3 + stay => raw.events.push(press(false)),
                _ => next = true,
            }
        }
        Do::Click(p) => match n {
            0 => raw.events.push(Event::PointerMoved(*p)),
            // The dialog must be under the pointer before the press.
            1 if a.dialog.is_some() && a.shots.quiet < 5 => {
                a.shots.quiet += 1;
                let l = a.ctx.layer_id_at(*p);
                let at = a.ctx.input(|i| i.pointer.latest_pos());
                a.shots
                    .log
                    .push(format!("click {p:?}: pointer {at:?}, layer {l:?}"));
                return;
            }
            1 => raw.events.push(button(*p, true)),
            2 => raw.events.push(button(*p, false)),
            _ => next = true,
        },
        Do::Hover(p) => {
            raw.events.push(Event::PointerMoved(*p));
            next = n > 2;
        }
        Do::Wait(k) => next = n >= *k,
        Do::Scroll(k) => {
            a.shots.scroll = Some(n as f32 / *k as f32);
            next = n >= *k;
        }
        Do::Twice(label) => {
            let bar: Option<Rect> = a.ctx.data(|d| d.get_temp(Id::unique(("slider", *label))));
            let b = bar.expect("a slider");
            let p = pos2(b.left() + b.width() * 0.2, b.center().y);
            match n {
                0 | 1 => raw.events.push(Event::PointerMoved(p)),
                2 | 4 => raw.events.push(button(p, true)),
                3 | 5 => raw.events.push(button(p, false)),
                _ => next = true,
            }
        }
        Do::Wheel(p) => match n {
            0..=3 => raw.events.push(Event::PointerMoved(*p)),
            4..=8 => raw.events.push(Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0.0, -1.0),
                phase: TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            }),
            _ => next = true,
        },
        Do::Key(k, m) => match n {
            0 => {
                raw.events.push(Event::ModifiersChanged(*m));
                raw.events.push(Event::Key {
                    key: *k,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: *m,
                })
            }
            1 => {
                raw.events.push(Event::Key {
                    key: *k,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: *m,
                });
                raw.events.push(Event::ModifiersChanged(Modifiers::NONE))
            }
            _ => next = true,
        },
        _ => return,
    }
    if next {
        a.shots.at += 1;
        a.shots.sub = 0;
    } else {
        a.shots.sub += 1;
    }
}
pub fn run(a: &mut App, ctx: &Context) {
    let Some(dir) = std::env::var_os("PHOTO_SHOTS").map(PathBuf::from) else {
        return;
    };
    ctx.request_repaint();
    if a.shots.steps.is_none() {
        let _ = std::fs::create_dir_all(&dir);
        a.ctx.set_theme(Theme::Dark);
        a.shots.steps = Some(if std::env::var_os("PHOTO_BENCH3").is_some() {
            bench_many()
        } else if std::env::var_os("PHOTO_BENCH2").is_some() {
            bench_tools()
        } else if std::env::var_os("PHOTO_BENCH").is_some() {
            bench()
        } else if std::env::var_os("PHOTO_STRESS").is_some() {
            stress()
        } else if std::env::var_os("PHOTO_DETAILS").is_some() {
            details()
        } else if std::env::var_os("PHOTO_FLOW").is_some() {
            flow()
        } else if std::env::var_os("PHOTO_SETTINGS").is_some() {
            settings()
        } else if std::env::var_os("PHOTO_COMPARE").is_some() {
            compare()
        } else if std::env::var_os("PHOTO_LISTS").is_some() {
            lists()
        } else if std::env::var_os("PHOTO_HEAL").is_some() {
            heal()
        } else if std::env::var_os("PHOTO_HOME").is_some() {
            if std::env::var_os("PHOTO_BIG").is_some() {
                big()
            } else {
                home()
            }
        } else if std::env::var_os("PHOTO_NOISE").is_some() {
            noise()
        } else if std::env::var_os("PHOTO_TOUR").is_some() {
            tour()
        } else if std::env::var_os("PHOTO_FIRST").is_some() {
            first()
        } else {
            script()
        });
        a.shots.started = Some(Instant::now());
    }
    let busy = !a.asked.is_empty()
        || a.work.long_job.is_some()
        || a.follow.busy.is_some()
        || a.measuring.is_some()
        || a.thumbs.values().any(|t| t.asked.is_some());
    let n = a.shots.sub;
    let at = a.shots.at;
    let go = |a: &mut App| {
        a.shots.at += 1;
        a.shots.sub = 0;
    };
    match &a.shots.steps.as_ref().unwrap().get(at) {
        Some(Do::Call(name, f)) => {
            let f = *f;
            let t = format!("step: {name}");
            a.shots.log.push(t);
            go(a);
            f(a);
        }
        Some(Do::Sharp) => {
            let id = a.cur.unwrap();
            if a.sharp(id) && a.panes[0].key.is_some() && n > 1 {
                go(a);
            } else {
                a.shots.sub += 1;
            }
        }
        Some(Do::Settle) => {
            a.shots.quiet = if busy { 0 } else { a.shots.quiet + 1 };
            if a.shots.quiet > 12 || a.shots.started.unwrap().elapsed().as_secs() > 100 {
                a.shots.quiet = 0;
                go(a);
            }
        }
        Some(Do::Shot(name)) => {
            let name = *name;
            if n == 0 {
                let slot = a.shots.image.clone();
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(ScreenshotCallback::new(
                    move |i| *slot.lock().unwrap() = Some(i),
                )));
                a.shots.sub = 1;
            } else if let Some(i) = {
                let v = a.shots.image.lock().unwrap().take();
                v
            } {
                let _ = image::save_buffer(
                    dir.join(format!("{name}.png")),
                    i.as_raw(),
                    i.resolution()[0] as u32,
                    i.resolution()[1] as u32,
                    image::ColorType::Rgba8,
                );
                if let Some(t) = &a.toast {
                    let t = format!("{name}: {}", t.0);
                    a.shots.log.push(t);
                }
                go(a);
            }
        }
        Some(Do::Frames) => {
            let (from, t) = a.shots.frames.unwrap();
            let n = a.frame - from;
            let e = a.edit().with(Param::Exposure, (n % 40) as f32 * 0.05);
            a.live(e);
            if n >= 200 {
                a.wip = None;
                let t = format!(
                    "slider drag at 100%: {:.0} frames per second",
                    n as f32 / t.elapsed().as_secs_f32()
                );
                a.shots.log.push(t);
                go(a);
            }
        }
        Some(Do::Quit) => {
            let _ = std::fs::write(dir.join("log.txt"), a.shots.log.join("\n"));
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        _ => {}
    }
}
