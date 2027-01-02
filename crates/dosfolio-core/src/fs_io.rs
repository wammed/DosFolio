//! Safe file reading, encoding/EOL detection, large/binary checks, and atomic saving.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chardetng::EncodingDetector;
use encoding_rs::{EUC_JP, ISO_2022_JP, SHIFT_JIS, UTF_8, UTF_16BE, UTF_16LE};
use serde::Serialize;

pub const BINARY_PROBE_BYTES: usize = 8 * 1024;
pub const PREVIEW_AUTO_UPDATE_LIMIT: u64 = 1024 * 1024; // 1 MB (calibrated in Step 0.4)
pub const PLAIN_TEXT_BYTES_LIMIT: u64 = 50 * 1024 * 1024; // 50 MB (D19)
pub const PLAIN_TEXT_LINES_LIMIT: usize = 500_000; // 500k lines (D19)
pub const LONG_LINE_CHARS_LIMIT: usize = 10_000; // 10k chars (D19)

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadFileResult {
    pub path: String,
    pub resolved_path: String,
    pub kind: &'static str, // "text" | "binary"
    pub content: String,
    pub bytes: u64,
    pub encoding: String,
    pub bom: bool,
    pub encoding_ambiguous: bool,
    pub eol: String, // "LF" | "CRLF" | "CR"
    pub mixed_eol: bool,
    pub trailing_newline: bool,
    pub is_symlink: bool,
    pub hardlink_count: u64,
    pub mtime_ms: u64,
    pub inode: Option<u64>,
    pub plain_text_mode: bool,
    pub long_line_no_highlight: bool,
    pub preview_auto_update: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFileResult {
    pub saved: bool,
    pub requires_hardlink_confirm: bool,
    pub hardlink_count: u64,
    pub path: String,
    pub resolved_path: String,
    pub bytes: u64,
    pub encoding: String,
    pub eol: String,
    pub mtime_ms: u64,
    pub inode: Option<u64>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedFileInput {
    pub doc_id: String,
    pub path: String,
    pub resolved_path: String,
    pub mtime_ms: u64,
    pub bytes: u64,
    pub inode: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileWatchEvent {
    pub doc_id: String,
    pub status: &'static str, // "modified" | "deleted" | "renamed"
    pub new_path: Option<String>,
    pub mtime_ms: u64,
    pub bytes: u64,
    pub inode: Option<u64>,
}

fn file_inode(meta: &fs::Metadata) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(meta.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        None
    }
}

fn file_mtime_ms(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn hardlink_count(meta: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.nlink()
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        1
    }
}

fn resolve_target_path(path: &Path) -> (PathBuf, bool) {
    let is_symlink = fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    let resolved = if is_symlink {
        fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    };
    (resolved, is_symlink)
}

fn detect_bom(bytes: &[u8]) -> Option<(&'static str, usize)> {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        Some(("UTF-8", 3))
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        Some(("UTF-16LE", 2))
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        Some(("UTF-16BE", 2))
    } else {
        None
    }
}

fn looks_like_iso_2022_jp(bytes: &[u8]) -> bool {
    // Match explicit JIS designation sequences only; ANSI CSI (`ESC [`) must not trigger this.
    bytes.windows(3).any(|w| {
        matches!(
            w,
            [0x1B, 0x24, 0x42] // ESC $ B (JIS X 0208-1983)
                | [0x1B, 0x24, 0x40] // ESC $ @ (JIS X 0208-1978)
                | [0x1B, 0x28, 0x4A] // ESC ( J (JIS X 0201 Latin)
        )
    }) || bytes.windows(4).any(|w| w == [0x1B, 0x24, 0x28, 0x44]) // ESC $ ( D (JIS X 0212)
}

fn decode_bytes(bytes: &[u8]) -> Result<(String, String, bool, bool), String> {
    if let Some((enc_name, bom_len)) = detect_bom(bytes) {
        let body = &bytes[bom_len..];
        let text = match enc_name {
            "UTF-8" => String::from_utf8(body.to_vec())
                .map_err(|e| format!("Invalid UTF-8 after BOM: {e}"))?,
            "UTF-16LE" => {
                let (cow, _, had_errors) = UTF_16LE.decode(body);
                if had_errors {
                    return Err("Invalid UTF-16LE byte sequence".to_string());
                }
                cow.into_owned()
            }
            "UTF-16BE" => {
                let (cow, _, had_errors) = UTF_16BE.decode(body);
                if had_errors {
                    return Err("Invalid UTF-16BE byte sequence".to_string());
                }
                cow.into_owned()
            }
            _ => unreachable!(),
        };
        return Ok((text, enc_name.to_string(), true, false));
    }

    if looks_like_iso_2022_jp(bytes) {
        let (cow, _, had_errors) = ISO_2022_JP.decode(bytes);
        if had_errors {
            return Err("Unsupported encoding or corrupted text file".to_string());
        }
        return Ok((cow.into_owned(), "ISO-2022-JP".to_string(), false, false));
    }

    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return Ok((utf8.to_string(), "UTF-8".to_string(), false, false));
    }

    let mut detector = EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
    detector.feed(bytes, true);
    let guessed = detector.guess(Some(b"ja"), chardetng::Utf8Detection::Allow);

    let (target_enc, enc_name) = if guessed == SHIFT_JIS {
        (SHIFT_JIS, "Shift_JIS")
    } else if guessed == EUC_JP {
        (EUC_JP, "EUC-JP")
    } else {
        // Check Shift_JIS vs EUC-JP cleanly
        let (_, _, sjis_err) = SHIFT_JIS.decode(bytes);
        let (_, _, euc_err) = EUC_JP.decode(bytes);
        if !sjis_err && euc_err {
            (SHIFT_JIS, "Shift_JIS")
        } else if sjis_err && !euc_err {
            (EUC_JP, "EUC-JP")
        } else {
            (SHIFT_JIS, "Shift_JIS")
        }
    };

    let (cow, _, had_errors) = target_enc.decode(bytes);
    if had_errors {
        return Err("Unsupported encoding or corrupted text file".to_string());
    }

    // Flag ambiguous if the alternative Japanese encoding also decodes cleanly.
    let alt_enc = if target_enc == SHIFT_JIS {
        EUC_JP
    } else {
        SHIFT_JIS
    };
    let (_, _, alt_err) = alt_enc.decode(bytes);
    let ambiguous = !alt_err;

    Ok((cow.into_owned(), enc_name.to_string(), false, ambiguous))
}

