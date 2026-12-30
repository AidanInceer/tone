//! Colours, fonts and icons. Greys are pure neutral, so they do not shift how photo colour looks.
use crate::skins::mix;
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2,
    Rect, Stroke, Theme, Ui, vec2,
};
use std::sync::RwLock;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub base: Color32,
    pub panel: Color32,
    pub head: Color32,
    pub stage: Color32,
    pub raise: Color32,
    pub line: Color32,
    pub track: Color32,
    pub ink: Color32,
    pub dim: Color32,
    pub accent: Color32,
}
impl From<[Color32; 10]> for Palette {
    fn from(c: [Color32; 10]) -> Self {
        let [
            base,
            panel,
            head,
            stage,
            raise,
            line,
            track,
            ink,
            dim,
            accent,
        ] = c;
        Self {
            base,
            panel,
            head,
            stage,
            raise,
            line,
            track,
            ink,
            dim,
            accent,
        }
    }
}
impl Palette {
    /// The ground of a chosen part, such as one of a few segments.
    pub fn chosen(&self) -> Color32 {
        mix(self.panel, self.ink, 0.155)
    }
}
/// The dark and the light theme in use.
static LOOKS: RwLock<[Option<Palette>; 2]> = RwLock::new([None; 2]);
/// Every line in the app has this width.
pub const LINE: f32 = 1.0;
/// Corner sizes: controls, and the trays that hold them.
pub const ROUND: u8 = 7;
pub const TRAY: u8 = 11;
/// Controls that cannot be used now: quiet, but still easy to recognise.
pub fn faint(ui: &Ui) -> Color32 {
    pal(ui).dim.gamma_multiply(0.5)
}
pub fn pal(ui: &Ui) -> Palette {
    look(ui.visuals().dark_mode)
}
pub fn look(dark: bool) -> Palette {
    let g = LOOKS.read().unwrap_or_else(|e| e.into_inner());
    g[usize::from(!dark)].unwrap_or_else(|| {
        let own = crate::skins::built_in();
        own.into_iter().find(|s| s.dark == dark).unwrap().look
    })
}

