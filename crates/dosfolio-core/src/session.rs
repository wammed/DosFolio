//! Session persistence under `~/.config/dosfolio/session.json` (D21 / D2).
//!
//! AI chat history is intentionally never stored in session state.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const SESSION_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionTab {
    #[serde(default)]
    pub doc_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub pane: String, // "left" | "right"
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub cursor_from: usize,
    #[serde(default)]
    pub cursor_to: usize,
    #[serde(default)]
    pub scroll_top: f64,
    #[serde(default)]
    pub is_binary: bool,
    #[serde(default)]
    pub is_preview: bool,
    #[serde(default = "default_true")]
    pub preview_follow: bool,
    #[serde(default)]
    pub preview_paired: bool,
    #[serde(default)]
    pub preview_target_doc_id: Option<String>,
    #[serde(default)]
    pub preview_target_path: Option<String>,
    #[serde(default)]
    pub preview_target_title: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionData {
    pub version: u32,
    #[serde(default)]
    pub workspace_root: Option<String>,
    #[serde(default = "default_pane")]
    pub active_pane: String,
    #[serde(default = "default_ratio")]
    pub left_ratio: f64,
    #[serde(default)]
    pub active_left_index: Option<usize>,
    #[serde(default)]
    pub active_right_index: Option<usize>,
    #[serde(default)]
    pub window_bounds: Option<WindowBounds>,
    #[serde(default)]
    pub tabs: Vec<SessionTab>,
}

fn default_pane() -> String {
    "left".to_string()
}

fn default_ratio() -> f64 {
    0.5
}

pub fn session_file_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("dosfolio").join("session.json");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home)
            .join(".config")
            .join("dosfolio")
            .join("session.json");
    }
    std::env::temp_dir().join("dosfolio").join("session.json")
}

/// Atomically writes `session.json` to `path` (temp file -> fsync -> rename).
pub fn save_session_to(path: &PathBuf, data: &SessionData) -> Result<String, String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| "Invalid session file path".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;

    let encoded =
        serde_json::to_vec_pretty(data).map_err(|e| format!("Failed to serialize session: {e}"))?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = parent.join(format!(".session.json.tmp-{}-{nonce}", std::process::id()));

    let write_res = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(&encoded)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        if let Ok(dir_f) = File::open(parent) {
            let _ = dir_f.sync_all();
        }
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to save session atomically: {err}"));
    }

    Ok(path.to_string_lossy().into_owned())
}

pub fn save_session(data: &SessionData) -> Result<String, String> {
    save_session_to(&session_file_path(), data)
}

/// Loads `session.json` from `path`.
/// If missing, returns `Ok(None)`.
/// If corrupted or invalid schema (D21), removes the broken file and returns `Ok(None)`.
pub fn load_session_from(path: &PathBuf) -> Result<Option<SessionData>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => {
            let _ = fs::remove_file(path);
            return Ok(None);
        }
    };
    match serde_json::from_str::<SessionData>(&raw) {
        Ok(data) if data.version == SESSION_SCHEMA_VERSION => Ok(Some(data)),
        _ => {
            let _ = fs::remove_file(path);
            Ok(None)
        }
    }
}

pub fn load_session() -> Result<Option<SessionData>, String> {
    load_session_from(&session_file_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("dosfolio_session_test_{label}_{nanos}"))
            .join("session.json")
    }

    #[test]
    fn saves_and_loads_session_roundtrip() {
        let path = unique_path("roundtrip");
        let sample = SessionData {
            version: SESSION_SCHEMA_VERSION,
            workspace_root: Some("/tmp/ws".to_string()),
            active_pane: "right".to_string(),
            left_ratio: 0.42,
            active_left_index: Some(0),
            active_right_index: Some(0),
            window_bounds: Some(WindowBounds {
                x: 10,
                y: 20,
                width: 1000,
                height: 700,
            }),
            tabs: vec![
                SessionTab {
                    doc_id: "/tmp/ws/a.md".to_string(),
                    title: "a.md".to_string(),
                    path: Some("/tmp/ws/a.md".to_string()),
                    pane: "left".to_string(),
                    locked: true,
                    cursor_from: 3,
                    cursor_to: 8,
                    scroll_top: 120.5,
                    is_binary: false,
                    is_preview: false,
                    preview_follow: true,
                    preview_paired: false,
                    preview_target_doc_id: None,
                    preview_target_path: None,
                    preview_target_title: None,
                },
                SessionTab {
                    doc_id: "preview-tab-2".to_string(),
                    title: "Preview".to_string(),
                    path: None,
                    pane: "right".to_string(),
                    locked: false,
                    cursor_from: 0,
                    cursor_to: 0,
                    scroll_top: 0.0,
                    is_binary: false,
                    is_preview: true,
                    preview_follow: false,
                    preview_paired: true,
                    preview_target_doc_id: Some("/tmp/ws/a.md".to_string()),
                    preview_target_path: Some("/tmp/ws/a.md".to_string()),
                    preview_target_title: Some("a.md".to_string()),
                },
            ],
        };

        save_session_to(&path, &sample).unwrap();
        let loaded = load_session_from(&path).unwrap().unwrap();
        assert_eq!(loaded, sample);
        assert!(loaded.tabs[1].preview_paired);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn defaults_preview_paired_to_false_for_legacy_session() {
        let path = unique_path("legacy_paired");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{
                "version": 1,
                "tabs": [{
                    "docId": "preview-tab-1",
                    "title": "Preview",
                    "pane": "right",
                    "isPreview": true,
                    "previewFollow": false
                }]
            }"#,
        )
        .unwrap();

        let loaded = load_session_from(&path).unwrap().unwrap();
        assert_eq!(loaded.tabs.len(), 1);
        assert!(!loaded.tabs[0].preview_paired);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn discards_corrupted_session_and_returns_none() {
        let path = unique_path("corrupt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ invalid json !!!").unwrap();

        let loaded = load_session_from(&path).unwrap();
        assert!(loaded.is_none());
        assert!(!path.exists(), "corrupted session file should be removed");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn discards_wrong_schema_version_and_returns_none() {
        let path = unique_path("version");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"version":999,"tabs":[]}"#).unwrap();

        let loaded = load_session_from(&path).unwrap();
        assert!(loaded.is_none());
        assert!(
            !path.exists(),
            "incompatible session file should be removed"
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