fn detect_eol_and_normalize(text: &str) -> (String, String, bool, bool) {
    let mut crlf = 0usize;
    let mut lf = 0usize;
    let mut cr = 0usize;
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                crlf += 1;
                i += 2;
            } else {
                cr += 1;
                i += 1;
            }
        } else if bytes[i] == b'\n' {
            lf += 1;
            i += 1;
        } else {
            i += 1;
        }
    }

    let kinds = usize::from(crlf > 0) + usize::from(lf > 0) + usize::from(cr > 0);
    let mixed_eol = kinds > 1;
    let eol = if crlf >= lf && crlf >= cr && crlf > 0 {
        "CRLF"
    } else if cr > lf && cr > crlf {
        "CR"
    } else {
        "LF"
    };

    let trailing_newline = text.ends_with('\n') || text.ends_with('\r');
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    (normalized, eol.to_string(), mixed_eol, trailing_newline)
}

fn restore_eol(normalized_lf: &str, eol: &str) -> String {
    match eol {
        "CRLF" => normalized_lf.replace('\n', "\r\n"),
        "CR" => normalized_lf.replace('\n', "\r"),
        _ => normalized_lf.to_string(),
    }
}

fn encode_text(text: &str, encoding: &str, bom: bool) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    match encoding {
        "UTF-8" => {
            if bom {
                out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            }
            let (cow, _, _) = UTF_8.encode(text);
            out.extend_from_slice(&cow);
            Ok(out)
        }
        "UTF-16LE" => {
            if bom {
                out.extend_from_slice(&[0xFF, 0xFE]);
            }
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            Ok(out)
        }
        "UTF-16BE" => {
            if bom {
                out.extend_from_slice(&[0xFE, 0xFF]);
            }
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_be_bytes());
            }
            Ok(out)
        }
        "Shift_JIS" => {
            let (cow, _, had_unmappable) = SHIFT_JIS.encode(text);
            if had_unmappable {
                return Err("Text contains characters not representable in Shift_JIS".to_string());
            }
            Ok(cow.into_owned())
        }
        "EUC-JP" => {
            let (cow, _, had_unmappable) = EUC_JP.encode(text);
            if had_unmappable {
                return Err("Text contains characters not representable in EUC-JP".to_string());
            }
            Ok(cow.into_owned())
        }
        "ISO-2022-JP" => {
            let (cow, _, had_unmappable) = ISO_2022_JP.encode(text);
            if had_unmappable {
                return Err("Text contains characters not representable in ISO-2022-JP".to_string());
            }
            Ok(cow.into_owned())
        }
        other => Err(format!("Unsupported encoding: {other}")),
    }
}

