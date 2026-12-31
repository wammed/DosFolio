//! File indexing, fuzzy filename search, and streaming full-text search.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Serialize;

const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", "dist", ".vite"];
const BINARY_PROBE_LEN: usize = 8 * 1024;

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub abs_path: PathBuf,
    pub rel_path: String,
    pub rel_lower: Vec<char>,
    pub file_name_lower: Vec<char>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirEntryInfo {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

#[derive(Debug, Serialize)]
pub struct FuzzyHit {
    pub path: String,
    pub score: i32,
}

#[derive(Debug, Serialize)]
pub struct TextMatch {
    pub path: String,
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexStats {
    pub file_count: usize,
    pub total_bytes: u64,
    pub scan_ms: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchTextSummary {
    pub done: bool,
    pub scanned_files: usize,
    pub skipped_binary: usize,
    pub total_matches: usize,
    pub emitted_matches: usize,
    pub first_match_ms: Option<f64>,
    pub total_ms: f64,
}

#[derive(Default)]
pub struct SearchState {
    pub root: Option<PathBuf>,
    pub entries: Vec<FileEntry>,
}

impl SearchState {
    pub fn build_index(&mut self, root: &Path) -> std::io::Result<IndexStats> {
        let t0 = Instant::now();
        let mut entries = Vec::new();
        let mut total_bytes = 0u64;
        walk_dir(root, root, &mut entries, &mut total_bytes)?;
        let scan_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let file_count = entries.len();
        self.root = Some(root.to_path_buf());
        self.entries = entries;
        Ok(IndexStats {
            file_count,
            total_bytes,
            scan_ms,
        })
    }

    pub fn fuzzy_query(&self, query: &str, limit: usize) -> (Vec<FuzzyHit>, f64) {
        let t0 = Instant::now();
        let q_chars: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
        if q_chars.is_empty() {
            let hits = self
                .entries
                .iter()
                .take(limit)
                .map(|e| FuzzyHit {
                    path: e.rel_path.clone(),
                    score: 0,
                })
                .collect();
            return (hits, t0.elapsed().as_secs_f64() * 1000.0);
        }

        let mut scored: Vec<(i32, usize)> = Vec::new();
        for (idx, entry) in self.entries.iter().enumerate() {
            let name_score = fuzzy_score(&entry.file_name_lower, &q_chars).map(|s| s + 40);
            let path_score = fuzzy_score(&entry.rel_lower, &q_chars);
            let best = match (name_score, path_score) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            if let Some(score) = best {
                scored.push((score, idx));
            }
        }

        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| self.entries[a.1].rel_path.cmp(&self.entries[b.1].rel_path))
        });

        let hits = scored
            .into_iter()
            .take(limit)
            .map(|(score, idx)| FuzzyHit {
                path: self.entries[idx].rel_path.clone(),
                score,
            })
            .collect();
        (hits, t0.elapsed().as_secs_f64() * 1000.0)
    }

    pub fn search_text<F>(
        &self,
        root: &Path,
        query: &str,
        max_results: usize,
        mut on_match: F,
    ) -> std::io::Result<SearchTextSummary>
    where
        F: FnMut(TextMatch) -> std::io::Result<()>,
    {
        let t0 = Instant::now();
        let needle = query.to_lowercase();
        if needle.is_empty() {
            return Ok(SearchTextSummary {
                done: true,
                scanned_files: 0,
                skipped_binary: 0,
                total_matches: 0,
                emitted_matches: 0,
                first_match_ms: None,
                total_ms: t0.elapsed().as_secs_f64() * 1000.0,
            });
        }

        let owned_entries;
        let entries = if self.root.as_deref() == Some(root) && !self.entries.is_empty() {
            &self.entries
        } else {
            let mut tmp = Vec::new();
            let mut bytes = 0u64;
            walk_dir(root, root, &mut tmp, &mut bytes)?;
            owned_entries = tmp;
            &owned_entries
        };

        let mut scanned_files = 0usize;
        let mut skipped_binary = 0usize;
        let mut total_matches = 0usize;
        let mut emitted_matches = 0usize;
        let mut first_match_ms: Option<f64> = None;
        let mut probe = [0u8; BINARY_PROBE_LEN];

        for entry in entries {
            let Ok(mut file) = fs::File::open(&entry.abs_path) else {
                continue;
            };
            let n = match file.read(&mut probe) {
                Ok(n) => n,
                Err(_) => continue,
            };
            if probe[..n].contains(&0) {
                skipped_binary += 1;
                continue;
            }
            let mut bytes = Vec::with_capacity(n + 1024);
            bytes.extend_from_slice(&probe[..n]);
            if file.read_to_end(&mut bytes).is_err() {
                continue;
            }
            let Ok(content) = String::from_utf8(bytes) else {
                skipped_binary += 1;
                continue;
            };

            scanned_files += 1;
            for (line_idx, line) in content.lines().enumerate() {
                if line.to_lowercase().contains(&needle) {
                    total_matches += 1;
                    if first_match_ms.is_none() {
                        first_match_ms = Some(t0.elapsed().as_secs_f64() * 1000.0);
                    }
                    if emitted_matches < max_results {
                        let snippet: String = line.chars().take(160).collect();
                        on_match(TextMatch {
                            path: entry.rel_path.clone(),
                            line: line_idx + 1,
                            text: snippet,
                        })?;
                        emitted_matches += 1;
                    }
                }
            }
        }

        Ok(SearchTextSummary {
            done: true,
            scanned_files,
            skipped_binary,
            total_matches,
            emitted_matches,
            first_match_ms,
            total_ms: t0.elapsed().as_secs_f64() * 1000.0,
        })
    }
}

