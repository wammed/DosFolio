//! Lightweight `.editorconfig` parser and glob matcher (D26).
//!
//! Supports:
//! - Walking parent directories upward, stopping at `root = true`
//! - Standard properties: `indent_style`, `indent_size`, `tab_width`,
//!   `end_of_line`, `charset`, `trim_trailing_whitespace`, `insert_final_newline`
//! - EditorConfig glob patterns: `*`, `**`, `?`, `[seq]`, `[!seq]`, `{a,b}`, `{num..num}`

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EditorConfigProps {
    pub indent_style: Option<String>, // "space" | "tab"
    pub indent_size: Option<u32>,
    pub tab_width: Option<u32>,
    pub end_of_line: Option<String>, // "LF" | "CRLF" | "CR"
    pub charset: Option<String>,     // "UTF-8" | "UTF-8-BOM" | "UTF-16LE" | "UTF-16BE"
    pub trim_trailing_whitespace: Option<bool>,
    pub insert_final_newline: Option<bool>,
    /// Files that contributed matching properties (nearest last).
    pub matched_files: Vec<String>,
}

/// Resolves `.editorconfig` properties for `file_path` by walking ancestor directories
/// up to the filesystem root, stopping at the first file with `root = true`.
pub fn resolve_for_file(file_path: &Path) -> EditorConfigProps {
    let abs_path = if file_path.is_absolute() {
        file_path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(file_path))
            .unwrap_or_else(|_| file_path.to_path_buf())
    };

    let Some(start_dir) = abs_path.parent() else {
        return EditorConfigProps::default();
    };

    let mut configs: Vec<(PathBuf, String)> = Vec::new();
    let mut dir = Some(start_dir);
    while let Some(current) = dir {
        let candidate = current.join(".editorconfig");
        if candidate.is_file()
            && let Ok(content) = fs::read_to_string(&candidate)
        {
            let is_root = has_root_true(&content);
            configs.push((current.to_path_buf(), content));
            if is_root {
                break;
            }
        }
        dir = current.parent();
    }

    // Apply from highest directory down to nearest so nearer files win.
    configs.reverse();

    let mut out = EditorConfigProps::default();
    let mut raw_indent_size_is_tab = false;

    for (base_dir, content) in configs {
        let rel = match abs_path.strip_prefix(&base_dir) {
            Ok(r) => r.to_string_lossy().replace('\\', "/"),
            Err(_) => continue,
        };
        let file_name = abs_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();

        let mut matched_this_file = false;
        let mut current_section_matches = false;

        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') && line.len() >= 2 {
                let pattern = &line[1..line.len() - 1];
                current_section_matches = match_editorconfig_glob(pattern, &rel, &file_name);
                continue;
            }
            if !current_section_matches {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_ascii_lowercase();

            match key.as_str() {
                "indent_style" => {
                    matched_this_file = true;
                    match val.as_str() {
                        "space" | "tab" => out.indent_style = Some(val),
                        "unset" => out.indent_style = None,
                        _ => {}
                    }
                }
                "indent_size" => {
                    matched_this_file = true;
                    if val == "tab" {
                        raw_indent_size_is_tab = true;
                        out.indent_size = out.tab_width;
                    } else if val == "unset" {
                        raw_indent_size_is_tab = false;
                        out.indent_size = None;
                    } else if let Ok(n) = val.parse::<u32>()
                        && (1..=16).contains(&n)
                    {
                        raw_indent_size_is_tab = false;
                        out.indent_size = Some(n);
                    }
                }
                "tab_width" => {
                    matched_this_file = true;
                    if val == "unset" {
                        out.tab_width = None;
                    } else if let Ok(n) = val.parse::<u32>()
                        && (1..=16).contains(&n)
                    {
                        out.tab_width = Some(n);
                        if raw_indent_size_is_tab {
                            out.indent_size = Some(n);
                        }
                    }
                }
                "end_of_line" => {
                    matched_this_file = true;
                    match val.as_str() {
                        "lf" => out.end_of_line = Some("LF".to_string()),
                        "crlf" => out.end_of_line = Some("CRLF".to_string()),
                        "cr" => out.end_of_line = Some("CR".to_string()),
                        "unset" => out.end_of_line = None,
                        _ => {}
                    }
                }
                "charset" => {
                    matched_this_file = true;
                    match val.as_str() {
                        "utf-8" => out.charset = Some("UTF-8".to_string()),
                        "utf-8-bom" => out.charset = Some("UTF-8-BOM".to_string()),
                        "utf-16le" => out.charset = Some("UTF-16LE".to_string()),
                        "utf-16be" => out.charset = Some("UTF-16BE".to_string()),
                        "unset" => out.charset = None,
                        _ => {}
                    }
                }
                "trim_trailing_whitespace" => {
                    matched_this_file = true;
                    match val.as_str() {
                        "true" => out.trim_trailing_whitespace = Some(true),
                        "false" => out.trim_trailing_whitespace = Some(false),
                        "unset" => out.trim_trailing_whitespace = None,
                        _ => {}
                    }
                }
                "insert_final_newline" => {
                    matched_this_file = true;
                    match val.as_str() {
                        "true" => out.insert_final_newline = Some(true),
                        "false" => out.insert_final_newline = Some(false),
                        "unset" => out.insert_final_newline = None,
                        _ => {}
                    }
                }
                _ => {}
            }
        }

        if matched_this_file {
            out.matched_files.push(
                base_dir
                    .join(".editorconfig")
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }

    if raw_indent_size_is_tab && out.indent_size.is_none() {
        out.indent_size = out.tab_width;
    }

    out
}

