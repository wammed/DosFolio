//! Core logic and NDJSON-RPC message handling for DosFolio.

pub mod markdown;

use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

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
        "shutdown" => HandleOutcome {
            response: Some(RpcResponse::ok(id, Value::Null)),
            should_exit: true,
        },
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