/// Reads a file with BOM/UTF-8/Japanese encoding detection, EOL tracking, and D19 checks.
pub fn read_file_detected(path: &Path) -> Result<ReadFileResult, String> {
    let (resolved_path, is_symlink) = resolve_target_path(path);
    let meta = fs::metadata(&resolved_path).map_err(|e| format!("Failed to stat file: {e}"))?;
    let bytes = meta.len();
    let nlink = hardlink_count(&meta);
    let mtime_ms = file_mtime_ms(&meta);
    let inode = file_inode(&meta);

    let raw = fs::read(&resolved_path).map_err(|e| format!("Failed to read file: {e}"))?;
    let probe_len = raw.len().min(BINARY_PROBE_BYTES);
    let has_utf16_bom = matches!(detect_bom(&raw), Some(("UTF-16LE" | "UTF-16BE", _)));
    if !has_utf16_bom && raw[..probe_len].contains(&0) {
        return Ok(ReadFileResult {
            path: path.to_string_lossy().into_owned(),
            resolved_path: resolved_path.to_string_lossy().into_owned(),
            kind: "binary",
            content: String::new(),
            bytes,
            encoding: "BINARY".to_string(),
            bom: false,
            encoding_ambiguous: false,
            eol: "LF".to_string(),
            mixed_eol: false,
            trailing_newline: false,
            is_symlink,
            hardlink_count: nlink,
            mtime_ms,
            inode,
            plain_text_mode: true,
            long_line_no_highlight: true,
            preview_auto_update: false,
        });
    }

    let (decoded, encoding, bom, encoding_ambiguous) = decode_bytes(&raw)?;
    let (content, eol, mixed_eol, trailing_newline) = detect_eol_and_normalize(&decoded);

    let mut line_count = 0usize;
    let mut long_line_no_highlight = false;
    for line in content.split('\n') {
        line_count += 1;
        if !long_line_no_highlight && line.chars().count() > LONG_LINE_CHARS_LIMIT {
            long_line_no_highlight = true;
        }
    }
    let plain_text_mode = bytes > PLAIN_TEXT_BYTES_LIMIT || line_count > PLAIN_TEXT_LINES_LIMIT;
    let preview_auto_update = bytes <= PREVIEW_AUTO_UPDATE_LIMIT && !plain_text_mode;

    Ok(ReadFileResult {
        path: path.to_string_lossy().into_owned(),
        resolved_path: resolved_path.to_string_lossy().into_owned(),
        kind: "text",
        content,
        bytes,
        encoding,
        bom,
        encoding_ambiguous,
        eol,
        mixed_eol,
        trailing_newline,
        is_symlink,
        hardlink_count: nlink,
        mtime_ms,
        inode,
        plain_text_mode,
        long_line_no_highlight,
        preview_auto_update,
    })
}

/// Backward-compatible wrapper used by earlier callers/tests.
pub fn read_file_utf8(path: &Path) -> Result<ReadFileResult, String> {
    let bytes_vec = fs::read(path).map_err(|e| format!("Failed to read file: {e}"))?;
    let bytes = bytes_vec.len() as u64;
    let content = String::from_utf8(bytes_vec).map_err(|e| {
        format!(
            "File is not valid UTF-8 (byte offset {}): {e}",
            e.utf8_error().valid_up_to()
        )
    })?;
    let (normalized, eol, mixed_eol, trailing_newline) = detect_eol_and_normalize(&content);
    Ok(ReadFileResult {
        path: path.to_string_lossy().into_owned(),
        resolved_path: path.to_string_lossy().into_owned(),
        kind: "text",
        content: normalized,
        bytes,
        encoding: "UTF-8".to_string(),
        bom: false,
        encoding_ambiguous: false,
        eol,
        mixed_eol,
        trailing_newline,
        is_symlink: false,
        hardlink_count: 1,
        mtime_ms: 0,
        inode: None,
        plain_text_mode: false,
        long_line_no_highlight: false,
        preview_auto_update: bytes <= PREVIEW_AUTO_UPDATE_LIMIT,
    })
}

