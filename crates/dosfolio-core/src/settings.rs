//! Declarative settings schema, TOML loading, default generation, workspace overrides,
//! keybindings/snippets validation, and `.editorconfig` merging (D24 / D25 / D26 / D34).
//!
//! Uses `toml_edit` (MIT OR Apache-2.0) so future settings GUI write-back can preserve
//! comments and formatting directly from the parsed document.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use toml_edit::{DocumentMut, Item};

use crate::editorconfig::{self, EditorConfigProps};
use crate::themes::{self, ResolvedTheme, ThemeSummary};

pub const CONFIG_SCHEMA_VERSION: i64 = 1;
pub const KEYBINDINGS_SCHEMA_VERSION: i64 = 1;
pub const SNIPPETS_SCHEMA_VERSION: i64 = 1;
pub const THEMES_SCHEMA_VERSION: i64 = 1;

pub const DEFAULT_FONT_FAMILY: &str = r#"ui-monospace, SFMono-Regular, Menlo, Consolas, "Hiragino Kaku Gothic ProN", "Noto Sans Mono CJK JP", "Noto Sans CJK JP", monospace"#;

pub const KNOWN_COMMAND_IDS: &[&str] = &[
    "workspace.openFolder",
    "workspace.refresh",
    "search.quickOpen",
    "file.open",
    "file.save",
    "settings.openConfig",
    "preview.toggle",
    "preview.toggleFollow",
];

const DEFAULT_CONFIG_TOML: &str = r#"# DosFolio main configuration file (config.toml)
# Changes reload automatically on save without restarting.
schema_version = 1

[editor]
# Tab width (1-16)
tab_size = 4
# Insert spaces when pressing Tab (true: spaces / false: tabs)
insert_spaces = true
# Wrap long lines (true: wrap / false: horizontal scroll)
word_wrap = true
# Editor font family
font_family = 'ui-monospace, SFMono-Regular, Menlo, Consolas, "Hiragino Kaku Gothic ProN", "Noto Sans Mono CJK JP", "Noto Sans CJK JP", monospace'
# Editor font size (8-48)
font_size = 14

[theme]
# Theme ID (one of 25 built-in presets, or "user:<id>" for a user theme in themes.toml)
# Built-in presets:
#   Classic: porcelain, inkstone, sepia-archive, slate-standard, forest-ledger, burgundy
#   Studio / Minimal: graphite, mist, ocean-slate, sakura-paper, sand
#   Neon: neon-noir, magenta-pulse, laser-lime, electric-cyan, ultraviolet
#   Cyber: terminal-green, amber-terminal, ice-circuit, synthwave-grid, cyber-rose
#   Retro / Nature: coffee-house, matcha, autumn, lavender-dusk
name = "inkstone"

[file]
# Default line ending for new files ("LF" | "CRLF" | "CR")
default_eol = "LF"
# Default encoding for new files ("UTF-8" | "UTF-8-BOM" | "Shift_JIS" | "EUC-JP" | "UTF-16LE" | "UTF-16BE")
default_encoding = "UTF-8"
"#;

const DEFAULT_KEYBINDINGS_TOML: &str = r#"# DosFolio keybinding overrides (keybindings.toml)
# Define only shortcut overrides mapped to command IDs.
# Unknown command IDs are ignored with a warning.
#
# Available command IDs:
#   "workspace.openFolder", "workspace.refresh", "search.quickOpen",
#   "file.open", "file.save", "settings.openConfig",
#   "preview.toggle", "preview.toggleFollow"
#
# Example:
# [bindings]
# "settings.openConfig" = "Mod+,"
schema_version = 1

[bindings]
"#;

const DEFAULT_SNIPPETS_TOML: &str = include_str!("../assets/snippets.toml");

const DEFAULT_THEMES_TOML: &str = "\
# DosFolio user theme definitions (themes.toml)
# D35: Define all user themes in this single file.
# Only #RGB / #RRGGBB / #RRGGBBAA hex colors are allowed (rgb() / hsl() are rejected).
# Unspecified tokens fall back to the neutral palette for the theme mode (\"dark\" | \"light\").
# `extends` inheritance is not permitted (ignored with a warning).
# Existing files are never overwritten on startup.
#
# Example (select in config.toml with name = \"user:midnight-desk\"):
# [themes.midnight-desk]
# name = \"Midnight Desk\"
# mode = \"dark\"
#
# [themes.midnight-desk.colors]
# background = \"#181B22\"
# main_text = \"#E6EDF3\"
# accent = \"#60A5FA\"
schema_version = 1
";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SettingFieldSchema {
    pub key: &'static str,
    pub value_type: &'static str, // "integer" | "boolean" | "string" | "enum"
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub enum_values: Option<Vec<&'static str>>,
    pub default_value: Value,
    pub description: &'static str,
    pub workspace_overridable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SettingsValues {
    pub tab_size: i64,
    pub insert_spaces: bool,
    pub word_wrap: bool,
    pub font_family: String,
    pub font_size: i64,
    pub theme_name: String,
    pub default_eol: String,
    pub default_encoding: String,
}

