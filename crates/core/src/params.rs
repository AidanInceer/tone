//! Every adjustable value, described once. The UI, shader and copy/paste all read this table.
use crate::lens::LensFit;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum Section {
    Profile,
    WhiteBalance,
    Light,
    Presence,
    ToneCurve,
    ColourMixer,
    ColourGrading,
    Detail,
    Lens,
    Transform,
    Effects,
    Calibration,
    Crop,
    Healing,
    Masks,
}

impl Section {
    pub const ALL: [Section; 15] = [
        Self::Profile,
        Self::WhiteBalance,
        Self::Light,
        Self::Presence,
        Self::ToneCurve,
        Self::ColourMixer,
        Self::ColourGrading,
        Self::Detail,
        Self::Lens,
        Self::Transform,
        Self::Effects,
        Self::Calibration,
        Self::Crop,
        Self::Healing,
        Self::Masks,
    ];
    pub fn label(self) -> &'static str {
        [
            "Profile",
            "White balance",
            "Light",
            "Presence",
            "Tone curve",
            "Colour mixer",
            "Colour grading",
            "Detail",
            "Lens corrections",
            "Transform",
            "Effects",
            "Calibration",
            "Crop",
            "Healing",
            "Masks",
        ][self as usize]
    }
    /// Crop, healing and masks belong to one photo, so bulk paste leaves them out by default.
    pub fn per_photo(self) -> bool {
        matches!(self, Self::Crop | Self::Healing | Self::Masks)
    }
}

pub struct ParamSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub default: f32,
    /** The shader receives value / scale. */
    pub scale: f32,
    pub section: Section,
}

macro_rules! params { ($( $sec:ident { $( $id:ident $key:literal $label:literal $min:literal $max:literal $step:literal $def:literal / $scale:literal; )* } )*) => {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)] #[repr(u8)] pub enum Param { $($($id,)*)* }
    pub static SPECS: &[ParamSpec] = &[ $($( ParamSpec { key: $key, label: $label, min: $min, max: $max, step: $step, default: $def, scale: $scale, section: Section::$sec }, )*)* ];
    impl Param { pub const ALL: &'static [Param] = &[ $($(Param::$id,)*)* ]; }
} }

