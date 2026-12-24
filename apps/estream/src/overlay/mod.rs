//! The overlay server: Clutch's own overlay pages (Alerts, Chat overlay, soundboard effects) for
//! browser sources, on the loopback address only. Every request needs the install's token; user
//! files are served by id, never by path. Pages get their settings and live events over a
//! WebSocket.
//!
//! Routes (all with `?t=<token>`): `/alerts`, `/chat` and `/soundboard` (the pages),
//! `/asset/<id>` (a registered file), `/templates/<path>` (the shipped templates' files, no token), `/ws?source=<id>` (JSON messages: `config` on connect and
//! when it changes, then `alert`s, the kept chat lines and new ones, or soundboard effects).

pub mod alerts;
pub mod audio;
pub mod chat;
pub mod live;
pub mod soundboard;

use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

const ALERTS_PAGE: &str = include_str!("alerts.html");
const CHAT_PAGE: &str = include_str!("chat.html");
const SOUNDBOARD_PAGE: &str = include_str!("soundboard.html");
/// Clients are pinged this often so dead ones are noticed.
const PING_EVERY: Duration = Duration::from_secs(15);
/// Messages kept per source for pages that connect later.
const BACKLOG: usize = 60;

/// The running server's base address (`http://127.0.0.1:<port>`) and token, for page URLs.
static BASE: RwLock<Option<(String, String)>> = RwLock::new(None);

/// The address of an overlay page for `source` (empty when the server isn't running).
pub fn page_url(page: &str, source: &str) -> String {
    match BASE.read().ok().and_then(|b| b.clone()) {
        Some((base, token)) => format!("{base}/{page}?t={token}&source={source}"),
        None => String::new(),
    }
}

/// Local pages served by the server: the page file per source id. The page's folder is served
/// with it.
static PAGES: RwLock<Option<HashMap<String, PathBuf>>> = RwLock::new(None);

/// Serves the local page `file` of browser source `source` and returns its address
/// (`/p/<token>/<source>/<file name>`), or `None` when the server isn't running. The token is
/// in the path so the page's relative links carry it.
pub fn serve_page(file: &Path, source: &str) -> Option<String> {
    let (base, token) = BASE.read().ok()?.clone()?;
    let name = file.file_name()?.to_str()?;
    PAGES
        .write()
        .ok()?
        .get_or_insert_with(HashMap::new)
        .insert(source.to_owned(), file.to_path_buf());
    Some(format!("{base}/p/{token}/{source}/{}", encode_path(name)))
}

/// A page served with the page clock and fixed inputs, for overlays of shorts. It has its own
/// list of files, and stops being served when dropped.
pub struct Clocked {
    /// The page's id (also its browser page's).
    pub id: String,
    /// The address of the frame around the page.
    pub url: String,
}

struct ClockedFiles {
    page: PathBuf,
    /// The frame document around the page.
    frame: String,
    /// The page's inputs, as JSON.
    inputs: String,
    assets: HashMap<String, PathBuf>,
}

static CLOCKED: Mutex<Option<HashMap<String, ClockedFiles>>> = Mutex::new(None);
/// Where a clocked page's files (its logo) are, next to the page.
const CLOCKED_ASSETS: &str = "clutch-asset/";

/// Serves `file` with the page clock at `width`x`height`. `inputs` gives its input values,
/// with addresses for the files they name. `None` when the server isn't running.
pub fn serve_clocked(
    file: &Path,
    width: u32,
    height: u32,
    inputs: impl FnOnce(&dyn Fn(&Path) -> String) -> Value,
) -> Option<Clocked> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let (base, token) = BASE.read().ok()?.clone()?;
    let id = format!("short-overlay-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let root = format!("/p/{token}/{id}/");
    let assets = std::cell::RefCell::new(HashMap::new());
    let inputs = inputs(&|path| {
        let asset = asset_id(path);
        let url = format!("{root}{CLOCKED_ASSETS}{asset}");
        assets.borrow_mut().insert(asset, path.to_path_buf());
        url
    });
    let page = format!("{root}{}", encode_path(file.file_name()?.to_str()?));
    let files = ClockedFiles {
        page: file.to_path_buf(),
        frame: estream_capture::media::page_clock::frame_html(&page, width, height),
        // `<` can't close the script early.
        inputs: inputs.to_string().replace('<', "\\u003c"),
        assets: assets.into_inner(),
    };
    CLOCKED
        .lock()
        .ok()?
        .get_or_insert_with(HashMap::new)
        .insert(id.clone(), files);
    Some(Clocked {
        url: format!("{base}{root}"),
        id,
    })
}

