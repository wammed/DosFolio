//! Theme presets (25 fixed), `themes.toml` loader, hex-only validation, neutral fallback,
//! duplicate detection, `extends` rejection, and WCAG contrast checking (D35).
//!
//! No OS appearance auto-following is performed; theme selection is manual only.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, TableLike};

use crate::settings::{SettingsDiagnostic, THEMES_SCHEMA_VERSION};

pub const DEFAULT_THEME_ID: &str = "inkstone";

pub const COLOR_KEYS: &[&str] = &[
    "background",
    "surface",
    "surface_raised",
    "border",
    "main_text",
    "sub_text",
    "sub_text_2",
    "selection_background",
    "cursor",
    "current_line",
    "line_number",
    "line_number_active",
    "search_highlight",
    "accent",
    "accent_text",
    "link",
    "focus_border",
];

pub const SYNTAX_KEYS: &[&str] = &[
    "comment",
    "keyword",
    "string",
    "number",
    "constant",
    "function",
    "type",
    "variable",
    "property",
    "operator",
    "punctuation",
    "tag",
    "attribute",
    "error",
];

pub const STATUS_KEYS: &[&str] = &[
    "success",
    "warning",
    "error",
    "info",
    "added",
    "modified",
    "deleted",
    "untracked",
    "conflict",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedTheme {
    pub id: String,
    pub name: String,
    pub category: String,
    pub mode: String,   // "dark" | "light"
    pub source: String, // "preset" | "user"
    pub colors: BTreeMap<String, String>,
    pub syntax: BTreeMap<String, String>,
    pub status: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeSummary {
    pub id: String,
    pub selector: String, // e.g. "inkstone" or "user:midnight-desk"
    pub name: String,
    pub category: String,
    pub mode: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LoadedThemes {
    pub active: ResolvedTheme,
    pub active_valid: bool,
    pub available: Vec<ThemeSummary>,
    pub errors: Vec<SettingsDiagnostic>,
    pub warnings: Vec<SettingsDiagnostic>,
}

fn neutral_dark() -> (
    BTreeMap<String, String>,
    BTreeMap<String, String>,
    BTreeMap<String, String>,
) {
    let colors = BTreeMap::from([
        ("background".into(), "#181B22".into()),
        ("surface".into(), "#20242E".into()),
        ("surface_raised".into(), "#2A2F3B".into()),
        ("border".into(), "#3A4152".into()),
        ("main_text".into(), "#E6EDF3".into()),
        ("sub_text".into(), "#AAB4C0".into()),
        ("sub_text_2".into(), "#838D9B".into()),
        ("selection_background".into(), "#2F5D8AB3".into()),
        ("cursor".into(), "#60A5FA".into()),
        ("current_line".into(), "#FFFFFF0D".into()),
        ("line_number".into(), "#6E7785".into()),
        ("line_number_active".into(), "#E6EDF3".into()),
        ("search_highlight".into(), "#FACC1566".into()),
        ("accent".into(), "#60A5FA".into()),
        ("accent_text".into(), "#0B1220".into()),
        ("link".into(), "#7DD3FC".into()),
        ("focus_border".into(), "#60A5FA".into()),
    ]);
    let syntax = BTreeMap::from([
        ("comment".into(), "#8B95A5".into()),
        ("keyword".into(), "#C084FC".into()),
        ("string".into(), "#86EFAC".into()),
        ("number".into(), "#FDBA74".into()),
        ("constant".into(), "#F9A8D4".into()),
        ("function".into(), "#7DD3FC".into()),
        ("type".into(), "#FDE68A".into()),
        ("variable".into(), "#E6EDF3".into()),
        ("property".into(), "#93C5FD".into()),
        ("operator".into(), "#AAB4C0".into()),
        ("punctuation".into(), "#8B95A5".into()),
        ("tag".into(), "#F87171".into()),
        ("attribute".into(), "#FDE68A".into()),
        ("error".into(), "#F87171".into()),
    ]);
    let status = BTreeMap::from([
        ("success".into(), "#4ADE80".into()),
        ("warning".into(), "#FACC15".into()),
        ("error".into(), "#F87171".into()),
        ("info".into(), "#38BDF8".into()),
        ("added".into(), "#4ADE80".into()),
        ("modified".into(), "#FACC15".into()),
        ("deleted".into(), "#F87171".into()),
        ("untracked".into(), "#38BDF8".into()),
        ("conflict".into(), "#FB923C".into()),
    ]);
    (colors, syntax, status)
}

fn neutral_light() -> (
    BTreeMap<String, String>,
    BTreeMap<String, String>,
    BTreeMap<String, String>,
) {
    let colors = BTreeMap::from([
        ("background".into(), "#FAF7F0".into()),
        ("surface".into(), "#F1ECE2".into()),
        ("surface_raised".into(), "#FFFFFF".into()),
        ("border".into(), "#D4CCBD".into()),
        ("main_text".into(), "#24211C".into()),
        ("sub_text".into(), "#575046".into()),
        ("sub_text_2".into(), "#6E665B".into()),
        ("selection_background".into(), "#BFDBFE99".into()),
        ("cursor".into(), "#2563EB".into()),
        ("current_line".into(), "#00000008".into()),
        ("line_number".into(), "#8C8375".into()),
        ("line_number_active".into(), "#24211C".into()),
        ("search_highlight".into(), "#FDE68A99".into()),
        ("accent".into(), "#2563EB".into()),
        ("accent_text".into(), "#FFFFFF".into()),
        ("link".into(), "#1D4ED8".into()),
        ("focus_border".into(), "#2563EB".into()),
    ]);
    let syntax = BTreeMap::from([
        ("comment".into(), "#6E665B".into()),
        ("keyword".into(), "#7C3AED".into()),
        ("string".into(), "#15803D".into()),
        ("number".into(), "#C2410C".into()),
        ("constant".into(), "#BE185D".into()),
        ("function".into(), "#0369A1".into()),
        ("type".into(), "#92400E".into()),
        ("variable".into(), "#24211C".into()),
        ("property".into(), "#1D4ED8".into()),
        ("operator".into(), "#575046".into()),
        ("punctuation".into(), "#6E665B".into()),
        ("tag".into(), "#B91C1C".into()),
        ("attribute".into(), "#92400E".into()),
        ("error".into(), "#DC2626".into()),
    ]);
    let status = BTreeMap::from([
        ("success".into(), "#16A34A".into()),
        ("warning".into(), "#CA8A04".into()),
        ("error".into(), "#DC2626".into()),
        ("info".into(), "#0284C7".into()),
        ("added".into(), "#16A34A".into()),
        ("modified".into(), "#CA8A04".into()),
        ("deleted".into(), "#DC2626".into()),
        ("untracked".into(), "#0284C7".into()),
        ("conflict".into(), "#EA580C".into()),
    ]);
    (colors, syntax, status)
}

#[derive(Clone, Copy)]
struct PresetSeed {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    mode: &'static str,
    bg: &'static str,
    surface: &'static str,
    raised: &'static str,
    border: &'static str,
    text: &'static str,
    sub: &'static str,
    accent: &'static str,
    accent_text: &'static str,
    keyword: &'static str,
    string: &'static str,
    number: &'static str,
    func: &'static str,
    comment: &'static str,
}

const PRESET_SEEDS: &[PresetSeed] = &[
    // Classic (6)
    PresetSeed {
        id: "porcelain",
        name: "Porcelain",
        category: "Classic",
        mode: "light",
        bg: "#FBFBFD",
        surface: "#F1F3F8",
        raised: "#FFFFFF",
        border: "#D4DAE6",
        text: "#1C2331",
        sub: "#4C566A",
        accent: "#2B5B9E",
        accent_text: "#FFFFFF",
        keyword: "#5E3FA3",
        string: "#1F6F4A",
        number: "#A84A14",
        func: "#1E5E8C",
        comment: "#626E84",
    },
    PresetSeed {
        id: "inkstone",
        name: "Inkstone",
        category: "Classic",
        mode: "dark",
        bg: "#171A21",
        surface: "#1F242E",
        raised: "#282E3A",
        border: "#394152",
        text: "#E6EBF2",
        sub: "#AAB4C4",
        accent: "#6B9CE6",
        accent_text: "#0D1320",
        keyword: "#C394E8",
        string: "#88CC9B",
        number: "#E8B17A",
        func: "#7FC3E8",
        comment: "#8B95A8",
    },
    PresetSeed {
        id: "sepia-archive",
        name: "Sepia Archive",
        category: "Classic",
        mode: "light",
        bg: "#F7F1E3",
        surface: "#EDE4D0",
        raised: "#FBF7EE",
        border: "#D1C4A9",
        text: "#2B241B",
        sub: "#5A4E3F",
        accent: "#8C5A2B",
        accent_text: "#FFFFFF",
        keyword: "#7A3E5D",
        string: "#3C6E47",
        number: "#9C4A1A",
        func: "#2F5E75",
        comment: "#6E614E",
    },
    PresetSeed {
        id: "slate-standard",
        name: "Slate Standard",
        category: "Classic",
        mode: "dark",
        bg: "#1D232A",
        surface: "#242C35",
        raised: "#2C3641",
        border: "#3E4A59",
        text: "#E2E8F0",
        sub: "#A3B1C2",
        accent: "#5FA8D3",
        accent_text: "#0B1620",
        keyword: "#B79CED",
        string: "#7EC8A0",
        number: "#E5B178",
        func: "#72BFE6",
        comment: "#8C9BAE",
    },
    PresetSeed {
        id: "forest-ledger",
        name: "Forest Ledger",
        category: "Classic",
        mode: "dark",
        bg: "#161F1B",
        surface: "#1D2924",
        raised: "#25342E",
        border: "#354A41",
        text: "#E4EFE9",
        sub: "#A3B8AD",
        accent: "#6BBF8E",
        accent_text: "#0C1812",
        keyword: "#C9A0E8",
        string: "#9FD18B",
        number: "#E6B67A",
        func: "#78C9C3",
        comment: "#849C90",
    },
    PresetSeed {
        id: "burgundy",
        name: "Burgundy",
        category: "Classic",
        mode: "dark",
        bg: "#1E161A",
        surface: "#281D22",
        raised: "#33252C",
        border: "#4A3640",
        text: "#F2E6EA",
        sub: "#C2AAB2",
        accent: "#D97A94",
        accent_text: "#1B0C11",
        keyword: "#D4A1E6",
        string: "#A8CC98",
        number: "#E8B088",
        func: "#8AC4DF",
        comment: "#A38A93",
    },
    // Studio / Minimal (5)
    PresetSeed {
        id: "graphite",
        name: "Graphite",
        category: "Studio / Minimal",
        mode: "dark",
        bg: "#1A1A1C",
        surface: "#232326",
        raised: "#2C2C30",
        border: "#3E3E44",
        text: "#ECECEF",
        sub: "#ADADB5",
        accent: "#8EA4C8",
        accent_text: "#111318",
        keyword: "#C4A7E7",
        string: "#9CC9A3",
        number: "#E6B88A",
        func: "#8ABCE0",
        comment: "#90909A",
    },
    PresetSeed {
        id: "mist",
        name: "Mist",
        category: "Studio / Minimal",
        mode: "light",
        bg: "#F4F6F8",
        surface: "#E9EDF1",
        raised: "#FFFFFF",
        border: "#CDD5DD",
        text: "#1E252C",
        sub: "#4D5966",
        accent: "#3B6E8C",
        accent_text: "#FFFFFF",
        keyword: "#644B9E",
        string: "#2B6F52",
        number: "#A3521E",
        func: "#25638A",
        comment: "#606E7D",
    },
    PresetSeed {
        id: "ocean-slate",
        name: "Ocean Slate",
        category: "Studio / Minimal",
        mode: "dark",
        bg: "#141D26",
        surface: "#1B2632",
        raised: "#233140",
        border: "#33475C",
        text: "#E3EDF5",
        sub: "#9FB4C7",
        accent: "#5EB6E5",
        accent_text: "#091824",
        keyword: "#B8A1F0",
        string: "#82CFB0",
        number: "#EDB885",
        func: "#72C8F0",
        comment: "#829BB2",
    },
    PresetSeed {
        id: "sakura-paper",
        name: "Sakura Paper",
        category: "Studio / Minimal",
        mode: "light",
        bg: "#FCF5F6",
        surface: "#F3E7EA",
        raised: "#FFFFFF",
        border: "#DFC9CE",
        text: "#2B1E22",
        sub: "#5E484E",
        accent: "#B04E6B",
        accent_text: "#FFFFFF",
        keyword: "#754494",
        string: "#2E6F4E",
        number: "#A84E1A",
        func: "#2B5F8A",
        comment: "#735C62",
    },
    PresetSeed {
        id: "sand",
        name: "Sand",
        category: "Studio / Minimal",
        mode: "light",
        bg: "#F8F4EC",
        surface: "#EEE8DB",
        raised: "#FFFDF8",
        border: "#D5CCB8",
        text: "#2A261F",
        sub: "#5A5346",
        accent: "#7E6743",
        accent_text: "#FFFFFF",
        keyword: "#6D468A",
        string: "#3A6B46",
        number: "#9C4E1D",
        func: "#2C5E78",
        comment: "#6E6556",
    },
    // Neon (5)
    PresetSeed {
        id: "neon-noir",
        name: "Neon Noir",
        category: "Neon",
        mode: "dark",
        bg: "#101118",
        surface: "#171923",
        raised: "#202332",
        border: "#343A52",
        text: "#EEF1FA",
        sub: "#A8B0CA",
        accent: "#5CE1E6",
        accent_text: "#061518",
        keyword: "#FF71CE",
        string: "#72F1B8",
        number: "#FFE066",
        func: "#5CE1E6",
        comment: "#8690B0",
    },
    PresetSeed {
        id: "magenta-pulse",
        name: "Magenta Pulse",
        category: "Neon",
        mode: "dark",
        bg: "#16101B",
        surface: "#1F1627",
        raised: "#2A1F35",
        border: "#443254",
        text: "#F6ECF8",
        sub: "#C2AEC9",
        accent: "#F472B6",
        accent_text: "#1F0815",
        keyword: "#F472B6",
        string: "#7CE8B8",
        number: "#FCD34D",
        func: "#7DD3FC",
        comment: "#9C84A8",
    },
    PresetSeed {
        id: "laser-lime",
        name: "Laser Lime",
        category: "Neon",
        mode: "dark",
        bg: "#0F1410",
        surface: "#161D18",
        raised: "#1E2821",
        border: "#314236",
        text: "#EFF6EF",
        sub: "#A8BBA8",
        accent: "#A3E635",
        accent_text: "#111A03",
        keyword: "#67E8F9",
        string: "#BEF264",
        number: "#FDE047",
        func: "#86EFAC",
        comment: "#849A86",
    },
    PresetSeed {
        id: "electric-cyan",
        name: "Electric Cyan",
        category: "Neon",
        mode: "dark",
        bg: "#0E151B",
        surface: "#141F28",
        raised: "#1B2A36",
        border: "#2D4659",
        text: "#EBF6FC",
        sub: "#9FC0D4",
        accent: "#22D3EE",
        accent_text: "#04161B",
        keyword: "#C084FC",
        string: "#6EE7B7",
        number: "#FDBA74",
        func: "#38BDF8",
        comment: "#7F9FB3",
    },
    PresetSeed {
        id: "ultraviolet",
        name: "Ultraviolet",
        category: "Neon",
        mode: "dark",
        bg: "#131020",
        surface: "#1B172D",
        raised: "#25203D",
        border: "#3D3561",
        text: "#F0ECFC",
        sub: "#B5ACD4",
        accent: "#A78BFA",
        accent_text: "#130C29",
        keyword: "#E879F9",
        string: "#6EE7B7",
        number: "#FCD34D",
        func: "#7DD3FC",
        comment: "#9087B3",
    },
    // Cyber (5)
    PresetSeed {
        id: "terminal-green",
        name: "Terminal Green",
        category: "Cyber",
        mode: "dark",
        bg: "#0C120E",
        surface: "#121B15",
        raised: "#18241C",
        border: "#2A3F30",
        text: "#D8F3DC",
        sub: "#94B89B",
        accent: "#4ADE80",
        accent_text: "#06190C",
        keyword: "#86EFAC",
        string: "#BBF7D0",
        number: "#FDE047",
        func: "#5EEAD4",
        comment: "#6E9677",
    },
    PresetSeed {
        id: "amber-terminal",
        name: "Amber Terminal",
        category: "Cyber",
        mode: "dark",
        bg: "#14100A",
        surface: "#1E180F",
        raised: "#292115",
        border: "#443723",
        text: "#F9EBC8",
        sub: "#C7B289",
        accent: "#F59E0B",
        accent_text: "#1A1002",
        keyword: "#FBBF24",
        string: "#FDE68A",
        number: "#FB923C",
        func: "#FCD34D",
        comment: "#9E8B67",
    },
    PresetSeed {
        id: "ice-circuit",
        name: "Ice Circuit",
        category: "Cyber",
        mode: "dark",
        bg: "#0E161E",
        surface: "#14202B",
        raised: "#1C2B3A",
        border: "#2F4861",
        text: "#E6F4FA",
        sub: "#9ABBD1",
        accent: "#38BDF8",
        accent_text: "#061824",
        keyword: "#818CF8",
        string: "#5EEAD4",
        number: "#FCD34D",
        func: "#7DD3FC",
        comment: "#7E9CB2",
    },
    PresetSeed {
        id: "synthwave-grid",
        name: "Synthwave Grid",
        category: "Cyber",
        mode: "dark",
        bg: "#171126",
        surface: "#211936",
        raised: "#2C2247",
        border: "#46376E",
        text: "#F5ECFF",
        sub: "#C1B1DB",
        accent: "#F472B6",
        accent_text: "#1D0716",
        keyword: "#F472B6",
        string: "#5EEAD4",
        number: "#FDE047",
        func: "#60A5FA",
        comment: "#9A89B8",
    },
    PresetSeed {
        id: "cyber-rose",
        name: "Cyber Rose",
        category: "Cyber",
        mode: "dark",
        bg: "#1A1016",
        surface: "#24161E",
        raised: "#301E28",
        border: "#4D3140",
        text: "#FAEBF0",
        sub: "#C9AAB5",
        accent: "#FB7185",
        accent_text: "#1F060A",
        keyword: "#FB7185",
        string: "#6EE7B7",
        number: "#FDBA74",
        func: "#7DD3FC",
        comment: "#A3828E",
    },
    // Retro / Nature (4)
    PresetSeed {
        id: "coffee-house",
        name: "Coffee House",
        category: "Retro / Nature",
        mode: "dark",
        bg: "#1C1613",
        surface: "#261E1A",
        raised: "#312722",
        border: "#493A33",
        text: "#F0E5DA",
        sub: "#C0AE9E",
        accent: "#D99A6C",
        accent_text: "#1A1008",
        keyword: "#D4A3C4",
        string: "#A8C68F",
        number: "#E6AC78",
        func: "#8EC3CE",
        comment: "#9C8A7A",
    },
    PresetSeed {
        id: "matcha",
        name: "Matcha",
        category: "Retro / Nature",
        mode: "light",
        bg: "#F2F5EC",
        surface: "#E5EAD9",
        raised: "#FAFCF6",
        border: "#C5CFB0",
        text: "#22291B",
        sub: "#4C593F",
        accent: "#4B6F36",
        accent_text: "#FFFFFF",
        keyword: "#75447E",
        string: "#2E6A3A",
        number: "#9C4E1B",
        func: "#2D5F75",
        comment: "#5E6B50",
    },
    PresetSeed {
        id: "autumn",
        name: "Autumn",
        category: "Retro / Nature",
        mode: "dark",
        bg: "#1D1512",
        surface: "#271C18",
        raised: "#332520",
        border: "#4E3931",
        text: "#F5E9DF",
        sub: "#C7B09E",
        accent: "#E07A5F",
        accent_text: "#1A0A06",
        keyword: "#E07A5F",
        string: "#B7C983",
        number: "#F2CC8F",
        func: "#81B29A",
        comment: "#A38A78",
    },
    PresetSeed {
        id: "lavender-dusk",
        name: "Lavender Dusk",
        category: "Retro / Nature",
        mode: "dark",
        bg: "#1A1826",
        surface: "#232033",
        raised: "#2D2A42",
        border: "#433F61",
        text: "#EEEBF8",
        sub: "#B6B0CF",
        accent: "#B8A1F5",
        accent_text: "#151029",
        keyword: "#CFA1F2",
        string: "#98D1B5",
        number: "#F0BE8A",
        func: "#8FC8EB",
        comment: "#928CAF",
    },
];

fn build_preset(seed: &PresetSeed) -> ResolvedTheme {
    let (mut colors, mut syntax, status) = if seed.mode == "light" {
        neutral_light()
    } else {
        neutral_dark()
    };
    let is_light = seed.mode == "light";
    colors.insert("background".into(), seed.bg.into());
    colors.insert("surface".into(), seed.surface.into());
    colors.insert("surface_raised".into(), seed.raised.into());
    colors.insert("border".into(), seed.border.into());
    colors.insert("main_text".into(), seed.text.into());
    colors.insert("sub_text".into(), seed.sub.into());
    colors.insert("sub_text_2".into(), seed.comment.into());
    colors.insert("selection_background".into(), format!("{}40", seed.accent));
    colors.insert("cursor".into(), seed.accent.into());
    colors.insert(
        "current_line".into(),
        if is_light {
            "#00000009".into()
        } else {
            "#FFFFFF0D".into()
        },
    );
    colors.insert("line_number".into(), seed.comment.into());
    colors.insert("line_number_active".into(), seed.text.into());
    colors.insert("search_highlight".into(), format!("{}55", seed.number));
    colors.insert("accent".into(), seed.accent.into());
    colors.insert("accent_text".into(), seed.accent_text.into());
    colors.insert("link".into(), seed.func.into());
    colors.insert("focus_border".into(), seed.accent.into());

    syntax.insert("comment".into(), seed.comment.into());
    syntax.insert("keyword".into(), seed.keyword.into());
    syntax.insert("string".into(), seed.string.into());
    syntax.insert("number".into(), seed.number.into());
    syntax.insert("function".into(), seed.func.into());
    syntax.insert("variable".into(), seed.text.into());
    syntax.insert("property".into(), seed.func.into());
    syntax.insert("operator".into(), seed.sub.into());
    syntax.insert("punctuation".into(), seed.comment.into());
    syntax.insert("type".into(), seed.number.into());
    syntax.insert("constant".into(), seed.keyword.into());
    syntax.insert("attribute".into(), seed.number.into());

    ResolvedTheme {
        id: seed.id.to_string(),
        name: seed.name.to_string(),
        category: seed.category.to_string(),
        mode: seed.mode.to_string(),
        source: "preset".to_string(),
        colors,
        syntax,
        status,
    }
}

pub fn preset_themes() -> Vec<ResolvedTheme> {
    PRESET_SEEDS.iter().map(build_preset).collect()
}

pub fn default_theme() -> ResolvedTheme {
    preset_themes()
        .into_iter()
        .find(|t| t.id == DEFAULT_THEME_ID)
        .unwrap_or_else(|| build_preset(&PRESET_SEEDS[0]))
}

/// Validates hex-only color format: `#RGB`, `#RRGGBB`, or `#RRGGBBAA` (D35).
/// Rejects `rgb()`, `rgba()`, `hsl()`, named colors, and non-hex strings.
pub fn parse_hex_color(s: &str) -> Option<(u8, u8, u8, u8)> {
    let hex = s.strip_prefix('#')?;
    match hex.len() {
        3 => {
            if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some((r, g, b, 255))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some((r, g, b, 255))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some((r, g, b, a))
        }
        _ => None,
    }
}

fn srgb_channel_to_linear(c: u8) -> f64 {
    let v = (c as f64) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn blend_over(fg: (u8, u8, u8, u8), bg: (u8, u8, u8, u8)) -> (u8, u8, u8) {
    let a = (fg.3 as f64) / 255.0;
    let r = (fg.0 as f64 * a + bg.0 as f64 * (1.0 - a)).round() as u8;
    let g = (fg.1 as f64 * a + bg.1 as f64 * (1.0 - a)).round() as u8;
    let b = (fg.2 as f64 * a + bg.2 as f64 * (1.0 - a)).round() as u8;
    (r, g, b)
}

fn relative_luminance(rgb: (u8, u8, u8)) -> f64 {
    0.2126 * srgb_channel_to_linear(rgb.0)
        + 0.7152 * srgb_channel_to_linear(rgb.1)
        + 0.0722 * srgb_channel_to_linear(rgb.2)
}

/// WCAG 2.1 contrast ratio between `fg_hex` (alpha-composited over `bg_hex`) and `bg_hex`.
pub fn contrast_ratio(fg_hex: &str, bg_hex: &str) -> Option<f64> {
    let fg = parse_hex_color(fg_hex)?;
    let bg = parse_hex_color(bg_hex)?;
    let fg_rgb = blend_over(fg, bg);
    let bg_rgb = (bg.0, bg.1, bg.2);
    let l1 = relative_luminance(fg_rgb);
    let l2 = relative_luminance(bg_rgb);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    Some((hi + 0.05) / (lo + 0.05))
}

fn check_theme_contrast(
    theme: &ResolvedTheme,
    file_label: &str,
    warnings: &mut Vec<SettingsDiagnostic>,
) {
    let Some(bg) = theme.colors.get("background") else {
        return;
    };
    let checks: &[(&str, Option<&String>, &str, f64)] = &[
        ("colors.main_text", theme.colors.get("main_text"), bg, 4.5),
        ("colors.sub_text", theme.colors.get("sub_text"), bg, 4.5),
        ("colors.sub_text_2", theme.colors.get("sub_text_2"), bg, 3.0),
        ("syntax.comment", theme.syntax.get("comment"), bg, 3.0),
    ];
    for (token, fg_opt, bg_val, min_ratio) in checks {
        if let Some(fg) = fg_opt
            && let Some(ratio) = contrast_ratio(fg, bg_val)
            && ratio < *min_ratio
        {
            let strength = if *token == "colors.main_text" && ratio < 3.0 {
                "[Strong warning] "
            } else {
                ""
            };
            warnings.push(SettingsDiagnostic {
                file: file_label.to_string(),
                line: None,
                column: None,
                kind: "contrast".to_string(),
                message: format!(
                    "{strength}Contrast ratio for `{token}` against background in theme `{}` is too low ({ratio:.2}:1 < {min_ratio:.1}:1)",
                    theme.id
                ),
            });
        }
    }
    if let (Some(accent_text), Some(accent)) =
        (theme.colors.get("accent_text"), theme.colors.get("accent"))
        && let Some(ratio) = contrast_ratio(accent_text, accent)
        && ratio < 4.5
    {
        warnings.push(SettingsDiagnostic {
            file: file_label.to_string(),
            line: None,
            column: None,
            kind: "contrast".to_string(),
            message: format!(
                "Contrast ratio for `colors.accent_text` against `colors.accent` in theme `{}` is too low ({ratio:.2}:1 < 4.5:1)",
                theme.id
            ),
        });
    }
}

fn byte_offset_to_line_col(text: &str, offset: usize) -> (usize, usize) {
    let clamped = offset.min(text.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for ch in text[..clamped].chars() {
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn item_loc(text: &str, item: &Item) -> (Option<usize>, Option<usize>) {
    if let Some(span) = item.span() {
        let (l, c) = byte_offset_to_line_col(text, span.start);
        (Some(l), Some(c))
    } else {
        (None, None)
    }
}

/// Scans raw TOML lines for duplicate `[themes.<id>]` headers so duplicates are
/// reported explicitly rather than silently letting the later one win.
fn detect_duplicate_theme_headers(text: &str) -> Vec<(String, usize)> {
    let mut seen = HashSet::new();
    let mut dups = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if let Some(inner) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            let header = inner.trim();
            if let Some(rest) = header.strip_prefix("themes.")
                && !rest.contains('.')
            {
                let id = rest.trim().trim_matches('"').trim_matches('\'').to_string();
                if !seen.insert(id.clone()) {
                    dups.push((id, idx + 1));
                }
            }
        }
    }
    dups
}

struct Diagnostics<'a> {
    warnings: &'a mut Vec<SettingsDiagnostic>,
    errors: &'a mut Vec<SettingsDiagnostic>,
}

fn parse_color_group(
    text: &str,
    theme_id: &str,
    group_name: &str,
    table: &dyn TableLike,
    allowed_keys: &[&str],
    target: &mut BTreeMap<String, String>,
    diags: &mut Diagnostics<'_>,
) -> bool {
    let label = "themes.toml";
    let mut group_valid = true;
    for (k, item) in table.iter() {
        let (line, col) = item_loc(text, item);
        if !allowed_keys.contains(&k) {
            diags.warnings.push(SettingsDiagnostic {
                file: label.to_string(),
                line,
                column: col,
                kind: "unknown".to_string(),
                message: format!("Ignored unknown key `{group_name}.{k}` in theme `{theme_id}`"),
            });
            continue;
        }
        match item.as_str() {
            Some(color_str) if parse_hex_color(color_str.trim()).is_some() => {
                target.insert(k.to_string(), color_str.trim().to_string());
            }
            Some(bad) => {
                group_valid = false;
                diags.errors.push(SettingsDiagnostic {
                    file: label.to_string(),
                    line,
                    column: col,
                    kind: "invalid_value".to_string(),
                    message: format!(
                        "Invalid color `{bad}` for `{group_name}.{k}` in theme `{theme_id}` (only #RGB, #RRGGBB, and #RRGGBBAA are allowed; rgb()/hsl() are rejected)"
                    ),
                });
            }
            None => {
                group_valid = false;
                diags.errors.push(SettingsDiagnostic {
                    file: label.to_string(),
                    line,
                    column: col,
                    kind: "invalid_value".to_string(),
                    message: format!("`{group_name}.{k}` in theme `{theme_id}` must be a string"),
                });
            }
        }
    }
    group_valid
}

/// Loads user themes from `themes_path` and resolves the requested `selected_id`.
/// Invalid themes are rejected without crashing; `active_valid` indicates whether
/// the requested theme itself resolved cleanly.
pub fn load_themes(themes_path: &Path, selected_id: &str) -> LoadedThemes {
    let presets = preset_themes();
    let mut user_themes: BTreeMap<String, ResolvedTheme> = BTreeMap::new();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    if themes_path.is_file() {
        match fs::read_to_string(themes_path) {
            Ok(text) => {
                let dups = detect_duplicate_theme_headers(&text);
                for (dup_id, line_no) in &dups {
                    errors.push(SettingsDiagnostic {
                        file: "themes.toml".to_string(),
                        line: Some(*line_no),
                        column: Some(1),
                        kind: "duplicate".to_string(),
                        message: format!(
                            "Duplicate theme ID `{dup_id}` (last-wins override is not allowed)"
                        ),
                    });
                }

                match text.parse::<DocumentMut>() {
                    Ok(doc) => {
                        if let Some(sv) = doc.get("schema_version") {
                            let (line, col) = item_loc(&text, sv);
                            match sv.as_integer() {
                                Some(v) if v == THEMES_SCHEMA_VERSION => {}
                                Some(v) => warnings.push(SettingsDiagnostic {
                                    file: "themes.toml".to_string(),
                                    line,
                                    column: col,
                                    kind: "schema".to_string(),
                                    message: format!("Unknown schema_version ({v}). Expected: {THEMES_SCHEMA_VERSION}"),
                                }),
                                None => errors.push(SettingsDiagnostic {
                                    file: "themes.toml".to_string(),
                                    line,
                                    column: col,
                                    kind: "invalid_value".to_string(),
                                    message: "schema_version must be an integer".to_string(),
                                }),
                            }
                        }

                        for (top_k, top_item) in doc.as_table().iter() {
                            if top_k == "schema_version" {
                                continue;
                            }
                            if top_k != "themes" {
                                let (line, col) = item_loc(&text, top_item);
                                warnings.push(SettingsDiagnostic {
                                    file: "themes.toml".to_string(),
                                    line,
                                    column: col,
                                    kind: "unknown".to_string(),
                                    message: format!("Ignored unknown key `{top_k}`"),
                                });
                                continue;
                            }
                            let Some(themes_tbl) = top_item.as_table_like() else {
                                let (line, col) = item_loc(&text, top_item);
                                errors.push(SettingsDiagnostic {
                                    file: "themes.toml".to_string(),
                                    line,
                                    column: col,
                                    kind: "invalid_value".to_string(),
                                    message: "[themes] must be a table".to_string(),
                                });
                                continue;
                            };

                            for (theme_id, theme_item) in themes_tbl.iter() {
                                if user_themes.contains_key(theme_id) {
                                    let (line, col) = item_loc(&text, theme_item);
                                    errors.push(SettingsDiagnostic {
                                        file: "themes.toml".to_string(),
                                        line,
                                        column: col,
                                        kind: "duplicate".to_string(),
                                        message: format!("Duplicate theme ID `{theme_id}` (last-wins override is not allowed)"),
                                    });
                                    continue;
                                }
                                let Some(tbl) = theme_item.as_table_like() else {
                                    let (line, col) = item_loc(&text, theme_item);
                                    errors.push(SettingsDiagnostic {
                                        file: "themes.toml".to_string(),
                                        line,
                                        column: col,
                                        kind: "invalid_value".to_string(),
                                        message: format!("Theme `{theme_id}` must be a table"),
                                    });
                                    continue;
                                };

                                let mut valid = true;
                                let mut display_name = theme_id.to_string();
                                let mut mode = "dark".to_string();

                                if let Some(m_item) = tbl.get("mode") {
                                    let (line, col) = item_loc(&text, m_item);
                                    match m_item.as_str() {
                                        Some("dark") => mode = "dark".to_string(),
                                        Some("light") => mode = "light".to_string(),
                                        _ => {
                                            valid = false;
                                            errors.push(SettingsDiagnostic {
                                                file: "themes.toml".to_string(),
                                                line,
                                                column: col,
                                                kind: "invalid_value".to_string(),
                                                message: format!(
                                                    "`mode` in theme `{theme_id}` must be \"dark\" or \"light\""
                                                ),
                                            });
                                        }
                                    }
                                }

                                let (mut colors, mut syntax, mut status) = if mode == "light" {
                                    neutral_light()
                                } else {
                                    neutral_dark()
                                };

                                for (k, item) in tbl.iter() {
                                    let (line, col) = item_loc(&text, item);
                                    match k {
                                        "name" => {
                                            if let Some(s) = item.as_str()
                                                && !s.trim().is_empty()
                                            {
                                                display_name = s.trim().to_string();
                                            }
                                        }
                                        "mode" => {}
                                        "extends" => {
                                            warnings.push(SettingsDiagnostic {
                                                file: "themes.toml".to_string(),
                                                line,
                                                column: col,
                                                kind: "disabled".to_string(),
                                                message: format!(
                                                    "`extends` inheritance in theme `{theme_id}` is not permitted (ignored)"
                                                ),
                                            });
                                        }
                                        "colors" => {
                                            if let Some(g) = item.as_table_like() {
                                                let mut diags = Diagnostics {
                                                    warnings: &mut warnings,
                                                    errors: &mut errors,
                                                };
                                                if !parse_color_group(
                                                    &text,
                                                    theme_id,
                                                    "colors",
                                                    g,
                                                    COLOR_KEYS,
                                                    &mut colors,
                                                    &mut diags,
                                                ) {
                                                    valid = false;
                                                }
                                            } else {
                                                valid = false;
                                                errors.push(SettingsDiagnostic {
                                                    file: "themes.toml".to_string(),
                                                    line,
                                                    column: col,
                                                    kind: "invalid_value".to_string(),
                                                    message: format!("`colors` in theme `{theme_id}` must be a table"),
                                                });
                                            }
                                        }
                                        "syntax" => {
                                            if let Some(g) = item.as_table_like() {
                                                let mut diags = Diagnostics {
                                                    warnings: &mut warnings,
                                                    errors: &mut errors,
                                                };
                                                if !parse_color_group(
                                                    &text,
                                                    theme_id,
                                                    "syntax",
                                                    g,
                                                    SYNTAX_KEYS,
                                                    &mut syntax,
                                                    &mut diags,
                                                ) {
                                                    valid = false;
                                                }
                                            } else {
                                                valid = false;
                                                errors.push(SettingsDiagnostic {
                                                    file: "themes.toml".to_string(),
                                                    line,
                                                    column: col,
                                                    kind: "invalid_value".to_string(),
                                                    message: format!("`syntax` in theme `{theme_id}` must be a table"),
                                                });
                                            }
                                        }
                                        "status" => {
                                            if let Some(g) = item.as_table_like() {
                                                let mut diags = Diagnostics {
                                                    warnings: &mut warnings,
                                                    errors: &mut errors,
                                                };
                                                if !parse_color_group(
                                                    &text,
                                                    theme_id,
                                                    "status",
                                                    g,
                                                    STATUS_KEYS,
                                                    &mut status,
                                                    &mut diags,
                                                ) {
                                                    valid = false;
                                                }
                                            } else {
                                                valid = false;
                                                errors.push(SettingsDiagnostic {
                                                    file: "themes.toml".to_string(),
                                                    line,
                                                    column: col,
                                                    kind: "invalid_value".to_string(),
                                                    message: format!("`status` in theme `{theme_id}` must be a table"),
                                                });
                                            }
                                        }
                                        other => {
                                            warnings.push(SettingsDiagnostic {
                                                file: "themes.toml".to_string(),
                                                line,
                                                column: col,
                                                kind: "unknown".to_string(),
                                                message: format!("Ignored unknown key `{other}` in theme `{theme_id}`"),
                                            });
                                        }
                                    }
                                }

                                if valid {
                                    let resolved = ResolvedTheme {
                                        id: theme_id.to_string(),
                                        name: display_name,
                                        category: "User".to_string(),
                                        mode,
                                        source: "user".to_string(),
                                        colors,
                                        syntax,
                                        status,
                                    };
                                    check_theme_contrast(&resolved, "themes.toml", &mut warnings);
                                    user_themes.insert(theme_id.to_string(), resolved);
                                }
                            }
                        }
                    }
                    Err(err) => {
                        // Avoid duplicating the message if we already caught a duplicate header
                        if dups.is_empty() {
                            let (line, col) = if let Some(span) = err.span() {
                                let (l, c) = byte_offset_to_line_col(&text, span.start);
                                (Some(l), Some(c))
                            } else {
                                (None, None)
                            };
                            errors.push(SettingsDiagnostic {
                                file: "themes.toml".to_string(),
                                line,
                                column: col,
                                kind: "parse".to_string(),
                                message: err.message().to_string(),
                            });
                        }
                    }
                }
            }
            Err(e) => {
                errors.push(SettingsDiagnostic {
                    file: "themes.toml".to_string(),
                    line: None,
                    column: None,
                    kind: "io".to_string(),
                    message: format!("Failed to read file: {e}"),
                });
            }
        }
    }

    let mut available: Vec<ThemeSummary> = presets
        .iter()
        .map(|t| ThemeSummary {
            id: t.id.clone(),
            selector: t.id.clone(),
            name: t.name.clone(),
            category: t.category.clone(),
            mode: t.mode.clone(),
            source: "preset".to_string(),
        })
        .collect();
    for t in user_themes.values() {
        available.push(ThemeSummary {
            id: t.id.clone(),
            selector: format!("user:{}", t.id),
            name: t.name.clone(),
            category: "User".to_string(),
            mode: t.mode.clone(),
            source: "user".to_string(),
        });
    }

    let (active, active_valid) = if let Some(user_id) = selected_id.strip_prefix("user:") {
        if let Some(t) = user_themes.get(user_id) {
            (t.clone(), true)
        } else {
            errors.push(SettingsDiagnostic {
                file: "config.toml".to_string(),
                line: None,
                column: None,
                kind: "invalid_value".to_string(),
                message: format!("User theme `{user_id}` was not found or is invalid (keeping previous valid theme)"),
            });
            (default_theme(), false)
        }
    } else if let Some(p) = presets.iter().find(|t| t.id == selected_id) {
        (p.clone(), true)
    } else if let Some(u) = user_themes.get(selected_id) {
        (u.clone(), true)
    } else {
        warnings.push(SettingsDiagnostic {
            file: "config.toml".to_string(),
            line: None,
            column: None,
            kind: "unknown".to_string(),
            message: format!(
                "Unknown or invalid theme `{selected_id}` (keeping previous valid theme)"
            ),
        });
        (default_theme(), false)
    };

    LoadedThemes {
        active,
        active_valid,
        available,
        errors,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_file(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dosfolio_theme_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir.join("themes.toml")
    }

    #[test]
    fn has_25_presets_with_40_tokens_and_readable_contrast() {
        let presets = preset_themes();
        assert_eq!(presets.len(), 25);
        let light_count = presets.iter().filter(|t| t.mode == "light").count();
        assert_eq!(light_count, 6);
        for p in &presets {
            assert_eq!(p.colors.len(), 17, "preset {} colors len", p.id);
            assert_eq!(p.syntax.len(), 14, "preset {} syntax len", p.id);
            assert_eq!(p.status.len(), 9, "preset {} status len", p.id);
            let bg = &p.colors["background"];
            let fg = &p.colors["main_text"];
            let ratio = contrast_ratio(fg, bg).unwrap();
            assert!(ratio >= 4.5, "preset {} contrast too low: {ratio:.2}", p.id);
        }
    }

    #[test]
    fn validates_hex_only_and_rejects_rgb_hsl() {
        assert!(parse_hex_color("#fff").is_some());
        assert!(parse_hex_color("#181B22").is_some());
        assert!(parse_hex_color("#2F5D8AB3").is_some());
        assert!(parse_hex_color("rgb(1, 2, 3)").is_none());
        assert!(parse_hex_color("hsl(120, 100%, 50%)").is_none());
        assert!(parse_hex_color("red").is_none());
        assert!(parse_hex_color("#12345").is_none());

        let path = unique_file("rgb");
        fs::write(
            &path,
            "schema_version = 1\n[themes.bad]\nname = \"Bad\"\nmode = \"dark\"\n[themes.bad.colors]\nbackground = \"rgb(0, 0, 0)\"\n",
        )
        .unwrap();
        let loaded = load_themes(&path, "user:bad");
        assert!(!loaded.active_valid);
        assert!(loaded.errors.iter().any(|e| e.message.contains("rgb()")));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn fills_missing_tokens_from_mode_neutral_theme() {
        let path = unique_file("partial");
        fs::write(
            &path,
            "schema_version = 1\n[themes.my-light]\nname = \"My Light\"\nmode = \"light\"\n[themes.my-light.colors]\naccent = \"#D946EF\"\n",
        )
        .unwrap();
        let loaded = load_themes(&path, "user:my-light");
        assert!(loaded.active_valid);
        assert_eq!(loaded.active.mode, "light");
        assert_eq!(
            loaded.active.colors.get("accent").map(String::as_str),
            Some("#D946EF")
        );
        // Filled from neutral_light()
        assert_eq!(
            loaded.active.colors.get("background").map(String::as_str),
            Some("#FAF7F0")
        );
        assert_eq!(loaded.active.syntax.len(), 14);
        assert_eq!(loaded.active.status.len(), 9);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn warns_and_ignores_extends_and_unknown_keys() {
        let path = unique_file("extends");
        fs::write(
            &path,
            "schema_version = 1\n[themes.custom]\nname = \"Custom\"\nmode = \"dark\"\nextends = \"inkstone\"\nfoo = 1\n[themes.custom.colors]\nunknown_slot = \"#112233\"\n",
        )
        .unwrap();
        let loaded = load_themes(&path, "user:custom");
        assert!(loaded.active_valid);
        assert!(
            loaded
                .warnings
                .iter()
                .any(|w| w.message.contains("extends"))
        );
        assert!(loaded.warnings.iter().any(|w| w.message.contains("foo")));
        assert!(
            loaded
                .warnings
                .iter()
                .any(|w| w.message.contains("unknown_slot"))
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn rejects_duplicate_theme_ids_without_last_wins() {
        let path = unique_file("dup");
        fs::write(
            &path,
            "schema_version = 1\n[themes.same]\nname = \"First\"\nmode = \"dark\"\n[themes.same]\nname = \"Second\"\nmode = \"light\"\n",
        )
        .unwrap();
        let loaded = load_themes(&path, "user:same");
        assert!(!loaded.active_valid);
        assert!(
            loaded
                .errors
                .iter()
                .any(|e| e.kind == "duplicate" && e.message.contains("same")),
            "expected duplicate error, got: {:?}",
            loaded.errors
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn warns_on_low_contrast() {
        let path = unique_file("contrast");
        fs::write(
            &path,
            "schema_version = 1\n[themes.low]\nname = \"Low\"\nmode = \"dark\"\n[themes.low.colors]\nbackground = \"#202020\"\nmain_text = \"#282828\"\n",
        )
        .unwrap();
        let loaded = load_themes(&path, "user:low");
        assert!(loaded.active_valid);
        assert!(
            loaded
                .warnings
                .iter()
                .any(|w| w.kind == "contrast" && w.message.contains("main_text")),
            "expected contrast warning, got: {:?}",
            loaded.warnings
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