pub fn install(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    let rest = f
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (name, family) in [
        ("ui", FontFamily::Proportional),
        ("bold", FontFamily::Name("bold".into())),
    ] {
        let mut list = rest.clone();
        let own = crate::system::font(name == "bold");
        if let Some((own, b)) = own.and_then(|o| std::fs::read(&o.file).ok().map(|b| (o, b))) {
            let mut d = FontData::from_owned(b);
            if let Some(w) = own.weight {
                d.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", w)]);
            }
            f.font_data.insert(name.into(), d.into());
            list.insert(0, name.into());
        }
        f.families.insert(family, list);
    }
    ctx.set_fonts(f);
    dress(ctx, look(true), look(false));
}
/// Uses these two palettes from now on.
pub fn dress(ctx: &egui::Context, dark: Palette, light: Palette) {
    *LOOKS.write().unwrap_or_else(|e| e.into_inner()) = [Some(dark), Some(light)];
    for (t, p) in [(Theme::Dark, dark), (Theme::Light, light)] {
        ctx.style_mut_of(t, |s| {
            for (k, z) in [
                (egui::TextStyle::Body, 12.5),
                (egui::TextStyle::Button, 12.5),
                (egui::TextStyle::Small, 11.0),
                (egui::TextStyle::Heading, 24.0),
            ] {
                s.text_styles.insert(k, FontId::proportional(z));
            }
            s.spacing.item_spacing = vec2(4.0, 4.0);
            s.spacing.button_padding = vec2(9.0, 4.0);
            s.spacing.menu_margin = egui::Margin::same(6);
            s.spacing.interact_size.y = 26.0;
            s.spacing.scroll = egui::style::ScrollStyle {
                bar_width: 6.0,
                ..egui::style::ScrollStyle::floating()
            };
            // Fields to type in need an edge, also on a white dialog.
            s.visuals.text_edit_bg_color = Some(mix(
                p.panel,
                p.ink,
                if t == Theme::Dark { 0.06 } else { 0.04 },
            ));
            s.interaction.selectable_labels = false;
            // Hints come quickly, also while the mouse still moves.
            s.interaction.tooltip_delay = 0.12;
            s.interaction.tooltip_grace_time = 0.4;
            s.interaction.show_tooltips_only_when_still = false;
            let v = &mut s.visuals;
            v.panel_fill = p.panel;
            v.window_fill = p.panel;
            v.extreme_bg_color = p.raise;
            v.faint_bg_color = p.head;
            v.override_text_color = Some(p.ink);
            v.weak_text_color = Some(p.dim);
            v.window_stroke = Stroke::new(LINE, p.line);
            v.window_corner_radius = CornerRadius::same(14);
            v.menu_corner_radius = CornerRadius::same(10);
            v.selection.bg_fill = mix(p.panel, p.ink, 0.165);
            v.selection.stroke = Stroke::new(1.0, p.ink);
            let on = |a| {
                if t == Theme::Dark {
                    Color32::from_white_alpha(a)
                } else {
                    Color32::from_black_alpha(a)
                }
            };
            let r = CornerRadius::same(ROUND);
            for (w, fill, weak, line) in [
                (&mut v.widgets.noninteractive, p.panel, p.panel, p.line),
                (
                    &mut v.widgets.inactive,
                    p.track,
                    Color32::TRANSPARENT,
                    p.track,
                ),
                (&mut v.widgets.hovered, p.track, on(14), p.track),
                (&mut v.widgets.active, p.track, on(26), p.track),
                (&mut v.widgets.open, p.raise, on(20), p.track),
            ] {
                w.bg_fill = fill;
                w.weak_bg_fill = weak;
                w.bg_stroke = Stroke::new(1.0, line);
                w.fg_stroke = Stroke::new(1.0, p.ink);
                w.corner_radius = r;
                w.expansion = 0.0;
            }
            v.widgets.inactive.bg_stroke = Stroke::NONE;
            v.widgets.hovered.bg_stroke = Stroke::NONE;
            v.widgets.active.bg_stroke = Stroke::NONE;
        });
    }
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Icons on a 16 x 16 grid. M and L take absolute points, O takes centre and radius.
#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Import,
    Grid,
    Sliders,
    Flag,
    Undo,
    Redo,
    Copy,
    Paste,
    Crop,
    Heal,
    Mask,
    One,
    Side,
    Swap,
    Close,
    Straight,
    ChevronLeft,
    ChevronRight,
    Minimise,
    Maximise,
    Restore,
    Brush,
    Linear,
    Mirrored,
    Radial,
    Square,
    Luminance,
    Drop,
    Saturation,
    Detail,
    Eye,
    Full,
    Pick,
    TurnLeft,
    TurnRight,
    FlipH,
    FlipV,
    Clip,
    Plus,
    PanelLeft,
    PanelRight,
    Mosaic,
    Folder,
    Stack,
    Split,
    Sort,
    ChevronDown,
    None,
    PickFlag,
    RejectFlag,
    Gear,
    More,
    /** Half light, half dark, for themes. */
    Theme,
    /** A star with four points, for AI. */
    Spark,
    /** A keyboard. */
    Keys,
    /** A list with some lines ticked. */
    PasteSome,
    Film,
    Before,
    Link,
    Cloud,
    Camera,
    Heart,
    Star,
    Home,
    Mountain,
    Wave,
    Tree,
    Plane,
    Car,
    City,
    Person,
    Bird,
    Cup,
    Pencil,
}
impl Icon {
    fn path(self) -> &'static str {
        match self {
            Self::Import => "M8 2.5L8 10M5 7L8 10L11 7M3 13L13 13",
            Self::Grid => {
                "R2.5 2.5 4.5 4.5 1.3R9 2.5 4.5 4.5 1.3R2.5 9 4.5 4.5 1.3R9 9 4.5 4.5 1.3"
            }
            Self::Sliders => {
                "M2.5 5L8.6 5M12.4 5L13.5 5O10.5 5 1.9M2.5 11L3.600 11M7.400 11L13.500 11O5.500 11 1.900"
            }
            Self::Flag => "M4 13.500L4 3L12 3L10.200 5.800L12 8.600L4 8.600",
            Self::Straight => {
                "M1.800 8L14.200 8M4 11.500L4 12.500M8 10.500L8 13M12 11.500L12 12.500M5 5.500Q8 2.500 11 5.500"
            }
            Self::ChevronLeft => "M9.500 4L5.500 8L9.500 12",
            Self::ChevronRight => "M6.500 4L10.500 8L6.500 12",
            Self::Undo => {
                "M5.500 3L2.700 5.800L5.500 8.600M2.700 5.800L9.300 5.800Q13.300 5.800 13.300 9.500Q13.300 13 9.300 13L6.500 13"
            }
            Self::Redo => {
                "M10.500 3L13.300 5.800L10.500 8.600M13.300 5.800L6.700 5.800Q2.700 5.800 2.700 9.500Q2.700 13 6.700 13L9.500 13"
            }
            Self::Copy => {
                "R5.700 5.700 7.800 7.800 1.800M3.400 10.300Q2.500 10.300 2.500 9.300L2.500 4.200Q2.500 2.500 4.200 2.500L9.300 2.500Q10.300 2.500 10.300 3.400"
            }
            Self::Paste => "R3 3.500 10 10 1.800R5.700 2.200 4.600 2.800 1",
            Self::Crop => "M4.500 2L4.500 11.500L14 11.500M2 4.500L11.500 4.500L11.500 14",
            Self::Heal => {
                "M8.813 3.298L9.705 2.702L10.758 2.492L11.810 2.702L12.702 3.298L13.298 4.190L13.508 5.242L13.298 6.295L12.702 7.187L7.187 12.702L6.295 13.298L5.242 13.508L4.190 13.298L3.298 12.702L2.702 11.810L2.492 10.758L2.702 9.705L3.298 8.813L8.813 3.298M4.394 7.717L8.283 11.606M7.717 4.394L11.606 8.283D8.000 8.000 0.900"
            }
            Self::Mask => {
                "M13.731 6.598L13.858 7.294L13.900 8.000L13.858 8.706L13.731 9.402M13.044 11.061L12.641 11.642L12.172 12.172L11.642 12.641L11.061 13.044M9.402 13.731L8.706 13.858L8.000 13.900L7.294 13.858L6.598 13.731M4.939 13.044L4.358 12.641L3.828 12.172L3.359 11.642L2.956 11.061M2.269 9.402L2.142 8.706L2.100 8.000L2.142 7.294L2.269 6.598M2.956 4.939L3.359 4.358L3.828 3.828L4.358 3.359L4.939 2.956M6.598 2.269L7.294 2.142L8.000 2.100L8.706 2.142L9.402 2.269M11.061 2.956L11.642 3.359L12.172 3.828L12.641 4.358L13.044 4.939D8 8 2.700"
            }
            Self::One => "R2.500 3.500 11 9 2",
            Self::Side => "R1.800 3 5.500 10 1R8.700 3 5.500 10 1",
            Self::Maximise => "R4 4 8 8 1.500",
            Self::Restore => {
                "R3.500 5.500 7 7 1.500M6 3.500L11 3.500Q12.500 3.500 12.500 5L12.500 10"
            }
            Self::Minimise => "M4 8L12 8",
            Self::Swap => "M3 6L13 6L10.500 3.500M13 10L3 10L5.500 12.500",
            Self::Close => "M4.200 4.200L11.800 11.800M11.800 4.200L4.200 11.800",
            Self::Eye => "M1.800 8Q8 0.800 14.200 8Q8 15.200 1.800 8O8 8 1.900",
            Self::Full => {
                "M2.800 6L2.800 4.300Q2.800 2.800 4.300 2.800L6 2.800M10 2.800L11.700 2.800Q13.200 2.800 13.200 4.300L13.200 6M13.200 10L13.200 11.700Q13.200 13.200 11.700 13.200L10 13.200M6 13.200L4.300 13.200Q2.800 13.200 2.800 11.700L2.800 10"
            }
            Self::Pick => {
                "M10.800 2.700L13.300 5.200L11 7.500L8.500 5L10.800 2.700M9.200 6.800L4.200 11.800L2.900 13.100L4.200 11.800L3.700 11.300L8.900 6.100"
            }
            Self::TurnLeft => {
                "M5.500 3.200L3 5.700L5.500 8.200M3 5.700L9 5.700Q13 5.700 13 9.200Q13 12.700 9 12.700L7 12.700"
            }
            Self::TurnRight => {
                "M10.500 3.200L13 5.700L10.500 8.200M13 5.700L7 5.700Q3 5.700 3 9.200Q3 12.700 7 12.700L9 12.700"
            }
            Self::FlipH => {
                "M8 2.500L8 13.500M5.800 5L2.500 11.500L5.800 11.500L5.800 5M10.200 5L13.500 11.500L10.200 11.500L10.200 5"
            }
            Self::FlipV => {
                "M2.500 8L13.500 8M5 5.800L11.500 2.500L11.500 5.800L5 5.800M5 10.200L11.500 13.500L11.500 10.200L5 10.200"
            }
            Self::Mosaic => {
                "R2.500 2.500 4.500 6.500 1.300R9 2.500 4.500 3.500 1.300R2.500 11 4.500 2.500 1.100R9 8 4.500 5.500 1.300"
            }
            Self::Folder => {
                "M2.300 5.800L2.300 11.500Q2.300 13 3.800 13L12.200 13Q13.700 13 13.700 11.500L13.700 6.500Q13.700 5 12.200 5L8 5L6.500 3.200L3.600 3.200Q2.300 3.200 2.300 4.600L2.300 5.800"
            }
            Self::Stack => "R3 1.800 10 5.500 1R3 8.700 10 5.500 1",
            Self::Split => "R2.500 3.500 11 9 2M8 2L8 14",
            Self::Sort => "M2.500 4.500L13.500 4.500M2.500 8L10.500 8M2.500 11.500L7 11.500",
            Self::ChevronDown => "M4 6.300L8 10.300L12 6.300",
            Self::None => "",
            Self::PickFlag => {
                "M3.500 13.700L3.500 3L13 3L13 9.500L3.500 9.500M6.200 6.200L7.800 7.700L10.500 4.900"
            }
            Self::RejectFlag => {
                "M3.500 13.700L3.500 3L13 3L13 9.500L3.500 9.500M6.900 4.900L9.700 7.600M9.700 4.900L6.900 7.600"
            }
            Self::Gear => {
                "O8 8 4.600O8 8 1.700M13.00 8.00L14.40 8.00M11.54 11.54L12.53 12.53M8.00 13.00L8.00 14.40M4.46 11.54L3.47 12.53M3.00 8.00L1.60 8.00M4.46 4.46L3.47 3.47M8.00 3.00L8.00 1.60M11.54 4.46L12.53 3.47"
            }
            Self::Theme => {
                "O8 8 5.700M8 3.4L11.194 3.4M8 4.7L12.524 4.7M8 6L13.231 6M8 7.3L13.556 7.3M8 8.6L13.568 8.6M8 9.9L13.268 9.9M8 11.2L12.596 11.2M8 12.5L11.333 12.5"
            }
            Self::Spark => {
                "M7 2Q7.600 7.400 13 8Q7.600 8.600 7 14Q6.400 8.600 1 8Q6.400 7.400 7 2M13 1.500L13 4.500M11.500 3L14.500 3"
            }
            Self::Keys => {
                "R1.500 4 13 8 1.800M4.200 6.500L4.300 6.500M7 6.500L7.100 6.500M9.800 6.500L9.900 6.500M5 9.500L11 9.500"
            }
            Self::PasteSome => {
                "M2.500 4.200L3.800 5.500L6 3M2.500 11.200L3.800 12.500L6 10M8.500 4.500L13.500 4.500M8.500 11.500L13.500 11.500"
            }
            Self::More => "D3.200 8 1.350D8 8 1.350D12.800 8 1.350",
            Self::Film => "R2 3 12 10 2M2 9.500L14 9.500M6 9.500L6 13M10 9.500L10 13",
            Self::Before => {
                "M6.500 3.500L4 3.500Q2.500 3.500 2.500 5L2.500 11Q2.500 12.500 4 12.500L6.500 12.500M8 2L8 14M9.500 3.500L12 3.500Q13.500 3.500 13.500 5L13.500 11Q13.500 12.500 12 12.500L9.500 12.500M10.700 6L10.700 10"
            }
            Self::Link => {
                "M6.700 9.300L9.300 6.700M7.300 4.900L8.700 3.500Q10.600 1.900 12.400 3.600Q14.100 5.400 12.500 7.300L11.100 8.700M8.700 11.100L7.300 12.500Q5.400 14.100 3.600 12.400Q1.900 10.600 3.500 8.700L4.900 7.300"
            }
            Self::Cloud => {
                "M4.700 12.300Q2 12.300 2 9.900Q2 7.700 4.300 7.500Q4.800 4 8.100 4Q11.200 4 11.700 7.300Q14 7.500 14 9.800Q14 12.300 11.400 12.300L4.700 12.300"
            }
            Self::Pencil => {
                "M2.700 13.300L3.500 10L10.600 2.900Q11.700 1.900 12.800 3.000Q14.100 4.300 13.100 5.400L6.000 12.500L2.700 13.300M9.200 4.400L11.600 6.800"
            }
            Self::Camera => {
                "R2 4.500 12 8.500 1.800O8 8.700 2.500M5.700 4.500L6.700 2.800L9.300 2.800L10.300 4.500"
            }
            Self::Heart => {
                "M8 13L3 8.200Q1.300 6 3 4.200Q5.300 2.400 8 5.200Q10.700 2.400 13 4.200Q14.700 6 13 8.200L8 13"
            }
            Self::Star => {
                "M8 2L9.800 5.900L14 6.400L10.900 9.300L11.700 13.500L8 11.400L4.300 13.500L5.100 9.300L2 6.400L6.200 5.900L8 2"
            }
            Self::Home => {
                "M2.300 7.700L8 2.700L13.700 7.700M4 6.500L4 13L12 13L12 6.500M6.700 13L6.700 9.300L9.300 9.300L9.300 13"
            }
            Self::Mountain => {
                "M1.800 12.800L6.300 4.500L9 9.300L10.500 7L14.200 12.800L1.800 12.800"
            }
            Self::Wave => {
                "M1.800 6.500Q4 3.800 6 6.300Q8 8.800 10 6.300Q12 3.800 14.200 6.500M1.800 11Q4 8.300 6 10.800Q8 13.300 10 10.800Q12 8.300 14.200 11"
            }
            Self::Tree => {
                "M8 14L8 11M8 1.800L4.700 6.300L6.200 6.300L3.300 11L12.700 11L9.800 6.300L11.300 6.300L8 1.800"
            }
            Self::Plane => {
                "M8 1.800Q9 2.300 9 4L9 6.300L14 9.300L14 10.700L9 9.300L9 12L10.700 13.300L10.700 14.200L8 13.500L5.300 14.200L5.300 13.300L7 12L7 9.300L2 10.700L2 9.300L7 6.300L7 4Q7 2.300 8 1.800"
            }
            Self::Car => {
                "M2 11.500L2 8.500L3.500 7.800L5 4.500L11 4.500L12.500 7.800L14 8.500L14 11.500L2 11.500M3.500 7.800L12.500 7.800O4.800 11.700 1.200O11.200 11.700 1.200"
            }
            Self::City => {
                "M2.500 13.500L2.500 6.500L7 6.500L7 13.500M7 13.500L7 2.500L13 2.500L13 13.500M1.800 13.500L14.200 13.500M9.300 5.300L10.700 5.300M9.300 8L10.700 8M9.300 10.700L10.700 10.700"
            }
            Self::Person => {
                "O8 5 2.500M3.200 13.500Q3.200 9.300 8 9.300Q12.800 9.300 12.800 13.500"
            }
            Self::Bird => "M1.800 6.500Q5 4 8 8Q11 4 14.200 6.500M8 8L8 9.500",
            Self::Cup => {
                "M3 5L11 5L11 9.500Q11 12.500 8 12.500L6 12.500Q3 12.500 3 9.500L3 5M11 6.300Q13.700 6 13.700 7.900Q13.700 9.900 11 9.600"
            }
            Self::Plus => "M8 3L8 13M3 8L13 8",
            Self::PanelLeft => "R2 3 12 10 2M6.200 3L6.200 13",
            Self::PanelRight => "R2 3 12 10 2M9.800 3L9.800 13",
            Self::Clip => "M8 3.500L13.300 12.500L2.700 12.500L8 3.500",
            Self::Brush => {
                "M13 3L7.300 8.700M6 8.500Q8 8.500 7.700 10.300Q7.200 13 3 13Q4.300 12 4.200 10.500Q4.200 8.700 6 8.500"
            }
            Self::Linear => "R2.500 2.500 11 11 2M2.500 6L13.500 6M5 9L11 9M7 11.300L9 11.300",
            Self::Mirrored => {
                "R2.500 2.500 11 11 2M4.500 8L11.500 8M6 5.300L10 5.300M6 10.700L10 10.700"
            }
            Self::Radial => "O8 8 5.700O8 8 2.500",
            Self::Square => "R2.500 4 11 8 2R5.500 6.500 5 3 1",
            Self::Luminance => {
                "O8 8 2.700M8 1.800L8 2.900M8 13.100L8 14.200M1.800 8L2.900 8M13.100 8L14.200 8M3.600 3.600L4.400 4.400M11.600 11.600L12.400 12.400M3.600 12.400L4.400 11.600M11.600 4.400L12.400 3.600"
            }
            Self::Drop => {
                "M8 2.300Q12.300 7 12.300 9.500Q12.300 13.600 8 13.600Q3.700 13.600 3.700 9.500Q3.700 7 8 2.300"
            }
            Self::Saturation => "O6 6.500 3.500O10 6.500 3.500O8 10 3.500",
            Self::Detail => "M2.500 10L5 5L7 11L9 4L11 10L13.500 6.500",
        }
    }
}
/// Draws an icon with even, round-ended lines.
pub fn icon(p: &Painter, r: Rect, i: Icon, colour: Color32) {
    let k = r.width() / 16.0;
    let s = Stroke::new(1.35 * k.max(0.85), colour);
    let mut line: Vec<Pos2> = vec![];
    let path = i.path();
    let cut = |v: &mut Vec<Pos2>| {
        if v.len() > 1 {
            for q in v.iter() {
                p.circle_filled(*q, s.width / 2.0, colour);
            }
            p.line(std::mem::take(v), s);
        }
        v.clear();
    };
    let mut at = 0;
    while at < path.len() {
        let c = path.as_bytes()[at];
        let end = path[at + 1..]
            .find(|c: char| c.is_ascii_uppercase())
            .map_or(path.len(), |n| at + 1 + n);
        let v: Vec<f32> = path[at + 1..end]
            .split(' ')
            .filter_map(|x| x.parse().ok())
            .collect();
        let to = |x: f32, y: f32| r.min + vec2(x, y) * k;
        match c {
            b'D' => {
                cut(&mut line);
                p.circle_filled(to(v[0], v[1]), v[2] * k, colour);
            }
            b'O' => {
                cut(&mut line);
                p.circle_stroke(to(v[0], v[1]), v[2] * k, s);
            }
            b'R' => {
                cut(&mut line);
                p.rect_stroke(
                    Rect::from_min_size(to(v[0], v[1]), vec2(v[2], v[3]) * k),
                    v[4] * k,
                    s,
                    egui::StrokeKind::Middle,
                );
            }
            b'M' => {
                cut(&mut line);
                line.push(to(v[0], v[1]));
            }
            b'Q' => {
                let (a, b, c) = (*line.last().unwrap(), to(v[0], v[1]), to(v[2], v[3]));
                line.extend((1..=8).map(|i| {
                    let t = i as f32 / 8.0;
                    a.lerp(b, t).lerp(b.lerp(c, t), t)
                }));
            }
            _ => line.push(to(v[0], v[1])),
        }
        at = end;
    }
    cut(&mut line);
}