impl Drop for Clocked {
    fn drop(&mut self) {
        if let Ok(mut c) = CLOCKED.lock()
            && let Some(c) = c.as_mut()
        {
            c.remove(&self.id);
        }
    }
}

/// What a clocked page's address holds.
enum ClockedReply {
    Html(String),
    File(PathBuf),
}

/// `rest` of clocked page `id`: its frame (empty), its page with the clock and inputs, one of
/// its assets, or another file of its folder. `None` when `id` isn't a clocked page.
fn clocked_reply(id: &str, rest: &str) -> Option<Option<ClockedReply>> {
    let clocked = CLOCKED.lock().ok()?;
    let files = clocked.as_ref()?.get(id)?;
    if rest.is_empty() {
        return Some(Some(ClockedReply::Html(files.frame.clone())));
    }
    if let Some(asset) = rest.strip_prefix(CLOCKED_ASSETS) {
        return Some(files.assets.get(asset).cloned().map(ClockedReply::File));
    }
    let Some(file) = page_file(&files.page, rest) else {
        return Some(None);
    };
    if files.page.canonicalize().ok().as_ref() != Some(&file) {
        return Some(Some(ClockedReply::File(file)));
    }
    let html = std::fs::read(&file).ok()?;
    let inputs = format!("<script>window.__clutchInputs={};</script>", files.inputs);
    // The clock goes first, so it's there before anything that could use the time.
    Some(Some(ClockedReply::Html(
        estream_capture::media::page_clock::with_clock(&String::from_utf8_lossy(&html), &inputs),
    )))
}

