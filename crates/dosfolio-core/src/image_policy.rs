//! Image allowlist policy, Public Suffix List matcher, and private-IP guard (D28).
//!
//! Uses the official Mozilla Public Suffix List (`assets/public_suffix_list.dat`, MPL-2.0)
//! bundled as a standalone file. Remote origins are stored globally in
//! `~/.config/dosfolio/image_allowlist.toml` (`[[remote]]`), and workspace-scoped local
//! image directories are stored in the same user-owned file under `[local_dirs]` so that
//! repository-provided `.dosfolio.toml` files can never widen filesystem read access (D25).

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::settings::{SettingsDiagnostic, config_dir};

pub const IMAGE_ALLOWLIST_SCHEMA_VERSION: i64 = 1;
const PSL_DATA: &str = include_str!("../assets/public_suffix_list.dat");

const DEFAULT_ALLOWLIST_TOML: &str = "\
# DosFolio image allowlist (image_allowlist.toml)
# D28: Stores globally allowed remote image origins and per-workspace local image
# directories (owned by the user, never in repository .dosfolio.toml). Safe to edit manually.
#
# Example:
# [[remote]]
# origin = \"https://example.com\"
# include_subdomains = false
# allow_private = false
#
# [local_dirs]
# \"/path/to/workspace\" = [\"/path/to/shared-assets\"]
schema_version = 1
";

struct PslRules {
    exact: HashSet<String>,
    wildcard: HashSet<String>,
    exception: HashSet<String>,
}

fn load_psl_rules() -> &'static PslRules {
    static RULES: OnceLock<PslRules> = OnceLock::new();
    RULES.get_or_init(|| {
        let mut exact = HashSet::new();
        let mut wildcard = HashSet::new();
        let mut exception = HashSet::new();
        for raw_line in PSL_DATA.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            let rule = line.split_whitespace().next().unwrap_or("");
            if rule.is_empty() {
                continue;
            }
            let lower = rule.trim_end_matches('.').to_ascii_lowercase();
            if let Some(exc) = lower.strip_prefix('!') {
                exception.insert(exc.to_string());
            } else if let Some(wc) = lower.strip_prefix("*.") {
                wildcard.insert(wc.to_string());
            } else {
                exact.insert(lower);
            }
        }
        PslRules {
            exact,
            wildcard,
            exception,
        }
    })
}

/// Returns true if `host` itself is a public suffix (ICANN or Private section in PSL),
/// e.g. `com`, `co.jp`, `github.io`, `s3.amazonaws.com`.
pub fn is_public_suffix(host: &str) -> bool {
    let norm = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if norm.is_empty() {
        return true;
    }
    let rules = load_psl_rules();
    if rules.exception.contains(&norm) {
        return false;
    }
    if rules.exact.contains(&norm) {
        return true;
    }
    if let Some((_first, parent)) = norm.split_once('.')
        && rules.wildcard.contains(parent)
    {
        return true;
    }
    false
}

/// Returns true if `host` is an IP literal or localhost/private range.
pub fn is_ip_literal(host: &str) -> bool {
    let stripped = host.trim_start_matches('[').trim_end_matches(']');
    stripped.parse::<IpAddr>().is_ok()
}

pub fn is_private_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback() // 127.0.0.0/8
        || ip.is_private() // 10/8, 172.16/12, 192.168/16
        || ip.is_link_local() // 169.254.0.0/16
        || ip.is_unspecified() // 0.0.0.0
        || o[0] == 0 // 0.0.0.0/8
        || (o[0] == 100 && (64..=127).contains(&o[1])) // CGNAT 100.64.0.0/10
}

pub fn is_private_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_private_ipv4(v4);
    }
    let segs = ip.segments();
    ip.is_loopback() // ::1
        || ip.is_unspecified() // ::
        || (segs[0] & 0xfe00) == 0xfc00 // fc00::/7 (ULA)
        || (segs[0] & 0xffc0) == 0xfe80 // fe80::/10 (link-local)
}