/// Atomically writes `content` to `path` (D17):
/// - resolves symlinks so the target file is replaced and the link remains
/// - checks hardlinks (`nlink > 1`) and requires confirmation unless `force_hardlink`
/// - writes to a temp file in the same directory, copies permissions, fsyncs, renames, fsyncs dir
pub fn save_file_atomic(
    path: &Path,
    content_lf: &str,
    encoding: &str,
    bom: bool,
    eol: &str,
    force_hardlink: bool,
) -> Result<SaveFileResult, String> {
    let (resolved_path, _is_symlink) = resolve_target_path(path);
    let existing_meta = fs::metadata(&resolved_path).ok();
    let nlink = existing_meta.as_ref().map(hardlink_count).unwrap_or(1);

    if nlink > 1 && !force_hardlink {
        return Ok(SaveFileResult {
            saved: false,
            requires_hardlink_confirm: true,
            hardlink_count: nlink,
            path: path.to_string_lossy().into_owned(),
            resolved_path: resolved_path.to_string_lossy().into_owned(),
            bytes: 0,
            encoding: encoding.to_string(),
            eol: eol.to_string(),
            mtime_ms: existing_meta.as_ref().map(file_mtime_ms).unwrap_or(0),
            inode: existing_meta.as_ref().and_then(file_inode),
        });
    }

    let with_eol = restore_eol(content_lf, eol);
    let encoded = encode_text(&with_eol, encoding, bom)?;
    let bytes_len = encoded.len() as u64;

    let parent = resolved_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = resolved_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp_path = parent.join(format!(
        ".{file_name}.dosfolio-tmp-{}-{nonce}",
        std::process::id()
    ));

    let write_res = (|| -> std::io::Result<()> {
        let mut tmp_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        tmp_file.write_all(&encoded)?;
        if let Some(ref meta) = existing_meta {
            tmp_file.set_permissions(meta.permissions())?;
        }
        tmp_file.sync_all()?;
        drop(tmp_file);
        fs::rename(&tmp_path, &resolved_path)?;
        if let Ok(dir_file) = File::open(parent) {
            let _ = dir_file.sync_all();
        }
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to save file atomically: {err}"));
    }

    let after_meta = fs::metadata(&resolved_path).ok();
    Ok(SaveFileResult {
        saved: true,
        requires_hardlink_confirm: false,
        hardlink_count: nlink,
        path: path.to_string_lossy().into_owned(),
        resolved_path: resolved_path.to_string_lossy().into_owned(),
        bytes: bytes_len,
        encoding: encoding.to_string(),
        eol: eol.to_string(),
        mtime_ms: after_meta.as_ref().map(file_mtime_ms).unwrap_or(0),
        inode: after_meta.as_ref().and_then(file_inode),
    })
}

fn find_by_inode(dir: &Path, target_inode: u64, depth: usize) -> Option<PathBuf> {
    if depth > 6 {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_dir() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if matches!(s.as_ref(), ".git" | "node_modules" | "target" | "dist") {
                continue;
            }
            if let Some(found) = find_by_inode(&path, target_inode, depth + 1) {
                return Some(found);
            }
        } else if meta.file_type().is_file() && file_inode(&meta) == Some(target_inode) {
            return Some(path);
        }
    }
    None
}

/// Checks watched files for external modification, deletion, or inode-tracked rename (D13/D20).
pub fn check_file_changes(
    files: &[WatchedFileInput],
    workspace_root: Option<&Path>,
) -> Vec<FileWatchEvent> {
    let mut events = Vec::new();
    for f in files {
        let (resolved, _is_sym) = resolve_target_path(Path::new(&f.path));
        match fs::metadata(&resolved) {
            Ok(meta) => {
                let cur_mtime = file_mtime_ms(&meta);
                let cur_bytes = meta.len();
                let cur_inode = file_inode(&meta);
                if cur_mtime != f.mtime_ms || cur_bytes != f.bytes || cur_inode != f.inode {
                    events.push(FileWatchEvent {
                        doc_id: f.doc_id.clone(),
                        status: "modified",
                        new_path: None,
                        mtime_ms: cur_mtime,
                        bytes: cur_bytes,
                        inode: cur_inode,
                    });
                }
            }
            Err(_) => {
                let mut renamed_to = None;
                if let Some(ino) = f.inode {
                    let search_root = workspace_root
                        .map(Path::to_path_buf)
                        .or_else(|| Path::new(&f.resolved_path).parent().map(Path::to_path_buf));
                    if let Some(root) = search_root {
                        renamed_to = find_by_inode(&root, ino, 0);
                    }
                }
                if let Some(new_p) = renamed_to {
                    let meta = fs::metadata(&new_p).ok();
                    events.push(FileWatchEvent {
                        doc_id: f.doc_id.clone(),
                        status: "renamed",
                        new_path: Some(new_p.to_string_lossy().into_owned()),
                        mtime_ms: meta.as_ref().map(file_mtime_ms).unwrap_or(0),
                        bytes: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                        inode: meta.as_ref().and_then(file_inode),
                    });
                } else {
                    events.push(FileWatchEvent {
                        doc_id: f.doc_id.clone(),
                        status: "deleted",
                        new_path: None,
                        mtime_ms: 0,
                        bytes: 0,
                        inode: None,
                    });
                }
            }
        }
    }
    events
}