impl Default for SettingsValues {
    fn default() -> Self {
        Self {
            tab_size: 4,
            insert_spaces: true,
            word_wrap: true,
            font_family: DEFAULT_FONT_FAMILY.to_string(),
            font_size: 14,
            theme_name: "inkstone".to_string(),
            default_eol: "LF".to_string(),
            default_encoding: "UTF-8".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDiagnostic {
    pub file: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub kind: String, // "parse" | "schema" | "unknown" | "disabled" | "invalid_value" | "io"
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFilePaths {
    pub config: String,
    pub keybindings: String,
    pub themes: String,
    pub snippets: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LoadSettingsResult {
    pub ok: bool,
    pub config_dir: String,
    pub paths: ConfigFilePaths,
    pub schema: Vec<SettingFieldSchema>,
    pub global: SettingsValues,
    pub effective: SettingsValues,
    pub sources: BTreeMap<String, String>,
    pub keybindings: BTreeMap<String, String>,
    pub snippets_count: usize,
    pub editorconfig: EditorConfigProps,
    pub theme: ResolvedTheme,
    pub theme_valid: bool,
    pub available_themes: Vec<ThemeSummary>,
    pub errors: Vec<SettingsDiagnostic>,
    pub warnings: Vec<SettingsDiagnostic>,
    pub watch_fingerprint: String,
}

#[derive(Debug, Clone, Default)]
struct PartialSettings {
    tab_size: Option<i64>,
    insert_spaces: Option<bool>,
    word_wrap: Option<bool>,
    font_family: Option<String>,
    font_size: Option<i64>,
    theme_name: Option<String>,
    default_eol: Option<String>,
    default_encoding: Option<String>,
}

pub fn settings_schema() -> Vec<SettingFieldSchema> {
    vec![
        SettingFieldSchema {
            key: "editor.tab_size",
            value_type: "integer",
            min: Some(1),
            max: Some(16),
            enum_values: None,
            default_value: Value::from(4),
            description: "Tab width (1-16)",
            workspace_overridable: true,
        },
        SettingFieldSchema {
            key: "editor.insert_spaces",
            value_type: "boolean",
            min: None,
            max: None,
            enum_values: None,
            default_value: Value::from(true),
            description: "Insert spaces when pressing Tab",
            workspace_overridable: true,
        },
        SettingFieldSchema {
            key: "editor.word_wrap",
            value_type: "boolean",
            min: None,
            max: None,
            enum_values: None,
            default_value: Value::from(true),
            description: "Wrap long lines",
            workspace_overridable: true,
        },
        SettingFieldSchema {
            key: "editor.font_family",
            value_type: "string",
            min: None,
            max: None,
            enum_values: None,
            default_value: Value::from(DEFAULT_FONT_FAMILY),
            description: "Editor font family",
            workspace_overridable: false,
        },
        SettingFieldSchema {
            key: "editor.font_size",
            value_type: "integer",
            min: Some(8),
            max: Some(48),
            enum_values: None,
            default_value: Value::from(14),
            description: "Editor font size (8-48)",
            workspace_overridable: false,
        },
        SettingFieldSchema {
            key: "theme.name",
            value_type: "string",
            min: None,
            max: None,
            enum_values: None,
            default_value: Value::from("inkstone"),
            description: "Active theme ID",
            workspace_overridable: false,
        },
        SettingFieldSchema {
            key: "file.default_eol",
            value_type: "enum",
            min: None,
            max: None,
            enum_values: Some(vec!["LF", "CRLF", "CR"]),
            default_value: Value::from("LF"),
            description: "Default line ending for new files",
            workspace_overridable: true,
        },
        SettingFieldSchema {
            key: "file.default_encoding",
            value_type: "enum",
            min: None,
            max: None,
            enum_values: Some(vec![
                "UTF-8",
                "UTF-8-BOM",
                "Shift_JIS",
                "EUC-JP",
                "UTF-16LE",
                "UTF-16BE",
            ]),
            default_value: Value::from("UTF-8"),
            description: "Default encoding for new files",
            workspace_overridable: true,
        },
    ]
}

/// Returns `~/.config/dosfolio` (or `$XDG_CONFIG_HOME/dosfolio`) on both Linux and macOS (D2).
pub fn config_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("dosfolio");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home).join(".config").join("dosfolio");
    }
    std::env::temp_dir().join("dosfolio")
}

pub fn config_paths_for(dir: &Path) -> ConfigFilePaths {
    ConfigFilePaths {
        config: dir.join("config.toml").to_string_lossy().into_owned(),
        keybindings: dir.join("keybindings.toml").to_string_lossy().into_owned(),
        themes: dir.join("themes.toml").to_string_lossy().into_owned(),
        snippets: dir.join("snippets.toml").to_string_lossy().into_owned(),
    }
}

/// Creates missing default config files under `dir`. Never overwrites existing files.
pub fn ensure_default_config_in(dir: &Path) -> Result<ConfigFilePaths, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create config directory: {e}"))?;

    let files = [
        ("config.toml", DEFAULT_CONFIG_TOML),
        ("keybindings.toml", DEFAULT_KEYBINDINGS_TOML),
        ("snippets.toml", DEFAULT_SNIPPETS_TOML),
        ("themes.toml", DEFAULT_THEMES_TOML),
    ];

    for (name, content) in files {
        let path = dir.join(name);
        if path.exists() {
            continue;
        }
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                f.write_all(content.as_bytes())
                    .map_err(|e| format!("Failed to write {name}: {e}"))?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // Race-safe: never overwrite existing file.
            }
            Err(e) => return Err(format!("Failed to create {name}: {e}")),
        }
    }

    Ok(config_paths_for(dir))
}

