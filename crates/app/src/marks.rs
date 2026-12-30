//! Marks for projects: icons with a colour, and simple country flags. All are drawn, so no image files are needed.
use crate::theme::{Icon, icon, pal};
use crate::widgets::Hint;
use eframe::egui::*;

pub const ICONS: [(&str, Icon); 22] = [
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
    // Drawn as the word.
    ("raw", Icon::None),
    ("pencil", Icon::Pencil),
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
    ("AM", "Armenia", "h d90012 0033a0 f2a800"),
    (
        "AU",
        "Australia",
        "b 00008b;r c8102e 6.2 0 2.6 10;r c8102e 0 3.7 15 2.6;s ffffff 7.5 15 2.8;s ffffff 22 4 1.7;s ffffff 22 16 1.7;s ffffff 18 9 1.7;s ffffff 26 8 1.7",
    ),
    ("AT", "Austria", "h ed2939 ffffff ed2939"),
    (
        "BS",
        "Bahamas",
        "h 00778b ffc72c 00778b;p 000000 0 0 14 10 0 20",
    ),
    ("BD", "Bangladesh", "b 006a4e;c f42a41 13.5 10 6"),
    ("BE", "Belgium", "v 000000 fae042 ed2939"),
    ("BO", "Bolivia", "h d52b1e f9e300 007934"),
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
    ("BG", "Bulgaria", "h ffffff 00966e d62612"),
    (
        "KH",
        "Cambodia",
        "h 032ea1 e00025 e00025 032ea1;r ffffff 9.5 12.6 11 1.4;r ffffff 10.4 9.4 2 3.4;r ffffff 14 7.4 2 5.4;r ffffff 17.6 9.4 2 3.4",
    ),
    ("CM", "Cameroon", "v 007a5e ce1126 fcd116;s fcd116 15 10 3"),
    (
        "CA",
        "Canada",
        "v ff0000 ffffff ffffff ff0000;p ff0000 15 4 18.5 9.5 15 14 11.5 9.5;l ff0000 1 15 13 15 16.5",
    ),
    ("TD", "Chad", "v 002664 fecb00 c60c30"),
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
        "CO",
        "Colombia",
        "b fcd116;r 003893 0 10 30 5;r ce1126 0 15 30 5",
    ),
    (
        "CR",
        "Costa Rica",
        "h 002b7f ffffff ce1126 ce1126 ffffff 002b7f",
    ),
    (
        "HR",
        "Croatia",
        "h ff0000 ffffff 171796;r ff0000 12.5 6 5 7.500",
    ),
    (
        "CU",
        "Cuba",
        "h 002a8f ffffff 002a8f ffffff 002a8f;p cf142b 0 0 15 10 0 20;s ffffff 5 10 3",
    ),
    (
        "CY",
        "Cyprus",
        "b ffffff;p d57800 9 9.6 15 8 21.6 4.6 17 10.4 12 11.6;l 4e5b31 0.8 11 13.4 15 15.4;l 4e5b31 0.8 19 13.4 15 15.4",
    ),
    ("CZ", "Czechia", "h ffffff d7141a;p 11457e 0 0 15 10 0 20"),
    (
        "DK",
        "Denmark",
        "b c8102e;r ffffff 8 0 3.5 20;r ffffff 0 8.2 30 3.5",
    ),
    (
        "DO",
        "Dominican Republic",
        "b ffffff;r 002d62 0 0 12.8 7.8;r ce1126 17.2 0 12.8 7.8;r ce1126 0 12.2 12.8 7.8;r 002d62 17.2 12.2 12.8 7.8",
    ),
    (
        "EC",
        "Ecuador",
        "b ffdd00;r 034ea2 0 10 30 5;r ed1c24 0 15 30 5;c 8f6b32 15 9.6 3;c 9ad3ea 15 9.6 2",
    ),
    ("EG", "Egypt", "h ce1126 ffffff 000000;c c09300 15 10 2"),
    (
        "SV",
        "El Salvador",
        "h 0f47af ffffff 0f47af;c 009f3c 15 10 2.4;c ffffff 15 10 1.4",
    ),
    (
        "EN",
        "England",
        "b ffffff;r ce1124 13 0 4 20;r ce1124 0 8 30 4",
    ),
    ("EE", "Estonia", "h 0072ce 000000 ffffff"),
    (
        "ET",
        "Ethiopia",
        "h 078930 fcdd09 da121a;c 0f47af 15 10 5;s fcdd09 15 10 3.6",
    ),
    (
        "FO",
        "Faroe Islands",
        "b ffffff;r 0065bd 8 0 5 20;r 0065bd 0 7.5 30 5;r ed2939 9.3 0 2.4 20;r ed2939 0 8.8 30 2.4",
    ),
    (
        "FI",
        "Finland",
        "b ffffff;r 002f6c 8 0 5 20;r 002f6c 0 7.5 30 5",
    ),
    ("FR", "France", "v 002395 ffffff ed2939"),
    ("GA", "Gabon", "h 009e60 fcd116 3a75c4"),
    (
        "GE",
        "Georgia",
        "b ffffff;r ff0000 13 0 4 20;r ff0000 0 8 30 4;r ff0000 5.9 1.8 1.2 4.4;r ff0000 4.3 3.4 4.4 1.2;r ff0000 22.9 1.8 1.2 4.4;r ff0000 21.3 3.4 4.4 1.2;r ff0000 5.9 13.8 1.2 4.4;r ff0000 4.3 15.4 4.4 1.2;r ff0000 22.9 13.8 1.2 4.4;r ff0000 21.3 15.4 4.4 1.2",
    ),
    ("DE", "Germany", "h 000000 dd0000 ffce00"),
    ("GH", "Ghana", "h ce1126 fcd116 006b3f;s 000000 15 10 3.4"),
    (
        "GR",
        "Greece",
        "h 0d5eaf ffffff 0d5eaf ffffff 0d5eaf ffffff 0d5eaf ffffff 0d5eaf;r 0d5eaf 0 0 11.1 11.1;r ffffff 4.4 0 2.2 11.1;r ffffff 0 4.4 11.1 2.2",
    ),
    (
        "GL",
        "Greenland",
        "h ffffff d00c33;c d00c33 11 10 6;p ffffff 5 10 17 10 16.2 13 14 15.2 11 16 8 15.2 5.8 13",
    ),
    (
        "GT",
        "Guatemala",
        "v 4997d0 ffffff 4997d0;c 6c9a3b 15 10 2.4;c ffffff 15 10 1.4",
    ),
    (
        "HN",
        "Honduras",
        "h 00bce4 ffffff 00bce4;s 00bce4 15 10 1.2;s 00bce4 11.4 8.4 1.2;s 00bce4 18.6 8.4 1.2;s 00bce4 11.4 11.6 1.2;s 00bce4 18.6 11.6 1.2",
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
    (
        "IL",
        "Israel",
        "b ffffff;r 0038b8 0 2.4 30 2.6;r 0038b8 0 15 30 2.6;l 0038b8 0.6 15 6.2 18.3 11.9;l 0038b8 0.6 18.3 11.9 11.7 11.9;l 0038b8 0.6 11.7 11.9 15 6.2;l 0038b8 0.6 15 13.8 18.3 8.1;l 0038b8 0.6 18.3 8.1 11.7 8.1;l 0038b8 0.6 11.7 8.1 15 13.8",
    ),
    ("IT", "Italy", "v 009246 ffffff ce2b37"),
    ("CI", "Ivory Coast", "v f77f00 ffffff 009e60"),
    (
        "JM",
        "Jamaica",
        "b fed100;p 009b3a 3.4 0 26.6 0 15 7.8;p 009b3a 3.4 20 26.6 20 15 12.2;p 000000 0 2.2 11.8 10 0 17.8;p 000000 30 2.2 18.2 10 30 17.8",
    ),
    ("JP", "Japan", "b ffffff;c bc002d 15 10 5.6"),
    (
        "JO",
        "Jordan",
        "h 000000 ffffff 007a3d;p ce1126 0 0 15 10 0 20;s ffffff 5 10 1.8",
    ),
    (
        "KZ",
        "Kazakhstan",
        "b 00afca;c fec50c 15 9 4;p fec50c 9 12.4 15 14.6 21 12.4 15 16.4",
    ),
    (
        "KE",
        "Kenya",
        "h 000000 bb0000 006600;r ffffff 0 6 30 1.2;r ffffff 0 12.8 30 1.2;c ffffff 15 10 3.8;c bb0000 15 10 2.8",
    ),
    (
        "LA",
        "Laos",
        "h ce1126 002868 002868 ce1126;c ffffff 15 10 4",
    ),
    ("LV", "Latvia", "h 9e3039 9e3039 ffffff 9e3039 9e3039"),
    (
        "LB",
        "Lebanon",
        "h ee161f ffffff ffffff ee161f;p 00a651 15 5.4 20 14 10 14;r 00a651 14.4 14 1.2 1",
    ),
    ("LT", "Lithuania", "h fdb913 006a44 c1272d"),
    ("LU", "Luxembourg", "h ed2939 ffffff 00a1de"),
    (
        "MG",
        "Madagascar",
        "b fc3d32;r 007e3a 0 10 30 10;r ffffff 0 0 10 20",
    ),
    (
        "MW",
        "Malawi",
        "h 000000 ce1126 339e35;c ce1126 15 6.7 3.2;r ce1126 11 6.7 8 3.4",
    ),
    (
        "MY",
        "Malaysia",
        "h cc0001 ffffff cc0001 ffffff cc0001 ffffff cc0001 ffffff cc0001 ffffff cc0001 ffffff cc0001 ffffff;r 010066 0 0 15 11.4;c ffcc00 5.8 5.7 3.8;c 010066 7.1 5.7 3.3;s ffcc00 10.4 5.7 2.6",
    ),
    (
        "MV",
        "Maldives",
        "b d21034;r 007e3a 7.5 5 15 10;c ffffff 15 10 3.6;c 007e3a 16.6 10 3.4",
    ),
    ("ML", "Mali", "v 14b53a fcd116 ce1126"),
    ("MT", "Malta", "v ffffff cf142b"),
    ("MU", "Mauritius", "h ea2839 1a206d ffd500 00a551"),
    ("MX", "Mexico", "v 006847 ffffff ce1126;c 8c6b2f 15 10 2.2"),
    ("MC", "Monaco", "h ce1126 ffffff"),
    (
        "MN",
        "Mongolia",
        "v c4272f 015197 c4272f;c f9cf02 5 6.5 1.6;r f9cf02 2.4 9 1.2 7;r f9cf02 6.4 9 1.2 7;r f9cf02 4 10 2 4",
    ),
    ("MA", "Morocco", "b c1272d;s 006233 15 10 5"),
    (
        "MM",
        "Myanmar",
        "h fecb00 34b233 ea2839;s ffffff 15 10.5 6.5",
    ),
    (
        "NA",
        "Namibia",
        "p 003580 0 0 30 0 0 20;p 009543 30 0 30 20 0 20;l ffffff 8 -3 22 33 -2;l d21034 5.5 -3 22 33 -2;c ffce00 6 5.5 2.4",
    ),
    (
        "NP",
        "Nepal",
        "b ffffff;p 003893 7 0.5 22 10.8 7 10.8;p 003893 7 7.5 21 19.5 7 19.5;p dc143c 8 2.6 18.8 9.9 8 9.9;p dc143c 8 9.5 18.4 18.6 8 18.6;c ffffff 10.8 7.6 1.5;c dc143c 10.8 6.8 1.4;c ffffff 11 14.8 1.8",
    ),
    ("NL", "Netherlands", "h ae1c28 ffffff 21468b"),
    (
        "NZ",
        "New Zealand",
        "b 00247d;r cc142b 6.2 0 2.6 10;r cc142b 0 3.7 15 2.6;s cc142b 22.5 4 2;s cc142b 22.5 16 2.2;s cc142b 19 9 2;s cc142b 26 8 1.8",
    ),
    (
        "NI",
        "Nicaragua",
        "h 0067c6 ffffff 0067c6;p e8b923 15 7.8 17.2 11.8 12.8 11.8",
    ),
    ("NE", "Niger", "h e05206 ffffff 0db02b;c e05206 15 10 2.6"),
    ("NG", "Nigeria", "v 008751 ffffff 008751"),
    (
        "NO",
        "Norway",
        "b ba0c2f;r ffffff 8 0 5 20;r ffffff 0 7.5 30 5;r 00205b 9.3 0 2.4 20;r 00205b 0 8.8 30 2.4",
    ),
    ("OM", "Oman", "h ffffff db161b 008000;r db161b 0 0 7.5 20"),
    (
        "PK",
        "Pakistan",
        "b 01411c;r ffffff 0 0 7.5 20;c ffffff 18.6 10.4 5.6;c 01411c 20.2 9 5;s ffffff 22 6.8 1.9",
    ),
    (
        "PA",
        "Panama",
        "b ffffff;r da121a 15 0 15 10;r 072357 0 10 15 10;s 072357 7.5 5 2.8;s da121a 22.5 15 2.8",
    ),
    (
        "PY",
        "Paraguay",
        "h d52b1e ffffff 0038a8;c 009b3a 15 10 2;c ffffff 15 10 1.3;s fedf00 15 10 1.1",
    ),
    ("PE", "Peru", "v d91023 ffffff d91023"),
    (
        "PH",
        "Philippines",
        "h 0038a8 ce1126;p ffffff 0 0 16 10 0 20;c fcd116 5.4 10 2.3",
    ),
    ("PL", "Poland", "h ffffff dc143c"),
    (
        "PT",
        "Portugal",
        "b ff0000;r 006600 0 0 12 20;c ffcc00 12 10 4;c ff0000 12 10 2.4",
    ),
    (
        "PR",
        "Puerto Rico",
        "h ed0000 ffffff ed0000 ffffff ed0000;p 0050f0 0 0 15 10 0 20;s ffffff 5 10 3",
    ),
    (
        "QA",
        "Qatar",
        "b 8a1538;r ffffff 0 0 9 20;p ffffff 9 0 11.6 2.2 9 4.4;p ffffff 9 4.4 11.6 6.7 9 8.9;p ffffff 9 8.9 11.6 11.1 9 13.3;p ffffff 9 13.3 11.6 15.5 9 17.7;p ffffff 9 17.7 11.6 20 9 20",
    ),
    ("RO", "Romania", "v 002b7f fcd116 ce1126"),
    ("RU", "Russia", "h ffffff 0039a6 d52b1e"),
    (
        "RW",
        "Rwanda",
        "b 00a1de;r fad201 0 10 30 5;r 20603d 0 15 30 5;c fad201 24 5 2.4",
    ),
    (
        "SC",
        "Scotland",
        "b 005eb8;l ffffff 3.4 -2 -1.3 32 21.3;l ffffff 3.4 -2 21.3 32 -1.3",
    ),
    ("SN", "Senegal", "v 00853f fdef42 e31b23;s 00853f 15 10 3"),
    (
        "RS",
        "Serbia",
        "h c6363c 0c4076 ffffff;p c6363c 7.4 5 12.6 5 12.4 11.4 10 13.6 7.6 11.4;r ffffff 9.5 6.2 1 6;r ffffff 7.9 8.4 4.2 1",
    ),
    ("SL", "Sierra Leone", "h 1eb53a ffffff 0072c6"),
    (
        "SG",
        "Singapore",
        "h ed2939 ffffff;c ffffff 6.5 5 3.2;c ed2939 8 5 2.8",
    ),
    (
        "SK",
        "Slovakia",
        "h ffffff 0b4ea2 ee1c25;p ffffff 4 4.4 13 4.4 12.8 11.6 8.5 15.6 4.2 11.6;p ee1c25 4.6 5 12.4 5 12.2 11.4 8.5 14.8 4.8 11.4;r ffffff 8 6 1 6.6;r ffffff 6.7 7.2 3.6 0.9;r ffffff 6.1 9.2 4.8 0.9",
    ),
    (
        "SI",
        "Slovenia",
        "h ffffff 005da4 ed1c24;p ed1c24 5.6 3.6 10.6 3.6 10.4 8.2 8.1 10.4 5.8 8.2;p 005da4 6 4 10.2 4 10 8 8.1 9.8 6.2 8;p ffffff 8.1 5.8 9.8 8.2 8.1 9.4 6.4 8.2",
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
        "LK",
        "Sri Lanka",
        "b ffbe29;r 00534e 1.4 1.4 4 17.2;r eb7400 5.4 1.4 4 17.2;r 8d153a 10.8 1.4 17.8 17.2;c ffbe29 19 11 3.6;r ffbe29 21 5 1 8;c ffbe29 16 7.6 2",
    ),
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
        "TW",
        "Taiwan",
        "b fe0000;r 000095 0 0 15 10;c ffffff 7.5 5 2.8",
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
        "TN",
        "Tunisia",
        "b e70013;c ffffff 15 10 5.4;c e70013 15 10 3.9;c ffffff 16.2 10 3.2;s e70013 16.4 10 2.4",
    ),
    (
        "TR",
        "Türkiye",
        "b e30a17;c ffffff 11 10 5;c e30a17 12.4 10 4;s ffffff 18.5 10 2.6",
    ),
    ("AE", "UAE", "h 00732f ffffff 000000;r ff0000 0 0 8 20"),
    (
        "UG",
        "Uganda",
        "h 000000 fcdc04 d90000 000000 fcdc04 d90000;c ffffff 15 10 3.2;c 5b5b5b 15 10.4 1.4;c d90000 15.8 8.6 0.8",
    ),
    ("UA", "Ukraine", "h 0057b7 ffd700"),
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
    (
        "UY",
        "Uruguay",
        "h ffffff 0038a8 ffffff 0038a8 ffffff 0038a8 ffffff 0038a8 ffffff;r ffffff 0 0 11 11.1;c fcd116 5.5 5.5 3",
    ),
    (
        "VE",
        "Venezuela",
        "h ffcc00 00247d cf142b;s ffffff 9.6 11.6 1;s ffffff 12.4 9.4 1;s ffffff 15 8.6 1;s ffffff 17.6 9.4 1;s ffffff 20.4 11.6 1",
    ),
    ("VN", "Vietnam", "b da251d;s ffff00 15 10 5.5"),
    (
        "ZM",
        "Zambia",
        "b 198a00;r de2010 21 8 3 12;r 000000 24 8 3 12;r ef7d00 27 8 3 12;p ef7d00 21 3.4 25.5 5 30 3.4 25.5 6.6",
    ),
    (
        "ZW",
        "Zimbabwe",
        "h 006400 ffd200 d40000 000000 d40000 ffd200 006400;p ffffff 0 0 13 10 0 20;s d40000 4.6 10 3.4;c ffd200 4.6 10 1.2",
    ),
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
    if mark == "raw" {
        let f = crate::theme::bold(r.width() * 0.40);
        let c = r.center() - vec2(0.0, r.width() * 0.01);
        ui.painter()
            .text(c, Align2::CENTER_CENTER, "RAW", f, Color32::WHITE);
        return true;
    }
    let q = Rect::from_center_size(r.center(), r.size() * 0.66);
    icon(ui.painter(), q, *i, Color32::WHITE);
    true
}