params! {
    Profile { ProfileAmount "pamt" "Amount" 0.0 200.0 1.0 100.0 / 100.0; }
    WhiteBalance { Temp "temp" "Temperature" -100.0 100.0 1.0 0.0 / 100.0; Tint "tint" "Tint" -100.0 100.0 1.0 0.0 / 100.0; }
    Light {
        Exposure "exp" "Exposure" -5.0 5.0 0.05 0.0 / 1.0; Contrast "con" "Contrast" -100.0 100.0 1.0 0.0 / 100.0;
        Highlights "hi" "Highlights" -100.0 100.0 1.0 0.0 / 100.0; Shadows "sh" "Shadows" -100.0 100.0 1.0 0.0 / 100.0;
        Whites "wh" "Whites" -100.0 100.0 1.0 0.0 / 100.0; Blacks "bl" "Blacks" -100.0 100.0 1.0 0.0 / 100.0;
    }
    Presence {
        Texture "tex" "Texture" -100.0 100.0 1.0 0.0 / 100.0; Clarity "cla" "Clarity" -100.0 100.0 1.0 0.0 / 100.0; Dehaze "deh" "Dehaze" -100.0 100.0 1.0 0.0 / 100.0;
        Vibrance "vib" "Vibrance" -100.0 100.0 1.0 0.0 / 100.0; Saturation "sat" "Saturation" -100.0 100.0 1.0 0.0 / 100.0;
    }
    ToneCurve {
        CurveHighlights "ph" "Highlights" -100.0 100.0 1.0 0.0 / 100.0; CurveLights "pl" "Lights" -100.0 100.0 1.0 0.0 / 100.0;
        CurveDarks "pd" "Darks" -100.0 100.0 1.0 0.0 / 100.0; CurveShadows "ps" "Shadows" -100.0 100.0 1.0 0.0 / 100.0;
        CurveSaturation "rsat" "Saturation" -100.0 100.0 1.0 0.0 / 100.0;
    }
    ColourMixer {
        HueRed "h0" "Red" -100.0 100.0 1.0 0.0 / 100.0; HueOrange "h1" "Orange" -100.0 100.0 1.0 0.0 / 100.0; HueYellow "h2" "Yellow" -100.0 100.0 1.0 0.0 / 100.0; HueGreen "h3" "Green" -100.0 100.0 1.0 0.0 / 100.0;
        HueAqua "h4" "Aqua" -100.0 100.0 1.0 0.0 / 100.0; HueBlue "h5" "Blue" -100.0 100.0 1.0 0.0 / 100.0; HuePurple "h6" "Purple" -100.0 100.0 1.0 0.0 / 100.0; HueMagenta "h7" "Magenta" -100.0 100.0 1.0 0.0 / 100.0;
        SatRed "s0" "Red" -100.0 100.0 1.0 0.0 / 100.0; SatOrange "s1" "Orange" -100.0 100.0 1.0 0.0 / 100.0; SatYellow "s2" "Yellow" -100.0 100.0 1.0 0.0 / 100.0; SatGreen "s3" "Green" -100.0 100.0 1.0 0.0 / 100.0;
        SatAqua "s4" "Aqua" -100.0 100.0 1.0 0.0 / 100.0; SatBlue "s5" "Blue" -100.0 100.0 1.0 0.0 / 100.0; SatPurple "s6" "Purple" -100.0 100.0 1.0 0.0 / 100.0; SatMagenta "s7" "Magenta" -100.0 100.0 1.0 0.0 / 100.0;
        LumRed "l0" "Red" -100.0 100.0 1.0 0.0 / 100.0; LumOrange "l1" "Orange" -100.0 100.0 1.0 0.0 / 100.0; LumYellow "l2" "Yellow" -100.0 100.0 1.0 0.0 / 100.0; LumGreen "l3" "Green" -100.0 100.0 1.0 0.0 / 100.0;
        LumAqua "l4" "Aqua" -100.0 100.0 1.0 0.0 / 100.0; LumBlue "l5" "Blue" -100.0 100.0 1.0 0.0 / 100.0; LumPurple "l6" "Purple" -100.0 100.0 1.0 0.0 / 100.0; LumMagenta "l7" "Magenta" -100.0 100.0 1.0 0.0 / 100.0;
        GreyRed "bw0" "Red" -100.0 100.0 1.0 0.0 / 100.0; GreyOrange "bw1" "Orange" -100.0 100.0 1.0 0.0 / 100.0; GreyYellow "bw2" "Yellow" -100.0 100.0 1.0 0.0 / 100.0; GreyGreen "bw3" "Green" -100.0 100.0 1.0 0.0 / 100.0;
        GreyAqua "bw4" "Aqua" -100.0 100.0 1.0 0.0 / 100.0; GreyBlue "bw5" "Blue" -100.0 100.0 1.0 0.0 / 100.0; GreyPurple "bw6" "Purple" -100.0 100.0 1.0 0.0 / 100.0; GreyMagenta "bw7" "Magenta" -100.0 100.0 1.0 0.0 / 100.0;
    }
    ColourGrading {
        ShadowHue "gsh" "Shadows hue" 0.0 360.0 1.0 0.0 / 1.0; ShadowSat "gss" "Shadows tint" 0.0 100.0 1.0 0.0 / 100.0; ShadowLum "gsl" "Shadows luminance" -100.0 100.0 1.0 0.0 / 100.0;
        MidHue "gmh" "Midtones hue" 0.0 360.0 1.0 0.0 / 1.0; MidSat "gms" "Midtones tint" 0.0 100.0 1.0 0.0 / 100.0; MidLum "gml" "Midtones luminance" -100.0 100.0 1.0 0.0 / 100.0;
        HighHue "ghh" "Highlights hue" 0.0 360.0 1.0 0.0 / 1.0; HighSat "ghs" "Highlights tint" 0.0 100.0 1.0 0.0 / 100.0; HighLum "ghl" "Highlights luminance" -100.0 100.0 1.0 0.0 / 100.0;
        GlobalHue "ggh" "Global hue" 0.0 360.0 1.0 0.0 / 1.0; GlobalSat "ggs" "Global tint" 0.0 100.0 1.0 0.0 / 100.0; GlobalLum "ggl" "Global luminance" -100.0 100.0 1.0 0.0 / 100.0;
        GradeBlend "gbl" "Blending" 0.0 100.0 1.0 50.0 / 100.0; GradeBalance "gba" "Balance" -100.0 100.0 1.0 0.0 / 100.0;
    }
    Detail {
        Sharpen "shp" "Amount" 0.0 150.0 1.0 0.0 / 100.0; SharpenRadius "shr" "Radius" 0.5 3.0 0.1 1.0 / 1.0; SharpenDetail "shd" "Detail" 0.0 100.0 1.0 25.0 / 100.0; SharpenMask "shm" "Masking" 0.0 100.0 1.0 0.0 / 100.0;
        AiNoise "ain" "Amount" 0.0 100.0 1.0 0.0 / 100.0;
        Noise "nr" "Amount" 0.0 100.0 1.0 0.0 / 100.0; NoiseDetail "nrd" "Detail" 0.0 100.0 1.0 50.0 / 100.0; NoiseContrast "nrc" "Contrast" 0.0 100.0 1.0 0.0 / 100.0;
        ColourNoise "cn" "Amount" 0.0 100.0 1.0 0.0 / 100.0; ColourNoiseDetail "cnd" "Detail" 0.0 100.0 1.0 50.0 / 100.0; ColourNoiseSmooth "cns" "Smoothness" 0.0 100.0 1.0 50.0 / 100.0;
    }
    Lens {
        Distortion "ldist" "Distortion" -100.0 100.0 1.0 0.0 / 100.0; LensVignette "lvig" "Vignetting" -100.0 100.0 1.0 0.0 / 100.0; LensVignetteMid "lvm" "Midpoint" 0.0 100.0 1.0 50.0 / 100.0;
        ProfileDistortion "lpd" "Distortion" 0.0 200.0 1.0 100.0 / 100.0; ProfileVignette "lpv" "Vignetting" 0.0 200.0 1.0 100.0 / 100.0;
        FringeRed "car" "Red, cyan" -100.0 100.0 1.0 0.0 / 100.0; FringeBlue "cab" "Blue, yellow" -100.0 100.0 1.0 0.0 / 100.0;
        DefringePurple "dfp" "Purple fringe" 0.0 20.0 1.0 0.0 / 20.0; DefringeGreen "dfg" "Green fringe" 0.0 20.0 1.0 0.0 / 20.0;
    }
    Transform {
        Vertical "tv" "Vertical" -100.0 100.0 1.0 0.0 / 100.0; Horizontal "th" "Horizontal" -100.0 100.0 1.0 0.0 / 100.0; Rotate "trot" "Rotate" -10.0 10.0 0.1 0.0 / 1.0;
        Aspect "tasp" "Aspect" -100.0 100.0 1.0 0.0 / 100.0; Scale "tsc" "Scale" 50.0 150.0 1.0 100.0 / 100.0; OffsetX "tx" "X offset" -100.0 100.0 1.0 0.0 / 100.0; OffsetY "ty" "Y offset" -100.0 100.0 1.0 0.0 / 100.0;
    }
    Effects {
        Vignette "vig" "Amount" -100.0 100.0 1.0 0.0 / 100.0; VignetteMid "vmid" "Midpoint" 0.0 100.0 1.0 50.0 / 100.0; VignetteRound "vrnd" "Roundness" -100.0 100.0 1.0 0.0 / 100.0;
        VignetteFeather "vfe" "Feather" 0.0 100.0 1.0 50.0 / 100.0; VignetteHighlights "vhi" "Highlights" 0.0 100.0 1.0 0.0 / 100.0;
        Grain "gr" "Amount" 0.0 100.0 1.0 0.0 / 100.0; GrainSize "grs" "Size" 0.0 100.0 1.0 25.0 / 100.0; GrainRough "grr" "Roughness" 0.0 100.0 1.0 50.0 / 100.0;
    }
    Calibration {
        ShadowTint "kst" "Shadows tint" -100.0 100.0 1.0 0.0 / 100.0; RedHue "krh" "Red hue" -100.0 100.0 1.0 0.0 / 100.0; RedSat "krs" "Red saturation" -100.0 100.0 1.0 0.0 / 100.0;
        GreenHue "kgh" "Green hue" -100.0 100.0 1.0 0.0 / 100.0; GreenSat "kgs" "Green saturation" -100.0 100.0 1.0 0.0 / 100.0; BlueHue "kbh" "Blue hue" -100.0 100.0 1.0 0.0 / 100.0; BlueSat "kbs" "Blue saturation" -100.0 100.0 1.0 0.0 / 100.0;
    }
    Crop { Angle "ang" "Angle" -45.0 45.0 0.1 0.0 / 1.0; }
}