/// Percent-encodes a path segment (keeps letters, digits and `-._~`).
fn encode_path(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Undoes percent-encoding; `None` for broken escapes or text that isn't UTF-8.
fn decode_path(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The file `rest` asks for inside `page`'s folder, or `None` when it would leave the folder
/// (`..`, an absolute path, or a link that leads outside).
fn page_file(page: &Path, rest: &str) -> Option<PathBuf> {
    use std::path::Component;
    let root = page.parent()?.canonicalize().ok()?;
    let rest = decode_path(rest)?;
    let rest = rest.trim_start_matches('/');
    if rest.is_empty() {
        return Some(page.to_path_buf());
    }
    let rel = Path::new(rest);
    if rest.contains('\\') || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    let full = root.join(rel).canonicalize().ok()?;
    full.starts_with(&root).then_some(full)
}

/// Forgets the local pages of sources other than `keep`.
pub fn retain_pages(keep: &[String]) {
    if let Ok(mut p) = PAGES.write()
        && let Some(p) = p.as_mut()
    {
        p.retain(|s, _| keep.contains(s));
    }
}

/// The page script: `Clutch.on(...)` for fields and live state (see `clutch.js`).
const CLUTCH_JS: &str = include_str!("clutch.js");

/// A new random token.
pub fn new_token() -> String {
    estream_clips::integrations::gsi::new_token()
}

struct Client {
    source: String,
    tx: Sender<String>,
}

#[derive(Default)]
struct Shared {
    /// The page settings per source id.
    configs: Mutex<HashMap<String, Value>>,
    /// Registered files by id.
    assets: Mutex<HashMap<String, PathBuf>>,
    /// The latest messages per source, replayed to pages that connect (see `send_kept`).
    backlog: Mutex<HashMap<String, std::collections::VecDeque<String>>>,
    clients: Mutex<Vec<Client>>,
    /// The latest state messages (`variables`, `air`, `outputs`) by (source, type); source "" is
    /// every page. Pages get them as they connect.
    states: Mutex<HashMap<(String, String), String>>,
    /// Messages pages sent (`{ "type": "set", … }`), by source, for the app to handle.
    requests: Mutex<Vec<(String, Value)>>,
}

pub struct OverlayServer {
    port: u16,
    token: String,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
}

impl OverlayServer {
    /// Listens on `127.0.0.1:port`, or a free port when that one is taken.
    pub fn start(port: u16, token: &str) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .or_else(|_| TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let shared = Arc::new(Shared::default());
        let stop = Arc::new(AtomicBool::new(false));
        {
            let (shared, stop, token) = (shared.clone(), stop.clone(), token.to_owned());
            std::thread::Builder::new()
                .name("estream-overlay".into())
                .spawn(move || accept(&listener, &shared, &stop, &token))?;
        }
        if let Ok(mut b) = BASE.write() {
            *b = Some((format!("http://127.0.0.1:{port}"), token.to_owned()));
        }
        tracing::info!(port, "overlay server started");
        Ok(Self {
            port,
            token: token.to_owned(),
            shared,
            stop,
        })
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Registers a file and returns its address (stable per path).
    pub fn asset_url(&self, path: &Path) -> String {
        let id = asset_id(path);
        if let Ok(mut a) = self.shared.assets.lock() {
            a.insert(id.clone(), path.to_path_buf());
        }
        format!("/asset/{id}?t={}", self.token)
    }

    /// Sets the page settings for `source`, sending them to its open pages when they changed.
    pub fn set_config(&self, source: &str, config: Value) {
        let changed = self
            .shared
            .configs
            .lock()
            .map(|mut c| c.insert(source.to_owned(), config.clone()).as_ref() != Some(&config))
            .unwrap_or(false);
        if changed {
            let msg = serde_json::json!({ "type": "config", "config": config }).to_string();
            self.send(Some(source), &msg);
        }
    }

    /// Sets every stream variable by name, sending them to every page when they changed.
    pub fn set_variables(&self, variables: &Value) {
        self.set_state(None, "variables", variables);
    }

    /// What pages asked to change since the last call: (source id, message), oldest first.
    pub fn take_requests(&self) -> Vec<(String, Value)> {
        self.shared
            .requests
            .lock()
            .map(|mut r| std::mem::take(&mut *r))
            .unwrap_or_default()
    }

    /// Sets a state message (`{ "type": kind, kind: value }`) of `source`'s pages, or of every
    /// page, sending it when it changed. Pages that connect later get the latest one.
    pub fn set_state(&self, source: Option<&str>, kind: &str, value: &Value) {
        let msg = serde_json::json!({ "type": kind, kind: value }).to_string();
        let key = (source.unwrap_or_default().to_owned(), kind.to_owned());
        let changed = self.shared.states.lock().is_ok_and(|mut s| {
            let changed = s.get(&key) != Some(&msg);
            if changed {
                s.insert(key, msg.clone());
            }
            changed
        });
        if changed {
            self.send(source, &msg);
        }
    }

    /// Forgets the state messages of pages other than `keep` (shared ones stay).
    pub fn retain_states(&self, keep: &[String]) {
        if let Ok(mut s) = self.shared.states.lock() {
            s.retain(|(source, _), _| source.is_empty() || keep.contains(source));
        }
    }

    /// Forgets sources that are gone.
    pub fn retain_sources(&self, keep: &[String]) {
        if let Ok(mut c) = self.shared.configs.lock() {
            c.retain(|s, _| keep.contains(s));
        }
        if let Ok(mut b) = self.shared.backlog.lock() {
            b.retain(|s, _| keep.contains(s));
        }
    }

    /// Sends a message to the pages of `source` and keeps it (the last [`BACKLOG`]), so a page
    /// that connects later gets it too.
    pub fn send_kept(&self, source: &str, message: &str) {
        if let Ok(mut b) = self.shared.backlog.lock() {
            let kept = b.entry(source.to_owned()).or_default();
            kept.push_back(message.to_owned());
            while kept.len() > BACKLOG {
                kept.pop_front();
            }
        }
        self.send(Some(source), message);
    }

    /// Whether a page of `source` is connected.
    pub fn has_page(&self, source: &str) -> bool {
        self.shared
            .clients
            .lock()
            .is_ok_and(|c| c.iter().any(|c| c.source == source))
    }

    /// A handle that sends to pages from another thread.
    pub fn sender(&self) -> PageSender {
        PageSender(self.shared.clone())
    }

    /// Sends a message to the pages of `source`, or to every page.
    pub fn send(&self, source: Option<&str>, message: &str) {
        self.shared.send(source, message);
    }
}

/// Sends messages to pages (from any thread).
#[derive(Clone)]
pub struct PageSender(Arc<Shared>);

impl PageSender {
    pub fn send(&self, source: Option<&str>, message: &str) {
        self.0.send(source, message);
    }
}

impl Shared {
    fn send(&self, source: Option<&str>, message: &str) {
        if let Ok(mut clients) = self.clients.lock() {
            clients.retain(|c| {
                if source.is_some_and(|s| s != c.source) {
                    return true;
                }
                c.tx.send(message.to_owned()).is_ok()
            });
        }
    }
}

impl Drop for OverlayServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Ok(mut b) = BASE.write() {
            *b = None;
        }
    }
}

/// A file's id: a hash of its path (so the same file keeps its address).
fn asset_id(path: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>, stop: &AtomicBool, token: &str) {
    while !stop.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => {
                let (shared, token) = (shared.clone(), token.to_owned());
                let _ = std::thread::Builder::new()
                    .name("estream-overlay-conn".into())
                    .spawn(move || {
                        if let Err(e) = handle(stream, &shared, &token) {
                            tracing::debug!(error = %e, "overlay request failed");
                        }
                    });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                tracing::warn!(error = %e, "overlay server stopped accepting");
                return;
            }
        }
    }
}

