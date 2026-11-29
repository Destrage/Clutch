//! `clutch --mcp-stdio`: an MCP server over stdin/stdout for assistants that can only start a
//! program. It relays each JSON-RPC message to the running Clutch's endpoint
//! (`http://127.0.0.1:<port>/mcp`) and writes the answer back, one message per line.

use crate::settings::{Paths, Settings};
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

const NOT_RUNNING: &str = "Clutch isn't running, or AI assistants are off. Open Clutch and turn \
     on Settings → Remote control → AI assistants.";

/// Runs the bridge until stdin closes. Returns the process exit code.
pub fn run() -> i32 {
    let settings = Settings::load(&Paths::new().settings());
    let mcp = &settings.mcp;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, mcp.port));
    if !mcp.enabled
        || mcp.token.is_empty()
        || TcpStream::connect_timeout(&addr, Duration::from_secs(2)).is_err()
    {
        eprintln!("{NOT_RUNNING}");
        return 1;
    }
    let url = format!("http://127.0.0.1:{}/mcp", mcp.port);
    let auth = format!("Bearer {}", mcp.token);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into();
    let mut session: Option<String> = None;
    let mut version: Option<String> = None;
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let message: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        let id = message.get("id").cloned();
        let is_request = message.get("method").is_some() && id.is_some();
        let mut request = agent
            .post(&url)
            .header("Authorization", &auth)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        if let Some(s) = &session {
            request = request.header("Mcp-Session-Id", s);
        }
        if let Some(v) = &version {
            request = request.header("MCP-Protocol-Version", v);
        }
        let reply = match request.send(line.as_str()) {
            Ok(mut resp) => {
                if let Some(s) = resp
                    .headers()
                    .get("mcp-session-id")
                    .and_then(|v| v.to_str().ok())
                {
                    session = Some(s.to_owned());
                }
                let status = resp.status().as_u16();
                let body = resp.body_mut().read_to_string().unwrap_or_default();
                match status {
                    202 => None,
                    // Clutch restarted: the session is gone. The assistant reconnects.
                    404 => Some(error(id, "Clutch restarted. Reconnect to continue.")),
                    401 => Some(error(
                        id,
                        "Clutch's token changed. Copy the connection again from Settings.",
                    )),
                    _ => {
                        let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                        if let Some(p) =
                            v.pointer("/result/protocolVersion").and_then(Value::as_str)
                        {
                            version = Some(p.to_owned());
                        }
                        (!v.is_null()).then_some(v)
                    }
                }
            }
            Err(_) => Some(error(id, NOT_RUNNING)),
        };
        if let Some(reply) = reply
            && is_request
            && writeln!(stdout, "{reply}")
                .and_then(|_| stdout.flush())
                .is_err()
        {
            break;
        }
    }
    if let Some(s) = session {
        let _ = agent
            .delete(&url)
            .header("Authorization", &auth)
            .header("Mcp-Session-Id", &s)
            .call();
    }
    0
}

fn error(id: Option<Value>, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id.unwrap_or(Value::Null),
        "error": { "code": -32000, "message": message },
    })
}
