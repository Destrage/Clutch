//! The MCP Streamable HTTP endpoint (`POST /mcp`), on 127.0.0.1 only, behind a bearer token.
//!
//! Each connection has its own thread (assistants open one or two). JSON-RPC requests that
//! only need static data (`initialize`, `tools/list`, `ping`) are answered here; tool calls are
//! queued for the app thread ([`super::Mcp::tick`]) and their result awaited. Server-sent
//! events aren't needed: every request gets one JSON response, so `GET` answers 405.

use super::tools;
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Protocol revisions Clutch speaks, newest first.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 1024 * 1024;
const MAX_CONNECTIONS: usize = 16;
/// How long a tool call may wait for the app thread.
const CALL_TIMEOUT: Duration = Duration::from_secs(20);
/// An assistant that hasn't sent anything for this long no longer counts as connected.
pub const SESSION_IDLE: Duration = Duration::from_secs(120);

const INSTRUCTIONS: &str = "Clutch is a streaming, recording and clipping studio. A setup holds \
    scenes for one kind of stream (often one per game); a canvas is one output picture (16:9, \
    9:16); scenes are layouts on a canvas and sources are what they show and play. Use the \
    list_* tools to learn names before changing anything, and refer to things by name. Going \
    live, ending a stream and stopping a recording only work if the user allowed it in Clutch.";

/// A tool call waiting for the app thread.
pub struct Call {
    /// The assistant's name from `initialize` (for the log).
    pub client: String,
    pub tool: String,
    pub arguments: Value,
    pub reply: Sender<Result<Value, String>>,
}

struct Session {
    client: String,
    last_seen: Instant,
}

struct Shared {
    token: String,
    port: u16,
    sessions: Mutex<HashMap<String, Session>>,
    calls: Sender<Call>,
    stop: AtomicBool,
    connections: AtomicUsize,
}

pub struct Server {
    shared: Arc<Shared>,
    calls: Receiver<Call>,
    accept: Option<JoinHandle<()>>,
}

impl Server {
    /// Listens on 127.0.0.1:`port` (0 = any free port).
    pub fn start(port: u16, token: String) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let (tx, rx) = unbounded();
        let shared = Arc::new(Shared {
            token,
            port,
            sessions: Mutex::new(HashMap::new()),
            calls: tx,
            stop: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
        });
        let accept = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("mcp-accept".into())
                .spawn(move || accept_loop(&listener, &shared))?
        };
        tracing::info!(port, "AI assistant (MCP) server listening on 127.0.0.1");
        Ok(Self {
            shared,
            calls: rx,
            accept: Some(accept),
        })
    }

    pub fn port(&self) -> u16 {
        self.shared.port
    }

    /// Tool calls waiting for an answer.
    pub fn pending(&self) -> impl Iterator<Item = Call> + '_ {
        self.calls.try_iter()
    }

    /// Names of assistants that talked to Clutch recently.
    pub fn clients(&self) -> Vec<String> {
        let mut sessions = self
            .shared
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        sessions.retain(|_, s| s.last_seen.elapsed() < SESSION_IDLE * 10);
        let mut names: Vec<String> = sessions
            .values()
            .filter(|s| s.last_seen.elapsed() < SESSION_IDLE)
            .map(|s| s.client.clone())
            .collect();
        names.sort();
        names.dedup();
        names
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.accept.take() {
            let _ = t.join();
        }
    }
}