/// A parsed request head.
struct Request {
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
}

fn read_request(stream: &TcpStream) -> std::io::Result<Request> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let target = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let query = query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    Ok(Request {
        path: path.to_owned(),
        query,
        headers,
    })
}

/// Compares without stopping at the first difference.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn handle(mut stream: TcpStream, shared: &Shared, token: &str) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let req = read_request(&stream)?;
    // The page script holds nothing private, so pages can load it from `/clutch.js`.
    if req.path == "/clutch.js" {
        return respond(
            &mut stream,
            "200 OK",
            "text/javascript; charset=utf-8",
            CLUTCH_JS.as_bytes(),
        );
    }
    if let Some(rest) = req.path.strip_prefix("/p/") {
        return serve_local_page(&mut stream, &req, rest, token);
    }
    // The shipped templates' shared files (fonts, styles, scripts): nothing private.
    if let Some(rest) = req.path.strip_prefix("/templates/") {
        let file = estream_capture::media::page_fields::template_root()
            .and_then(|root| page_file(&root.join("x"), rest));
        return match file {
            Some(file) if file.is_file() => {
                serve_file(&mut stream, &file, req.headers.get("range"))
            }
            _ => respond(&mut stream, "404 Not Found", "text/plain", b"not found"),
        };
    }
    if !req.query.get("t").is_some_and(|t| same(t, token)) {
        return respond(&mut stream, "403 Forbidden", "text/plain", b"forbidden");
    }
    match req.path.as_str() {
        "/alerts" => respond(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            ALERTS_PAGE.as_bytes(),
        ),
        "/chat" => respond(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            CHAT_PAGE.as_bytes(),
        ),
        "/soundboard" => respond(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            SOUNDBOARD_PAGE.as_bytes(),
        ),
        "/ws" => websocket(stream, &req, shared),
        p => match p.strip_prefix("/asset/") {
            Some(id) => {
                let path = shared.assets.lock().ok().and_then(|a| a.get(id).cloned());
                match path {
                    Some(path) => serve_file(&mut stream, &path, req.headers.get("range")),
                    None => respond(&mut stream, "404 Not Found", "text/plain", b"not found"),
                }
            }
            None => respond(&mut stream, "404 Not Found", "text/plain", b"not found"),
        },
    }
}