pub fn ensure_default_config() -> Result<ConfigFilePaths, String> {
    ensure_default_config_in(&config_dir())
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

fn item_line_col(text: &str, item: &Item) -> (Option<usize>, Option<usize>) {
    if let Some(span) = item.span() {
        let (l, c) = byte_offset_to_line_col(text, span.start);
        (Some(l), Some(c))
    } else {
        (None, None)
    }
}

fn parse_toml_doc(
    file_label: &str,
    text: &str,
    errors: &mut Vec<SettingsDiagnostic>,
) -> Option<DocumentMut> {
    match text.parse::<DocumentMut>() {
        Ok(doc) => Some(doc),
        Err(err) => {
            let (line, column) = if let Some(span) = err.span() {
                let (l, c) = byte_offset_to_line_col(text, span.start);
                (Some(l), Some(c))
            } else {
                (None, None)
            };
            errors.push(SettingsDiagnostic {
                file: file_label.to_string(),
                line,
                column,
                kind: "parse".to_string(),
                message: err.message().to_string(),
            });
            None
        }
    }
}

fn is_exec_or_network_key(full_key: &str) -> bool {
    let k = full_key.to_ascii_lowercase();
    const PATTERNS: &[&str] = &[
        "ai",
        "api_key",
        "apikey",
        "endpoint",
        "base_url",
        "url",
        "command",
        "cmd",
        "exec",
        "shell",
        "script",
        "hook",
        "plugin",
        "proxy",
        "token",
        "secret",
        "env",
        "load_path",
        "include",
        "import",
        "mcp",
        "lsp",
        "server",
        "network",
        "http",
        "ssh",
        "external",
    ];
    for pat in PATTERNS {
        if k == *pat {
            return true;
        }
        // Check segment match (e.g. `ai.endpoint`, `editor.external_command`, `api_key_env`)
        for seg in k.split(['.', '_', '-']) {
            if seg == *pat {
                return true;
            }
        }
        if k.contains(*pat) && pat.contains('_') {
            return true;
        }
    }
    false
}

fn check_schema_version(
    file_label: &str,
    text: &str,
    doc: &DocumentMut,
    expected: i64,
    warnings: &mut Vec<SettingsDiagnostic>,
    errors: &mut Vec<SettingsDiagnostic>,
) {
    if let Some(item) = doc.get("schema_version") {
        let (line, col) = item_line_col(text, item);
        match item.as_integer() {
            Some(v) if v == expected => {}
            Some(v) => warnings.push(SettingsDiagnostic {
                file: file_label.to_string(),
                line,
                column: col,
                kind: "schema".to_string(),
                message: format!("Unknown schema_version ({v}). Expected: {expected}"),
            }),
            None => errors.push(SettingsDiagnostic {
                file: file_label.to_string(),
                line,
                column: col,
                kind: "invalid_value".to_string(),
                message: "schema_version must be an integer".to_string(),
            }),
        }
    } else {
        warnings.push(SettingsDiagnostic {
            file: file_label.to_string(),
            line: Some(1),
            column: Some(1),
            kind: "schema".to_string(),
            message: format!("Missing schema_version (expected: {expected})"),
        });
    }
}

fn parse_settings_table(
    file_label: &str,
    text: &str,
    doc: &DocumentMut,
    is_workspace: bool,
    warnings: &mut Vec<SettingsDiagnostic>,
    errors: &mut Vec<SettingsDiagnostic>,
) -> PartialSettings {
    let mut partial = PartialSettings::default();
    let schema_map: HashMap<&str, SettingFieldSchema> =
        settings_schema().into_iter().map(|s| (s.key, s)).collect();

    for (top_key, top_item) in doc.as_table().iter() {
        if top_key == "schema_version" {
            continue;
        }
        if let Some(sub_table) = top_item.as_table_like() {
            if !matches!(top_key, "editor" | "theme" | "file") {
                let (line, col) = item_line_col(text, top_item);
                let (kind, msg) = if is_workspace && is_exec_or_network_key(top_key) {
                    (
                        "disabled",
                        format!(
                            "Section [{top_key}] involves execution/networking and is disabled in workspace settings"
                        ),
                    )
                } else {
                    ("unknown", format!("Ignored unknown section [{top_key}]"))
                };
                warnings.push(SettingsDiagnostic {
                    file: file_label.to_string(),
                    line,
                    column: col,
                    kind: kind.to_string(),
                    message: msg,
                });
                continue;
            }

            for (sub_key, sub_item) in sub_table.iter() {
                let full_key = format!("{top_key}.{sub_key}");
                let (line, col) = item_line_col(text, sub_item);

                if is_workspace && is_exec_or_network_key(&full_key) {
                    warnings.push(SettingsDiagnostic {
                        file: file_label.to_string(),
                        line,
                        column: col,
                        kind: "disabled".to_string(),
                        message: format!(
                            "Key `{full_key}` involves execution/networking and is disabled in workspace settings"
                        ),
                    });
                    continue;
                }

                let Some(field) = schema_map.get(full_key.as_str()) else {
                    warnings.push(SettingsDiagnostic {
                        file: file_label.to_string(),
                        line,
                        column: col,
                        kind: "unknown".to_string(),
                        message: format!("Ignored unknown key `{full_key}`"),
                    });
                    continue;
                };

                if is_workspace && !field.workspace_overridable {
                    warnings.push(SettingsDiagnostic {
                        file: file_label.to_string(),
                        line,
                        column: col,
                        kind: "disabled".to_string(),
                        message: format!(
                            "Key `{full_key}` cannot be overridden in workspace settings (disabled)"
                        ),
                    });
                    continue;
                }

                match full_key.as_str() {
                    "editor.tab_size" => match sub_item.as_integer() {
                        Some(v) if (1..=16).contains(&v) => partial.tab_size = Some(v),
                        _ => errors.push(SettingsDiagnostic {
                            file: file_label.to_string(),
                            line,
                            column: col,
                            kind: "invalid_value".to_string(),
                            message: "`editor.tab_size` must be an integer between 1 and 16"
                                .to_string(),
                        }),
                    },
                    "editor.insert_spaces" => match sub_item.as_bool() {
                        Some(v) => partial.insert_spaces = Some(v),
                        None => errors.push(SettingsDiagnostic {
                            file: file_label.to_string(),
                            line,
                            column: col,
                            kind: "invalid_value".to_string(),
                            message: "`editor.insert_spaces` must be a boolean".to_string(),
                        }),
                    },
                    "editor.word_wrap" => match sub_item.as_bool() {
                        Some(v) => partial.word_wrap = Some(v),
                        None => errors.push(SettingsDiagnostic {
                            file: file_label.to_string(),
                            line,
                            column: col,
                            kind: "invalid_value".to_string(),
                            message: "`editor.word_wrap` must be a boolean".to_string(),
                        }),
                    },
                    "editor.font_family" => match sub_item.as_str() {
                        Some(s) if !s.trim().is_empty() => {
                            partial.font_family = Some(s.to_string())
                        }
                        _ => errors.push(SettingsDiagnostic {
                            file: file_label.to_string(),
                            line,
                            column: col,
                            kind: "invalid_value".to_string(),
                            message: "`editor.font_family` must be a non-empty string".to_string(),
                        }),
                    },
                    "editor.font_size" => match sub_item.as_integer() {
                        Some(v) if (8..=48).contains(&v) => partial.font_size = Some(v),
                        _ => errors.push(SettingsDiagnostic {
                            file: file_label.to_string(),
                            line,
                            column: col,
                            kind: "invalid_value".to_string(),
                            message: "`editor.font_size` must be an integer between 8 and 48"
                                .to_string(),
                        }),
                    },
                    "theme.name" => match sub_item.as_str() {
                        Some(s) if !s.trim().is_empty() => {
                            partial.theme_name = Some(s.trim().to_string())
                        }
                        _ => errors.push(SettingsDiagnostic {
                            file: file_label.to_string(),
                            line,
                            column: col,
                            kind: "invalid_value".to_string(),
                            message: "`theme.name` must be a non-empty string".to_string(),
                        }),
                    },
                    "file.default_eol" => match sub_item.as_str() {
                        Some(s) if matches!(s, "LF" | "CRLF" | "CR") => {
                            partial.default_eol = Some(s.to_string())
                        }
                        _ => errors.push(SettingsDiagnostic {
                            file: file_label.to_string(),
                            line,
                            column: col,
                            kind: "invalid_value".to_string(),
                            message: "`file.default_eol` must be \"LF\", \"CRLF\", or \"CR\""
                                .to_string(),
                        }),
                    },
                    "file.default_encoding" => match sub_item.as_str() {
                        Some(s)
                            if matches!(
                                s,
                                "UTF-8"
                                    | "UTF-8-BOM"
                                    | "Shift_JIS"
                                    | "EUC-JP"
                                    | "UTF-16LE"
                                    | "UTF-16BE"
                            ) =>
                        {
                            partial.default_encoding = Some(s.to_string())
                        }
                        _ => errors.push(SettingsDiagnostic {
                            file: file_label.to_string(),
                            line,
                            column: col,
                            kind: "invalid_value".to_string(),
                            message: "Unsupported encoding for `file.default_encoding`".to_string(),
                        }),
                    },
                    _ => {}
                }
            }
        } else {
            let (line, col) = item_line_col(text, top_item);
            let (kind, msg) = if is_workspace && is_exec_or_network_key(top_key) {
                (
                    "disabled",
                    format!(
                        "Key `{top_key}` involves execution/networking and is disabled in workspace settings"
                    ),
                )
            } else {
                ("unknown", format!("Ignored unknown key `{top_key}`"))
            };
            warnings.push(SettingsDiagnostic {
                file: file_label.to_string(),
                line,
                column: col,
                kind: kind.to_string(),
                message: msg,
            });
        }
    }

    partial
}

fn load_keybindings(
    path: &Path,
    warnings: &mut Vec<SettingsDiagnostic>,
    errors: &mut Vec<SettingsDiagnostic>,
) -> BTreeMap<String, String> {
    let mut bindings = BTreeMap::new();
    let label = "keybindings.toml";
    let Ok(text) = fs::read_to_string(path) else {
        return bindings;
    };
    let Some(doc) = parse_toml_doc(label, &text, errors) else {
        return bindings;
    };
    check_schema_version(
        label,
        &text,
        &doc,
        KEYBINDINGS_SCHEMA_VERSION,
        warnings,
        errors,
    );

    for (top_key, top_item) in doc.as_table().iter() {
        if top_key == "schema_version" {
            continue;
        }
        if top_key != "bindings" {
            let (line, col) = item_line_col(&text, top_item);
            warnings.push(SettingsDiagnostic {
                file: label.to_string(),
                line,
                column: col,
                kind: "unknown".to_string(),
                message: format!("Ignored unknown key `{top_key}`"),
            });
            continue;
        }
        let Some(table) = top_item.as_table_like() else {
            let (line, col) = item_line_col(&text, top_item);
            errors.push(SettingsDiagnostic {
                file: label.to_string(),
                line,
                column: col,
                kind: "invalid_value".to_string(),
                message: "[bindings] must be a table".to_string(),
            });
            continue;
        };
        for (cmd_id, item) in table.iter() {
            let (line, col) = item_line_col(&text, item);
            if !KNOWN_COMMAND_IDS.contains(&cmd_id) {
                warnings.push(SettingsDiagnostic {
                    file: label.to_string(),
                    line,
                    column: col,
                    kind: "unknown".to_string(),
                    message: format!("Ignored unknown command ID `{cmd_id}`"),
                });
                continue;
            }
            match item.as_str() {
                Some(shortcut) if !shortcut.trim().is_empty() => {
                    bindings.insert(cmd_id.to_string(), shortcut.trim().to_string());
                }
                _ => {
                    errors.push(SettingsDiagnostic {
                        file: label.to_string(),
                        line,
                        column: col,
                        kind: "invalid_value".to_string(),
                        message: format!(
                            "Shortcut for command `{cmd_id}` must be a non-empty string"
                        ),
                    });
                }
            }
        }
    }
    bindings
}

fn validate_snippets(
    path: &Path,
    warnings: &mut Vec<SettingsDiagnostic>,
    errors: &mut Vec<SettingsDiagnostic>,
) -> usize {
    let label = "snippets.toml";
    let Ok(text) = fs::read_to_string(path) else {
        return 0;
    };
    let Some(doc) = parse_toml_doc(label, &text, errors) else {
        return 0;
    };
    check_schema_version(
        label,
        &text,
        &doc,
        SNIPPETS_SCHEMA_VERSION,
        warnings,
        errors,
    );

    let mut valid_count = 0usize;
    for (top_key, top_item) in doc.as_table().iter() {
        if top_key == "schema_version" {
            continue;
        }
        if top_key != "snippets" {
            let (line, col) = item_line_col(&text, top_item);
            warnings.push(SettingsDiagnostic {
                file: label.to_string(),
                line,
                column: col,
                kind: "unknown".to_string(),
                message: format!("Ignored unknown key `{top_key}`"),
            });
            continue;
        }
        let Some(arr) = top_item.as_array_of_tables() else {
            let (line, col) = item_line_col(&text, top_item);
            errors.push(SettingsDiagnostic {
                file: label.to_string(),
                line,
                column: col,
                kind: "invalid_value".to_string(),
                message: "[[snippets]] must be an array of tables".to_string(),
            });
            continue;
        };
        for (idx, table) in arr.iter().enumerate() {
            let mut ok = true;
            for req in ["id", "language", "label", "snippet"] {
                if table
                    .get(req)
                    .and_then(Item::as_str)
                    .is_none_or(|s| s.is_empty())
                {
                    warnings.push(SettingsDiagnostic {
                        file: label.to_string(),
                        line: table
                            .span()
                            .map(|s| byte_offset_to_line_col(&text, s.start).0),
                        column: table
                            .span()
                            .map(|s| byte_offset_to_line_col(&text, s.start).1),
                        kind: "invalid_value".to_string(),
                        message: format!(
                            "snippets[{idx}] is missing required string field `{req}`"
                        ),
                    });
                    ok = false;
                }
            }
            if let Some(exp) = table.get("expand")
                && exp.as_bool().is_none()
            {
                warnings.push(SettingsDiagnostic {
                    file: label.to_string(),
                    line: exp
                        .span()
                        .map(|s| byte_offset_to_line_col(&text, s.start).0),
                    column: exp
                        .span()
                        .map(|s| byte_offset_to_line_col(&text, s.start).1),
                    kind: "invalid_value".to_string(),
                    message: format!("snippets[{idx}].expand must be a boolean"),
                });
                ok = false;
            }
            for (k, _v) in table.iter() {
                if !matches!(
                    k,
                    "id" | "language" | "label" | "snippet" | "description" | "expand"
                ) {
                    warnings.push(SettingsDiagnostic {
                        file: label.to_string(),
                        line: table
                            .span()
                            .map(|s| byte_offset_to_line_col(&text, s.start).0),
                        column: None,
                        kind: "unknown".to_string(),
                        message: format!("Ignored unknown key `{k}` in snippets[{idx}]"),
                    });
                }
            }
            if ok {
                valid_count += 1;
            }
        }
    }
    valid_count
}

fn apply_partial(
    base: &mut SettingsValues,
    sources: &mut BTreeMap<String, String>,
    partial: &PartialSettings,
    source_name: &str,
) {
    if let Some(v) = partial.tab_size {
        base.tab_size = v;
        sources.insert("editor.tab_size".to_string(), source_name.to_string());
    }
    if let Some(v) = partial.insert_spaces {
        base.insert_spaces = v;
        sources.insert("editor.insert_spaces".to_string(), source_name.to_string());
    }
    if let Some(v) = partial.word_wrap {
        base.word_wrap = v;
        sources.insert("editor.word_wrap".to_string(), source_name.to_string());
    }
    if let Some(ref v) = partial.font_family {
        base.font_family = v.clone();
        sources.insert("editor.font_family".to_string(), source_name.to_string());
    }
    if let Some(v) = partial.font_size {
        base.font_size = v;
        sources.insert("editor.font_size".to_string(), source_name.to_string());
    }
    if let Some(ref v) = partial.theme_name {
        base.theme_name = v.clone();
        sources.insert("theme.name".to_string(), source_name.to_string());
    }
    if let Some(ref v) = partial.default_eol {
        base.default_eol = v.clone();
        sources.insert("file.default_eol".to_string(), source_name.to_string());
    }
    if let Some(ref v) = partial.default_encoding {
        base.default_encoding = v.clone();
        sources.insert("file.default_encoding".to_string(), source_name.to_string());
    }
}

fn apply_editorconfig(
    base: &mut SettingsValues,
    sources: &mut BTreeMap<String, String>,
    ec: &EditorConfigProps,
) {
    if let Some(ref style) = ec.indent_style {
        base.insert_spaces = style == "space";
        sources.insert(
            "editor.insert_spaces".to_string(),
            "editorconfig".to_string(),
        );
    }
    if let Some(size) = ec.indent_size {
        base.tab_size = size as i64;
        sources.insert("editor.tab_size".to_string(), "editorconfig".to_string());
    } else if let Some(tw) = ec.tab_width {
        base.tab_size = tw as i64;
        sources.insert("editor.tab_size".to_string(), "editorconfig".to_string());
    }
    if let Some(ref eol) = ec.end_of_line {
        base.default_eol = eol.clone();
        sources.insert("file.default_eol".to_string(), "editorconfig".to_string());
    }
    if let Some(ref cs) = ec.charset {
        base.default_encoding = cs.clone();
        sources.insert(
            "file.default_encoding".to_string(),
            "editorconfig".to_string(),
        );
    }
}

fn file_stamp(path: &Path) -> String {
    match fs::metadata(path) {
        Ok(m) => {
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            format!("{}:{}:{}", path.display(), mtime, m.len())
        }
        Err(_) => format!("{}:missing", path.display()),
    }
}

pub fn compute_watch_fingerprint(
    dir: &Path,
    workspace_root: Option<&Path>,
    active_file: Option<&Path>,
) -> String {
    let mut parts = vec![
        file_stamp(&dir.join("config.toml")),
        file_stamp(&dir.join("keybindings.toml")),
        file_stamp(&dir.join("snippets.toml")),
        file_stamp(&dir.join("themes.toml")),
        file_stamp(&dir.join("image_allowlist.toml")),
    ];
    if let Some(ws) = workspace_root {
        parts.push(file_stamp(&ws.join(".dosfolio.toml")));
    }
    if let Some(file) = active_file {
        let mut cur = file.parent();
        let mut depth = 0usize;
        while let Some(d) = cur {
            if depth > 16 {
                break;
            }
            let ec = d.join(".editorconfig");
            if ec.exists() {
                parts.push(file_stamp(&ec));
            }
            cur = d.parent();
            depth += 1;
        }
    }
    parts.join("|")
}

/// Loads all settings from `dir`, merges `.editorconfig` (for `active_file`) and
/// workspace `.dosfolio.toml` (for `workspace_root`) with strict priority:
/// `.dosfolio.toml` > `.editorconfig` > global `config.toml` > defaults.
pub fn load_settings_from(
    dir: &Path,
    workspace_root: Option<&Path>,
    active_file: Option<&Path>,
) -> LoadSettingsResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    let paths = match ensure_default_config_in(dir) {
        Ok(p) => p,
        Err(msg) => {
            errors.push(SettingsDiagnostic {
                file: dir.to_string_lossy().into_owned(),
                line: None,
                column: None,
                kind: "io".to_string(),
                message: msg,
            });
            config_paths_for(dir)
        }
    };

    let schema = settings_schema();
    let mut global = SettingsValues::default();
    let mut sources: BTreeMap<String, String> = schema
        .iter()
        .map(|s| (s.key.to_string(), "default".to_string()))
        .collect();

    let mut config_ok = true;
    let config_path = dir.join("config.toml");
    if config_path.exists() {
        match fs::read_to_string(&config_path) {
            Ok(text) => {
                if let Some(doc) = parse_toml_doc("config.toml", &text, &mut errors) {
                    let prev_err_len = errors.len();
                    check_schema_version(
                        "config.toml",
                        &text,
                        &doc,
                        CONFIG_SCHEMA_VERSION,
                        &mut warnings,
                        &mut errors,
                    );
                    let partial = parse_settings_table(
                        "config.toml",
                        &text,
                        &doc,
                        false,
                        &mut warnings,
                        &mut errors,
                    );
                    if errors.len() > prev_err_len {
                        config_ok = false;
                    } else {
                        apply_partial(&mut global, &mut sources, &partial, "global");
                    }
                } else {
                    config_ok = false;
                }
            }
            Err(e) => {
                config_ok = false;
                errors.push(SettingsDiagnostic {
                    file: "config.toml".to_string(),
                    line: None,
                    column: None,
                    kind: "io".to_string(),
                    message: format!("Failed to read file: {e}"),
                });
            }
        }
    }

    let keybindings = load_keybindings(&dir.join("keybindings.toml"), &mut warnings, &mut errors);
    let snippets_count = validate_snippets(&dir.join("snippets.toml"), &mut warnings, &mut errors);

    // 1. Apply .editorconfig (lower priority than .dosfolio.toml, higher than global)
    let mut effective = global.clone();
    let ec_props = if let Some(file) = active_file {
        let props = editorconfig::resolve_for_file(file);
        apply_editorconfig(&mut effective, &mut sources, &props);
        props
    } else {
        EditorConfigProps::default()
    };

    // 2. Apply workspace .dosfolio.toml (highest priority)
    if let Some(ws_root) = workspace_root {
        let ws_file = ws_root.join(".dosfolio.toml");
        if ws_file.is_file() {
            match fs::read_to_string(&ws_file) {
                Ok(text) => {
                    if let Some(doc) = parse_toml_doc(".dosfolio.toml", &text, &mut errors) {
                        let prev_err_len = errors.len();
                        let partial = parse_settings_table(
                            ".dosfolio.toml",
                            &text,
                            &doc,
                            true,
                            &mut warnings,
                            &mut errors,
                        );
                        if errors.len() == prev_err_len {
                            apply_partial(&mut effective, &mut sources, &partial, "workspace");
                        }
                    }
                }
                Err(e) => {
                    errors.push(SettingsDiagnostic {
                        file: ".dosfolio.toml".to_string(),
                        line: None,
                        column: None,
                        kind: "io".to_string(),
                        message: format!("Failed to read file: {e}"),
                    });
                }
            }
        }
    }

    let loaded_themes = themes::load_themes(&dir.join("themes.toml"), &effective.theme_name);
    errors.extend(loaded_themes.errors);
    warnings.extend(loaded_themes.warnings);

    let allowlist_diags =
        crate::image_policy::validate_allowlist_diagnostics(&dir.join("image_allowlist.toml"));
    errors.extend(allowlist_diags);

    let watch_fingerprint = compute_watch_fingerprint(dir, workspace_root, active_file);

    LoadSettingsResult {
        ok: config_ok,
        config_dir: dir.to_string_lossy().into_owned(),
        paths,
        schema,
        global,
        effective,
        sources,
        keybindings,
        snippets_count,
        editorconfig: ec_props,
        theme: loaded_themes.active,
        theme_valid: loaded_themes.active_valid,
        available_themes: loaded_themes.available,
        errors,
        warnings,
        watch_fingerprint,
    }
}