fn accept_loop(listener: &TcpListener, shared: &Arc<Shared>) {
    while !shared.stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                if shared.connections.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
                    continue;
                }
                let _ = stream.set_nonblocking(false);
                let shared = shared.clone();
                shared.connections.fetch_add(1, Ordering::Relaxed);
                let spawned = std::thread::Builder::new()
                    .name("mcp-connection".into())
                    .spawn({
                        let shared = shared.clone();
                        move || {
                            if let Err(e) = serve(stream, &shared) {
                                tracing::debug!(error = %e, "MCP connection ended");
                            }
                            shared.connections.fetch_sub(1, Ordering::Relaxed);
                        }
                    });
                if spawned.is_err() {
                    shared.connections.fetch_sub(1, Ordering::Relaxed);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                tracing::warn!(error = %e, "MCP accept failed");
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

pub struct Request {
    pub method: String,
    pub path: String,
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub struct Response {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl Response {
    fn empty(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    fn text(status: u16, text: &str) -> Self {
        Self {
            status,
            headers: vec![("Content-Type", "text/plain; charset=utf-8".into())],
            body: text.as_bytes().to_vec(),
        }
    }

    fn json(status: u16, value: &Value) -> Self {
        Self {
            status,
            headers: vec![("Content-Type", "application/json".into())],
            body: serde_json::to_vec(value).unwrap_or_default(),
        }
    }
}

fn serve(stream: TcpStream, shared: &Shared) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(120)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;
    while let Some(request) = read_request(&mut reader)? {
        let close = request
            .header("Connection")
            .is_some_and(|c| c.eq_ignore_ascii_case("close"));
        let response = handle(&request, shared);
        write_response(&mut writer, &response, close)?;
        if close || shared.stop.load(Ordering::Relaxed) {
            break;
        }
    }
    Ok(())
}

/// Reads one HTTP/1.1 request (`None` when the client closed the connection).
pub fn read_request(reader: &mut impl BufRead) -> io::Result<Option<Request>> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_owned());
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut size = line.len();
    let mut parts = line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| bad("empty request line"))?
        .to_owned();
    let path = parts.next().ok_or_else(|| bad("no path"))?.to_owned();
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 {
            return Err(bad("connection closed in the headers"));
        }
        size += h.len();
        if size > MAX_HEAD {
            return Err(bad("headers too large"));
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    let mut request = Request {
        method,
        path,
        headers,
        body: Vec::new(),
    };
    if request
        .header("Transfer-Encoding")
        .is_some_and(|t| t.eq_ignore_ascii_case("chunked"))
    {
        return Err(bad("chunked bodies aren't supported"));
    }
    let length: usize = request
        .header("Content-Length")
        .map(|l| l.parse().map_err(|_| bad("bad Content-Length")))
        .transpose()?
        .unwrap_or(0);
    if length > MAX_BODY {
        return Err(bad("body too large"));
    }
    request.body.resize(length, 0);
    reader.read_exact(&mut request.body)?;
    Ok(Some(request))
}

fn write_response(w: &mut impl Write, r: &Response, close: bool) -> io::Result<()> {
    let reason = match r.status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    let mut head = format!(
        "HTTP/1.1 {} {reason}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n",
        r.status,
        r.body.len()
    );
    for (k, v) in &r.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    if close {
        head.push_str("Connection: close\r\n");
    }
    head.push_str("\r\n");
    w.write_all(head.as_bytes())?;
    w.write_all(&r.body)?;
    w.flush()
}

/// Constant-time comparison, so the token can't be guessed byte by byte from timings.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn local_host(host: &str, port: u16) -> bool {
    ["127.0.0.1", "localhost", "[::1]"]
        .iter()
        .any(|h| host.eq_ignore_ascii_case(h) || host.eq_ignore_ascii_case(&format!("{h}:{port}")))
}

fn local_origin(origin: &str) -> bool {
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    rest.is_some_and(|r| {
        let host = r.split(':').next().unwrap_or("");
        host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || r.starts_with("[::1]")
    })
}

/// A random session id (128 bits, hex).
fn session_id() -> String {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // No OS randomness: still unique per process, and the token guards access anyway.
        let n = Instant::now().elapsed().as_nanos() ^ u128::from(std::process::id());
        bytes = n.to_le_bytes();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn handle(r: &Request, shared: &Shared) -> Response {
    // DNS rebinding: a web page must not reach this through a name that points at us.
    if !r.header("Host").is_some_and(|h| local_host(h, shared.port)) {
        return Response::text(403, "Only local connections are accepted");
    }
    if let Some(origin) = r.header("Origin")
        && !local_origin(origin)
    {
        return Response::text(403, "Requests from web pages are not accepted");
    }
    if r.path.split('?').next() != Some("/mcp") {
        return Response::text(404, "Clutch's AI assistant endpoint is /mcp");
    }
    let token = r
        .header("Authorization")
        .and_then(|a| {
            a.strip_prefix("Bearer ")
                .or_else(|| a.strip_prefix("bearer "))
        })
        .map(str::trim);
    if !token.is_some_and(|t| same(t.as_bytes(), shared.token.as_bytes())) {
        let mut resp = Response::text(
            401,
            "Missing or wrong token. Copy the connection from Clutch: Settings → Remote control → AI assistants.",
        );
        resp.headers.push(("WWW-Authenticate", "Bearer".into()));
        return resp;
    }
    match r.method.as_str() {
        "POST" => post(r, shared),
        "DELETE" => {
            if let Some(id) = r.header("Mcp-Session-Id") {
                shared
                    .sessions
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(id);
            }
            Response::empty(204)
        }
        _ => {
            let mut resp = Response::empty(405);
            resp.headers.push(("Allow", "POST, DELETE".into()));
            resp
        }
    }
}

fn post(r: &Request, shared: &Shared) -> Response {
    let message: Value = match serde_json::from_slice(&r.body) {
        Ok(v) => v,
        Err(e) => {
            return Response::json(
                400,
                &rpc_error(Value::Null, -32700, &format!("parse error: {e}")),
            );
        }
    };
    if message.is_array() {
        return Response::json(
            400,
            &rpc_error(Value::Null, -32600, "batched messages aren't supported"),
        );
    }
    let method = message.get("method").and_then(Value::as_str);
    let id = message.get("id").cloned();
    let (Some(method), Some(id)) = (method, id) else {
        // A notification or a response to us: nothing to answer.
        return Response::empty(202);
    };
    let params = message.get("params").cloned().unwrap_or(Value::Null);

    if method == "initialize" {
        let asked = params.get("protocolVersion").and_then(Value::as_str);
        let version = asked
            .filter(|v| PROTOCOL_VERSIONS.contains(v))
            .unwrap_or(PROTOCOL_VERSIONS[0]);
        let info = params.get("clientInfo");
        let client = info
            .and_then(|c| c.get("title").or_else(|| c.get("name")))
            .and_then(Value::as_str)
            .unwrap_or("AI assistant")
            .chars()
            .take(60)
            .collect::<String>();
        let session = session_id();
        tracing::info!(client = %client, protocol = version, "AI assistant connected");
        shared
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                session.clone(),
                Session {
                    client,
                    last_seen: Instant::now(),
                },
            );
        let mut resp = Response::json(
            200,
            &rpc_result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": {
                        "name": "clutch",
                        "title": "Clutch",
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                    "instructions": INSTRUCTIONS,
                }),
            ),
        );
        resp.headers.push(("Mcp-Session-Id", session));
        return resp;
    }

    if let Some(v) = r.header("MCP-Protocol-Version")
        && !PROTOCOL_VERSIONS.contains(&v)
    {
        return Response::json(
            400,
            &rpc_error(id, -32600, &format!("unsupported protocol version {v}")),
        );
    }
    let Some(session) = r.header("Mcp-Session-Id") else {
        return Response::json(
            400,
            &rpc_error(id, -32600, "missing Mcp-Session-Id: send initialize first"),
        );
    };
    let client = {
        let mut sessions = shared.sessions.lock().unwrap_or_else(|e| e.into_inner());
        match sessions.get_mut(session) {
            Some(s) => {
                s.last_seen = Instant::now();
                s.client.clone()
            }
            // Clutch restarted since: the client starts a new session.
            None => return Response::json(404, &rpc_error(id, -32001, "session not found")),
        }
    };

    let result = match method {
        "ping" => rpc_result(id, json!({})),
        "tools/list" => rpc_result(id, json!({ "tools": tools::definitions() })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            if !tools::exists(name) {
                rpc_error(id, -32602, &format!("unknown tool: {name}"))
            } else {
                let (tx, rx) = bounded(1);
                let call = Call {
                    client,
                    tool: name.to_owned(),
                    arguments: params.get("arguments").cloned().unwrap_or(json!({})),
                    reply: tx,
                };
                let outcome = if shared.calls.send(call).is_err() {
                    Err("Clutch is closing".to_owned())
                } else {
                    rx.recv_timeout(CALL_TIMEOUT)
                        .unwrap_or_else(|_| Err("Clutch didn't answer in time".to_owned()))
                };
                rpc_result(id, tool_content(outcome))
            }
        }
        other => rpc_error(id, -32601, &format!("method not found: {other}")),
    };
    Response::json(200, &result)
}