/// `/p/<token>/<source>/<path>`: a file of a local page's folder.
fn serve_local_page(
    stream: &mut TcpStream,
    req: &Request,
    rest: &str,
    token: &str,
) -> std::io::Result<()> {
    let mut parts = rest.splitn(3, '/');
    let (Some(t), Some(source)) = (parts.next(), parts.next()) else {
        return respond(stream, "404 Not Found", "text/plain", b"not found");
    };
    if !same(t, token) {
        return respond(stream, "403 Forbidden", "text/plain", b"forbidden");
    }
    match clocked_reply(source, parts.clone().next().unwrap_or("")) {
        Some(Some(ClockedReply::Html(html))) => {
            return respond(
                stream,
                "200 OK",
                "text/html; charset=utf-8",
                html.as_bytes(),
            );
        }
        Some(Some(ClockedReply::File(file))) if file.is_file() => {
            return serve_file(stream, &file, req.headers.get("range"));
        }
        Some(_) => return respond(stream, "404 Not Found", "text/plain", b"not found"),
        None => {}
    }
    let page = PAGES
        .read()
        .ok()
        .and_then(|p| p.as_ref()?.get(source).cloned());
    match page.and_then(|page| page_file(&page, parts.next().unwrap_or(""))) {
        Some(file) if file.is_file() => serve_file(stream, &file, req.headers.get("range")),
        _ => respond(stream, "404 Not Found", "text/plain", b"not found"),
    }
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("txt") => "text/plain; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("mov") => "video/quicktime",
        Some("woff") => "font/woff",
        Some("flac") => "audio/flac",
        Some("m4a") => "audio/mp4",
        Some("webm") => "video/webm",
        Some("mp4") => "video/mp4",
        Some("webp") => "image/webp",
        Some("png" | "apng") => "image/png",
        Some("gif") => "image/gif",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        Some("mp3") => "audio/mpeg",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Serves a file, honouring a `bytes=start-[end]` range (video elements ask for ranges).
fn serve_file(stream: &mut TcpStream, path: &Path, range: Option<&String>) -> std::io::Result<()> {
    let Ok(mut file) = std::fs::File::open(path) else {
        return respond(stream, "404 Not Found", "text/plain", b"not found");
    };
    let len = file.metadata()?.len();
    let kind = content_type(path);
    let span = range
        .and_then(|r| r.strip_prefix("bytes="))
        .and_then(|r| r.split_once('-'))
        .and_then(|(a, b)| {
            let start: u64 = a.parse().ok()?;
            let end: u64 = if b.is_empty() {
                len.checked_sub(1)?
            } else {
                b.parse().ok()?
            };
            (start <= end && end < len).then_some((start, end))
        });
    match span {
        Some((start, end)) => {
            let n = end - start + 1;
            write!(
                stream,
                "HTTP/1.1 206 Partial Content\r\nContent-Type: {kind}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{len}\r\nContent-Length: {n}\r\nConnection: close\r\n\r\n"
            )?;
            file.seek(SeekFrom::Start(start))?;
            std::io::copy(&mut file.take(n), stream)?;
        }
        None => {
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nAccept-Ranges: bytes\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
            )?;
            std::io::copy(&mut file, stream)?;
        }
    }
    Ok(())
}