pub fn list_dir(dir: &Path) -> std::io::Result<Vec<DirEntryInfo>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_dir = file_type.is_dir();
        if is_dir && SKIP_DIRS.contains(&name.as_str()) {
            continue;
        }
        entries.push(DirEntryInfo {
            name,
            path: path.to_string_lossy().into_owned(),
            is_dir,
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(entries)
}

fn walk_dir(
    root: &Path,
    dir: &Path,
    out: &mut Vec<FileEntry>,
    total_bytes: &mut u64,
) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if file_type.is_dir() {
            if SKIP_DIRS.contains(&name_str.as_ref()) {
                continue;
            }
            walk_dir(root, &path, out, total_bytes)?;
        } else if file_type.is_file() {
            if let Ok(meta) = entry.metadata() {
                *total_bytes += meta.len();
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let file_name = path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let rel_lower = rel.chars().flat_map(char::to_lowercase).collect();
            let file_name_lower = file_name.chars().flat_map(char::to_lowercase).collect();
            out.push(FileEntry {
                abs_path: path,
                rel_path: rel,
                rel_lower,
                file_name_lower,
            });
        }
    }
    Ok(())
}

fn fuzzy_score(haystack: &[char], needle: &[char]) -> Option<i32> {
    let mut hi = 0usize;
    let mut score = 0i32;
    let mut prev_match: Option<usize> = None;

    for &nc in needle {
        let mut found = None;
        for (i, &hc) in haystack.iter().enumerate().skip(hi) {
            if hc == nc {
                found = Some(i);
                break;
            }
        }
        let pos = found?;
        score += 10;
        if let Some(prev) = prev_match
            && pos == prev + 1
        {
            score += 15; // consecutive match bonus
        }
        if pos == 0 || matches!(haystack[pos - 1], '/' | '_' | '-' | '.') {
            score += 12; // word/path boundary bonus
        }
        prev_match = Some(pos);
        hi = pos + 1;
    }

    score -= (haystack.len() as i32) / 8;
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dosfolio_search_test_{label}_{nanos}"));
        fs::create_dir_all(dir.join("docs/日本語")).unwrap();
        fs::write(
            dir.join("docs/日本語/仕様メモ.md"),
            "DosFolio テスト文書\nunique_rare_token\n",
        )
        .unwrap();
        fs::write(dir.join("main.rs"), "fn main() { println!(\"hello\"); }\n").unwrap();
        fs::write(dir.join("blob.bin"), [0u8, 1, 2, 3, 0, 4]).unwrap();
        dir
    }

    #[test]
    fn indexes_and_fuzzy_matches_ascii_and_japanese() {
        let dir = make_temp_dir("fuzzy");
        let mut state = SearchState::default();
        let stats = state.build_index(&dir).unwrap();
        assert_eq!(stats.file_count, 3);

        let (hits_jp, _) = state.fuzzy_query("仕様", 10);
        assert_eq!(hits_jp.len(), 1);
        assert!(hits_jp[0].path.contains("仕様メモ.md"));

        let (hits_rs, _) = state.fuzzy_query("mnrs", 10);
        assert!(!hits_rs.is_empty());
        assert_eq!(hits_rs[0].path, "main.rs");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn streams_text_matches_and_skips_binary() {
        let dir = make_temp_dir("text");
        let mut state = SearchState::default();
        state.build_index(&dir).unwrap();

        let mut found = Vec::new();
        let summary = state
            .search_text(&dir, "unique_rare_token", 10, |m| {
                found.push(m);
                Ok(())
            })
            .unwrap();
        assert_eq!(summary.scanned_files, 2);
        assert_eq!(summary.skipped_binary, 1);
        assert_eq!(summary.total_matches, 1);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line, 2);
        assert!(summary.first_match_ms.is_some());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_directory_entries_sorted_dirs_first() {
        let dir = make_temp_dir("listdir");
        fs::create_dir_all(dir.join(".git")).unwrap();
        let entries = list_dir(&dir).unwrap();
        assert_eq!(entries.len(), 3);
        assert!(entries[0].is_dir);
        assert_eq!(entries[0].name, "docs");
        assert!(!entries[1].is_dir);
        assert!(!entries.iter().any(|e| e.name == ".git"));
        let _ = fs::remove_dir_all(&dir);
    }
}
