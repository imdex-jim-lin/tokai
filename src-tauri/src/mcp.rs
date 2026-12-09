//! `tokai --mcp`: a Model Context Protocol server on stdin/stdout, ported from
//! Token Furnace (`src/mcp.ts`). One read-only tool, `banked_resets`, lets an
//! agent ask for the limit resets the Claude Code and Codex sign-ins on this
//! machine still hold. It reads them with the panel's own collectors and
//! never redeems one. One JSON-RPC message per line; logs go to stderr.

use std::io::{self, BufRead, Write};

use serde_json::{json, Value};

/// The protocol revisions this server speaks, newest first. A client's own is echoed back.
const PROTOCOL: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const TOOL: &str = "banked_resets";
const SOURCES: [&str; 2] = ["claude", "codex"];

/// Serve until stdin closes.
pub(crate) fn serve() {
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(message) => answer(&message, banked_resets),
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
        };
        if let Some(reply) = reply {
            if writeln!(out, "{reply}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
}

/// One message in, one reply out. A notification gets none; a bad request gets the JSON-RPC error.
fn answer(message: &Value, tool: impl FnOnce() -> Value) -> Option<Value> {
    let Some(request) = message.as_object() else {
        return Some(error(&Value::Null, -32600, "Invalid request."));
    };
    let method = request.get("method").and_then(Value::as_str)?;
    let id = request.get("id")?;
    if request.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
        || !(id.is_string() || id.is_number())
    {
        return Some(error(&Value::Null, -32600, "Invalid request."));
    }
    let params = request.get("params");
    let result = |value: Value| json!({"jsonrpc": "2.0", "id": id, "result": value});
    Some(match method {
        "initialize" => {
            let asked = params
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str);
            result(json!({
                "protocolVersion": asked.filter(|v| PROTOCOL.contains(v)).unwrap_or(PROTOCOL[0]),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "tokai", "version": env!("CARGO_PKG_VERSION")},
            }))
        }
        "ping" => result(json!({})),
        "tools/list" => result(json!({"tools": [{
            "name": TOOL,
            "title": "Banked resets",
            "description": "Limit resets the Claude Code and Codex sign-ins on this machine still hold: how many, and when each one expires (unix seconds). Read-only.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "openWorldHint": true},
        }]})),
        "tools/call" => {
            if params.and_then(|p| p.get("name")).and_then(Value::as_str) != Some(TOOL) {
                return Some(error(id, -32602, "Unknown tool."));
            }
            let args = params.and_then(|p| p.get("arguments"));
            if args.is_some_and(|a| a.as_object().is_none_or(|o| !o.is_empty())) {
                return Some(error(id, -32602, "This tool takes no arguments."));
            }
            let answer = tool();
            let text = serde_json::to_string_pretty(&answer).unwrap_or_default();
            result(json!({
                "content": [{"type": "text", "text": text}],
                "structuredContent": answer,
                "isError": false,
            }))
        }
        _ => error(id, -32601, &format!("Unknown method: {method}")),
    })
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// Each tool's reset grants, read the way the panel reads them.
fn banked_resets() -> Value {
    let snapshot = crate::providers::collect_sources(&SOURCES);
    let tools: Vec<Value> = snapshot
        .providers
        .iter()
        .filter(|p| SOURCES.contains(&p.source.as_str()))
        .map(|p| {
            json!({
                "tool": p.name,
                "status": p.status,
                "note": p.note,
                "available": p.resets.iter().map(|g| g.count).sum::<u32>(),
                "nextExpiresAt": p.resets.iter().map(|g| g.expires_at).min(),
                "grants": p.resets,
            })
        })
        .collect();
    json!({ "tools": tools })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(message: &Value) -> Option<Value> {
        answer(message, || json!({"tools": []}))
    }

    #[test]
    fn initialize_lists_and_calls_the_one_tool() {
        let init = ask(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-03-26"}}))
        .unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(init["result"]["serverInfo"]["name"], "tokai");
        let newest = ask(&json!({"jsonrpc": "2.0", "id": 2, "method": "initialize",
            "params": {"protocolVersion": "1999-01-01"}}))
        .unwrap();
        assert_eq!(newest["result"]["protocolVersion"], PROTOCOL[0]);

        let list = ask(&json!({"jsonrpc": "2.0", "id": "l", "method": "tools/list"})).unwrap();
        assert_eq!(list["id"], "l");
        assert_eq!(list["result"]["tools"][0]["name"], TOOL);

        let call = ask(&json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {"name": TOOL, "arguments": {}}}))
        .unwrap();
        assert_eq!(call["result"]["structuredContent"], json!({"tools": []}));
        assert_eq!(call["result"]["isError"], false);
    }

    #[test]
    fn bad_requests_get_json_rpc_errors_and_notifications_get_nothing() {
        let code = |reply: Option<Value>| reply.unwrap()["error"]["code"].as_i64();
        // A notification (no id) and a client's response (no method) get no reply.
        assert_eq!(
            ask(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})),
            None
        );
        assert_eq!(ask(&json!({"jsonrpc": "2.0", "id": 9, "result": {}})), None);
        assert_eq!(
            code(ask(&json!({"jsonrpc": "2.0", "id": 1, "method": "nope"}))),
            Some(-32601)
        );
        assert_eq!(
            code(ask(&json!({"jsonrpc": "1.0", "id": 1, "method": "ping"}))),
            Some(-32600)
        );
        assert_eq!(
            code(ask(&json!({"jsonrpc": "2.0", "id": [1], "method": "ping"}))),
            Some(-32600)
        );
        assert_eq!(code(ask(&json!([1, 2]))), Some(-32600));
        assert_eq!(
            code(ask(
                &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": "redeem"}})
            )),
            Some(-32602)
        );
        assert_eq!(
            code(ask(
                &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": TOOL, "arguments": {"all": true}}})
            )),
            Some(-32602)
        );
    }
}