fn recovery_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("dosfolio").join("recovery");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home)
            .join(".cache")
            .join("dosfolio")
            .join("recovery");
    }
    std::env::temp_dir().join("dosfolio").join("recovery")
}

fn stable_hash_hex(key: &str) -> String {
    // FNV-1a 64-bit hash for deterministic, filesystem-safe recovery filenames.
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in key.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryEntry {
    pub doc_id: String,
    #[serde(default)]
    pub path: Option<String>,
    pub content: String,
    #[serde(default)]
    pub disk_mtime_ms: Option<u64>,
    #[serde(default)]
    pub disk_bytes: Option<u64>,
    #[serde(default)]
    pub disk_inode: Option<u64>,
    #[serde(default)]
    pub updated_at_ms: u64,
}

/// Writes an unsaved buffer snapshot under `~/.cache/dosfolio/recovery/` (D14).
pub fn write_recovery_buffer(
    doc_id: &str,
    path: Option<&str>,
    content: &str,
    disk_mtime_ms: Option<u64>,
    disk_bytes: Option<u64>,
    disk_inode: Option<u64>,
) -> Result<String, String> {
    let dir = recovery_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create recovery dir: {e}"))?;
    let target = dir.join(format!("{}.json", stable_hash_hex(doc_id)));
    let payload = RecoveryEntry {
        doc_id: doc_id.to_string(),
        path: path.map(str::to_string),
        content: content.to_string(),
        disk_mtime_ms,
        disk_bytes,
        disk_inode,
        updated_at_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
    };
    let data = serde_json::to_vec(&payload)
        .map_err(|e| format!("Failed to serialize recovery data: {e}"))?;
    let tmp = dir.join(format!(
        ".{}.tmp-{}",
        stable_hash_hex(doc_id),
        std::process::id()
    ));
    fs::write(&tmp, &data).map_err(|e| format!("Failed to write recovery tmp: {e}"))?;
    fs::rename(&tmp, &target).map_err(|e| format!("Failed to commit recovery file: {e}"))?;
    Ok(target.to_string_lossy().into_owned())
}

/// Lists all readable recovery snapshots under `~/.cache/dosfolio/recovery/`.
pub fn list_recovery_buffers() -> Vec<RecoveryEntry> {
    let dir = recovery_dir();
    let Ok(read_dir) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for item in read_dir.flatten() {
        let path = item.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(parsed) = serde_json::from_str::<RecoveryEntry>(&raw)
        {
            entries.push(parsed);
        }
    }
    entries
}

/// Removes a recovery snapshot after save or close.
pub fn remove_recovery_buffer(doc_id: &str) -> Result<(), String> {
    let target = recovery_dir().join(format!("{}.json", stable_hash_hex(doc_id)));
    if target.exists() {
        fs::remove_file(&target).map_err(|e| format!("Failed to remove recovery file: {e}"))?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalImageResult {
    pub data_url: String,
    pub mime: &'static str,
    pub bytes: u64,
    pub resolved_path: String,
}

const LOCAL_IMAGE_MAX_BYTES: u64 = 10 * 1024 * 1024; // 10 MB

fn image_mime_for_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        "avif" => Some("image/avif"),
        _ => None,
    }
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Reads a local image only if its canonical path resides within the workspace root,
/// the active document's parent directory, or an explicitly allowed local directory
/// stored in user-owned `image_allowlist.toml` (D28 / §10 path-escape protection).
pub fn read_local_image(
    raw_path: &Path,
    doc_path: Option<&Path>,
    workspace_root: Option<&Path>,
) -> Result<LocalImageResult, String> {
    read_local_image_with_allowlist(raw_path, doc_path, workspace_root, &[])
}

pub fn read_local_image_with_allowlist(
    raw_path: &Path,
    doc_path: Option<&Path>,
    workspace_root: Option<&Path>,
    extra_allowed_dirs: &[PathBuf],
) -> Result<LocalImageResult, String> {
    let candidate = if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else if let Some(dp) = doc_path
        && let Some(parent) = dp.parent()
    {
        parent.join(raw_path)
    } else if let Some(ws) = workspace_root {
        ws.join(raw_path)
    } else {
        return Err("outside_allowed_dir: no base directory available".to_string());
    };

    let resolved =
        fs::canonicalize(&candidate).map_err(|e| format!("Image not found or unreadable: {e}"))?;

    let mut allowed = false;
    if let Some(ws) = workspace_root
        && let Ok(canon_ws) = fs::canonicalize(ws)
        && resolved.starts_with(&canon_ws)
    {
        allowed = true;
    }
    if !allowed
        && let Some(dp) = doc_path
        && let Some(parent) = dp.parent()
        && let Ok(canon_dir) = fs::canonicalize(parent)
        && resolved.starts_with(&canon_dir)
    {
        allowed = true;
    }
    if !allowed {
        for dir in extra_allowed_dirs {
            if let Ok(canon_extra) = fs::canonicalize(dir)
                && resolved.starts_with(&canon_extra)
            {
                allowed = true;
                break;
            }
        }
    }
    if !allowed {
        let dir_hint = resolved
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        return Err(format!("outside_allowed_dir:{dir_hint}"));
    }

    let mime = image_mime_for_path(&resolved)
        .ok_or_else(|| "Unsupported image file extension".to_string())?;
    let meta = fs::metadata(&resolved).map_err(|e| format!("Failed to stat image: {e}"))?;
    if !meta.is_file() {
        return Err("Image target is not a regular file".to_string());
    }
    if meta.len() > LOCAL_IMAGE_MAX_BYTES {
        return Err("Image exceeds 10 MB limit".to_string());
    }
    let bytes = fs::read(&resolved).map_err(|e| format!("Failed to read image: {e}"))?;
    let encoded = base64_encode(&bytes);
    Ok(LocalImageResult {
        data_url: format!("data:{mime};base64,{encoded}"),
        mime,
        bytes: bytes.len() as u64,
        resolved_path: resolved.to_string_lossy().into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("dosfolio_fs_io_{label}_{nanos}"))
    }

    #[test]
    fn reads_valid_utf8_file() {
        let path = unique_temp_path("utf8.md");
        fs::write(&path, "# DosFolio\n日本語テスト\n").unwrap();
        let res = read_file_detected(&path).unwrap();
        assert_eq!(res.kind, "text");
        assert_eq!(res.encoding, "UTF-8");
        assert!(!res.bom);
        assert_eq!(res.eol, "LF");
        assert!(res.trailing_newline);
        assert_eq!(res.content, "# DosFolio\n日本語テスト\n");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn detects_and_roundtrips_shift_jis_and_crlf() {
        let path = unique_temp_path("sjis.txt");
        let original = "日本語テスト\r\n2行目です\r\n";
        let (encoded, _, err) = SHIFT_JIS.encode(original);
        assert!(!err);
        fs::write(&path, &*encoded).unwrap();

        let read = read_file_detected(&path).unwrap();
        assert_eq!(read.kind, "text");
        assert_eq!(read.encoding, "Shift_JIS");
        assert_eq!(read.eol, "CRLF");
        assert_eq!(read.content, "日本語テスト\n2行目です\n");

        let save = save_file_atomic(
            &path,
            "日本語テスト保存\n2行目です\n",
            &read.encoding,
            read.bom,
            &read.eol,
            false,
        )
        .unwrap();
        assert!(save.saved);

        let raw_after = fs::read(&path).unwrap();
        let (expected, _, _) = SHIFT_JIS.encode("日本語テスト保存\r\n2行目です\r\n");
        assert_eq!(raw_after, expected.as_ref());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn rejects_unmappable_chars_in_shift_jis() {
        let path = unique_temp_path("unmappable.txt");
        fs::write(&path, b"").unwrap();
        let err = save_file_atomic(&path, "emoji 🚀", "Shift_JIS", false, "LF", false).unwrap_err();
        assert!(err.contains("Shift_JIS"), "unexpected error: {err}");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn detects_and_roundtrips_iso_2022_jp() {
        let path = unique_temp_path("iso2022jp.txt");
        let original = "日本語ISO-2022-JPテスト\n2行目です\n";
        let (encoded, _, err) = ISO_2022_JP.encode(original);
        assert!(!err);
        fs::write(&path, &*encoded).unwrap();

        let read = read_file_detected(&path).unwrap();
        assert_eq!(read.kind, "text");
        assert_eq!(read.encoding, "ISO-2022-JP");
        assert!(!read.bom);
        assert!(!read.encoding_ambiguous);
        assert_eq!(read.eol, "LF");
        assert_eq!(read.content, original);

        let updated = "日本語ISO-2022-JP保存\n2行目です\n";
        let save =
            save_file_atomic(&path, updated, &read.encoding, read.bom, &read.eol, false).unwrap();
        assert!(save.saved);

        let reread = read_file_detected(&path).unwrap();
        assert_eq!(reread.encoding, "ISO-2022-JP");
        assert!(!reread.encoding_ambiguous);
        assert_eq!(reread.content, updated);

        let raw_after = fs::read(&path).unwrap();
        let (expected, _, _) = ISO_2022_JP.encode(updated);
        assert_eq!(raw_after, expected.as_ref());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn does_not_misdetect_ansi_escape_as_iso_2022_jp() {
        let path = unique_temp_path("ansi_utf8.txt");
        let text = "\x1b[31mred\x1b[0m 日本語\n";
        fs::write(&path, text.as_bytes()).unwrap();

        let read = read_file_detected(&path).unwrap();
        assert_eq!(read.kind, "text");
        assert_eq!(read.encoding, "UTF-8");
        assert!(!read.encoding_ambiguous);
        assert_eq!(read.content, text);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn rejects_unmappable_chars_in_iso_2022_jp() {
        let path = unique_temp_path("unmappable_jis.txt");
        fs::write(&path, b"").unwrap();
        let err =
            save_file_atomic(&path, "emoji 🚀", "ISO-2022-JP", false, "LF", false).unwrap_err();
        assert!(err.contains("ISO-2022-JP"), "unexpected error: {err}");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn detects_utf8_bom_and_utf16_le_as_text() {
        let p_utf8 = unique_temp_path("bom.txt");
        let mut data = vec![0xEF, 0xBB, 0xBF];
        data.extend_from_slice("BOMあり".as_bytes());
        fs::write(&p_utf8, &data).unwrap();
        let r1 = read_file_detected(&p_utf8).unwrap();
        assert_eq!(r1.kind, "text");
        assert_eq!(r1.encoding, "UTF-8");
        assert!(r1.bom);
        assert_eq!(r1.content, "BOMあり");
        let _ = fs::remove_file(&p_utf8);

        let p_u16 = unique_temp_path("u16.txt");
        let mut u16_data = vec![0xFF, 0xFE];
        for u in "UTF16テスト".encode_utf16() {
            u16_data.extend_from_slice(&u.to_le_bytes());
        }
        fs::write(&p_u16, &u16_data).unwrap();
        let r2 = read_file_detected(&p_u16).unwrap();
        assert_eq!(r2.kind, "text");
        assert_eq!(r2.encoding, "UTF-16LE");
        assert!(r2.bom);
        assert_eq!(r2.content, "UTF16テスト");
        let _ = fs::remove_file(&p_u16);
    }

    #[test]
    fn detects_binary_file_by_nul_byte() {
        let path = unique_temp_path("bin.dat");
        fs::write(&path, [0x89, 0x50, 0x4E, 0x47, 0x00, 0x01]).unwrap();
        let res = read_file_detected(&path).unwrap();
        assert_eq!(res.kind, "binary");
        assert!(res.content.is_empty());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn read_local_image_allows_doc_dir_and_blocks_escape() {
        let base = unique_temp_path("img_test");
        let ws = base.join("ws");
        let sub = ws.join("docs");
        let outside = base.join("outside");
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir_all(&outside).unwrap();

        let png_bytes = [0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        fs::write(sub.join("ok.png"), png_bytes).unwrap();
        fs::write(outside.join("secret.png"), png_bytes).unwrap();
        let doc = sub.join("note.md");
        fs::write(&doc, "# hi").unwrap();

        let ok = read_local_image(Path::new("ok.png"), Some(&doc), Some(&ws)).unwrap();
        assert_eq!(ok.mime, "image/png");
        assert!(ok.data_url.starts_with("data:image/png;base64,"));

        let err = read_local_image(Path::new("../../outside/secret.png"), Some(&doc), Some(&ws))
            .unwrap_err();
        assert!(err.contains("outside_allowed_dir"), "unexpected err: {err}");

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let sym = sub.join("escape_link.png");
            symlink(outside.join("secret.png"), &sym).unwrap();
            let sym_err =
                read_local_image(Path::new("escape_link.png"), Some(&doc), Some(&ws)).unwrap_err();
            assert!(
                sym_err.contains("outside_allowed_dir"),
                "symlink escape should be blocked: {sym_err}"
            );
        }

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn returns_error_for_missing_file() {
        let path = unique_temp_path("missing.txt");
        let err = read_file_detected(&path).unwrap_err();
        assert!(
            err.contains("Failed to stat file"),
            "unexpected error: {err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn preserves_permissions_symlink_and_warns_hardlink() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let dir = unique_temp_path("unix_dir");
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("real.txt");
        let link = dir.join("link.txt");
        let hard = dir.join("hard.txt");

        fs::write(&target, "initial\n").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).unwrap();
        symlink(&target, &link).unwrap();

        // Save via symlink preserves link and permissions
        let saved = save_file_atomic(&link, "updated\n", "UTF-8", false, "LF", false).unwrap();
        assert!(saved.saved);
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&target).unwrap(), "updated\n");
        let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o755);

        // Hardlink warning
        fs::hard_link(&target, &hard).unwrap();
        let warned = save_file_atomic(&target, "hard\n", "UTF-8", false, "LF", false).unwrap();
        assert!(!warned.saved);
        assert!(warned.requires_hardlink_confirm);
        assert!(warned.hardlink_count >= 2);

        let forced = save_file_atomic(&target, "hard\n", "UTF-8", false, "LF", true).unwrap();
        assert!(forced.saved);
        assert_eq!(fs::read_to_string(&target).unwrap(), "hard\n");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_external_modify_rename_and_delete() {
        let dir = unique_temp_path("watch_dir");
        fs::create_dir_all(&dir).unwrap();
        let file_a = dir.join("a.txt");
        let file_b = dir.join("b.txt");
        fs::write(&file_a, "v1\n").unwrap();

        let opened = read_file_detected(&file_a).unwrap();
        let watched = vec![WatchedFileInput {
            doc_id: opened.resolved_path.clone(),
            path: opened.path.clone(),
            resolved_path: opened.resolved_path.clone(),
            mtime_ms: opened.mtime_ms,
            bytes: opened.bytes,
            inode: opened.inode,
        }];

        // No change initially
        assert!(check_file_changes(&watched, Some(&dir)).is_empty());

        // Modify externally
        fs::write(&file_a, "v1_modified\n").unwrap();
        let mods = check_file_changes(&watched, Some(&dir));
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].status, "modified");

        // Rename within workspace (inode tracking on unix)
        fs::rename(&file_a, &file_b).unwrap();
        let rens = check_file_changes(&watched, Some(&dir));
        assert_eq!(rens.len(), 1);
        #[cfg(unix)]
        {
            assert_eq!(rens[0].status, "renamed");
            assert_eq!(rens[0].new_path.as_deref(), file_b.to_str());
        }

        // Delete
        fs::remove_file(&file_b).unwrap();
        let dels = check_file_changes(&watched, Some(&dir));
        assert_eq!(dels.len(), 1);
        assert_eq!(dels[0].status, "deleted");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn writes_and_removes_recovery_buffer() {
        let doc_id = format!("test-recovery-{}", std::process::id());
        let saved_path = write_recovery_buffer(
            &doc_id,
            Some("/tmp/x.md"),
            "unsaved\n",
            Some(123),
            Some(45),
            Some(678),
        )
        .unwrap();
        assert!(Path::new(&saved_path).exists());
        let body = fs::read_to_string(&saved_path).unwrap();
        assert!(body.contains("unsaved"));
        let list = list_recovery_buffers();
        assert!(list.iter().any(|e| e.doc_id == doc_id));
        remove_recovery_buffer(&doc_id).unwrap();
        assert!(!Path::new(&saved_path).exists());
    }
}