pub fn is_private_or_localhost(host: &str) -> bool {
    let norm = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if norm == "localhost" || norm.ends_with(".localhost") {
        return true;
    }
    let stripped = norm.trim_start_matches('[').trim_end_matches(']');
    match stripped.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => is_private_ipv4(v4),
        Ok(IpAddr::V6(v6)) => is_private_ipv6(v6),
        Err(_) => false,
    }
}

/// Checks whether registering `*.host` (include_subdomains = true) is allowed.
pub fn validate_subdomain_wildcard(host: &str) -> Result<(), String> {
    let norm = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if norm.is_empty() || !norm.contains('.') {
        return Err(format!(
            "`{norm}` is a single-label host and cannot allow subdomains"
        ));
    }
    if is_ip_literal(&norm) || is_private_or_localhost(&norm) {
        return Err(format!(
            "`{norm}` is an IP address or localhost and cannot allow subdomains"
        ));
    }
    if is_public_suffix(&norm) {
        return Err(format!(
            "`{norm}` is a shared domain (Public Suffix); allowing subdomains (*.{norm}) is prohibited"
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedOrigin {
    pub scheme: String, // "http" | "https"
    pub host: String,   // lowercase, IPv6 bracketed
    pub raw_host: String,
    pub port: u16,
    pub origin: String, // canonical e.g. "https://example.com" or "http://localhost:8080"
}

pub fn parse_origin(raw_url: &str) -> Result<ParsedOrigin, String> {
    let s = raw_url.trim();
    let (scheme_raw, rest) = s
        .split_once("://")
        .ok_or_else(|| "URL is missing a scheme (http:// or https://)".to_string())?;
    let scheme = scheme_raw.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(format!("Unsupported URL scheme: {scheme}"));
    }

    // Strip path, query, fragment
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let mut authority = &rest[..authority_end];
    // Strip optional userinfo (we never send credentials)
    if let Some((_user, host_part)) = authority.rsplit_once('@') {
        authority = host_part;
    }
    if authority.is_empty() {
        return Err("URL is missing a hostname".to_string());
    }

    let default_port: u16 = if scheme == "https" { 443 } else { 80 };
    let (host, raw_host, port) = if authority.starts_with('[') {
        // IPv6 literal
        let close = authority
            .find(']')
            .ok_or_else(|| "Invalid IPv6 address literal".to_string())?;
        let ipv6_inner = authority[1..close].to_ascii_lowercase();
        let after = &authority[close + 1..];
        let p = if after.is_empty() {
            default_port
        } else if let Some(p_str) = after.strip_prefix(':') {
            p_str
                .parse::<u16>()
                .map_err(|_| "Invalid port number".to_string())?
        } else {
            return Err("Invalid URL authority".to_string());
        };
        (format!("[{ipv6_inner}]"), ipv6_inner, p)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        let host_clean = h.trim_end_matches('.').to_ascii_lowercase();
        let p = p_str
            .parse::<u16>()
            .map_err(|_| "Invalid port number".to_string())?;
        (host_clean.clone(), host_clean, p)
    } else {
        let host_clean = authority.trim_end_matches('.').to_ascii_lowercase();
        (host_clean.clone(), host_clean, default_port)
    };

    if raw_host.is_empty() {
        return Err("URL is missing a hostname".to_string());
    }

    let origin = if port == default_port {
        format!("{scheme}://{host}")
    } else {
        format!("{scheme}://{host}:{port}")
    };

    Ok(ParsedOrigin {
        scheme,
        host,
        raw_host,
        port,
        origin,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAllowEntry {
    pub origin: String,
    #[serde(default)]
    pub include_subdomains: bool,
    #[serde(default)]
    pub allow_private: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImageAllowlist {
    pub remote: Vec<RemoteAllowEntry>,
    pub local_dirs: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteCheckResult {
    pub allowed: bool,
    pub reason: String, // "allowed" | "unlisted" | "private_blocked" | "invalid_url"
    pub origin: String,
    pub host: String,
    pub is_private: bool,
    pub is_public_suffix: bool,
    pub can_include_subdomains: bool,
    pub subdomain_blocked_reason: Option<String>,
    pub origin_listed: bool,
}

pub fn allowlist_file_path() -> PathBuf {
    config_dir().join("image_allowlist.toml")
}

pub fn ensure_allowlist_file(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config directory: {e}"))?;
    }
    if path.exists() {
        return Ok(());
    }
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut f) => f
            .write_all(DEFAULT_ALLOWLIST_TOML.as_bytes())
            .map_err(|e| format!("Failed to write image_allowlist.toml: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(format!("Failed to create image_allowlist.toml: {e}")),
    }
}

pub fn load_allowlist_from(path: &Path) -> ImageAllowlist {
    let mut out = ImageAllowlist::default();
    let Ok(text) = fs::read_to_string(path) else {
        return out;
    };
    let Ok(doc) = text.parse::<DocumentMut>() else {
        return out;
    };

    if let Some(arr) = doc.get("remote").and_then(Item::as_array_of_tables) {
        for tbl in arr.iter() {
            let Some(origin_raw) = tbl.get("origin").and_then(Item::as_str) else {
                continue;
            };
            let Ok(parsed) = parse_origin(origin_raw) else {
                continue;
            };
            let include_subdomains = tbl
                .get("include_subdomains")
                .and_then(Item::as_bool)
                .unwrap_or(false)
                && validate_subdomain_wildcard(&parsed.raw_host).is_ok();
            let allow_private = tbl
                .get("allow_private")
                .and_then(Item::as_bool)
                .unwrap_or(false);
            out.remote.push(RemoteAllowEntry {
                origin: parsed.origin,
                include_subdomains,
                allow_private,
            });
        }
    }

    if let Some(tbl) = doc.get("local_dirs").and_then(Item::as_table_like) {
        for (ws_key, item) in tbl.iter() {
            let Some(arr) = item.as_array() else {
                continue;
            };
            let dirs: Vec<String> = arr
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            if !dirs.is_empty() {
                out.local_dirs.insert(ws_key.to_string(), dirs);
            }
        }
    }

    out
}

/// Validates `image_allowlist.toml` and returns diagnostics attributed to that file.
/// Does not weaken fail-closed loading (`load_allowlist_from` still returns empty on parse error).
pub fn validate_allowlist_diagnostics(path: &Path) -> Vec<SettingsDiagnostic> {
    let mut diags = Vec::new();
    let label = "image_allowlist.toml";
    if !path.is_file() {
        return diags;
    }
    let text = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            diags.push(SettingsDiagnostic {
                file: label.to_string(),
                line: None,
                column: None,
                kind: "io".to_string(),
                message: format!("Failed to read file: {e}"),
            });
            return diags;
        }
    };
    let doc = match text.parse::<DocumentMut>() {
        Ok(d) => d,
        Err(err) => {
            let (line, column) = if let Some(span) = err.span() {
                let clamped = span.start.min(text.len());
                let mut l = 1usize;
                let mut c = 1usize;
                for ch in text[..clamped].chars() {
                    if ch == '\n' {
                        l += 1;
                        c = 1;
                    } else {
                        c += 1;
                    }
                }
                (Some(l), Some(c))
            } else {
                (None, None)
            };
            diags.push(SettingsDiagnostic {
                file: label.to_string(),
                line,
                column,
                kind: "parse".to_string(),
                message: format!(
                    "Parse error; failing closed and treating all images as unapproved: {}",
                    err.message()
                ),
            });
            return diags;
        }
    };
    let _ = doc;
    diags
}

pub fn load_allowlist() -> ImageAllowlist {
    load_allowlist_from(&allowlist_file_path())
}

fn save_allowlist_atomic(path: &Path, list: &ImageAllowlist) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config directory: {e}"))?;
    }

    let mut doc = if path.exists() {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| s.parse::<DocumentMut>().ok())
            .unwrap_or_else(|| DEFAULT_ALLOWLIST_TOML.parse::<DocumentMut>().unwrap())
    } else {
        DEFAULT_ALLOWLIST_TOML.parse::<DocumentMut>().unwrap()
    };

    doc["schema_version"] = value(IMAGE_ALLOWLIST_SCHEMA_VERSION);

    let mut remote_aot = toml_edit::ArrayOfTables::new();
    for entry in &list.remote {
        let mut t = Table::new();
        t["origin"] = value(entry.origin.as_str());
        t["include_subdomains"] = value(entry.include_subdomains);
        t["allow_private"] = value(entry.allow_private);
        remote_aot.push(t);
    }
    if remote_aot.is_empty() {
        doc.remove("remote");
    } else {
        doc["remote"] = Item::ArrayOfTables(remote_aot);
    }

    if list.local_dirs.is_empty() {
        doc.remove("local_dirs");
    } else {
        let mut ld_tbl = Table::new();
        for (ws, dirs) in &list.local_dirs {
            let mut arr = Array::new();
            for d in dirs {
                arr.push(d.as_str());
            }
            ld_tbl[ws.as_str()] = value(arr);
        }
        doc["local_dirs"] = Item::Table(ld_tbl);
    }

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = parent.join(format!(
        ".image_allowlist.toml.tmp-{}-{nonce}",
        std::process::id()
    ));

    let res = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(doc.to_string().as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        if let Ok(df) = File::open(parent) {
            let _ = df.sync_all();
        }
        Ok(())
    })();

    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to save image_allowlist.toml: {e}"));
    }
    Ok(())
}