impl Param {
    pub fn spec(self) -> &'static ParamSpec {
        &SPECS[self as usize]
    }
    pub fn from_key(key: &str) -> Option<Param> {
        Self::ALL.iter().copied().find(|p| p.spec().key == key)
    }
    /// The parameter `n` places after this one in the table. Used for colour bands.
    pub fn nth(self, n: usize) -> Param {
        Self::ALL[self as usize + n]
    }
    pub fn format(self, v: f32) -> String {
        let s = self.spec();
        format_value(v, s.min, s.step)
    }
}
pub fn format_value(v: f32, min: f32, step: f32) -> String {
    let d = if step < 0.1 {
        2
    } else if step < 1.0 {
        1
    } else {
        0
    };
    let sign = if v > 0.0 && min < 0.0 { "+" } else { "" };
    format!("{sign}{:.d$}", if v == 0.0 { 0.0 } else { v })
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub const FULL: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Profile {
    #[default]
    Standard,
    Vivid,
    Landscape,
    Portrait,
    Neutral,
    Flat,
}
impl Profile {
    pub const ALL: [Profile; 6] = [
        Self::Standard,
        Self::Vivid,
        Self::Landscape,
        Self::Portrait,
        Self::Neutral,
        Self::Flat,
    ];
    pub fn label(self) -> &'static str {
        [
            "Standard",
            "Vivid",
            "Landscape",
            "Portrait",
            "Neutral",
            "Flat",
        ][self as usize]
    }
    /// (contrast, saturation) at 100 %.
    pub fn look(self) -> (f32, f32) {
        [
            (0.0, 0.0),
            (0.18, 0.22),
            (0.10, 0.16),
            (-0.06, -0.04),
            (-0.18, -0.12),
            (-0.4, -0.2),
        ][self as usize]
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VignetteStyle {
    #[default]
    HighlightPriority,
    ColourPriority,
    PaintOverlay,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointColour {
    pub hue: f32,
    pub sat: f32,
    pub lum: f32,
    pub range: f32,
    pub d_hue: f32,
    pub d_sat: f32,
    pub d_lum: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpotKind {
    Heal,
    Clone,
    RedEye,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub kind: SpotKind,
    pub at: [f32; 2],
    pub from: [f32; 2],
    pub size: f32,
    pub feather: f32,
    pub opacity: f32,
    /// Spots painted in one go share a number. They move together.
    #[serde(default)]
    pub stroke: u32,
}

/// An object to take out of the photo. The area is filled from the rest of the photo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Removal {
    /// Dabs as x, y, radius.
    pub dabs: Vec<[f32; 3]>,
    /// Each number gives a different fill.
    #[serde(default)]
    pub seed: u32,
    /// Where to copy from. `None` looks everywhere around the object.
    #[serde(default)]
    pub source: Option<[f32; 2]>,
    /// Filled by the model on this PC, in place of texture from the photo.
    #[serde(default)]
    pub ai: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MaskShape {
    /// Full strength at `a`, none at `b`.
    Linear {
        a: [f32; 2],
        b: [f32; 2],
    },
    /// A band: full strength at `a`, fading out to both sides at the distance of `b`.
    Mirrored {
        a: [f32; 2],
        b: [f32; 2],
    },
    Radial {
        centre: [f32; 2],
        radius: [f32; 2],
    },
    Rectangle {
        centre: [f32; 2],
        radius: [f32; 2],
    },
    Luminance {
        from: f32,
        to: f32,
    },
    /// How strong the colour is, from grey to vivid.
    Saturation {
        from: f32,
        to: f32,
    },
    /// How much fine detail there is, from smooth to textured.
    Detail {
        from: f32,
        to: f32,
    },
    Colour {
        rgb: [f32; 3],
        range: f32,
    },
    /// Dabs as x, y, radius. A negative radius erases.
    Brush {
        dabs: Vec<[f32; 3]>,
    },
    Whole,
}
impl MaskShape {
    /// Every shape at its starting values, in menu order.
    pub fn all() -> [MaskShape; 10] {
        let (centre, radius) = ([0.5, 0.5], [0.25, 0.28]);
        [
            Self::Brush { dabs: vec![] },
            Self::Linear {
                a: [0.5, 0.08],
                b: [0.5, 0.55],
            },
            Self::Mirrored {
                a: [0.5, 0.5],
                b: [0.5, 0.72],
            },
            Self::Radial { centre, radius },
            Self::Rectangle { centre, radius },
            Self::Luminance {
                from: 60.0,
                to: 100.0,
            },
            Self::Colour {
                rgb: [0.5; 3],
                range: 35.0,
            },
            Self::Saturation {
                from: 40.0,
                to: 100.0,
            },
            Self::Detail {
                from: 30.0,
                to: 100.0,
            },
            Self::Whole,
        ]
    }
    pub fn label(&self) -> &'static str {
        match self {
            Self::Linear { .. } => "Linear",
            Self::Mirrored { .. } => "Mirrored",
            Self::Radial { .. } => "Radial",
            Self::Rectangle { .. } => "Rectangle",
            Self::Luminance { .. } => "Luminance",
            Self::Saturation { .. } => "Saturation",
            Self::Detail { .. } => "Detail",
            Self::Colour { .. } => "Colour",
            Self::Brush { .. } => "Brush",
            Self::Whole => "Whole photo",
        }
    }
    pub fn has_feather(&self) -> bool {
        !matches!(
            self,
            Self::Linear { .. } | Self::Colour { .. } | Self::Whole
        )
    }
}
/// Local adjustments, in shader order. Labels and ranges come from the global parameter of the same name.
pub const LOCAL: [Param; 16] = [
    Param::Exposure,
    Param::Contrast,
    Param::Highlights,
    Param::Shadows,
    Param::Whites,
    Param::Blacks,
    Param::Temp,
    Param::Tint,
    Param::Saturation,
    Param::Clarity,
    Param::Texture,
    Param::Dehaze,
    Param::Vibrance,
    Param::Sharpen,
    Param::Noise,
    Param::Grain,
];
/// How a part of a mask joins the parts before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Combine {
    #[default]
    Add,
    Subtract,
    Intersect,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaskPart {
    #[serde(default)]
    pub combine: Combine,
    pub shape: MaskShape,
    pub feather: f32,
    #[serde(default)]
    pub invert: bool,
    /// Brush only, 0 to 100: how closely the paint keeps to the colours under the brush.
    #[serde(default)]
    pub edges: f32,
    /// Radial and rectangle only: turned clockwise, in degrees.
    #[serde(default)]
    pub angle: f32,
}
impl MaskPart {
    pub fn new(shape: MaskShape, combine: Combine) -> Self {
        // New brushes keep to the edges of the subject.
        let edges = if matches!(shape, MaskShape::Brush { .. }) {
            60.0
        } else {
            0.0
        };
        Self {
            combine,
            shape,
            feather: 50.0,
            invert: false,
            edges,
            angle: 0.0,
        }
    }
}
/// One or more shapes joined together, with its own adjustments.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "MaskFile")]
pub struct Mask {
    pub name: Option<String>,
    pub parts: Vec<MaskPart>,
    pub amount: f32,
    pub invert: bool,
    pub hidden: bool,
    pub adjust: [f32; LOCAL.len()],
    /// Hue shift in degrees, -180 to 180.
    pub hue: f32,
    /// Colour wash: hue in degrees, strength 0 to 100.
    pub wash: [f32; 2],
    /// The same for shadows, midtones and highlights, and then their brightness, -100 to 100.
    pub tones: [[f32; 3]; 3],
}
impl Mask {
    pub fn new(shape: MaskShape) -> Self {
        Self {
            name: None,
            parts: vec![MaskPart::new(shape, Combine::Add)],
            amount: 100.0,
            invert: false,
            hidden: false,
            adjust: [0.0; LOCAL.len()],
            hue: 0.0,
            wash: [0.0; 2],
            tones: [[0.0; 3]; 3],
        }
    }
    pub fn title(&self) -> String {
        self.name.clone().unwrap_or_else(|| {
            let first = self.parts.first().map_or("Mask", |p| p.shape.label());
            if self.parts.len() > 1 {
                format!("{first} + {}", self.parts.len() - 1)
            } else {
                first.into()
            }
        })
    }
}
/// Every mask layout that a library can hold. The first version had one shape and no parts.
#[derive(Deserialize)]
#[serde(default)]
struct MaskFile {
    name: Option<String>,
    parts: Vec<MaskPart>,
    amount: f32,
    invert: bool,
    hidden: bool,
    adjust: Vec<f32>,
    hue: f32,
    wash: [f32; 2],
    tones: [[f32; 3]; 3],
    shape: Option<MaskShape>,
    feather: f32,
}
impl Default for MaskFile {
    fn default() -> Self {
        Self {
            name: None,
            parts: vec![],
            amount: 100.0,
            invert: false,
            hidden: false,
            adjust: vec![],
            hue: 0.0,
            wash: [0.0; 2],
            tones: [[0.0; 3]; 3],
            shape: None,
            feather: 50.0,
        }
    }
}
impl From<MaskFile> for Mask {
    fn from(f: MaskFile) -> Self {
        let mut parts = f.parts;
        if let (true, Some(shape)) = (parts.is_empty(), f.shape) {
            parts.push(MaskPart {
                combine: Combine::Add,
                shape,
                feather: f.feather,
                invert: false,
                edges: 0.0,
                angle: 0.0,
            });
        }
        let mut adjust = [0.0; LOCAL.len()];
        adjust.iter_mut().zip(f.adjust).for_each(|(a, v)| *a = v);
        Self {
            name: f.name,
            parts,
            amount: f.amount,
            invert: f.invert,
            hidden: f.hidden,
            adjust,
            hue: f.hue,
            wash: f.wash,
            tones: f.tones,
        }
    }
}

pub const MAX_MASKS: usize = 12;
/// Parts in all masks of one photo.
pub const MAX_PARTS: usize = 32;
/// Brush parts in all masks of one photo. Each needs its own small texture.
pub const MAX_BRUSHES: usize = 12;
pub const MAX_SPOTS: usize = 128;
pub const MAX_REMOVALS: usize = 40;
pub const MAX_POINTS: usize = 4;

/// One complete set of edits. It never changes the original file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditState {
    #[serde(with = "values_map")]
    values: Vec<f32>,
    pub monochrome: bool,
    pub profile: Profile,
    pub vignette_style: VignetteStyle,
    pub fill_frame: bool,
    /// Corrects distortion and dark corners with `lens`.
    pub lens_profile: bool,
    /// Corrects colour fringes with `lens`.
    pub lens_ca: bool,
    pub lens: Option<LensFit>,
    /// Point curves: RGB, red, green, blue. Empty means a straight line.
    pub curves: [Vec<[f32; 2]>; 4],
    pub crop: Rect,
    /** Quarter turns clockwise. */
    pub turns: u8,
    pub flip_x: bool,
    pub flip_y: bool,
    pub points: Vec<PointColour>,
    pub spots: Vec<Spot>,
    pub removals: Vec<Removal>,
    pub masks: Vec<Mask>,
    /// Sections that are switched off but keep their values.
    pub off: Vec<Section>,
}
impl Default for EditState {
    fn default() -> Self {
        Self {
            values: SPECS.iter().map(|s| s.default).collect(),
            monochrome: false,
            profile: Profile::Standard,
            vignette_style: Default::default(),
            fill_frame: false,
            lens_profile: false,
            lens_ca: false,
            lens: None,
            curves: Default::default(),
            crop: Rect::FULL,
            turns: 0,
            flip_x: false,
            flip_y: false,
            points: vec![],
            spots: vec![],
            removals: vec![],
            masks: vec![],
            off: vec![],
        }
    }
}

impl EditState {
    pub fn get(&self, p: Param) -> f32 {
        self.values[p as usize]
    }
    pub fn set(&mut self, p: Param, v: f32) {
        let s = p.spec();
        self.values[p as usize] = v.clamp(s.min, s.max);
    }
    pub fn with(mut self, p: Param, v: f32) -> Self {
        self.set(p, v);
        self
    }
    /// Values as the shader reads them.
    pub fn uniforms(&self) -> impl Iterator<Item = f32> + '_ {
        self.values.iter().zip(SPECS).map(|(v, s)| v / s.scale)
    }

    pub fn copy_section(&mut self, from: &EditState, sec: Section) {
        for (i, s) in SPECS.iter().enumerate() {
            if s.section == sec {
                self.values[i] = from.values[i];
            }
        }
        match sec {
            Section::Profile => {
                self.monochrome = from.monochrome;
                self.profile = from.profile;
            }
            Section::ToneCurve => self.curves = from.curves.clone(),
            Section::ColourMixer => self.points = from.points.clone(),
            Section::Effects => self.vignette_style = from.vignette_style,
            Section::Transform => self.fill_frame = from.fill_frame,
            Section::Lens => {
                self.lens_profile = from.lens_profile;
                self.lens_ca = from.lens_ca;
                self.lens = from.lens.clone();
            }
            Section::Crop => {
                self.crop = from.crop;
                self.turns = from.turns;
                self.flip_x = from.flip_x;
                self.flip_y = from.flip_y;
            }
            Section::Healing => {
                self.spots = from.spots.clone();
                self.removals = from.removals.clone();
            }
            Section::Masks => self.masks = from.masks.clone(),
            _ => {}
        }
        self.off.retain(|s| *s != sec);
        if from.off.contains(&sec) {
            self.off.push(sec);
        }
    }
    pub fn reset_section(&mut self, sec: Section) {
        self.copy_section(&EditState::default(), sec);
    }
    pub fn is_changed(&self, sec: Section) -> bool {
        let mut c = self.clone();
        c.reset_section(sec);
        c != *self
    }
    pub fn toggle_section(&mut self, sec: Section) {
        if self.off.contains(&sec) {
            self.off.retain(|s| *s != sec)
        } else {
            self.off.push(sec)
        }
    }
    /// The edits that show, with switched-off sections at their defaults.
    pub fn effective(&self) -> EditState {
        let mut e = self.clone();
        for s in std::mem::take(&mut e.off) {
            e.reset_section(s);
        }
        e
    }
    /// Only crop, rotation and flips. Used for the "before" view so that both sides line up.
    pub fn geometry_only(&self) -> EditState {
        let mut e = EditState::default();
        let s = self.effective();
        for sec in [Section::Crop, Section::Transform] {
            e.copy_section(&s, sec);
        }
        for p in [Param::Distortion, Param::ProfileDistortion] {
            e.set(p, s.get(p));
        }
        // The shape of the photo, but not its brightness or fringes.
        e.set(Param::ProfileVignette, 0.0);
        e.lens_profile = s.lens_profile;
        e.lens = s.lens;
        e
    }
}

/// Stores only changed values, by key. New parameters then load at their default from old libraries.
mod values_map {
    use super::*;
    use serde::{Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &[f32], s: S) -> Result<S::Ok, S::Error> {
        SPECS
            .iter()
            .zip(v)
            .filter(|(p, v)| p.default != **v)
            .map(|(p, v)| (p.key, *v))
            .collect::<BTreeMap<_, _>>()
            .serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<f32>, D::Error> {
        let m = BTreeMap::<String, f32>::deserialize(d)?;
        Ok(SPECS
            .iter()
            .map(|p| m.get(p.key).map_or(p.default, |v| v.clamp(p.min, p.max)))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_from_the_first_version_still_load() {
        let old = r#"{"shape":{"Radial":{"centre":[0.5,0.4],"radius":[0.2,0.3]}},"amount":80.0,"feather":30.0,"invert":true,"hidden":false,"adjust":[1.5,0,0,0,0,0,0,0,-20,0,0,0]}"#;
        let m: Mask = serde_json::from_str(old).unwrap();
        assert_eq!(
            (m.parts.len(), m.parts[0].feather, m.invert, m.amount),
            (1, 30.0, true, 80.0)
        );
        assert_eq!((m.adjust[0], m.adjust[8], m.adjust[15]), (1.5, -20.0, 0.0));
        assert_eq!(
            serde_json::from_str::<Mask>(&serde_json::to_string(&m).unwrap()).unwrap(),
            m
        );
    }
    #[test]
    fn keys_are_unique() {
        let mut k: Vec<_> = SPECS.iter().map(|s| s.key).collect();
        k.sort();
        let n = k.len();
        k.dedup();
        assert_eq!(n, k.len());
    }
    #[test]
    fn json_keeps_only_changes_and_ignores_unknown_keys() {
        let e = EditState::default().with(Param::Exposure, 0.5);
        let j = serde_json::to_string(&e).unwrap();
        assert!(j.contains(r#""values":{"exp":0.5}"#), "{j}");
        assert_eq!(serde_json::from_str::<EditState>(&j).unwrap(), e);
        let old: EditState = serde_json::from_str(r#"{"values":{"exp":0.5,"gone":3}}"#).unwrap();
        assert_eq!(old, e);
    }
    #[test]
    fn sections_copy_reset_and_switch_off() {
        let a = EditState::default()
            .with(Param::Vignette, -40.0)
            .with(Param::Exposure, 1.0);
        let mut b = EditState::default();
        b.copy_section(&a, Section::Effects);
        assert_eq!(
            (b.get(Param::Vignette), b.get(Param::Exposure)),
            (-40.0, 0.0)
        );
        assert!(b.is_changed(Section::Effects) && !b.is_changed(Section::Light));
        b.toggle_section(Section::Effects);
        assert_eq!(b.effective(), EditState::default());
        assert_eq!(b.get(Param::Vignette), -40.0);
    }
}
