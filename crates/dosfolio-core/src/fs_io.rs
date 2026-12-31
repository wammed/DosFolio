//! File reading helpers for DosFolio sidecar (UTF-8 baseline for Step 1.1).

use std::fs;
use std::path::Path;

use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadFileResult {
    pub path: String,
    pub content: String,
    pub bytes: u64,
}

/// Reads a file as UTF-8. Encoding detection (D18) is deferred to Step 1.3.
pub fn read_file_utf8(path: &Path) -> Result<ReadFileResult, String> {
    let bytes_vec = fs::read(path).map_err(|e| format!("Failed to read file: {e}"))?;
    let bytes = bytes_vec.len() as u64;
    let content = String::from_utf8(bytes_vec).map_err(|e| {
        format!(
            "File is not valid UTF-8 (byte offset {}): {e}",
            e.utf8_error().valid_up_to()
        )
    })?;
    Ok(ReadFileResult {
        path: path.to_string_lossy().into_owned(),
        content,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_path(label: &str) -> std::path::PathBuf {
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
        let res = read_file_utf8(&path).unwrap();
        assert_eq!(res.content, "# DosFolio\n日本語テスト\n");
        assert!(res.bytes > 0);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn returns_error_for_invalid_utf8_file() {
        let path = unique_temp_path("invalid.bin");
        fs::write(&path, [0xff, 0xfe, 0xfd]).unwrap();
        let err = read_file_utf8(&path).unwrap_err();
        assert!(err.contains("UTF-8"), "unexpected error: {err}");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn returns_error_for_missing_file() {
        let path = unique_temp_path("missing.txt");
        let err = read_file_utf8(&path).unwrap_err();
        assert!(
            err.contains("Failed to read file"),
            "unexpected error: {err}"
        );
    }
}
