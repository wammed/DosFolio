//! Core logic and NDJSON-RPC message handling for DosFolio.

pub mod editorconfig;
pub mod fs_io;
pub mod html;
pub mod image_policy;
pub mod markdown;
pub mod search;
pub mod session;
pub mod settings;
pub mod themes;

use std::path::Path;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::search::{SearchState, TextMatch};

pub const PROTOCOL_VERSION: u32 = 1;
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Deserialize)]
pub struct RpcRequest {
    #[allow(dead_code)]
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct RpcResponse {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

#[derive(Debug, Serialize)]
pub struct RpcNotification {
    pub jsonrpc: &'static str,
    pub method: &'static str,
    pub params: Value,
}

impl RpcResponse {
    pub fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Value, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(RpcError {
                code,
                message: message.into(),
            }),
        }
    }
}

pub struct HandleOutcome {
    pub response: Option<RpcResponse>,
    pub should_exit: bool,
}

pub fn handle_line(line: &str) -> HandleOutcome {
    let mut state = SearchState::default();
    handle_line_with_state(line, &mut state, |_n| Ok(()))
}

pub fn handle_line_with_state<F>(
    line: &str,
    search_state: &mut SearchState,
    mut emit_notification: F,
) -> HandleOutcome
where
    F: FnMut(RpcNotification) -> std::io::Result<()>,
{
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return HandleOutcome {
            response: None,
            should_exit: false,
        };
    }

    let req: RpcRequest = match serde_json::from_str(trimmed) {
        Ok(r) => r,
        Err(e) => {
            return HandleOutcome {
                response: Some(RpcResponse::err(
                    Value::Null,
                    -32700,
                    format!("Parse error: {e}"),
                )),
                should_exit: false,
            };
        }
    };

    let id = req.id.unwrap_or(Value::Null);
    match req.method.as_str() {
        "initialize" => {
            let client_protocol = req
                .params
                .get("protocolVersion")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32;
            HandleOutcome {
                response: Some(RpcResponse::ok(
                    id,
                    json!({
                        "protocolVersion": PROTOCOL_VERSION,
                        "clientProtocolVersion": client_protocol,
                        "version": CORE_VERSION,
                    }),
                )),
                should_exit: false,
            }
        }
        "ping" => HandleOutcome {
            response: Some(RpcResponse::ok(id, json!("pong"))),
            should_exit: false,
        },
        "read_file" => {
            let Some(path_str) = req.params.get("path").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `path`",
                    )),
                    should_exit: false,
                };
            };
            match fs_io::read_file_detected(Path::new(path_str)) {
                Ok(result) => HandleOutcome {
                    response: Some(RpcResponse::ok(id, json!(result))),
                    should_exit: false,
                },
                Err(msg) => HandleOutcome {
                    response: Some(RpcResponse::err(id, -32000, msg)),
                    should_exit: false,
                },
            }
        }
        "save_file" => {
            let Some(path_str) = req.params.get("path").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `path`",
                    )),
                    should_exit: false,
                };
            };
            let Some(content) = req.params.get("content").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `content`",
                    )),
                    should_exit: false,
                };
            };
            let encoding = req
                .params
                .get("encoding")
                .and_then(Value::as_str)
                .unwrap_or("UTF-8");
            let bom = req
                .params
                .get("bom")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let eol = req
                .params
                .get("eol")
                .and_then(Value::as_str)
                .unwrap_or("LF");
            let force_hardlink = req
                .params
                .get("forceHardlink")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            match fs_io::save_file_atomic(
                Path::new(path_str),
                content,
                encoding,
                bom,
                eol,
                force_hardlink,
            ) {
                Ok(result) => HandleOutcome {
                    response: Some(RpcResponse::ok(id, json!(result))),
                    should_exit: false,
                },
                Err(msg) => HandleOutcome {
                    response: Some(RpcResponse::err(id, -32000, msg)),
                    should_exit: false,
                },
            }
        }
        "read_local_image" => {
            let Some(path_str) = req.params.get("path").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `path`",
                    )),
                    should_exit: false,
                };
            };
            let doc_path = req
                .params
                .get("docPath")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(Path::new);
            let ws_root = req
                .params
                .get("workspaceRoot")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(Path::new);
            let session_dirs: Vec<String> = req
                .params
                .get("sessionAllowedDirs")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();
            let mut extra_dirs = image_policy::allowed_local_dirs_for(ws_root);
            for d in session_dirs {
                if let Ok(canon) = std::fs::canonicalize(Path::new(&d))
                    && canon.is_dir()
                {
                    extra_dirs.push(canon);
                }
            }
            match fs_io::read_local_image_with_allowlist(
                Path::new(path_str),
                doc_path,
                ws_root,
                &extra_dirs,
            ) {
                Ok(result) => HandleOutcome {
                    response: Some(RpcResponse::ok(id, json!(result))),
                    should_exit: false,
                },
                Err(msg) => HandleOutcome {
                    response: Some(RpcResponse::err(id, -32000, msg)),
                    should_exit: false,
                },
            }
        }
        "check_remote_image" => {
            let Some(url_str) = req.params.get("url").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `url`",
                    )),
                    should_exit: false,
                };
            };
            let session_origins: Vec<String> = req
                .params
                .get("sessionAllowedOrigins")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();
            let session_private: Vec<String> = req
                .params
                .get("sessionAllowPrivateOrigins")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();
            let list = image_policy::load_allowlist();
            let res = image_policy::check_remote_image_with(
                &list,
                url_str,
                &session_origins,
                &session_private,
            );
            HandleOutcome {
                response: Some(RpcResponse::ok(id, json!(res))),
                should_exit: false,
            }
        }
        "allow_remote_image" => {
            let Some(url_str) = req.params.get("url").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `url`",
                    )),
                    should_exit: false,
                };
            };
            let include_subdomains = req
                .params
                .get("includeSubdomains")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let allow_private = req
                .params
                .get("allowPrivate")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            match image_policy::allow_remote_image_in(
                &image_policy::allowlist_file_path(),
                url_str,
                include_subdomains,
                allow_private,
            ) {
                Ok(list) => HandleOutcome {
                    response: Some(RpcResponse::ok(
                        id,
                        json!({
                            "path": image_policy::allowlist_file_path().to_string_lossy(),
                            "allowlist": list,
                        }),
                    )),
                    should_exit: false,
                },
                Err(msg) => HandleOutcome {
                    response: Some(RpcResponse::err(id, -32000, msg)),
                    should_exit: false,
                },
            }
        }
        "allow_local_image_dir" => {
            let Some(dir_str) = req.params.get("dirPath").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `dirPath`",
                    )),
                    should_exit: false,
                };
            };
            let ws_root = req
                .params
                .get("workspaceRoot")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(Path::new);
            match image_policy::allow_local_image_dir_in(
                &image_policy::allowlist_file_path(),
                Path::new(dir_str),
                ws_root,
            ) {
                Ok(list) => HandleOutcome {
                    response: Some(RpcResponse::ok(
                        id,
                        json!({
                            "path": image_policy::allowlist_file_path().to_string_lossy(),
                            "allowlist": list,
                        }),
                    )),
                    should_exit: false,
                },
                Err(msg) => HandleOutcome {
                    response: Some(RpcResponse::err(id, -32000, msg)),
                    should_exit: false,
                },
            }
        }
        "get_image_allowlist" => {
            let path = image_policy::allowlist_file_path();
            let _ = image_policy::ensure_allowlist_file(&path);
            let list = image_policy::load_allowlist_from(&path);
            HandleOutcome {
                response: Some(RpcResponse::ok(
                    id,
                    json!({
                        "path": path.to_string_lossy(),
                        "allowlist": list,
                    }),
                )),
                should_exit: false,
            }
        }
        "render_markdown" => {
            let Some(text) = req.params.get("markdown").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `markdown`",
                    )),
                    should_exit: false,
                };
            };
            let t0 = Instant::now();
            let html = markdown::render_markdown(text);
            let convert_ms = t0.elapsed().as_secs_f64() * 1000.0;
            HandleOutcome {
                response: Some(RpcResponse::ok(
                    id,
                    json!({
                        "html": html,
                        "convertMs": convert_ms,
                    }),
                )),
                should_exit: false,
            }
        }
        "render_html" => {
            let Some(source) = req.params.get("source").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `source`",
                    )),
                    should_exit: false,
                };
            };
            let t0 = Instant::now();
            let html = html::render_html_document(source);
            let convert_ms = t0.elapsed().as_secs_f64() * 1000.0;
            HandleOutcome {
                response: Some(RpcResponse::ok(
                    id,
                    json!({
                        "html": html,
                        "convertMs": convert_ms,
                    }),
                )),
                should_exit: false,
            }
        }
        "list_dir" => {
            let Some(path_str) = req.params.get("path").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `path`",
                    )),
                    should_exit: false,
                };
            };
            match search::list_dir(Path::new(path_str)) {
                Ok(entries) => HandleOutcome {
                    response: Some(RpcResponse::ok(id, json!({ "entries": entries }))),
                    should_exit: false,
                },
                Err(e) => HandleOutcome {
                    response: Some(RpcResponse::err(id, -32000, format!("List dir error: {e}"))),
                    should_exit: false,
                },
            }
        }
        "search_index" => {
            let Some(root_str) = req.params.get("root").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `root`",
                    )),
                    should_exit: false,
                };
            };
            match search_state.build_index(Path::new(root_str)) {
                Ok(stats) => HandleOutcome {
                    response: Some(RpcResponse::ok(id, json!(stats))),
                    should_exit: false,
                },
                Err(e) => HandleOutcome {
                    response: Some(RpcResponse::err(id, -32000, format!("Index error: {e}"))),
                    should_exit: false,
                },
            }
        }
        "search_fuzzy" => {
            let Some(query) = req.params.get("query").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `query`",
                    )),
                    should_exit: false,
                };
            };
            let limit = req
                .params
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(50) as usize;
            let (hits, query_ms) = search_state.fuzzy_query(query, limit);
            HandleOutcome {
                response: Some(RpcResponse::ok(
                    id,
                    json!({
                        "hits": hits,
                        "queryMs": query_ms,
                    }),
                )),
                should_exit: false,
            }
        }
        "search_text" => {
            let Some(root_str) = req.params.get("root").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `root`",
                    )),
                    should_exit: false,
                };
            };
            let Some(query) = req.params.get("query").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `query`",
                    )),
                    should_exit: false,
                };
            };
            let max_results = req
                .params
                .get("maxResults")
                .and_then(Value::as_u64)
                .unwrap_or(200) as usize;

            let req_id_for_notif = id.clone();
            let result = search_state.search_text(
                Path::new(root_str),
                query,
                max_results,
                |m: TextMatch| {
                    emit_notification(RpcNotification {
                        jsonrpc: "2.0",
                        method: "search_text_match",
                        params: json!({
                            "requestId": req_id_for_notif,
                            "path": m.path,
                            "line": m.line,
                            "text": m.text,
                        }),
                    })
                },
            );
            match result {
                Ok(summary) => HandleOutcome {
                    response: Some(RpcResponse::ok(id, json!(summary))),
                    should_exit: false,
                },
                Err(e) => HandleOutcome {
                    response: Some(RpcResponse::err(id, -32000, format!("Search error: {e}"))),
                    should_exit: false,
                },
            }
        }
        "shutdown" => HandleOutcome {
            response: Some(RpcResponse::ok(id, Value::Null)),
            should_exit: true,
        },
        "check_file_changes" => {
            let files: Vec<fs_io::WatchedFileInput> = req
                .params
                .get("files")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();
            let ws_root = req
                .params
                .get("workspaceRoot")
                .and_then(Value::as_str)
                .map(Path::new);
            let events = fs_io::check_file_changes(&files, ws_root);
            HandleOutcome {
                response: Some(RpcResponse::ok(id, json!({ "events": events }))),
                should_exit: false,
            }
        }
        "write_recovery_buffer" => {
            let Some(doc_id) = req.params.get("docId").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `docId`",
                    )),
                    should_exit: false,
                };
            };
            let Some(content) = req.params.get("content").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `content`",
                    )),
                    should_exit: false,
                };
            };
            let path = req.params.get("path").and_then(Value::as_str);
            let disk_mtime_ms = req.params.get("diskMtimeMs").and_then(Value::as_u64);
            let disk_bytes = req.params.get("diskBytes").and_then(Value::as_u64);
            let disk_inode = req.params.get("diskInode").and_then(Value::as_u64);
            match fs_io::write_recovery_buffer(
                doc_id,
                path,
                content,
                disk_mtime_ms,
                disk_bytes,
                disk_inode,
            ) {
                Ok(recovery_path) => HandleOutcome {
                    response: Some(RpcResponse::ok(id, json!({ "path": recovery_path }))),
                    should_exit: false,
                },
                Err(msg) => HandleOutcome {
                    response: Some(RpcResponse::err(id, -32000, msg)),
                    should_exit: false,
                },
            }
        }
        "list_recovery_buffers" => {
            let entries = fs_io::list_recovery_buffers();
            HandleOutcome {
                response: Some(RpcResponse::ok(id, json!({ "entries": entries }))),
                should_exit: false,
            }
        }
        "load_session" => match session::load_session() {
            Ok(data) => HandleOutcome {
                response: Some(RpcResponse::ok(id, json!({ "session": data }))),
                should_exit: false,
            },
            Err(msg) => HandleOutcome {
                response: Some(RpcResponse::err(id, -32000, msg)),
                should_exit: false,
            },
        },
        "save_session" => {
            let Some(raw_session) = req.params.get("session").cloned() else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing object field `session`",
                    )),
                    should_exit: false,
                };
            };
            let parsed: session::SessionData = match serde_json::from_value(raw_session) {
                Ok(d) => d,
                Err(e) => {
                    return HandleOutcome {
                        response: Some(RpcResponse::err(
                            id,
                            -32602,
                            format!("Invalid session payload: {e}"),
                        )),
                        should_exit: false,
                    };
                }
            };
            match session::save_session(&parsed) {
                Ok(p) => HandleOutcome {
                    response: Some(RpcResponse::ok(id, json!({ "path": p }))),
                    should_exit: false,
                },
                Err(msg) => HandleOutcome {
                    response: Some(RpcResponse::err(id, -32000, msg)),
                    should_exit: false,
                },
            }
        }
        "remove_recovery_buffer" => {
            let Some(doc_id) = req.params.get("docId").and_then(Value::as_str) else {
                return HandleOutcome {
                    response: Some(RpcResponse::err(
                        id,
                        -32602,
                        "Invalid params: missing string field `docId`",
                    )),
                    should_exit: false,
                };
            };
            match fs_io::remove_recovery_buffer(doc_id) {
                Ok(()) => HandleOutcome {
                    response: Some(RpcResponse::ok(id, json!({ "removed": true }))),
                    should_exit: false,
                },
                Err(msg) => HandleOutcome {
                    response: Some(RpcResponse::err(id, -32000, msg)),
                    should_exit: false,
                },
            }
        }
        "ensure_default_config" => match settings::ensure_default_config() {
            Ok(paths) => HandleOutcome {
                response: Some(RpcResponse::ok(
                    id,
                    json!({
                        "configDir": settings::config_dir().to_string_lossy(),
                        "paths": paths,
                    }),
                )),
                should_exit: false,
            },
            Err(msg) => HandleOutcome {
                response: Some(RpcResponse::err(id, -32000, msg)),
                should_exit: false,
            },
        },
        "load_settings" => {
            let ws_root = req
                .params
                .get("workspaceRoot")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(Path::new);
            let active_file = req
                .params
                .get("activeFilePath")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(Path::new);
            let result = settings::load_settings(ws_root, active_file);
            HandleOutcome {
                response: Some(RpcResponse::ok(id, json!(result))),
                should_exit: false,
            }
        }
        "check_settings_changes" => {
            let ws_root = req
                .params
                .get("workspaceRoot")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(Path::new);
            let active_file = req
                .params
                .get("activeFilePath")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(Path::new);
            let prev = req
                .params
                .get("previousFingerprint")
                .and_then(Value::as_str)
                .unwrap_or("");
            let dir = settings::config_dir();
            let fingerprint = settings::compute_watch_fingerprint(&dir, ws_root, active_file);
            let changed = !prev.is_empty() && fingerprint != prev;
            HandleOutcome {
                response: Some(RpcResponse::ok(
                    id,
                    json!({
                        "changed": changed,
                        "fingerprint": fingerprint,
                    }),
                )),
                should_exit: false,
            }
        }
        other => HandleOutcome {
            response: Some(RpcResponse::err(
                id,
                -32601,
                format!("Method not found: {other}"),
            )),
            should_exit: false,
        },
    }
}