fn has_root_true(content: &str) -> bool {
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') {
            break;
        }
        if let Some((k, v)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case("root")
            && v.trim().eq_ignore_ascii_case("true")
        {
            return true;
        }
    }
    false
}

/// Matches an EditorConfig glob pattern against a relative path (using `/`) or basename.
pub fn match_editorconfig_glob(pattern: &str, rel_path: &str, file_name: &str) -> bool {
    let has_slash = pattern.contains('/');
    let (norm_pat, target) = if has_slash {
        let p = pattern.strip_prefix('/').unwrap_or(pattern);
        (p, rel_path)
    } else {
        (pattern, file_name)
    };

    let pat_chars: Vec<char> = norm_pat.chars().collect();
    let tgt_chars: Vec<char> = target.chars().collect();
    match_tokens(&pat_chars, 0, &tgt_chars, 0)
}

fn match_tokens(pat: &[char], pi: usize, tgt: &[char], ti: usize) -> bool {
    if pi >= pat.len() {
        return ti >= tgt.len();
    }

    match pat[pi] {
        '\\' => {
            if pi + 1 >= pat.len() {
                return ti < tgt.len() && tgt[ti] == '\\' && match_tokens(pat, pi + 1, tgt, ti + 1);
            }
            if ti < tgt.len() && tgt[ti] == pat[pi + 1] {
                match_tokens(pat, pi + 2, tgt, ti + 1)
            } else {
                false
            }
        }
        '*' => {
            if pi + 1 < pat.len() && pat[pi + 1] == '*' {
                // `**` matches zero or more of any character including `/`
                let mut next_pi = pi + 2;
                while next_pi < pat.len() && pat[next_pi] == '*' {
                    next_pi += 1;
                }
                for next_ti in ti..=tgt.len() {
                    if match_tokens(pat, next_pi, tgt, next_ti) {
                        return true;
                    }
                }
                false
            } else {
                // `*` matches zero or more characters except `/`
                for next_ti in ti..=tgt.len() {
                    if match_tokens(pat, pi + 1, tgt, next_ti) {
                        return true;
                    }
                    if next_ti < tgt.len() && tgt[next_ti] == '/' {
                        break;
                    }
                }
                false
            }
        }
        '?' => {
            if ti < tgt.len() && tgt[ti] != '/' {
                match_tokens(pat, pi + 1, tgt, ti + 1)
            } else {
                false
            }
        }
        '[' => {
            if ti >= tgt.len() || tgt[ti] == '/' {
                return false;
            }
            if let Some((end_idx, matched)) = match_char_class(pat, pi, tgt[ti]) {
                matched && match_tokens(pat, end_idx + 1, tgt, ti + 1)
            } else {
                tgt[ti] == '[' && match_tokens(pat, pi + 1, tgt, ti + 1)
            }
        }
        '{' => {
            if let Some((end_idx, inner_slice)) = find_matching_brace(pat, pi) {
                let inner: String = inner_slice.iter().collect();
                // Numeric range {a..b}
                if let Some((start_s, end_s)) = inner.split_once("..")
                    && !inner.contains(',')
                    && let (Ok(a), Ok(b)) = (start_s.parse::<i64>(), end_s.parse::<i64>())
                {
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    let remaining_tgt: String = tgt[ti..].iter().collect();
                    // Try matching leading digits (optionally signed)
                    for len in 1..=remaining_tgt.len() {
                        let prefix = &remaining_tgt[..len];
                        if !prefix.bytes().all(|c| c.is_ascii_digit() || c == b'-') {
                            break;
                        }
                        if let Ok(num) = prefix.parse::<i64>()
                            && num >= lo
                            && num <= hi
                        {
                            let consumed = prefix.chars().count();
                            if match_tokens(pat, end_idx + 1, tgt, ti + consumed) {
                                return true;
                            }
                        }
                    }
                    return false;
                }

                // Alternation {s1,s2,...}
                let rest: Vec<char> = pat[end_idx + 1..].to_vec();
                for alt in split_brace_alts(inner_slice) {
                    let mut combined = alt;
                    combined.extend_from_slice(&rest);
                    if match_tokens(&combined, 0, tgt, ti) {
                        return true;
                    }
                }
                false
            } else {
                ti < tgt.len() && tgt[ti] == '{' && match_tokens(pat, pi + 1, tgt, ti + 1)
            }
        }
        c => ti < tgt.len() && tgt[ti] == c && match_tokens(pat, pi + 1, tgt, ti + 1),
    }
}