/// A tool's answer as MCP content: its JSON as text, with a JPEG in `_image` (base64) sent as
/// an image beside it.
fn tool_content(outcome: Result<Value, String>) -> Value {
    match outcome {
        Ok(mut v) => {
            let image = v
                .as_object_mut()
                .and_then(|o| o.remove("_image"))
                .and_then(|i| i.as_str().map(str::to_owned));
            let text = serde_json::to_string_pretty(&v).unwrap_or_default();
            let mut content = Vec::new();
            if let Some(data) = image {
                content.push(json!({ "type": "image", "data": data, "mimeType": "image/jpeg" }));
            }
            content.push(json!({ "type": "text", "text": text }));
            json!({ "content": content, "isError": false })
        }
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_sent_as_an_image() {
        let out = tool_content(Ok(json!({ "_image": "QUJD", "canvas": "Main" })));
        assert_eq!(out["content"][0]["type"], "image");
        assert_eq!(out["content"][0]["data"], "QUJD");
        assert_eq!(out["content"][0]["mimeType"], "image/jpeg");
        assert!(!out["content"][1]["text"].as_str().unwrap().contains("QUJD"));
        let err = tool_content(Err("no".into()));
        assert_eq!(err["isError"], true);
    }

    #[test]
    fn hosts_and_origins() {
        assert!(local_host("127.0.0.1:4477", 4477));
        assert!(local_host("localhost:4477", 4477));
        assert!(local_host("localhost", 4477));
        assert!(!local_host("evil.example:4477", 4477));
        assert!(!local_host("127.0.0.1:80", 4477));
        assert!(local_origin("http://localhost:3000"));
        assert!(local_origin("http://127.0.0.1"));
        assert!(!local_origin("https://evil.example"));
        assert!(!local_origin("http://localhost.evil.example"));
    }

    #[test]
    fn token_compare() {
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd"));
        assert!(!same(b"abc", b"abcd"));
    }

    #[test]
    fn parses_a_request() {
        let raw = b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:1\r\nContent-Length: 2\r\n\r\n{}";
        let r = read_request(&mut &raw[..]).unwrap().unwrap();
        assert_eq!(r.method, "POST");
        assert_eq!(r.path, "/mcp");
        assert_eq!(r.header("content-length"), Some("2"));
        assert_eq!(r.body, b"{}");
        assert!(read_request(&mut &b""[..]).unwrap().is_none());
    }
}