fn websocket(mut stream: TcpStream, req: &Request, shared: &Shared) -> std::io::Result<()> {
    use tungstenite::protocol::{Message, Role, WebSocket};
    let Some(key) = req.headers.get("sec-websocket-key") else {
        return respond(
            &mut stream,
            "400 Bad Request",
            "text/plain",
            b"not a websocket",
        );
    };
    let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
    write!(
        stream,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    )?;
    let source = req.query.get("source").cloned().unwrap_or_default();
    let (tx, rx): (Sender<String>, Receiver<String>) = channel();
    let config = shared
        .configs
        .lock()
        .ok()
        .and_then(|c| c.get(&source).cloned());
    if let Some(config) = config {
        let _ = tx.send(serde_json::json!({ "type": "config", "config": config }).to_string());
    }
    let states: Vec<String> = shared
        .states
        .lock()
        .map(|s| {
            s.iter()
                .filter(|((src, _), _)| src.is_empty() || *src == source)
                .map(|(_, m)| m.clone())
                .collect()
        })
        .unwrap_or_default();
    for message in states {
        let _ = tx.send(message);
    }
    let kept = shared
        .backlog
        .lock()
        .ok()
        .and_then(|b| b.get(&source).cloned());
    for message in kept.into_iter().flatten() {
        let _ = tx.send(message);
    }
    if let Ok(mut clients) = shared.clients.lock() {
        clients.push(Client {
            source: source.clone(),
            tx,
        });
    }
    // Sends as messages come; between them, looks briefly for messages from the page.
    stream.set_read_timeout(Some(Duration::from_millis(1)))?;
    let mut socket = WebSocket::from_raw_socket(stream, Role::Server, None);
    let mut pinged = std::time::Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(15)) {
            Ok(text) => {
                if socket.send(Message::text(text)).is_err() {
                    return Ok(());
                }
                continue;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
        if pinged.elapsed() >= PING_EVERY {
            pinged = std::time::Instant::now();
            if socket.send(Message::Ping(Vec::new().into())).is_err() {
                return Ok(());
            }
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                // Only small JSON requests; anything else is ignored.
                if text.len() <= 64 * 1024
                    && let Ok(msg) = serde_json::from_str::<Value>(&text)
                    && msg.get("type").and_then(Value::as_str) == Some("set")
                    && let Ok(mut r) = shared.requests.lock()
                    && r.len() < 256
                {
                    r.push((source.clone(), msg));
                }
            }
            Ok(Message::Close(_)) => return Ok(()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(port: u16, target: &str, extra: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {target} HTTP/1.1\r\nHost: x\r\n{extra}\r\n").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn requests_need_the_token_and_assets_are_served_by_id() {
        let server = OverlayServer::start(0, "secret").unwrap();
        let port = server.port();
        assert!(get(port, "/alerts", "").starts_with("HTTP/1.1 403"));
        assert!(get(port, "/alerts?t=wrong", "").starts_with("HTTP/1.1 403"));
        assert!(get(port, "/alerts?t=secret", "").starts_with("HTTP/1.1 200"));

        let file = std::env::temp_dir().join(format!("estream-overlay-{}.wav", std::process::id()));
        std::fs::write(&file, b"0123456789").unwrap();
        let url = server.asset_url(&file);
        let whole = get(port, &url, "");
        assert!(
            whole.starts_with("HTTP/1.1 200") && whole.ends_with("0123456789"),
            "{whole}"
        );
        let part = get(port, &url, "Range: bytes=2-4\r\n");
        assert!(
            part.starts_with("HTTP/1.1 206") && part.ends_with("234"),
            "{part}"
        );
        assert!(get(port, "/asset/0000000000000000?t=secret", "").starts_with("HTTP/1.1 404"));
        // Paths aren't ids.
        let by_path = format!("/asset/{}?t=secret", file.display());
        assert!(get(port, &by_path, "").starts_with("HTTP/1.1 404"));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn local_pages_serve_their_folder_only() {
        let base = std::env::temp_dir().join(format!("clutch-page-{}", std::process::id()));
        let dir = base.join("my page");
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(dir.join("index.html"), "<p>hi</p>").unwrap();
        std::fs::write(dir.join("style.css"), "p{}").unwrap();
        std::fs::write(dir.join("assets").join("a b.txt"), "spaced").unwrap();
        std::fs::write(base.join("secret.txt"), "nope").unwrap();
        // Registered as `serve_page` does (its address depends on the running server).
        PAGES
            .write()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert("pg1".into(), dir.join("index.html"));
        let server = OverlayServer::start(0, "tok").unwrap();
        let port = server.port();
        let page = get(port, "/p/tok/pg1/index.html", "");
        assert!(
            page.starts_with("HTTP/1.1 200") && page.contains("text/html"),
            "{page}"
        );
        assert!(get(port, "/p/tok/pg1/", "").ends_with("<p>hi</p>"));
        let css = get(port, "/p/tok/pg1/style.css", "");
        assert!(css.contains("text/css") && css.ends_with("p{}"), "{css}");
        assert!(get(port, "/p/tok/pg1/assets/a%20b.txt", "").ends_with("spaced"));
        assert!(get(port, "/p/bad/pg1/index.html", "").starts_with("HTTP/1.1 403"));
        assert!(get(port, "/p/tok/other/index.html", "").starts_with("HTTP/1.1 404"));
        for escape in [
            "/p/tok/pg1/../secret.txt",
            "/p/tok/pg1/%2e%2e/secret.txt",
            "/p/tok/pg1/assets/..%2f..%2fsecret.txt",
            "/p/tok/pg1/..%5csecret.txt",
            "/p/tok/pg1/C:%5cWindows%5cwin.ini",
        ] {
            let r = get(port, escape, "");
            assert!(r.starts_with("HTTP/1.1 404"), "{escape}: {r}");
        }
        // The page script needs no token.
        assert!(get(port, "/clutch.js", "").contains("window.Clutch"));
        retain_pages(&[]);
        assert!(get(port, "/p/tok/pg1/index.html", "").starts_with("HTTP/1.1 404"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn page_paths_round_trip() {
        assert_eq!(encode_path("my page.html"), "my%20page.html");
        assert_eq!(
            decode_path("my%20page.html").as_deref(),
            Some("my page.html")
        );
        assert_eq!(decode_path("%zz"), None);
        assert_eq!(decode_path("%2"), None);
    }

    #[test]
    fn pages_get_their_config_then_events() {
        let server = OverlayServer::start(0, "tok").unwrap();
        server.set_config("src1", serde_json::json!({ "a": 1 }));
        let url = format!("ws://127.0.0.1:{}/ws?t=tok&source=src1", server.port());
        let (mut ws, _) = tungstenite::connect(url).unwrap();
        let first = ws.read().unwrap().into_text().unwrap();
        assert!(
            first.contains("\"config\"") && first.contains("\"a\":1"),
            "{first}"
        );
        // The client registers right after the handshake; give it a moment.
        std::thread::sleep(Duration::from_millis(100));
        server.send(Some("other"), "not for you");
        server.send(Some("src1"), "{\"type\":\"alert\"}");
        let next = ws.read().unwrap().into_text().unwrap();
        assert_eq!(next.as_str(), "{\"type\":\"alert\"}");
    }

    #[test]
    fn kept_lines_reach_pages_that_connect_later() {
        let server = OverlayServer::start(0, "tok").unwrap();
        server.set_config("chat1", serde_json::json!({ "style": "boxed" }));
        for n in 0..BACKLOG + 5 {
            server.send_kept("chat1", &format!("line {n}"));
        }
        server.send_kept("chat2", "elsewhere");
        let url = format!("ws://127.0.0.1:{}/ws?t=tok&source=chat1", server.port());
        let (mut ws, _) = tungstenite::connect(url).unwrap();
        let first = ws.read().unwrap().into_text().unwrap();
        assert!(first.contains("\"config\""), "{first}");
        // Only the latest are kept, oldest first.
        let kept = ws.read().unwrap().into_text().unwrap();
        assert_eq!(kept.as_str(), "line 5");

        server.retain_sources(&["chat2".to_owned()]);
        let url = format!("ws://127.0.0.1:{}/ws?t=tok&source=chat1", server.port());
        let (mut ws, _) = tungstenite::connect(url).unwrap();
        server.send(Some("chat1"), "new");
        std::thread::sleep(Duration::from_millis(100));
        server.send(Some("chat1"), "new");
        assert_eq!(ws.read().unwrap().into_text().unwrap().as_str(), "new");
    }
}