fn match_char_class(pat: &[char], start: usize, ch: char) -> Option<(usize, bool)> {
    let mut i = start + 1;
    let mut negated = false;
    if i < pat.len() && pat[i] == '!' {
        negated = true;
        i += 1;
    }
    let mut matched = false;
    let mut closed = false;
    while i < pat.len() {
        if pat[i] == ']' {
            closed = true;
            break;
        }
        let c1 = if pat[i] == '\\' && i + 1 < pat.len() {
            i += 1;
            pat[i]
        } else {
            pat[i]
        };
        if i + 2 < pat.len() && pat[i + 1] == '-' && pat[i + 2] != ']' {
            let c2 = pat[i + 2];
            if ch >= c1 && ch <= c2 {
                matched = true;
            }
            i += 3;
        } else {
            if ch == c1 {
                matched = true;
            }
            i += 1;
        }
    }
    if !closed {
        return None;
    }
    Some((i, if negated { !matched } else { matched }))
}

fn find_matching_brace(pat: &[char], start: usize) -> Option<(usize, &[char])> {
    let mut depth = 0usize;
    let mut i = start;
    while i < pat.len() {
        match pat[i] {
            '\\' => i += 1,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((i, &pat[start + 1..i]));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_brace_alts(inner: &[char]) -> Vec<Vec<char>> {
    let mut alts = Vec::new();
    let mut cur = Vec::new();
    let mut depth = 0usize;
    let mut i = 0;
    while i < inner.len() {
        let c = inner[i];
        if c == '\\' && i + 1 < inner.len() {
            cur.push(c);
            cur.push(inner[i + 1]);
            i += 2;
            continue;
        }
        match c {
            '{' => {
                depth += 1;
                cur.push(c);
            }
            '}' => {
                depth = depth.saturating_sub(1);
                cur.push(c);
            }
            ',' if depth == 0 => {
                alts.push(cur);
                cur = Vec::new();
            }
            _ => cur.push(c),
        }
        i += 1;
    }
    alts.push(cur);
    alts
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
        let dir = std::env::temp_dir().join(format!("dosfolio_ec_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn matches_globs_correctly() {
        assert!(match_editorconfig_glob("*.rs", "src/main.rs", "main.rs"));
        assert!(!match_editorconfig_glob("*.rs", "src/main.ts", "main.ts"));
        assert!(match_editorconfig_glob(
            "*.{js,ts,svelte}",
            "a/b.ts",
            "b.ts"
        ));
        assert!(match_editorconfig_glob(
            "Makefile",
            "sub/Makefile",
            "Makefile"
        ));
        assert!(match_editorconfig_glob(
            "src/**.md",
            "src/docs/a.md",
            "a.md"
        ));
        assert!(match_editorconfig_glob("/root.txt", "root.txt", "root.txt"));
        assert!(!match_editorconfig_glob(
            "/root.txt",
            "sub/root.txt",
            "root.txt"
        ));
        assert!(match_editorconfig_glob(
            "file[0-9].txt",
            "file3.txt",
            "file3.txt"
        ));
        assert!(!match_editorconfig_glob(
            "file[!0-9].txt",
            "file3.txt",
            "file3.txt"
        ));
        assert!(match_editorconfig_glob(
            "test{1..12}.md",
            "test10.md",
            "test10.md"
        ));
        assert!(!match_editorconfig_glob(
            "test{1..12}.md",
            "test99.md",
            "test99.md"
        ));
    }

    #[test]
    fn resolves_hierarchy_and_stops_at_root_true() {
        let outer = unique_dir("hierarchy");
        let inner = outer.join("project");
        let sub = inner.join("sub");
        fs::create_dir_all(&sub).unwrap();

        fs::write(
            outer.join(".editorconfig"),
            "[*]\nindent_size = 8\ncharset = utf-16le\n",
        )
        .unwrap();
        fs::write(
            inner.join(".editorconfig"),
            "root = true\n\n[*]\nindent_style = space\nindent_size = 4\nend_of_line = lf\ninsert_final_newline = true\n",
        )
        .unwrap();
        fs::write(
            sub.join(".editorconfig"),
            "[*.md]\nindent_size = 3\ntrim_trailing_whitespace = false\n",
        )
        .unwrap();

        let file = sub.join("note.md");
        let props = resolve_for_file(&file);
        assert_eq!(props.indent_style.as_deref(), Some("space"));
        assert_eq!(props.indent_size, Some(3));
        assert_eq!(props.end_of_line.as_deref(), Some("LF"));
        assert_eq!(props.insert_final_newline, Some(true));
        assert_eq!(props.trim_trailing_whitespace, Some(false));
        // Stopped at project/.editorconfig (root = true), so outer charset must NOT leak in.
        assert_eq!(props.charset, None);

        let _ = fs::remove_dir_all(&outer);
    }

    #[test]
    fn indent_size_tab_inherits_tab_width() {
        let dir = unique_dir("tabwidth");
        fs::write(
            dir.join(".editorconfig"),
            "root = true\n\n[Makefile]\nindent_style = tab\nindent_size = tab\ntab_width = 8\n",
        )
        .unwrap();

        let props = resolve_for_file(&dir.join("Makefile"));
        assert_eq!(props.indent_style.as_deref(), Some("tab"));
        assert_eq!(props.tab_width, Some(8));
        assert_eq!(props.indent_size, Some(8));

        let _ = fs::remove_dir_all(&dir);
    }
}