/// The logo without its square: a circle, half light and half dark, with a T that changes sides in
/// the middle. `ground` is the colour behind it. The shape matches icon.py.
pub fn logo(p: &Painter, r: Rect, ink: Color32, ground: Color32) {
    // The circle fills the box. Lines of the T sit on whole pixels, so that it is sharp when it is small.
    let px = p.ctx().pixels_per_point();
    let snap = |v: f32| (v * px).round() / px;
    let k = r.width() / 47.0;
    let c = Pos2::new(snap(r.center().x), snap(r.center().y));
    let (rad, w) = (21.0 * k, (3.5 * k).max(1.5));
    p.circle_stroke(c, rad, Stroke::new(w, ink));
    // The half goes on top and reaches into the ring, so that no seam shows.
    let half = (0..=48).map(|i| (i as f32 / 48.0 * 180.0 - 90.0).to_radians());
    let half = half
        .map(|a| c + vec2(a.cos(), a.sin()) * (rad + w / 2.0))
        .collect();
    p.add(egui::Shape::convex_polygon(half, ink, Stroke::NONE));
    let [wide, stem, top, bottom, bar] = [13.3, 5.2, -12.5, 14.0, 8.0].map(|v| snap(v * k));
    for (side, colour) in [(-1.0, ink), (1.0, ground)] {
        for (x, y0, y1) in [(wide, top, top + bar), (stem, top, bottom)] {
            let a = c + vec2(0.0, y0);
            let b = c + vec2(side * x, y1);
            p.rect_filled(Rect::from_two_pos(a, b), 0.0, colour);
        }
    }
}