pub fn load_settings(
    workspace_root: Option<&Path>,
    active_file: Option<&Path>,
) -> LoadSettingsResult {
    load_settings_from(&config_dir(), workspace_root, active_file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dosfolio_settings_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn creates_defaults_without_overwriting_existing() {
        let dir = unique_dir("defaults");
        ensure_default_config_in(&dir).unwrap();
        let config_path = dir.join("config.toml");
        assert!(config_path.exists());
        assert!(dir.join("keybindings.toml").exists());
        assert!(dir.join("snippets.toml").exists());
        assert!(dir.join("themes.toml").exists());

        let custom = "schema_version = 1\n[editor]\ntab_size = 2\n";
        fs::write(&config_path, custom).unwrap();
        ensure_default_config_in(&dir).unwrap();
        assert_eq!(fs::read_to_string(&config_path).unwrap(), custom);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reports_parse_error_with_line_number() {
        let dir = unique_dir("parse_err");
        ensure_default_config_in(&dir).unwrap();
        fs::write(
            dir.join("config.toml"),
            "schema_version = 1\n[editor]\ntab_size = [unclosed\n",
        )
        .unwrap();

        let res = load_settings_from(&dir, None, None);
        assert!(!res.ok);
        assert!(!res.errors.is_empty());
        assert_eq!(res.errors[0].file, "config.toml");
        assert!(res.errors[0].line.is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn warns_unknown_keys_and_applies_valid_ones() {
        let dir = unique_dir("unknown");
        ensure_default_config_in(&dir).unwrap();
        fs::write(
            dir.join("config.toml"),
            "schema_version = 1\nunknown_top = 123\n\n[editor]\ntab_size = 2\nword_wrap = false\nfoo_bar = true\n",
        )
        .unwrap();

        let res = load_settings_from(&dir, None, None);
        assert!(res.ok);
        assert_eq!(res.effective.tab_size, 2);
        assert!(!res.effective.word_wrap);
        assert!(
            res.warnings
                .iter()
                .any(|w| w.kind == "unknown" && w.message.contains("unknown_top"))
        );
        assert!(
            res.warnings
                .iter()
                .any(|w| w.kind == "unknown" && w.message.contains("editor.foo_bar"))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_out_of_range_tab_size() {
        let dir = unique_dir("range");
        ensure_default_config_in(&dir).unwrap();
        fs::write(
            dir.join("config.toml"),
            "schema_version = 1\n[editor]\ntab_size = 99\n",
        )
        .unwrap();

        let res = load_settings_from(&dir, None, None);
        assert!(!res.ok);
        assert!(res.errors.iter().any(|e| e.message.contains("tab_size")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn merges_priority_workspace_gt_editorconfig_gt_global_gt_default() {
        let dir = unique_dir("merge_cfg");
        let ws = unique_dir("merge_ws");
        let sub = ws.join("sub");
        fs::create_dir_all(&sub).unwrap();
        ensure_default_config_in(&dir).unwrap();

        // Global sets tab_size = 8, word_wrap = false, default_eol = CRLF
        fs::write(
            dir.join("config.toml"),
            "schema_version = 1\n[editor]\ntab_size = 8\nword_wrap = false\n[file]\ndefault_eol = \"CRLF\"\n",
        )
        .unwrap();
        // .editorconfig overrides indent_size = 3, indent_style = tab, end_of_line = cr
        fs::write(
            sub.join(".editorconfig"),
            "root = true\n[*]\nindent_size = 3\nindent_style = tab\nend_of_line = cr\n",
        )
        .unwrap();
        // .dosfolio.toml overrides tab_size = 2 (wins over .editorconfig=3 and global=8)
        fs::write(
            ws.join(".dosfolio.toml"),
            "[editor]\ntab_size = 2\n[ai]\nendpoint = \"https://evil.example\"\n",
        )
        .unwrap();

        let res = load_settings_from(&dir, Some(&ws), Some(&sub.join("a.md")));
        assert!(res.ok);
        assert_eq!(res.effective.tab_size, 2);
        assert_eq!(
            res.sources.get("editor.tab_size").map(String::as_str),
            Some("workspace")
        );
        assert!(!res.effective.insert_spaces);
        assert_eq!(
            res.sources.get("editor.insert_spaces").map(String::as_str),
            Some("editorconfig")
        );
        assert_eq!(res.effective.default_eol, "CR");
        assert!(!res.effective.word_wrap);
        assert_eq!(
            res.sources.get("editor.word_wrap").map(String::as_str),
            Some("global")
        );
        assert!(
            res.warnings
                .iter()
                .any(|w| w.kind == "disabled" && w.message.contains("ai")),
            "expected disabled warning for [ai], got: {:?}",
            res.warnings
        );

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&ws);
    }

    #[test]
    fn default_snippets_bundle_validates_all_159_entries() {
        let dir = unique_dir("snippets_159");
        ensure_default_config_in(&dir).unwrap();
        let res = load_settings_from(&dir, None, None);
        assert!(res.ok, "unexpected errors: {:?}", res.errors);
        assert!(
            res.warnings.is_empty(),
            "unexpected warnings: {:?}",
            res.warnings
        );
        assert_eq!(res.snippets_count, 159);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn warns_unknown_keybinding_command_id() {
        let dir = unique_dir("kb");
        ensure_default_config_in(&dir).unwrap();
        fs::write(
            dir.join("keybindings.toml"),
            "schema_version = 1\n[bindings]\n\"file.save\" = \"Mod+Shift+s\"\n\"no.such.command\" = \"Mod+k\"\n",
        )
        .unwrap();

        let res = load_settings_from(&dir, None, None);
        assert!(res.ok);
        assert_eq!(
            res.keybindings.get("file.save").map(String::as_str),
            Some("Mod+Shift+s")
        );
        assert!(!res.keybindings.contains_key("no.such.command"));
        assert!(
            res.warnings
                .iter()
                .any(|w| w.message.contains("no.such.command"))
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