fn entry_matches(entry: &RemoteAllowEntry, target: &ParsedOrigin) -> bool {
    let Ok(rule) = parse_origin(&entry.origin) else {
        return false;
    };
    // Scheme must match strictly (https entry NEVER matches http!).
    if rule.scheme != target.scheme {
        return false;
    }
    // Effective port must match strictly.
    if rule.port != target.port {
        return false;
    }
    if rule.raw_host == target.raw_host {
        return true;
    }
    if entry.include_subdomains && validate_subdomain_wildcard(&rule.raw_host).is_ok() {
        let suffix = format!(".{}", rule.raw_host);
        return target.raw_host.ends_with(&suffix);
    }
    false
}

pub fn check_remote_image_with(
    list: &ImageAllowlist,
    raw_url: &str,
    session_allowed_origins: &[String],
    session_allow_private_origins: &[String],
) -> RemoteCheckResult {
    let parsed = match parse_origin(raw_url) {
        Ok(p) => p,
        Err(msg) => {
            return RemoteCheckResult {
                allowed: false,
                reason: format!("invalid_url: {msg}"),
                origin: String::new(),
                host: String::new(),
                is_private: false,
                is_public_suffix: true,
                can_include_subdomains: false,
                subdomain_blocked_reason: Some(msg),
                origin_listed: false,
            };
        }
    };

    let is_private = is_private_or_localhost(&parsed.raw_host);
    let pub_suffix = is_public_suffix(&parsed.raw_host);
    let sub_err = validate_subdomain_wildcard(&parsed.raw_host).err();
    let can_include_subdomains = sub_err.is_none();

    let mut matched_entry = false;
    let mut private_explicitly_allowed = false;

    for entry in &list.remote {
        if entry_matches(entry, &parsed) {
            matched_entry = true;
            if entry.allow_private {
                private_explicitly_allowed = true;
            }
        }
    }

    let session_origin_ok = session_allowed_origins.iter().any(|o| {
        parse_origin(o)
            .map(|so| so.origin == parsed.origin)
            .unwrap_or(false)
    });
    let session_private_ok = session_allow_private_origins.iter().any(|o| {
        parse_origin(o)
            .map(|so| so.origin == parsed.origin)
            .unwrap_or(false)
    });

    if is_private {
        if private_explicitly_allowed || session_private_ok {
            return RemoteCheckResult {
                allowed: true,
                reason: "allowed".to_string(),
                origin: parsed.origin,
                host: parsed.raw_host,
                is_private,
                is_public_suffix: pub_suffix,
                can_include_subdomains,
                subdomain_blocked_reason: sub_err,
                origin_listed: matched_entry,
            };
        }
        return RemoteCheckResult {
            allowed: false,
            reason: "private_blocked".to_string(),
            origin: parsed.origin,
            host: parsed.raw_host,
            is_private,
            is_public_suffix: pub_suffix,
            can_include_subdomains,
            subdomain_blocked_reason: sub_err,
            origin_listed: matched_entry,
        };
    }

    if matched_entry || session_origin_ok {
        RemoteCheckResult {
            allowed: true,
            reason: "allowed".to_string(),
            origin: parsed.origin,
            host: parsed.raw_host,
            is_private,
            is_public_suffix: pub_suffix,
            can_include_subdomains,
            subdomain_blocked_reason: sub_err,
            origin_listed: matched_entry,
        }
    } else {
        RemoteCheckResult {
            allowed: false,
            reason: "unlisted".to_string(),
            origin: parsed.origin,
            host: parsed.raw_host,
            is_private,
            is_public_suffix: pub_suffix,
            can_include_subdomains,
            subdomain_blocked_reason: sub_err,
            origin_listed: false,
        }
    }
}

