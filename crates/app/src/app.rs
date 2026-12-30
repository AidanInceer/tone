//! App state, actions and shortcuts.
use crate::{dialogs::Dialog, theme, widgets::Act, work::*};
use anyhow::{Context as _, Result};
use eframe::{
    egui::{self, *},
    egui_wgpu,
};
use photo_catalog::{Catalog, Photo};
use photo_core::{EditState, History, Section, params::Profile};
use photo_fill::Base;
use photo_render::{GpuImage, Renderer};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Library,
    Edit,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Source {
    All,
    Picks,
    Rejected,
    Edited,
    Project(String),
    /** A folder on disk, in this project. */
    Folder(String, PathBuf),
}
impl Source {
    /// The project that this belongs to.
    pub fn trip(&self) -> Option<&String> {
        match self {
            Self::Project(t) | Self::Folder(t, _) => Some(t),
            _ => None,
        }
    }
}
/// The order of the projects.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProjectOrder {
    Own,
    Newest,
    Name,
}
/// One action in the library that can be undone.
pub enum Step {
    /// Photos that one bulk edit changed.
    Edits(Vec<i64>),
    /// Where these photos were before.
    Moved(Vec<photo_catalog::Goal>),
}
/// How the library shows photos.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Cascade,
    Days,
    Folders,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Taken,
    Name,
    Rating,
    Added,
}
impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Self::Taken => "Date taken",
            Self::Name => "Name",
            Self::Rating => "Stars",
            Self::Added => "Date added",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    All,
    Picks,
    Stars,
    Raw,
    Unedited,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Adjust,
    Crop,
    Heal,
    Mask,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Compare {
    One,
    Side,
    Top,
    Split,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Zoom {
    Fit,
    Fill,
    Times(f32),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    WhiteBalance,
    Point,
    MaskColour,
    Level,
}

/// UI choices that are not part of the edits.
pub struct Ui2 {
    pub tool: Tool,
    pub compare: Compare,
    pub before: usize,
    pub reference: Option<i64>,
    pub swap: bool,
    pub peek: bool,
    pub zoom: Zoom,
    pub centre: [f32; 2],
    pub divider: f32,
    pub clip: u32,
    pub guide: usize,
    pub guide_turn: usize,
    pub dim: bool,
    pub lock: bool,
    pub ratio: usize,
    pub custom: [f32; 2],
    pub pick: Option<Pick>,
    pub mask: usize,
    /** Selected shape in the mask. */
    pub part: usize,
    pub overlay: u32,
    /** Which colour wash of a mask shows: 0 to 2 are tones, 3 is all. */
    pub wash: usize,
    /** Trays that are closed. */
    pub closed: HashSet<&'static str>,
    /** The mouse is on the slider for AI noise reduction. */
    pub near_noise: bool,
    pub heal_size: f32,
    /** Fill the next object with the model. */
    pub heal_ai: bool,
    /** When a mask adjustment last moved. The overlay hides for a moment. */
    pub adjusted: f64,
    /** When the mouse button last went down. */
    pub pressed: f64,
    pub heal_pick: crate::heal::HealPick,
    pub heal_stroke: Option<crate::heal::HealStroke>,
    /** Where the user drags the source of a removed object. */
    pub heal_ghost: Option<[f32; 2]>,
    /** Lines around strokes that are ready to draw. */
    /** The room for the photo on screen, in pixels. */
    pub stage: Vec2,
    pub outlines: std::cell::RefCell<HashMap<u64, std::rc::Rc<Vec<Vec<[f32; 2]>>>>>,
    pub show_mask: bool,
    pub brush: f32,
    pub erase: bool,
    pub heal: crate::heal::HealMode,
    pub open: HashSet<Section>,
    pub mixer: usize,
    pub curve: usize,
    /** Colour mixer: 0 by hue, saturation and luminance, 1 by colour, 2 point colours. */
    pub mixer_view: usize,
    /** Colour that the mixer shows. */
    pub band: usize,
    pub more_masks: bool,
    pub hist: Option<crate::hist::Hist>,
    pub full_seen: f64,
}
#[derive(Default)]
pub struct Pane {
    pub tex: Option<(photo_render::wgpu::Texture, TextureId)>,
    pub key: Option<PaneKey>,
}
#[derive(Clone, PartialEq)]
pub struct PaneKey {
    pub image: usize,
    pub edit: EditState,
    pub area: [f32; 4],
    pub size: (u32, u32),
    pub uncropped: bool,
    pub clip: u32,
    pub mask: Option<usize>,
    pub overlay: u32,
}
pub struct Thumb {
    pub tex: Option<TextureHandle>,
    pub version: u64,
    pub asked: Option<u64>,
    pub used: u64,
}

pub struct App {
    pub update: crate::update::Update,
    pub cat: Catalog,
    pub r: Arc<Renderer>,
    pub gui: Arc<egui::mutex::RwLock<egui_wgpu::Renderer>>,
    pub work: Workers,
    pub ctx: Context,
    pub photos: Vec<Photo>,
    pub index: HashMap<i64, usize>,
    pub hist: HashMap<i64, History>,
    /** The history of a photo before its last prune, for undo. */
    pub pruned: Option<(i64, History)>,
    /** The library copy that a new build makes at its first start. */
    backup: Option<std::thread::JoinHandle<Result<()>>>,
    /** When the full-size photo was last on screen. */
    pub full_used: Instant,
    /** Lens profile and chromatic aberration removal for photos without edits. */
    pub lens_default: [bool; 2],
    /** Go to the next photo after stars, a label or a flag. */
    pub advance: bool,
    /** An export goes to the Edits folder of each project, unless the user says so in the dialog. */
    pub to_edits: bool,
    /** When edit files were last brought up to date. */
    pub edits_at: Instant,
    /** Something changed after that. */
    pub edits_due: bool,
    /** A preset that shows while the mouse is over its name. */
    pub preview: Option<EditState>,
    /** When the open photo was opened. */
    pub opened: Instant,
    /** Photo that is selected in the library, and since when. It loads before it is opened. */
    pub waiting: (Option<i64>, Instant),
    /** Direction of the last step from photo to photo: 1, -1, or 0 for a jump. */
    pub heading: isize,
    pub presets: Vec<(String, EditState)>,
    pub mode: Mode,
    pub source: Source,
    pub filter: Filter,
    /** Only photos with this colour label. 0 is off. */
    pub label_filter: u8,
    pub view: View,
    /** Order, and true for high to low. */
    pub sort: (Sort, bool),
    pub projects: Vec<crate::projects::Entry>,
    pub follow: crate::projects::Follow,
    pub strip_open: bool,
    /** Widths of the left and right panels. */
    pub widths: [f32; 2],
    pub settings: crate::settings::Settings,
    /** Projects whose folders are hidden in the left panel. */
    pub folded: HashSet<String>,
    /** Projects that show their folders although another one is open. */
    pub shown_projects: HashSet<String>,
    /** Folders in the left panel that show their subfolders. */
    pub unfolded: HashSet<PathBuf>,
    pub project_order: ProjectOrder,
    /** Photos that the user drags to a folder. */
    pub carry: Option<crate::folders::Carry>,
    /** Scrolling with the middle button, and whether it ends after this frame. */
    pub gliding: Option<crate::library::Glide>,
    pub glide_ends: bool,
    /** A frame that the user draws around photos: where it starts in the list, and what was chosen before. */
    pub frame_from: Option<crate::library::Lasso>,
    pub sel: BTreeSet<i64>,
    pub anchor: Option<i64>,
    pub cur: Option<i64>,
    pub cell: f32,
    /** Side panels that are open. */
    pub left: bool,
    pub right: bool,
    pub full: bool,
    pub scroll_to: Option<i64>,
    pub wip: Option<EditState>,
    pub clip: Option<(String, i64, EditState)>,
    batches: Vec<Step>,
    undone: Vec<Step>,
    pub ui: Ui2,
    /** Photos in GPU memory. The last number says which objects are removed. */
    pub images: Vec<(i64, Level, Arc<GpuImage>, u64)>,
    pub asked: HashSet<(i64, Level, u64)>,
    pub failed: HashMap<i64, String>,
    /** Photo whose colour fringes are being measured. */
    pub measuring: Option<i64>,
    pub panes: [Pane; 2],
    pub thumbs: HashMap<i64, Thumb>,
    /** Version last asked for, per thumbnail. */
    pub shown: HashMap<i64, u64>,
    pub frame: u64,
    pub toast: Option<(String, Instant)>,
    /** A folder that the message can open. */
    pub toast_folder: Option<PathBuf>,
    pub dialog: Option<Dialog>,
    /** A dialog was open in the last frame. */
    pub dialog_open: bool,
    pub preset_after_import: Option<EditState>,
    #[cfg(feature = "shots")]
    pub shots: crate::shots::Shots,
}

pub fn library_file() -> PathBuf {
    std::env::var_os("PHOTO_LIBRARY")
        .map_or_else(|| crate::system::data().join("library.db"), PathBuf::from)
}
/// Tone's own storage for edit files.
fn edits_folder() -> PathBuf {
    match std::env::var_os("PHOTO_LIBRARY") {
        Some(p) => PathBuf::from(p).with_extension("edits"),
        None => crate::add::tone_folder().join("_Edits"),
    }
}
/// Number of presets that come with Tone.
pub const OWN_PRESETS: usize = 4;
fn built_in() -> Vec<(String, EditState)> {
    use photo_core::Param::*;
    let mk = |v: &[(photo_core::Param, f32)]| {
        v.iter()
            .fold(EditState::default(), |e, (p, x)| e.with(*p, *x))
    };
    let mut bw = mk(&[
        (Contrast, 35.0),
        (Clarity, 25.0),
        (GreyBlue, -45.0),
        (GreyOrange, 25.0),
        (Grain, 18.0),
    ]);
    bw.monochrome = true;
    let mut film = mk(&[
        (Temp, 10.0),
        (CurveHighlights, -14.0),
        (CurveShadows, 18.0),
        (ShadowHue, 210.0),
        (ShadowSat, 14.0),
        (HighHue, 42.0),
        (HighSat, 18.0),
        (Grain, 20.0),
        (Saturation, -10.0),
    ]);
    film.profile = Profile::Portrait;
    vec![
        (
            "Soft contrast".into(),
            mk(&[
                (Contrast, -12.0),
                (Highlights, -35.0),
                (Shadows, 28.0),
                (Clarity, -8.0),
                (Vibrance, 10.0),
            ]),
        ),
        (
            "Crisp landscape".into(),
            mk(&[
                (Contrast, 12.0),
                (Highlights, -50.0),
                (Shadows, 35.0),
                (Clarity, 22.0),
                (Dehaze, 12.0),
                (Vibrance, 22.0),
                (Sharpen, 45.0),
            ]),
        ),
        ("Warm film".into(), film),
        ("High contrast B&W".into(), bw),
    ]
}
pub fn plural(n: usize) -> String {
    format!("{n} photo{}", if n == 1 { "" } else { "s" })
}

/// How many photos stay ready to show at once in Edit. Each takes about 20 MB of graphics memory.
const SMALL_COPIES: usize = 6;
/// The last problem that the graphics card reported.
static GRAPHICS_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

impl App {
    pub fn new(cc: &eframe::CreationContext) -> Result<Self> {
        let rs = cc
            .wgpu_render_state
            .as_ref()
            .context("This app needs a graphics card with Direct3D 12 or Vulkan")?;
        theme::install(&cc.egui_ctx);
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let file = library_file();
        // The default is to stop the app at any graphics error. One of them is harmless: a thumbnail that is
        // drawn just when the window changes its size. egui then sets up the window again.
        rs.device
            .on_uncaptured_error(Arc::new(|e: eframe::wgpu::Error| {
                let t = e.to_string();
                if !t.contains("Surface::configure") {
                    *GRAPHICS_ERROR.lock().unwrap() = Some(t);
                }
            }));
        let update = crate::update::Update::watch(cc.egui_ctx.clone());
        let cat = Catalog::open(&file)?;
        let (build, from) = (update.build.clone(), file.clone());
        let backup = std::thread::spawn(move || {
            Catalog::open(&from).and_then(|c| c.backup_before(&build, &from).map(|_| ()))
        });
        photo_ai::models::keep_in(library_file().parent().unwrap_or(std::path::Path::new(".")));
        let edits = cat
            .setting("edits.folder")?
            .map_or_else(edits_folder, PathBuf::from);
        let r = Arc::new(Renderer::new(rs.device.clone(), rs.queue.clone()));
        let work = Workers::new(cc.egui_ctx.clone(), r.clone(), file, edits);
        let theme = match cat.setting("theme")?.as_deref() {
            Some("light") => ThemePreference::Light,
            Some("dark") => ThemePreference::Dark,
            _ => ThemePreference::System,
        };
        cc.egui_ctx.set_theme(theme);
        let panels = cat.setting("panels")?.unwrap_or_default();
        let view = match cat.setting("view")?.as_deref() {
            Some("cascade") => View::Cascade,
            Some("folders") => View::Folders,
            _ => View::Days,
        };
        let saved = cat.setting("sort")?.unwrap_or_default();
        let all = [Sort::Taken, Sort::Name, Sort::Rating, Sort::Added];
        let by = all.into_iter().find(|s| saved.starts_with(s.label()));
        let sort = (by.unwrap_or(Sort::Taken), saved.ends_with('-'));
        let lens = cat.setting("lens")?.unwrap_or("11".into());
        let lens_default = [lens.starts_with('1'), lens.ends_with('1')];
        let advance = cat.setting("advance")?.as_deref() != Some("0");
        let to_edits = cat.setting("export.edits")?.as_deref() != Some("0");
        let folded = cat.setting("folded")?.unwrap_or_default();
        let folded = folded.lines().map(Into::into).collect();
        let project_order = match cat.setting("project.order")?.as_deref() {
            Some("newest") => ProjectOrder::Newest,
            Some("name") => ProjectOrder::Name,
            _ => ProjectOrder::Own,
        };
        let widths = cat.setting("widths")?.unwrap_or_default();
        let mut widths = widths.split(' ').map(|w| w.parse().ok());
        let widths =
            crate::chrome::PANELS.map(|p| widths.next().flatten().unwrap_or(p.1).clamp(p.0, p.2));
        let strip_open = cat.setting("strip")?.as_deref() != Some("0");
        let mut a = Self {
            update,
            cat,
            r,
            gui: rs.renderer.clone(),
            work,
            ctx: cc.egui_ctx.clone(),
            photos: vec![],
            index: HashMap::new(),
            hist: HashMap::new(),
            pruned: None,
            backup: Some(backup),
            full_used: Instant::now(),
            lens_default,
            advance,
            to_edits,
            edits_at: Instant::now(),
            // The first start writes files for all earlier edits.
            edits_due: true,
            preview: None,
            opened: Instant::now(),
            waiting: (None, Instant::now()),
            heading: 0,
            presets: vec![],
            mode: Mode::Library,
            source: Source::All,
            filter: Filter::All,
            label_filter: 0,
            view,
            sort,
            projects: vec![],
            follow: Default::default(),
            strip_open,
            widths,
            settings: Default::default(),
            folded,
            shown_projects: HashSet::new(),
            unfolded: HashSet::new(),
            project_order,
            carry: None,
            gliding: None,
            glide_ends: false,
            frame_from: None,
            sel: BTreeSet::new(),
            anchor: None,
            cur: None,
            cell: 170.0,
            left: !panels.starts_with('0'),
            right: !panels.ends_with('0'),
            full: false,
            scroll_to: None,
            wip: None,
            clip: None,
            batches: vec![],
            undone: vec![],
            ui: Ui2 {
                tool: Tool::Adjust,
                compare: Compare::One,
                before: 0,
                reference: None,
                swap: false,
                peek: false,
                zoom: Zoom::Fit,
                centre: [0.5; 2],
                divider: 0.5,
                clip: 0,
                guide: 0,
                guide_turn: 0,
                dim: true,
                lock: true,
                ratio: 0,
                custom: [3.0, 2.0],
                pick: None,
                mask: 0,
                part: 0,
                overlay: 0,
                wash: 3,
                closed: HashSet::new(),
                near_noise: false,
                heal_size: 4.0,
                heal_ai: false,
                adjusted: -9.0,
                pressed: 0.0,
                heal_pick: crate::heal::HealPick::None,
                heal_stroke: None,
                heal_ghost: None,
                stage: vec2(1100.0, 900.0),
                outlines: Default::default(),
                show_mask: true,
                brush: 8.0,
                erase: false,
                heal: crate::heal::HealMode::Remove,
                open: [Section::WhiteBalance, Section::Light, Section::Presence].into(),
                mixer: 0,
                curve: 1,
                mixer_view: 0,
                band: 0,
                more_masks: false,
                hist: None,
                full_seen: 0.0,
            },
            images: vec![],
            asked: HashSet::new(),
            failed: HashMap::new(),
            measuring: None,
            panes: Default::default(),
            thumbs: HashMap::new(),
            shown: HashMap::new(),
            frame: 0,
            toast: None,
            toast_folder: None,
            dialog: None,
            dialog_open: false,
            preset_after_import: None,
            #[cfg(feature = "shots")]
            shots: Default::default(),
        };
        // The lens list takes a moment to read. Have it ready before the first photo opens.
        std::thread::spawn(photo_lens::warm);
        a.presets = built_in();
        a.presets.extend(a.cat.presets()?);
        a.load_skins();
        a.load_choices();
        a.reload()?;
        a.resume();
        Ok(a)
    }
    pub fn reload(&mut self) -> Result<()> {
        self.photos = self.cat.photos()?;
        self.put_in_order();
        self.sel.retain(|i| self.index.contains_key(i));
        self.arrange()
    }
    /// Sorts the photos. All lists and views use this order.
    fn put_in_order(&mut self) {
        let (by, down) = self.sort;
        match by {
            Sort::Taken => self.photos.sort_by(|a, b| {
                (a.day(), &a.trip, &a.taken, a.id).cmp(&(b.day(), &b.trip, &b.taken, b.id))
            }),
            Sort::Name => self
                .photos
                .sort_by_cached_key(|p| (p.name().to_lowercase(), p.id)),
            Sort::Rating => self
                .photos
                .sort_by(|a, b| (a.rating, &a.taken, a.id).cmp(&(b.rating, &b.taken, b.id))),
            Sort::Added => self.photos.sort_by_key(|p| p.id),
        }
        if down {
            self.photos.reverse();
        }
        self.index = self
            .photos
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id, i))
            .collect();
    }
    pub fn set_sort(&mut self, by: Sort, down: bool) {
        self.sort = (by, down);
        self.put_in_order();
        let v = format!("{}{}", by.label(), if down { " -" } else { "" });
        let r = self
            .cat
            .set_setting("sort", &v)
            .and_then(|_| self.arrange());
        self.check(r);
    }
    pub fn set_view(&mut self, v: View) {
        self.view = v;
        if v == View::Folders {
            self.source = Source::All;
            self.sel.clear();
        } else {
            self.scroll_to = self.anchor;
        }
        let name = match v {
            View::Cascade => "cascade",
            View::Days => "days",
            View::Folders => "folders",
        };
        let r = self.cat.set_setting("view", name);
        self.check(r);
    }
    pub fn photo(&self, id: i64) -> Option<&Photo> {
        self.index.get(&id).map(|i| &self.photos[*i])
    }
    pub fn say(&mut self, m: impl Into<String>) {
        self.toast = Some((crate::system::keys(&m.into()), Instant::now()));
        self.toast_folder = None;
        self.ctx
            .request_repaint_after(std::time::Duration::from_secs(4));
    }
    pub fn check<T>(&mut self, r: Result<T>) -> Option<T> {
        match r {
            Ok(v) => Some(v),
            Err(e) => {
                self.say(format!("{e:#}"));
                None
            }
        }
    }

    pub fn in_source(&self, p: &Photo) -> bool {
        match &self.source {
            Source::All => true,
            Source::Picks => p.flag > 0,
            Source::Rejected => p.flag < 0,
            Source::Edited => p.edited,
            Source::Project(t) => p.trip == *t,
            Source::Folder(t, f) => p.trip == *t && crate::folders::is_in(&p.path, f),
        }
    }
    pub fn list(&self) -> Vec<i64> {
        self.photos
            .iter()
            .filter(|p| {
                self.in_source(p)
                    && (self.label_filter == 0 || p.label == self.label_filter)
                    && match self.filter {
                        Filter::All => true,
                        Filter::Picks => p.flag > 0,
                        Filter::Stars => p.rating >= 3,
                        Filter::Raw => photo_decode::is_raw(&p.path),
                        Filter::Unedited => !p.edited,
                    }
            })
            .map(|p| p.id)
            .collect()
    }
    pub fn targets(&self) -> Vec<i64> {
        if self.mode == Mode::Edit && self.sel.len() < 2 {
            self.cur.into_iter().collect()
        } else {
            self.sel.iter().copied().collect()
        }
    }

    /* edits */
    pub fn history(&mut self, id: i64) -> &mut History {
        if !self.hist.contains_key(&id) {
            let h = self.cat.history(id);
            let mut h = self.check(h).unwrap_or_default();
            // Older versions of Tone kept each move of a slider.
            h.tidy();
            // A photo without edits starts with the lens corrections from Settings.
            if h.is_new() {
                h = History::with_base(self.first_state(id));
            }
            self.hist.insert(id, h);
        }
        self.hist.get_mut(&id).unwrap()
    }
    pub fn edit_of(&mut self, id: i64) -> EditState {
        self.history(id).current().clone()
    }
    /// The current photo's edits, with a change that is still in progress.
    pub fn edit(&mut self) -> EditState {
        match (&self.wip, self.cur) {
            (Some(w), _) => w.clone(),
            (None, Some(id)) => self.edit_of(id),
            _ => EditState::default(),
        }
    }
    pub fn live(&mut self, e: EditState) {
        self.wip = Some(e);
    }
    pub fn save(&mut self, label: impl Into<String>) {
        let (Some(e), Some(id)) = (self.wip.take(), self.cur) else {
            return;
        };
        if self.history(id).commit_setting(label, e) {
            self.pruned = None;
            self.saved(&[id]);
        }
    }
    pub fn set(&mut self, e: EditState, label: impl Into<String>) {
        self.wip = Some(e);
        self.save(label);
    }
    pub fn apply(&mut self, act: Act, e: EditState, label: impl Into<String>) {
        match act {
            Act::None => {}
            Act::Live => self.live(e),
            Act::Done => self.set(e, label),
        }
    }
    fn saved(&mut self, ids: &[i64]) {
        self.edits_changed();
        let r = self
            .cat
            .save_histories(ids.iter().filter_map(|i| Some((*i, self.hist.get(i)?))));
        self.check(r);
        for id in ids {
            if let (Some(i), Some(h)) = (self.index.get(id), self.hist.get(id)) {
                self.photos[*i].edited = h.is_edited();
            }
            // The photo itself, and the pictures of its versions. Their keys are negative.
            let of = |k: i64| k == *id || k < 0 && -(k + 1) / 100_000 == *id;
            for (_, t) in self.thumbs.iter_mut().filter(|t| of(*t.0)) {
                t.version += 1;
            }
        }
    }
    pub fn checkout(&mut self, step: usize) {
        if let Some(id) = self.cur {
            self.wip = None;
            self.history(id).checkout(step);
            self.saved(&[id]);
        }
    }
    pub fn name_step(&mut self, n: String) {
        if let Some(id) = self.cur {
            self.history(id).name_head(Some(n));
            self.saved(&[id]);
        }
    }
    pub fn undo(&mut self, forward: bool) {
        if self.mode == Mode::Edit {
            let Some(id) = self.cur else { return };
            self.wip = None;
            if !forward && self.pruned.as_ref().is_some_and(|p| p.0 == id) {
                let (_, h) = self.pruned.take().unwrap();
                self.hist.insert(id, h);
                self.saved(&[id]);
                return self.say("The pruned steps are back");
            }
            let h = self.history(id);
            if if forward { h.redo() } else { h.undo() } {
                self.saved(&[id]);
            } else {
                self.say(if forward {
                    "Nothing to redo"
                } else {
                    "Nothing to undo"
                });
            }
            return;
        }
        let Some(step) = (if forward {
            self.undone.pop()
        } else {
            self.batches.pop()
        }) else {
            return self.say(if forward {
                "Nothing to redo"
            } else {
                "Nothing to undo"
            });
        };
        let ids = match step {
            Step::Edits(v) => v,
            Step::Moved(v) => {
                let why = if forward { Sent::Redo } else { Sent::Undo };
                if !self.send_goals(v.clone(), false, why) {
                    // Another job runs now. Keep the step for later.
                    let list = if forward {
                        &mut self.undone
                    } else {
                        &mut self.batches
                    };
                    list.push(Step::Moved(v));
                }
                return;
            }
        };
        let b = ids.iter().find_map(|i| {
            let h = self.history(*i);
            if forward {
                h.redo_commit().and_then(|c| c.batch)
            } else {
                h.head_commit().batch
            }
        });
        let done: Vec<i64> = ids
            .iter()
            .copied()
            .filter(|i| {
                let h = self.history(*i);
                let at = if forward {
                    h.redo_commit().and_then(|c| c.batch)
                } else {
                    h.head_commit().batch
                };
                b.is_some() && at == b && if forward { h.redo() } else { h.undo() }
            })
            .collect();
        self.saved(&done);
        self.say(format!(
            "{} bulk edit on {}",
            if forward { "Redid" } else { "Undid" },
            plural(done.len())
        ));
        if forward {
            self.batches.push(Step::Edits(ids))
        } else {
            self.undone.push(Step::Edits(ids))
        }
    }
    /// A move of photos, as a step that the user can undo.
    pub fn moved(&mut self, s: Step) {
        self.batches.push(s);
        self.undone.clear();
    }
    pub fn batch_push(&mut self, s: Step) {
        self.batches.push(s);
    }
    pub fn undone_push(&mut self, s: Step) {
        self.undone.push(s);
    }
    pub fn copy(&mut self) {
        let id = if self.mode == Mode::Edit {
            self.cur
        } else {
            self.anchor
                .filter(|a| self.sel.contains(a))
                .or(self.sel.first().copied())
        };
        if let Some(id) = id {
            let e = self.edit_of(id);
            let n = self.photo(id).map(|p| p.name()).unwrap_or_default();
            self.say(format!("Copied edits from {n}"));
            self.clip = Some((n, id, e));
        } else {
            self.say("Select a photo to copy from");
        }
    }
    pub fn bulk(&mut self, ids: &[i64], from: &EditState, sections: &[Section], label: &str) {
        self.bulk_with(ids, label, |a, id, e| {
            for s in sections {
                e.copy_section(from, *s);
            }
            if sections.contains(&Section::Lens) {
                a.fit_lens(id, e);
            }
        });
    }
    /// Changes many photos as one action. One undo in the library takes it back.
    pub fn bulk_with(
        &mut self,
        ids: &[i64],
        label: &str,
        change: impl Fn(&Self, i64, &mut EditState),
    ) {
        self.wip = None;
        let batch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_micros() as i64);
        let done: Vec<i64> = ids
            .iter()
            .copied()
            .filter(|id| {
                let mut e = self.edit_of(*id);
                change(self, *id, &mut e);
                self.history(*id).commit(label, e, Some(batch))
            })
            .collect();
        self.saved(&done);
        let n = done.len();
        if n == 0 {
            return self.say("These photos already have those edits");
        }
        self.batches.push(Step::Edits(done));
        self.undone.clear();
        self.say(format!(
            "{label}: {}. Ctrl+Z in Library undoes all of it.",
            plural(n)
        ));
    }
    pub fn paste(&mut self) {
        let Some((n, from, e)) = self.clip.clone() else {
            return self.say("Copy edits from a photo first (Ctrl+C)");
        };
        let ids: Vec<i64> = self.targets().into_iter().filter(|i| *i != from).collect();
        if ids.is_empty() {
            return self.say("Select other photos to paste to");
        }
        let s: Vec<Section> = Section::ALL
            .into_iter()
            .filter(|s| !s.per_photo())
            .collect();
        self.bulk(&ids, &e, &s, &format!("Pasted from {n}"));
    }

    /* photos */
    /// Names the photo, because the next one can already be on screen.
    fn say_of(&mut self, ids: &[i64], what: &str) {
        let one = ids.first().and_then(|i| self.photo(*i)).map(|p| p.name());
        match one {
            Some(n) if ids.len() == 1 => self.say(format!("{n}: {what}")),
            _ => self.say(format!("{}: {what}", plural(ids.len()))),
        }
    }
    /// Goes on to the next photo after a rating, if the user wants that.
    fn go_on(&mut self, ids: &[i64], rated: bool) {
        if self.advance && rated && ids.len() == 1 {
            self.step(1);
        }
    }
    /// Takes all edits off these photos. Photos without edits start with the lens corrections from Settings.
    pub fn reset_all(&mut self) {
        let ids = self.targets();
        if self.mode == Mode::Edit && ids.len() == 1 {
            let e = self.first_state(ids[0]);
            return self.set(e, "Reset all edits");
        }
        self.bulk_with(&ids, "Reset all edits", |a, id, e| *e = a.first_state(id));
    }
    /// What a photo looks like before any edit.
    fn first_state(&self, id: i64) -> EditState {
        let mut e = EditState::default();
        let [profile, ca] = self.lens_default;
        if self
            .photo(id)
            .is_some_and(|p| photo_decode::is_raw(&p.path))
        {
            (e.lens_profile, e.lens_ca) = (profile, ca);
            self.fit_lens(id, &mut e);
            if e.lens.is_none() {
                e = EditState::default();
            }
        }
        e
    }
    pub fn rate(&mut self, n: u8) {
        self.edits_changed();
        let ids = self.targets();
        let r = self.cat.set_rating(&ids, n);
        if self.check(r).is_some() {
            for i in &ids {
                if let Some(k) = self.index.get(i) {
                    self.photos[*k].rating = n;
                }
            }
            if self.mode == Mode::Edit {
                let t = match n {
                    0 => "no stars".into(),
                    1 => "1 star".into(),
                    _ => format!("{n} stars"),
                };
                self.say_of(&ids, &t);
            }
        }
        self.go_on(&ids, n > 0);
    }
    pub fn flag(&mut self, f: i8) {
        self.edits_changed();
        let ids = self.targets();
        let r = self.cat.set_flag(&ids, f);
        if self.check(r).is_some() {
            for i in &ids {
                if let Some(k) = self.index.get(i) {
                    self.photos[*k].flag = f;
                }
            }
            if self.mode == Mode::Edit {
                self.say_of(&ids, ["rejected", "no flag", "picked"][(f + 1) as usize]);
            }
        }
    }
    /// Picks or rejects the chosen photos. If all of them already have this flag, it goes away.
    pub fn flag_key(&mut self, f: i8) {
        let has = self.all_chosen(|p| p.flag == f);
        self.flag(if has { 0 } else { f });
    }
    /// True if there are chosen photos and this holds for each.
    pub fn all_chosen(&self, f: impl Fn(&photo_catalog::Photo) -> bool) -> bool {
        let ids = self.targets();
        !ids.is_empty() && ids.iter().all(|i| self.photo(*i).is_some_and(&f))
    }
    /// Sets a colour label, or removes it if all chosen photos already have it.
    pub fn label(&mut self, n: u8) {
        let has = self.all_chosen(|p| p.label == n);
        self.set_label(if has { 0 } else { n });
    }
    pub fn set_label(&mut self, n: u8) {
        self.edits_changed();
        let ids = self.targets();
        let r = self.cat.set_label(&ids, n);
        if self.check(r).is_some() {
            for i in &ids {
                if let Some(k) = self.index.get(i) {
                    self.photos[*k].label = n;
                }
            }
        }
        self.go_on(&ids, n > 0);
    }
    pub fn open(&mut self, id: i64) {
        self.gliding = None;
        if self.photo(id).is_some_and(|p| p.online && !p.missing) {
            self.say("This photo is only in the cloud. It downloads now.");
        }
        self.wip = None;
        if self.mode != Mode::Edit || self.cur != Some(id) {
            self.opened = Instant::now();
            self.ui.hist = None;
            self.heading = 0;
        }
        self.cur = Some(id);
        self.anchor = Some(id);
        if !self.sel.contains(&id) || self.sel.len() < 2 {
            self.sel = [id].into();
        }
        self.mode = Mode::Edit;
        self.ui.before = 0;
        self.ui.mask = 0;
        self.ui.heal_pick = crate::heal::HealPick::None;
        self.ui.heal_stroke = None;
        self.ui.pick = None;
        if self.ui.reference == Some(id) {
            self.ui.reference = None;
        }
        self.scroll_to = Some(id);
    }
    pub fn library(&mut self) {
        self.wip = None;
        if self.full {
            self.set_full(false);
        }
        photo_ai::release();
        self.mode = Mode::Library;
        self.ui.tool = Tool::Adjust;
        self.ui.compare = Compare::One;
        self.ui.pick = None;
        self.ui.zoom = Zoom::Fit;
        self.ui.reference = None;
        self.ui.peek = false;
        self.scroll_to = self.cur;
        // Keep the open photo ready, so that going back shows it at once.
        let now = self.cur;
        self.images
            .retain(|x| Some(x.0) == now && matches!(x.1, Level::Half | Level::Fit));
        self.panes = Default::default();
        self.r.device.poll(photo_render::wgpu::PollType::Poll).ok();
    }
    pub fn start_edit(&mut self) {
        if let Some(id) = self
            .anchor
            .filter(|a| self.sel.contains(a))
            .or(self.sel.first().copied())
            .or(self.cur)
        {
            self.open(id);
        } else {
            self.say("Select a photo to edit");
        }
    }
    pub fn step(&mut self, d: isize) {
        let l = self.list();
        if l.is_empty() {
            return;
        }
        let at = if self.mode == Mode::Edit {
            self.cur
        } else {
            self.anchor
        };
        let i = at
            .and_then(|a| l.iter().position(|x| *x == a))
            .map_or(0, |i| {
                (i as isize + d).clamp(0, l.len() as isize - 1) as usize
            });
        let id = l[i];
        self.sel = [id].into();
        if self.mode == Mode::Edit {
            self.open(id);
            self.heading = d.signum();
        } else {
            self.anchor = Some(id);
            self.scroll_to = Some(id);
        }
    }
    pub fn set_full(&mut self, on: bool) {
        self.full = on;
        self.ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
    }
    pub fn tool(&mut self, t: Tool) {
        self.ui.tool = t;
        self.ui.pick = None;
        if t != Tool::Adjust {
            self.ui.compare = Compare::One;
            self.ui.peek = false;
        }
        if t == Tool::Crop {
            self.ui.zoom = Zoom::Fit;
        }
    }
    pub fn compare(&mut self, c: Compare) {
        if self.ui.tool != Tool::Adjust {
            self.tool(Tool::Adjust);
        }
        self.ui.pick = None;
        self.ui.compare = if self.ui.compare == c {
            Compare::One
        } else {
            c
        };
    }
    /// True while a mask adjustment moves, and for a moment after that.
    pub fn adjusting(&self) -> bool {
        const REST: f64 = 0.7;
        let (now, down) = self.ctx.input(|i| (i.time, i.pointer.primary_down()));
        let since = now - self.ui.adjusted;
        if since < REST {
            let wait = std::time::Duration::from_secs_f64(REST - since + 0.02);
            self.ctx.request_repaint_after(wait);
        }
        // A finger that rests on the slider keeps the overlay away.
        since < REST || down && self.ui.adjusted > self.ui.pressed
    }
    fn show(&mut self, v: View) {
        if self.mode == Mode::Edit {
            self.library();
        }
        self.set_view(v);
    }
    fn tool_key(&mut self, t: Tool) {
        if self.mode == Mode::Library {
            self.start_edit();
        }
        if self.mode == Mode::Edit {
            self.tool(t);
        }
    }
    /// Compares two selected photos, or the open photo with its original.
    pub fn compare_key(&mut self) {
        if self.mode == Mode::Library && self.sel.len() == 2 {
            return self.compare_two();
        }
        if self.mode == Mode::Library {
            self.start_edit();
        }
        if self.mode == Mode::Edit {
            let c = self.ui.compare;
            self.compare(if c == Compare::One { Compare::Side } else { c });
        }
    }
    pub fn one_photo(&mut self) {
        if self.mode == Mode::Edit {
            self.ui.compare = Compare::One;
        } else {
            self.start_edit();
        }
    }
    fn next_sort(&mut self) {
        let all = [Sort::Taken, Sort::Name, Sort::Rating, Sort::Added];
        let at = all.iter().position(|s| *s == self.sort.0).unwrap_or(0);
        let next = all[(at + 1) % all.len()];
        self.set_sort(next, self.sort.1);
        self.say(format!("Sorted by {}", next.label().to_lowercase()));
    }
    pub fn toggle_strip(&mut self) {
        self.strip_open ^= true;
        let v = if self.strip_open { "1" } else { "0" };
        let r = self.cat.set_setting("strip", v);
        self.check(r);
    }
    /// The picture of one version of a photo.
    pub fn version_thumb(&mut self, id: i64, tip: usize) -> Option<(TextureId, Vec2)> {
        let key = -(id * 100_000 + tip as i64) - 1;
        let f = self.frame;
        let t = self.thumbs.entry(key).or_insert(Thumb {
            tex: None,
            version: 0,
            asked: None,
            used: f,
        });
        t.used = f;
        let out = t.tex.as_ref().map(|t| (t.id(), t.resolution_vec2()));
        let version = t.version;
        if self.shown.get(&key) != Some(&version) {
            t.asked = Some(version);
            self.shown.insert(key, version);
            let edit = self.history(id).commits()[tip].edit.clone();
            let edit = Some(Box::new(edit));
            self.work.push(Job::Thumb {
                id: key,
                photo: id,
                edit,
                version,
            });
        }
        out
    }
    /// Removes branches. One undo brings them back.
    pub fn prune(&mut self, act: impl FnOnce(&mut History) -> bool) {
        let Some(id) = self.cur else { return };
        let old = self.history(id).clone();
        self.wip = None;
        if act(self.history(id)) {
            let n = old.commits().len() - self.history(id).commits().len();
            self.pruned = Some((id, old));
            self.saved(&[id]);
            let s = if n == 1 { "" } else { "s" };
            self.say(format!("Pruned {n} step{s}. Ctrl+Z brings them back."));
        }
    }
    pub fn ask_prune_others(&mut self) {
        let Some(id) = self.cur else { return };
        let h = self.history(id);
        let own = |n: &str| !n.starts_with("Version ");
        let now = h.version();
        let named = h
            .versions()
            .iter()
            .enumerate()
            .filter(|(i, v)| *i != now && own(&v.name));
        let names: Vec<String> = named.map(|(_, v)| v.name.clone()).collect();
        if names.is_empty() {
            self.prune(|h| h.prune_others());
        } else {
            self.dialog = Some(Dialog::Prune(names));
        }
    }
    pub fn versions(&mut self, act: impl FnOnce(&mut History)) {
        if let Some(id) = self.cur {
            self.wip = None;
            act(self.history(id));
            self.saved(&[id]);
        }
    }
    pub fn compare_two(&mut self) {
        let v: Vec<i64> = self.sel.iter().copied().collect();
        if let [a, b] = v[..] {
            self.open(a);
            self.ui.reference = Some(b);
            self.ui.compare = Compare::Side;
        } else {
            self.say("Select two photos to compare");
        }
    }
    /// Switches between light and dark. If the result is what Windows uses, the app follows the system again.
    pub fn toggle_theme(&mut self) {
        let next = if self.ctx.theme() == Theme::Dark {
            Theme::Light
        } else {
            Theme::Dark
        };
        let (t, n) = match (self.ctx.system_theme() == Some(next), next) {
            (true, _) => (ThemePreference::System, "system"),
            (_, Theme::Light) => (ThemePreference::Light, "light"),
            _ => (ThemePreference::Dark, "dark"),
        };
        self.ctx.set_theme(t);
        let r = self.cat.set_setting("theme", n);
        self.check(r);
    }

    fn messages(&mut self) {
        while let Ok(m) = self.work.rx.try_recv() {
            match m {
                Msg::Photo {
                    id,
                    level,
                    fill,
                    image,
                } => {
                    self.asked.remove(&(id, level, fill));
                    match image {
                        // The file was just downloaded. Read its size and camera data, then load it again.
                        Ok(_)
                            if level != Level::Small
                                && self.photo(id).is_some_and(|p| p.online) =>
                        {
                            let path = self.photo(id).unwrap().path.clone();
                            let r = self.cat.refresh(id, &path).and_then(|_| self.reload());
                            if self.check(r).is_none() {
                                self.failed
                                    .insert(id, "This photo could not be read".into());
                            }
                            self.images.retain(|x| x.0 != id);
                            self.shown.remove(&id);
                            if let Some(t) = self.thumbs.get_mut(&id) {
                                t.version += 1;
                            }
                        }
                        Ok(i) => {
                            {
                                self.images
                                    .retain(|x| !(x.0 == id && x.1 == level && x.3 == fill));
                                self.images.push((id, level, i, fill));
                                // Two sets of edits can be on screen. Older ones, such as another strength, can go.
                                let old = |x: &(i64, Level, Arc<GpuImage>, u64)| {
                                    x.0 == id && x.1 == level && x.3 != 0
                                };
                                while self.images.iter().filter(|x| old(x)).count() > 2 {
                                    let k = self.images.iter().position(old).unwrap();
                                    self.images.remove(k);
                                }
                                let keep = [self.cur, self.ui.reference];
                                // Memory limit: one full-size photo, a half-size one only for a photo that is
                                // open, and small copies of the last few photos and the neighbours.
                                let edit = self.mode == Mode::Edit;
                                // Copies of the open photo with other edits must not push out its neighbours,
                                // or these would load again and again.
                                let same = |i: Option<i64>, l: Level| {
                                    let n = self.images.iter();
                                    n.filter(|x| x.1 == l && Some(x.0) == i).count()
                                };
                                let half = keep.iter().map(|k| same(*k, Level::Half)).sum();
                                let fit = if edit { SMALL_COPIES } else { 1 };
                                let fit = fit + same(self.cur, Level::Fit).saturating_sub(1);
                                for (l, max) in [
                                    (Level::Full, 1),
                                    (Level::Half, half),
                                    (Level::Fit, fit),
                                    (Level::Small, 6),
                                ] {
                                    while self.images.iter().filter(|x| x.1 == l).count() > max {
                                        let k = self
                                            .images
                                            .iter()
                                            .position(|x| x.1 == l && !keep.contains(&Some(x.0)))
                                            .or_else(|| self.images.iter().position(|x| x.1 == l))
                                            .unwrap();
                                        let x = self.images.remove(k);
                                        // The user went on. The small copy stays, for when they come back.
                                        if l == Level::Half
                                            && !self.images.iter().any(|y| {
                                                y.0 == x.0 && y.1 == Level::Fit && y.3 == x.3
                                            })
                                        {
                                            let s = Arc::new(self.r.smaller(&x.2));
                                            self.images.push((x.0, Level::Fit, s, x.3));
                                        }
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            if level != Level::Small {
                                let path =
                                    self.photo(id).map(|p| p.path.clone()).unwrap_or_default();
                                let t = if path.exists() {
                                    format!("{e:#}")
                                } else {
                                    let path = path.display();
                                    format!(
                                        "The file is not in its folder any more. Your edits are kept.\n{path}"
                                    )
                                };
                                self.failed.insert(id, t);
                            }
                        }
                    }
                }
                Msg::Thumb {
                    id,
                    version,
                    size,
                    rgba,
                } => {
                    let t = self.thumbs.entry(id).or_insert(Thumb {
                        tex: None,
                        version,
                        asked: None,
                        used: self.frame,
                    });
                    if t.asked == Some(version) {
                        t.asked = None;
                    }
                    if version >= t.version || t.tex.is_none() {
                        let i = ColorImage::from_rgba_unmultiplied(size, &rgba);
                        match &mut t.tex {
                            Some(x) => x.set(i, TextureOptions::LINEAR),
                            None => {
                                t.tex =
                                    Some(self.ctx.load_texture("thumb", i, TextureOptions::LINEAR))
                            }
                        }
                    }
                }
                Msg::Fringe { id, found } => self.measured(id, found),
                Msg::FollowProgress { trip, done, total } => {
                    self.follow_progress(trip, done, total)
                }
                Msg::Followed(all) => self.followed(all),
                Msg::Linked => {
                    let r = self.reload();
                    self.check(r);
                }
                Msg::Folders(link, v) => {
                    let v: std::collections::BTreeSet<_> = v.into_iter().collect();
                    if self.follow.folders.get(&link) != Some(&v) {
                        self.follow.folders.insert(link, v);
                        let r = self.arrange();
                        self.check(r);
                    }
                }
                Msg::Sent { r, copy, why } => {
                    self.work.long_job = None;
                    if let Some(r) = self.check(r) {
                        self.sent(r, copy, why);
                    }
                }
                Msg::Note(t) => self.say(t),
                Msg::EditFiles(e) => self.say(format!("Edit files: {e}")),
                Msg::Progress { done, total } => {
                    if let Some(j) = &mut self.work.long_job {
                        (j.1, j.2) = (done, total);
                    }
                }
                Msg::Imported(r) => {
                    self.work.long_job = None;
                    if let Some((rep, back)) = self.check(r) {
                        let l = self.reload();
                        self.check(l);
                        // New folders in the photos folder become projects that Tone follows.
                        self.check_folders();
                        let mut t = format!("Added {}", plural(rep.added.len()));
                        if rep.duplicates > 0 {
                            t += &format!(". Skipped {} already in the library", rep.duplicates);
                        }
                        if back > 0 {
                            t += &format!(". {} got earlier edits back", plural(back));
                        }
                        if let Some((p, e)) = rep.failed.first() {
                            t += &format!(
                                ". {} failed, first: {}: {e}",
                                rep.failed.len(),
                                p.file_name().unwrap_or_default().to_string_lossy()
                            );
                        }
                        if let Some(e) = self.preset_after_import.take()
                            && !rep.added.is_empty()
                        {
                            self.bulk(
                                &rep.added,
                                &e,
                                &Section::ALL
                                    .into_iter()
                                    .filter(|s| !s.per_photo())
                                    .collect::<Vec<_>>(),
                                "Import preset",
                            );
                        }
                        let mut names: Vec<String> = vec![];
                        for p in rep.added.iter().filter_map(|i| self.photo(*i)) {
                            if !names.contains(&p.trip) {
                                names.push(p.trip.clone());
                            }
                        }
                        if !names.is_empty() {
                            self.label_filter = 0;
                            self.source = if names.len() == 1 {
                                Source::Project(names.remove(0))
                            } else {
                                self.set_view(View::Folders);
                                Source::All
                            };
                            self.filter = Filter::All;
                            self.mode = Mode::Library;
                        }
                        self.say(t);
                    }
                }
                Msg::Exported {
                    done,
                    failed,
                    shrunk,
                    limit,
                    stopped,
                    folders,
                } => {
                    self.work.long_job = None;
                    let mut t = format!("Exported {}", plural(done));
                    if let [f] = &folders[..] {
                        let n = f.file_name().unwrap_or_default().to_string_lossy();
                        t += &format!(" to {n}");
                    } else {
                        t += &format!(" to {} folders", folders.len());
                    }
                    if let Some(mb) = limit.filter(|_| done > 0) {
                        let each = if done > 1 { ", each" } else { "" };
                        t += &format!("{each} below {mb} MB");
                    }
                    if shrunk > 0 {
                        let who = if done == 1 {
                            "It has".into()
                        } else {
                            format!("{shrunk} have")
                        };
                        t += &format!(". {who} fewer pixels, to fit without looking poor");
                    }
                    if stopped {
                        t += ". Stopped before the end";
                    }
                    if let Some(f) = failed.first() {
                        t += &format!(". {} failed, first: {f}", failed.len());
                    }
                    self.say(t);
                    // Photos that were exported to a project folder show up in it.
                    let links = &self.follow.links;
                    let own = |f: &PathBuf| links.iter().any(|l| f.starts_with(&l.folder));
                    if folders.iter().any(own) {
                        self.follow.quiet = true;
                        self.check_folders();
                    }
                    self.toast_folder = match &folders[..] {
                        [f] if done > 0 => Some(f.clone()),
                        _ => None,
                    };
                }
            }
        }
    }
    /// Loads a photo with these objects removed, unless that is already done or under way.
    /// Writes edit files a moment after a change, so that a moving slider does not write all the time.
    fn keep_edit_files(&mut self) {
        const WAIT: std::time::Duration = std::time::Duration::from_secs(2);
        if !self.edits_due {
            return;
        }
        let since = self.edits_at.elapsed();
        if since >= WAIT {
            self.edits_due = false;
            self.work.write_edits();
        } else {
            self.ctx.request_repaint_after(WAIT - since);
        }
    }
    fn edits_changed(&mut self) {
        (self.edits_due, self.edits_at) = (true, Instant::now());
    }
    /// Gives back memory that is not needed any more.
    fn free_memory(&mut self) {
        // The clean copy of a photo is large. Keep it only while its strength can change.
        let base = self.cur.map(|c| Base::of(&self.edit_of(c)));
        let base = base.filter(|_| self.mode == Mode::Edit).unwrap_or_default();
        // An export can need the last photo again, but the model comes back quickly.
        let wait = photo_ai::rest();
        if let Some(w) = wait {
            self.ctx.request_repaint_after(w);
        }
        if self.work.long_job.is_none() {
            if base == Base::default() {
                photo_fill::release();
            }
            // The user can be on the way to the slider, so a model that just started stays a moment.
            if wait.is_none() && base.noise == 0.0 {
                photo_ai::release_noise();
            }
        }
        if self.backup.as_ref().is_some_and(|b| b.is_finished())
            && let Ok(Err(e)) = self.backup.take().unwrap().join()
        {
            self.say(format!("Could not back up the library: {e:#}"));
        }
        // The full-size photo is the largest item. Keep it for a moment, because people zoom in and out.
        const KEEP: std::time::Duration = std::time::Duration::from_secs(8);
        if self.images.iter().any(|x| x.1 == Level::Full) {
            let since = self.full_used.elapsed();
            if since > KEEP {
                self.images.retain(|x| x.1 != Level::Full);
                for p in &mut self.panes {
                    p.key = None;
                }
                self.r.device.poll(photo_render::wgpu::PollType::Poll).ok();
            } else {
                self.ctx
                    .request_repaint_after(KEEP - since + std::time::Duration::from_millis(50));
            }
        }
    }
    /// Every change is in the library file already, so edits that nobody looks at can leave the memory.
    fn forget_histories(&mut self) {
        const MOST: usize = 300;
        if self.hist.len() <= MOST {
            return;
        }
        let near = |t: &Thumb| t.used + 200 >= self.frame;
        let seen: HashSet<i64> = self
            .thumbs
            .iter()
            .filter(|t| near(t.1))
            .map(|t| *t.0)
            .collect();
        let open = [self.cur, self.ui.reference];
        self.hist
            .retain(|i, _| seen.contains(i) || open.contains(&Some(*i)));
    }
    /// Loads the photo that is selected in the library, so that Edit opens with the final picture.
    fn load_ahead(&mut self) {
        if self.mode != Mode::Library {
            return;
        }
        let one = self.sel.first().copied().filter(|_| self.sel.len() == 1);
        if self.waiting.0 != one {
            self.waiting = (one, Instant::now());
        }
        // Not while the user moves quickly through the photos, and never as a download.
        let wait = std::time::Duration::from_millis(180);
        let Some(id) = one.filter(|i| self.photo(*i).is_some_and(|p| !p.online && !p.missing))
        else {
            return;
        };
        let since = self.waiting.1.elapsed();
        if since < wait {
            self.ctx.request_repaint_after(wait - since);
        } else if self.asked.is_empty() && self.work.long_job.is_none() {
            let base = self.plain_base(id);
            let level = self.level_for(id);
            self.ask_photo(id, level, &base);
        }
    }
    /// The size that a photo needs now, for how it is on screen and for its edits.
    pub fn level_for(&mut self, id: i64) -> Level {
        let Some((w, h)) = self.photo(id).map(|p| (p.width as f32, p.height as f32)) else {
            return Level::Half;
        };
        if self.mode == Mode::Edit && self.ui.zoom != Zoom::Fit || w * h == 0.0 {
            return Level::Half;
        }
        let e = match self.cur {
            Some(c) if c == id => self.edit(),
            _ => self.edit_of(id),
        };
        let e = e.effective();
        let crop = photo_core::geometry::fit_crop(&e, w / h);
        let (w, h) = if e.turns % 2 == 1 { (h, w) } else { (w, h) };
        let room = self.ui.stage;
        let scale = (room.x / (w * crop.w)).min(room.y / (h * crop.h));
        if photo_render::small_is_enough(&e, scale) {
            Level::Fit
        } else {
            Level::Half
        }
    }
    /// What a photo needs before Edit can show it. AI noise reduction comes after that, because it is slow.
    pub fn plain_base(&mut self, id: i64) -> Base {
        Base {
            noise: 0.0,
            ..Base::of(&self.edit_of(id))
        }
    }
    pub fn ask_photo(&mut self, id: i64, level: Level, base: &Base) {
        let fill = base.signature();
        if self.failed.contains_key(&id)
            || self.asked.contains(&(id, level, fill))
            || self.images.iter().any(|x| {
                // A half-size copy also serves where the small one is enough.
                let same = x.1 == level || level == Level::Fit && x.1 == Level::Half;
                x.0 == id && same && x.3 == fill
            })
        {
            return;
        }
        if let Some(p) = self.photo(id) {
            let (path, long) = (p.path.clone(), p.width.max(p.height));
            // Photos that the user has already left do not need to load any more.
            if matches!(level, Level::Half | Level::Fit) {
                let want = [self.cur, self.ui.reference, Some(id)];
                for old in self.work.drop_photos(|i| !want.contains(&Some(i))) {
                    self.asked.remove(&old);
                }
            }
            self.asked.insert((id, level, fill));
            self.work.push(Job::Photo {
                id,
                path,
                level,
                long,
                fill,
                base: base.clone(),
            });
        }
    }
    pub fn thumb(&mut self, id: i64) -> Option<(TextureId, Vec2)> {
        let f = self.frame;
        let e = self.thumbs.entry(id).or_insert(Thumb {
            tex: None,
            version: 0,
            asked: None,
            used: f,
        });
        e.used = f;
        let (v, out) = (
            e.version,
            e.tex.as_ref().map(|t| (t.id(), t.resolution_vec2())),
        );
        if self.shown.get(&id) != Some(&v) {
            let edited = self.photo(id).is_some_and(|p| p.edited);
            let edit = edited.then(|| Box::new(self.edit_of(id)));
            self.thumbs.get_mut(&id).unwrap().asked = Some(v);
            self.shown.insert(id, v);
            self.work.push(Job::Thumb {
                id,
                photo: id,
                edit,
                version: v,
            });
        }
        out
    }

    /// The back and forward buttons at the side of a mouse: back to the library, and forward to the photo.
    fn side_buttons(&mut self, ctx: &Context) {
        let (back, on, busy) = ctx.input(|i| {
            let p = &i.pointer;
            (
                p.button_pressed(PointerButton::Extra1),
                p.button_pressed(PointerButton::Extra2),
                // In the middle of a drag they would lose the change.
                p.primary_down(),
            )
        });
        if self.dialog.is_some() || busy || Popup::is_any_open(ctx) {
            return;
        }
        match self.mode {
            Mode::Edit if back => self.library(),
            Mode::Library if on && self.gliding.is_none() => self.start_edit(),
            _ => {}
        }
    }
    fn keys(&mut self, ctx: &Context) {
        if self.dialog.is_some() || ctx.text_edit_focused() {
            return;
        }
        let ed = self.mode == Mode::Edit;
        let crop = ed && self.ui.tool == Tool::Crop;
        let slider = ctx.memory(|m| m.focused().is_some());
        // Windows sends copy and paste as events, not as key presses.
        let (cp, ps, sh) = ctx.input(|i| {
            (
                i.events.iter().any(|e| matches!(e, Event::Copy)),
                i.events.iter().any(|e| matches!(e, Event::Paste(_))),
                i.modifiers.shift,
            )
        });
        if cp {
            self.copy();
        }
        if ps && !sh {
            self.paste();
        }
        let ev: Vec<(Key, Modifiers)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| {
                    if let Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = e
                    {
                        Some((*key, *modifiers))
                    } else {
                        None
                    }
                })
                .collect()
        });
        for (k, m) in ev {
            if m.command {
                match k {
                    Key::Z => self.undo(m.shift),
                    Key::Y => self.undo(true),
                    Key::C if !cp => self.copy(),
                    Key::V if m.shift => Dialog::paste(self),
                    Key::V if !ps => self.paste(),
                    Key::E if m.shift => self.export_again(),
                    Key::E => Dialog::export(self),
                    Key::R if m.shift => self.reset_all(),
                    Key::I => Dialog::add(self),
                    Key::Comma => self.dialog = Some(Dialog::Settings),
                    Key::A => self.sel = self.list().into_iter().collect(),
                    Key::U if ed => self.auto_tone(),
                    _ => {}
                }
                continue;
            }
            match k {
                Key::Delete | Key::Backspace if !ed && !self.sel.is_empty() => {
                    self.dialog = Some(Dialog::Remove(self.targets()));
                }
                Key::Y if ed => self.compare(if m.alt {
                    Compare::Top
                } else if m.shift {
                    Compare::Split
                } else {
                    Compare::Side
                }),
                Key::Escape if ed => {
                    if self.ui.pick.is_some() {
                        self.ui.pick = None
                    } else if self.full {
                        self.set_full(false)
                    } else if self.ui.tool != Tool::Adjust {
                        self.tool(Tool::Adjust)
                    } else {
                        self.library()
                    }
                }
                Key::Escape if self.gliding.is_some() || self.carry.is_some() => {}
                Key::Escape => self.sel.clear(),
                Key::O if crop => {
                    if m.shift {
                        self.ui.guide_turn = (self.ui.guide_turn + 1) % 4
                    } else {
                        self.ui.guide = (self.ui.guide + 1) % crate::edit::GUIDES.len()
                    }
                }
                Key::O if ed && self.ui.tool == Tool::Mask => self.ui.show_mask ^= true,
                Key::OpenBracket | Key::CloseBracket => {
                    let heal = self.ui.tool == Tool::Heal;
                    let v = if heal {
                        &mut self.ui.heal_size
                    } else {
                        &mut self.ui.brush
                    };
                    let k = if k == Key::OpenBracket { 0.85 } else { 1.18 };
                    *v = ((*v * k * 10.0).round() / 10.0).clamp(0.3, 30.0);
                }
                // The keys sit on the keyboard as the buttons sit on the screen.
                // Bottom left: the views.
                Key::Z => self.show(View::Cascade),
                Key::X => self.show(View::Days),
                Key::C => self.show(View::Folders),
                Key::V => self.compare_key(),
                Key::B => self.one_photo(),
                Key::N => self.next_sort(),
                // Top right: the tools, in the same order.
                Key::Q => self.tool_key(Tool::Adjust),
                Key::W => self.tool_key(Tool::Crop),
                Key::E => self.tool_key(Tool::Heal),
                Key::R => self.tool_key(Tool::Mask),
                Key::T if crop => self.swap_ratio(),
                Key::I if ed => self.pick(Pick::WhiteBalance),
                // Middle: pick, reject and clear, below the stars.
                Key::A | Key::P => self.flag_key(1),
                Key::S => self.flag_key(-1),
                Key::D | Key::U => self.flag(0),
                // Bottom right: zoom, filmstrip, original, full screen.
                Key::M if ed => {
                    self.ui.zoom = if self.ui.zoom == Zoom::Fit {
                        Zoom::Times(1.0)
                    } else {
                        Zoom::Fit
                    }
                }
                Key::Comma if ed => self.toggle_strip(),
                Key::Period | Key::Backslash if ed => {
                    self.ui.compare = Compare::One;
                    self.ui.peek ^= true;
                }
                Key::Questionmark => self.dialog = Some(Dialog::Keys),
                Key::Slash if m.shift => self.dialog = Some(Dialog::Keys),
                Key::G => self.library(),
                Key::Enter if !slider => {
                    if ed {
                        self.tool(Tool::Adjust)
                    } else {
                        self.start_edit()
                    }
                }
                Key::F | Key::Slash => {
                    if !ed {
                        self.start_edit();
                    }
                    if self.mode == Mode::Edit {
                        self.set_full(!self.full);
                    }
                }
                Key::J if ed => self.ui.clip = if self.ui.clip == 0 { 3 } else { 0 },
                Key::Tab => {
                    self.toggle_panels();
                    // Tab would also move the keyboard focus.
                    ctx.memory_mut(|m| {
                        if let Some(f) = m.focused() {
                            m.surrender_focus(f);
                        }
                    });
                }
                Key::ArrowRight if !slider => self.step(1),
                Key::ArrowLeft if !slider => self.step(-1),
                Key::Num6 => self.label(1),
                Key::Num7 => self.label(2),
                Key::Num8 => self.label(3),
                Key::Num9 => self.label(4),
                Key::Num0 => self.rate(0),
                Key::Num1 => self.rate(1),
                Key::Num2 => self.rate(2),
                Key::Num3 => self.rate(3),
                Key::Num4 => self.rate(4),
                Key::Num5 => self.rate(5),
                _ => {}
            }
        }
    }
    pub fn pick(&mut self, p: Pick) {
        self.ui.compare = Compare::One;
        self.ui.pick = if self.ui.pick == Some(p) {
            None
        } else {
            Some(p)
        };
        if self.ui.pick.is_some() {
            self.say(match p {
                Pick::WhiteBalance => "Click something that must be neutral grey",
                Pick::Level => "Drag along a line that must be level",
                _ => "Click a colour in the photo",
            });
        }
    }
}
impl eframe::App for App {
    fn on_exit(&mut self) {
        // The last changes, if their files are not written yet.
        let folder = self.work.edits.lock().unwrap().clone();
        let _ = self.cat.write_edit_files(&folder);
    }
    #[cfg(feature = "shots")]
    fn raw_input_hook(&mut self, _: &Context, raw: &mut RawInput) {
        crate::shots::input(self, raw)
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(feature = "shots")]
        self.shots.times.extend(_frame.info().cpu_usage);
        self.frame += 1;
        if let Some(t) = GRAPHICS_ERROR.lock().unwrap().take() {
            let first = t.lines().filter(|l| !l.trim().is_empty()).take(4);
            let first: Vec<&str> = first.map(str::trim).collect();
            self.say(format!("Graphics card problem: {}", first.join(" ")));
        }
        self.messages();
        self.free_memory();
        self.take_downloads();
        self.keep_edit_files();
        self.load_ahead();
        self.follow_links();
        if ctx.input(|i| i.pointer.primary_pressed()) {
            self.ui.pressed = ctx.input(|i| i.time);
        }
        #[cfg(feature = "shots")]
        crate::shots::run(self, &ctx);
        self.keys(&ctx);
        self.side_buttons(&ctx);
        if self.mode == Mode::Edit && self.cur.is_none_or(|c| !self.index.contains_key(&c)) {
            self.library();
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            if !self.drop_on_settings(&dropped) {
                Dialog::add_from(self, dropped);
            }
        }
        self.resize_edges(&ctx);
        if !self.full {
            self.top_bar(ui);
        }
        match self.mode {
            Mode::Library => self.library_view(ui),
            // Below, the bar and the panels are laid out by each screen.
            Mode::Edit => self.edit_view(ui),
        }
        self.dialogs(&ctx);
        self.toast(&ctx);
        // Forget work and textures that are off screen.
        if self.frame % 30 == 0 {
            self.forget_histories();
            for id in self.work.trim_thumbs(200) {
                if let Some(t) = self.thumbs.get_mut(&id) {
                    t.asked = None;
                    self.shown.remove(&id);
                }
            }
            // Keep the pictures on screen, and about two screens more.
            let now = self.frame;
            let seen = self.thumbs.values().filter(|t| t.used + 2 >= now).count();
            let most = (seen * 3).clamp(120, 400);
            if self.thumbs.len() > most {
                let f = self.frame;
                let mut v: Vec<(u64, i64)> = self
                    .thumbs
                    .iter()
                    .filter(|t| t.1.used + 2 < f && t.1.asked.is_none())
                    .map(|t| (t.1.used, *t.0))
                    .collect();
                v.sort();
                for (_, id) in v.into_iter().take(self.thumbs.len() - most) {
                    self.thumbs.remove(&id);
                    self.shown.remove(&id);
                }
            }
        }
    }
}