/// The icon of a folder that the user did not change: the word RAW for the photos from the camera, and a
/// pencil for the edited ones.
pub fn usual(name: &str) -> &'static str {
    match photo_catalog::role(name) {
        photo_catalog::Role::Start => "raw",
        photo_catalog::Role::End => "pencil",
        photo_catalog::Role::Other => "folder",
    }
}
/// The icon of a folder: only lines, in one quiet colour, so that the photos stay the brightest thing.
pub fn outline(ui: &Ui, r: Rect, mark: &str, ink: Color32) {
    if mark == "raw" {
        let b = Rect::from_center_size(r.center(), vec2(r.width() * 0.96, r.width() * 0.66));
        let line = Stroke::new(1.35, ink);
        ui.painter()
            .rect_stroke(b, r.width() * 0.16, line, StrokeKind::Inside);
        let f = crate::theme::bold(r.width() * 0.36);
        ui.painter()
            .text(b.center(), Align2::CENTER_CENTER, "RAW", f, ink);
        return;
    }
    let i = ICONS.iter().find(|i| i.0 == mark);
    let i = i.map_or(Icon::Folder, |i| i.1);
    icon(ui.painter(), r.shrink(r.width() * 0.08), i, ink);
}
/// Half the width of what `outline` draws in a box of 24 points.
pub fn half_width(mark: &str) -> f32 {
    if mark == "raw" { 11.5 } else { 8.0 }
}
/// Lets the user choose the icon of a folder. An empty name is the usual icon.
pub fn folder_picker(ui: &mut Ui, mark: &mut String, usual: &str) {
    let p = pal(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        let list = ICONS.iter().map(|i| i.0).filter(|n| *n != usual);
        for name in std::iter::once("").chain(list) {
            let (tip, show) = if name.is_empty() {
                ("The usual icon", usual)
            } else {
                (name, name)
            };
            let on = *mark == name;
            let (r, hit) = choice(ui, Vec2::splat(32.0), on, tip);
            outline(ui, r.shrink(5.0), show, if on { p.ink } else { p.dim });
            if hit {
                *mark = name.into();
            }
        }
    });
}
/// Other names for countries in `FLAGS`.
const ALSO: &[(&str, &str)] = &[
    ("uk", "GB"),
    ("britain", "GB"),
    ("usa", "US"),
    ("turkey", "TR"),
    ("turkiye", "TR"),
    ("holland", "NL"),
    ("korea", "KR"),
    ("czech republic", "CZ"),
    ("burma", "MM"),
    ("united arab emirates", "AE"),
    ("cote d ivoire", "CI"),
];
/// The flag for the first country in a name, such as "flag:JP" for "26-10 - Japan".
pub fn country(name: &str) -> Option<String> {
    let plain = |s: &str| {
        let s: String = s
            .to_lowercase()
            .chars()
            .map(|c| match c {
                'ü' => 'u',
                'ô' => 'o',
                c if c.is_alphanumeric() => c,
                _ => ' ',
            })
            .collect();
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let text = format!(" {} ", plain(name));
    let find = |n: &str| text.find(&format!(" {} ", plain(n)));
    let all = FLAGS.iter().map(|f| (f.1, f.0)).chain(ALSO.iter().copied());
    // The first in the text. At the same place, the longest name.
    all.filter_map(|(n, code)| Some((find(n)?, usize::MAX - n.len(), code)))
        .min()
        .map(|x| format!("flag:{}", x.2))
}
/// Lets the user choose an icon and its colour. `none` is what shows without a choice, and its name.
pub fn picker(ui: &mut Ui, mark: &mut String, colour: &mut u8, none: (&str, u8, &str)) {
    let p = pal(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        let (r, hit) = choice(ui, Vec2::splat(32.0), mark.is_empty(), none.2);
        if !self::mark(ui, r.shrink(4.0), none.0, none.1) {
            icon(ui.painter(), r.shrink(9.0), Icon::One, p.dim);
        }
        if hit {
            mark.clear();
        }
        for (name, _) in ICONS {
            let (r, hit) = choice(ui, Vec2::splat(32.0), *mark == name, name);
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
    fn countries_in_names() {
        let c = |n: &str| country(n).unwrap_or_default();
        assert_eq!(c("26-10 - Japan"), "flag:JP");
        assert_eq!(c("19-07 - South Africa"), "flag:ZA");
        assert_eq!(c("24-05 Africa"), "");
        assert_eq!(c("24-10 Jordan"), "flag:JO");
        assert_eq!(c("Türkiye & Greece"), "flag:TR");
        assert_eq!(c("Nigeria"), "flag:NG");
        assert_eq!(c("Japanese garden"), "");
        assert_eq!(c("USA_2025"), "flag:US");
    }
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