pub fn allow_remote_image_in(
    path: &Path,
    raw_url: &str,
    include_subdomains: bool,
    allow_private: bool,
) -> Result<ImageAllowlist, String> {
    let parsed = parse_origin(raw_url)?;
    if include_subdomains {
        validate_subdomain_wildcard(&parsed.raw_host)?;
    }

    let mut list = load_allowlist_from(path);
    if let Some(existing) = list.remote.iter_mut().find(|e| e.origin == parsed.origin) {
        existing.include_subdomains |= include_subdomains;
        existing.allow_private |= allow_private;
    } else {
        list.remote.push(RemoteAllowEntry {
            origin: parsed.origin,
            include_subdomains,
            allow_private,
        });
    }
    save_allowlist_atomic(path, &list)?;
    Ok(list)
}

pub fn allow_local_image_dir_in(
    path: &Path,
    dir_path: &Path,
    workspace_root: Option<&Path>,
) -> Result<ImageAllowlist, String> {
    let canon_dir =
        fs::canonicalize(dir_path).map_err(|e| format!("Failed to resolve directory path: {e}"))?;
    if !canon_dir.is_dir() {
        return Err("Target path is not a directory".to_string());
    }
    let ws_key = if let Some(ws) = workspace_root {
        fs::canonicalize(ws)
            .unwrap_or_else(|_| ws.to_path_buf())
            .to_string_lossy()
            .into_owned()
    } else {
        "__default__".to_string()
    };

    let dir_str = canon_dir.to_string_lossy().into_owned();
    let mut list = load_allowlist_from(path);
    let entry = list.local_dirs.entry(ws_key).or_default();
    if !entry.contains(&dir_str) {
        entry.push(dir_str);
        entry.sort();
    }
    save_allowlist_atomic(path, &list)?;
    Ok(list)
}

/// Returns canonicalized extra local image directories allowed for `workspace_root`.
pub fn allowed_local_dirs_for(workspace_root: Option<&Path>) -> Vec<PathBuf> {
    let list = load_allowlist();
    let ws_key = if let Some(ws) = workspace_root {
        fs::canonicalize(ws)
            .unwrap_or_else(|_| ws.to_path_buf())
            .to_string_lossy()
            .into_owned()
    } else {
        "__default__".to_string()
    };
    list.local_dirs
        .get(&ws_key)
        .into_iter()
        .flatten()
        .filter_map(|s| fs::canonicalize(Path::new(s)).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_file(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dosfolio_imgpol_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir.join("image_allowlist.toml")
    }

    #[test]
    fn psl_identifies_icann_and_private_suffixes() {
        assert!(is_public_suffix("com"));
        assert!(is_public_suffix("co.jp"));
        assert!(is_public_suffix("github.io"));
        assert!(is_public_suffix("s3.amazonaws.com"));
        assert!(!is_public_suffix("example.com"));
        assert!(!is_public_suffix("my-site.github.io"));

        assert!(validate_subdomain_wildcard("co.jp").is_err());
        assert!(validate_subdomain_wildcard("github.io").is_err());
        assert!(validate_subdomain_wildcard("127.0.0.1").is_err());
        assert!(validate_subdomain_wildcard("localhost").is_err());
        assert!(validate_subdomain_wildcard("example.com").is_ok());
    }

    #[test]
    fn https_allow_never_matches_http_and_subdomains_match_only_when_opted_in() {
        let list = ImageAllowlist {
            remote: vec![
                RemoteAllowEntry {
                    origin: "https://example.com".into(),
                    include_subdomains: false,
                    allow_private: false,
                },
                RemoteAllowEntry {
                    origin: "https://media.org".into(),
                    include_subdomains: true,
                    allow_private: false,
                },
            ],
            local_dirs: BTreeMap::new(),
        };

        assert!(check_remote_image_with(&list, "https://example.com/a.png", &[], &[]).allowed);
        assert!(!check_remote_image_with(&list, "http://example.com/a.png", &[], &[]).allowed);
        assert!(!check_remote_image_with(&list, "https://cdn.example.com/a.png", &[], &[]).allowed);
        assert!(check_remote_image_with(&list, "https://img.media.org/a.png", &[], &[]).allowed);
        assert!(!check_remote_image_with(&list, "http://img.media.org/a.png", &[], &[]).allowed);
        assert!(!check_remote_image_with(&list, "https://evilmedia.org/a.png", &[], &[]).allowed);
    }

    #[test]
    fn private_ips_and_localhost_require_explicit_allow_private() {
        let listed_without_private = ImageAllowlist {
            remote: vec![RemoteAllowEntry {
                origin: "http://127.0.0.1:8080".into(),
                include_subdomains: false,
                allow_private: false,
            }],
            local_dirs: BTreeMap::new(),
        };
        let r = check_remote_image_with(
            &listed_without_private,
            "http://127.0.0.1:8080/x.png",
            &[],
            &[],
        );
        assert!(!r.allowed);
        assert_eq!(r.reason, "private_blocked");
        assert!(r.origin_listed);

        let listed_with_private = ImageAllowlist {
            remote: vec![RemoteAllowEntry {
                origin: "http://127.0.0.1:8080".into(),
                include_subdomains: false,
                allow_private: true,
            }],
            local_dirs: BTreeMap::new(),
        };
        assert!(
            check_remote_image_with(
                &listed_with_private,
                "http://127.0.0.1:8080/x.png",
                &[],
                &[],
            )
            .allowed
        );

        assert!(is_private_or_localhost("localhost"));
        assert!(is_private_or_localhost("sub.localhost"));
        assert!(is_private_or_localhost("192.168.1.5"));
        assert!(is_private_or_localhost("10.0.0.1"));
        assert!(is_private_or_localhost("172.16.0.1"));
        assert!(is_private_or_localhost("[::1]"));
        assert!(!is_private_or_localhost("93.184.216.34"));
    }

    #[test]
    fn reports_parse_error_for_invalid_allowlist_while_failing_closed() {
        let path = unique_file("bad_toml");
        fs::write(
            &path,
            "schema_version = 1\n[[remote]\norigin = \"https://example.com\"\n",
        )
        .unwrap();
        let diags = validate_allowlist_diagnostics(&path);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].file, "image_allowlist.toml");
        assert_eq!(diags[0].line, Some(2));
        assert!(load_allowlist_from(&path).remote.is_empty());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn roundtrips_allowlist_toml_and_rejects_public_suffix_wildcard() {
        let path = unique_file("roundtrip");
        assert!(allow_remote_image_in(&path, "https://github.io/a.png", true, false).is_err());

        let saved = allow_remote_image_in(&path, "https://example.com/a.png", true, false).unwrap();
        assert_eq!(saved.remote.len(), 1);
        let reloaded = load_allowlist_from(&path);
        assert_eq!(reloaded.remote, saved.remote);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
