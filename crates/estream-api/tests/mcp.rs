//! The MCP endpoint over real HTTP against a headless engine.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use estream_api::{HealthAlert, Mcp, MediaAction, MediaStatus, Output, OutputStatus, Studio};
use estream_core::{Rational, SceneId, SourceId};
use estream_engine::{Engine, EngineConfig};
use estream_project::{Project, Scene, SceneItem, SourceDef};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const TOKEN: &str = "test-token-123";
const SECRET: &str = "SECRET-STREAM-KEY-987";

struct FakeStudio {
    engine: Engine,
    active: [bool; 4],
    markers: usize,
    played: Vec<String>,
    stops: usize,
    reloaded: Vec<SourceId>,
    ran: Vec<String>,
    applied: Vec<(String, estream_api::TemplateTarget, Value)>,
    /// Output changes and actions, as "set YouTube …" or "Stop YouTube".
    output_calls: Vec<String>,
    /// Stream details set: (platform, values).
    details_set: Vec<(String, Value)>,
}

fn index(o: Output) -> usize {
    match o {
        Output::Stream => 0,
        Output::Record => 1,
        Output::ReplayBuffer => 2,
        Output::VirtualCam => 3,
    }
}

impl Studio for FakeStudio {
    fn engine(&self) -> Option<&Engine> {
        Some(&self.engine)
    }
    fn collection_name(&self) -> String {
        "Apex".into()
    }
    fn record_directory(&self) -> PathBuf {
        PathBuf::from("C:/rec")
    }
    fn studio_mode(&self) -> bool {
        false
    }
    fn set_studio_mode(&mut self, _: bool) {}
    fn preview_scene(&self) -> Option<SceneId> {
        None
    }
    fn set_preview_scene(&mut self, _: SceneId) -> Result<(), String> {
        Ok(())
    }
    fn trigger_studio_transition(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn output_status(&self, output: Output) -> OutputStatus {
        OutputStatus {
            active: self.active[index(output)],
            ..Default::default()
        }
    }
    fn set_output_active(
        &mut self,
        output: Output,
        active: bool,
    ) -> Result<Option<PathBuf>, String> {
        self.active[index(output)] = active;
        Ok((!active && output == Output::Record).then(|| PathBuf::from("C:/rec/out.mkv")))
    }
    fn save_replay(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn last_replay(&self) -> Option<PathBuf> {
        None
    }
    fn last_recording(&self) -> Option<PathBuf> {
        None
    }
    fn media_status(&self, _: SourceId) -> Option<MediaStatus> {
        None
    }
    fn media_action(&mut self, _: SourceId, _: MediaAction) -> Result<(), String> {
        Err("no media".into())
    }
    fn media_seek(&mut self, _: SourceId, _: Duration) -> Result<(), String> {
        Err("no media".into())
    }
    fn press_input_button(&mut self, _: SourceId, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn setups(&self) -> Vec<String> {
        vec!["Apex".into(), "Just chatting".into()]
    }
    fn health_alerts(&self) -> Vec<HealthAlert> {
        vec![HealthAlert {
            severity: "warning".into(),
            title: "Frames dropped".into(),
            detail: "3 of 600".into(),
            advice: "Use a lighter profile".into(),
        }]
    }
    fn add_marker(&mut self) -> Result<(), String> {
        if !self.active[1] {
            return Err("Not recording".into());
        }
        self.markers += 1;
        Ok(())
    }
    fn pad_names(&self) -> Vec<String> {
        vec!["Bruh".into(), "Airhorn".into()]
    }
    fn play_pad(&mut self, pad: &str) -> Result<(), String> {
        self.played.push(pad.into());
        Ok(())
    }
    fn stop_pads(&mut self) {
        self.stops += 1;
    }
    fn start_countdown(&mut self, key: &str, spec: &str) -> Result<(), String> {
        let minutes: i64 = spec.parse().map_err(|_| format!("bad spec {spec}"))?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let command = estream_engine::Command::set_variable(
            &self.engine.snapshot(),
            key,
            &json!(now + minutes * 60_000),
        )?;
        self.engine
            .execute(command)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    fn reload_source(&mut self, source: SourceId) -> Result<(), String> {
        self.reloaded.push(source);
        Ok(())
    }
    fn run_macro(&mut self, name: &str) -> Result<(), String> {
        self.ran.push(name.into());
        Ok(())
    }
    fn templates(&self) -> Vec<estream_api::TemplateInfo> {
        vec![estream_api::TemplateInfo {
            id: "neon".into(),
            name: "Neon".into(),
            description: "Dark and electric".into(),
            scenes: vec!["Starting Soon".into(), "Live".into()],
            variables: vec![("channel".into(), "text".into(), "Channel name".into())],
        }]
    }
    fn apply_template(
        &mut self,
        template: &str,
        target: estream_api::TemplateTarget,
        values: &serde_json::Map<String, Value>,
        _camera: bool,
    ) -> Result<String, String> {
        self.applied
            .push((template.into(), target, Value::Object(values.clone())));
        Ok(format!("Added {template}"))
    }
    fn outputs(&self) -> Vec<estream_api::studio::OutputInfo> {
        use estream_api::studio::OutputInfo;
        vec![
            OutputInfo {
                name: "YouTube".into(),
                platform: "YouTube".into(),
                enabled: true,
                feed: Some("horizontal".into()),
                canvas: "Vertical".into(),
                size: "1080 × 1920".into(),
                state: if self.active[0] { "live" } else { "offline" }.into(),
                error: None,
            },
            OutputInfo {
                name: "Twitch".into(),
                platform: "Twitch".into(),
                enabled: false,
                feed: None,
                canvas: "Main".into(),
                size: "1920 × 1080".into(),
                state: "offline".into(),
                error: None,
            },
        ]
    }
    fn set_output(
        &mut self,
        name: &str,
        enabled: Option<bool>,
        canvas: Option<&str>,
    ) -> Result<String, String> {
        self.output_calls
            .push(format!("set {name} {enabled:?} {canvas:?}"));
        Ok(format!("{name} changed"))
    }
    fn output_action(
        &mut self,
        name: &str,
        action: estream_api::studio::OutputAction,
    ) -> Result<String, String> {
        self.output_calls.push(format!("{action:?} {name}"));
        Ok(format!("{action:?} {name}"))
    }
    fn live_outputs(&mut self) -> Result<estream_api::studio::Later, String> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        tx.send(Ok(
            json!({ "outputs": [{ "name": "YouTube", "youtube": { "latency": "ultra_low" } }] }),
        ))
        .unwrap();
        Ok(rx)
    }
    fn stream_details(&mut self, platform: &str) -> Result<estream_api::studio::Later, String> {
        // Answers from another thread a little later, as the network would.
        let (tx, rx) = crossbeam_channel::bounded(1);
        let platform = platform.to_owned();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            let _ = tx.send(Ok(json!({ "platform": platform, "title": "Ranked grind" })));
        });
        Ok(rx)
    }
    fn set_stream_details(
        &mut self,
        platform: &str,
        values: &serde_json::Map<String, Value>,
    ) -> Result<estream_api::studio::Later, String> {
        self.details_set
            .push((platform.into(), Value::Object(values.clone())));
        let (tx, rx) = crossbeam_channel::bounded(1);
        tx.send(Ok(json!({ "message": "Saved" }))).unwrap();
        Ok(rx)
    }
    fn canvas_image(
        &mut self,
        canvas: Option<&str>,
        long_side: u32,
    ) -> Result<estream_api::studio::Later, String> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        tx.send(Ok(json!({
            "_image": "/9j/AAAA",
            "canvas": canvas.unwrap_or("Main"),
            "size": format!("{long_side}"),
        })))
        .unwrap();
        Ok(rx)
    }
}

/// Scenes "Gameplay" (on air: "Box", "Mic", "Overlay") and "BRB"; a source with a secret in
/// its settings.
fn studio() -> FakeStudio {
    let mut project = Project::new_default(320, 180, Rational::fps(30));
    project.scenes[0].name = "Gameplay".into();
    let canvas = project.canvases[0].id;
    let boxed = SourceDef::new("Box", "color", json!({ "width": 64, "height": 32 }));
    let mic = SourceDef::new("Mic", "audio_test_tone", json!({}));
    let overlay = SourceDef::new(
        "Overlay",
        "color",
        json!({ "width": 8, "height": 8, "note": format!("https://alerts.example/?token={SECRET}") }),
    );
    for s in [&boxed, &mic, &overlay] {
        project.scenes[0].items.push(SceneItem::source(s.id));
    }
    project.scenes.push(Scene::new("BRB", canvas));
    project.sources.extend([boxed, mic, overlay]);
    let engine = Engine::start(
        project,
        EngineConfig {
            video: false,
            audio: false,
            ..Default::default()
        },
    )
    .unwrap();
    FakeStudio {
        engine,
        active: [false; 4],
        markers: 0,
        played: Vec::new(),
        stops: 0,
        reloaded: Vec::new(),
        ran: Vec::new(),
        applied: Vec::new(),
        output_calls: Vec::new(),
        details_set: Vec::new(),
    }
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap()
    }
}

fn http(port: u16, method: &str, headers: &[(&str, &str)], body: &str) -> Reply {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut req = format!(
        "{method} /mcp HTTP/1.1\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes()).unwrap();
    let mut r = BufReader::new(s);
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    let status = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        r.read_line(&mut h).unwrap();
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        let (k, v) = h.split_once(':').unwrap();
        headers.push((k.trim().to_owned(), v.trim().to_owned()));
    }
    let mut body = String::new();
    r.read_to_string(&mut body).unwrap();
    Reply {
        status,
        headers,
        body,
    }
}

/// Sends a request on another thread and ticks the server until it's answered.
fn rpc(
    mcp: &mut Mcp,
    studio: &mut FakeStudio,
    allow: bool,
    session: Option<&str>,
    method: &str,
    params: Value,
) -> Reply {
    let port = mcp.port();
    let host = format!("127.0.0.1:{port}");
    let session = session.map(str::to_owned);
    let body = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }).to_string();
    let t = std::thread::spawn(move || {
        let auth = format!("Bearer {TOKEN}");
        let mut h = vec![
            ("Host", host.as_str()),
            ("Authorization", auth.as_str()),
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
        ];
        if let Some(s) = &session {
            h.push(("Mcp-Session-Id", s.as_str()));
        }
        http(port, "POST", &h, &body)
    });
    let start = Instant::now();
    while !t.is_finished() {
        mcp.tick(studio, allow);
        std::thread::sleep(Duration::from_millis(5));
        assert!(start.elapsed() < Duration::from_secs(10), "no answer");
    }
    t.join().unwrap()
}

fn tool(
    mcp: &mut Mcp,
    studio: &mut FakeStudio,
    allow: bool,
    session: &str,
    name: &str,
    args: Value,
) -> (bool, String) {
    let r = rpc(
        mcp,
        studio,
        allow,
        Some(session),
        "tools/call",
        json!({ "name": name, "arguments": args }),
    );
    assert_eq!(r.status, 200, "{}", r.body);
    let v = r.json();
    let result = &v["result"];
    (
        result["isError"].as_bool().unwrap(),
        result["content"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|c| c["text"].as_str())
            .unwrap()
            .to_owned(),
    )
}

fn connect(mcp: &mut Mcp, studio: &mut FakeStudio) -> String {
    let r = rpc(
        mcp,
        studio,
        false,
        None,
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test-client", "version": "1" } }),
    );
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(r.json()["result"]["serverInfo"]["name"], "clutch");
    r.header("Mcp-Session-Id").unwrap().to_owned()
}

#[test]
fn rejects_without_the_token_or_from_elsewhere() {
    let mcp = Mcp::start(0, TOKEN.into()).unwrap();
    let port = mcp.port();
    let host = format!("127.0.0.1:{port}");
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let none = http(port, "POST", &[("Host", &host)], body);
    assert_eq!(none.status, 401);
    let wrong = http(
        port,
        "POST",
        &[("Host", &host), ("Authorization", "Bearer nope")],
        body,
    );
    assert_eq!(wrong.status, 401);
    let auth = format!("Bearer {TOKEN}");
    let rebinding = http(
        port,
        "POST",
        &[("Host", "evil.example"), ("Authorization", &auth)],
        body,
    );
    assert_eq!(rebinding.status, 403);
    let page = http(
        port,
        "POST",
        &[
            ("Host", &host),
            ("Authorization", &auth),
            ("Origin", "https://evil.example"),
        ],
        body,
    );
    assert_eq!(page.status, 403);
    let get = http(
        port,
        "GET",
        &[("Host", &host), ("Authorization", &auth)],
        "",
    );
    assert_eq!(get.status, 405);
    let no_session = http(
        port,
        "POST",
        &[("Host", &host), ("Authorization", &auth)],
        body,
    );
    assert_eq!(no_session.status, 400);
    let stale = http(
        port,
        "POST",
        &[
            ("Host", &host),
            ("Authorization", &auth),
            ("Mcp-Session-Id", "gone"),
        ],
        body,
    );
    assert_eq!(stale.status, 404);
}

#[test]
fn lists_tools_with_safety_annotations() {
    let mut s = studio();
    let mut mcp = Mcp::start(0, TOKEN.into()).unwrap();
    let session = connect(&mut mcp, &mut s);
    assert_eq!(mcp.clients(), ["test-client"]);
    let r = rpc(
        &mut mcp,
        &mut s,
        false,
        Some(&session),
        "tools/list",
        json!({}),
    );
    let tools = r.json()["result"]["tools"].as_array().unwrap().clone();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for expected in [
        "get_status",
        "list_setups",
        "list_canvases",
        "list_scenes",
        "list_sources",
        "get_stats",
        "get_health",
        "switch_scene",
        "set_source_visible",
        "set_text",
        "set_volume",
        "set_mute",
        "set_push_to_talk",
        "save_replay",
        "add_marker",
        "list_sounds",
        "play_sound",
        "stop_sounds",
        "start_recording",
        "stop_recording",
        "start_streaming",
        "stop_streaming",
        "list_variables",
        "set_variable",
        "create_variable",
        "start_countdown",
        "stop_countdown",
        "reload_browser_source",
        "list_templates",
        "apply_template",
        "list_macros",
        "get_macro",
        "save_macro",
        "delete_macro",
        "run_macro",
        "get_transition",
        "set_transition",
        "get_stream_details",
        "set_stream_details",
        "list_outputs",
        "set_output",
        "get_live_outputs",
        "start_output",
        "stop_output",
        "restart_output",
        "get_canvas_image",
        "get_live_numbers",
        "read_chat",
        "list_recordings",
        "reload_browser_sources",
        "list_settings_backups",
        "backup_settings",
        "restore_settings",
    ] {
        assert!(names.contains(&expected), "{expected} missing");
    }
    let destructive = |n: &str| {
        tools.iter().find(|t| t["name"] == n).unwrap()["annotations"]["destructiveHint"]
            .as_bool()
            .unwrap()
    };
    assert!(destructive("start_streaming"));
    assert!(destructive("stop_streaming"));
    assert!(destructive("stop_recording"));
    assert!(!destructive("start_recording"));
    assert!(!destructive("switch_scene"));
    assert!(destructive("delete_macro"));
    assert!(!destructive("apply_template"));
    assert!(destructive("stop_output"));
    assert!(destructive("restart_output"));
    assert!(!destructive("set_stream_details"));
    assert!(destructive("restore_settings"));
    assert!(!destructive("backup_settings"));
    // A notification is accepted without a body.
    let port = mcp.port();
    let host = format!("127.0.0.1:{port}");
    let auth = format!("Bearer {TOKEN}");
    let n = http(
        port,
        "POST",
        &[
            ("Host", &host),
            ("Authorization", &auth),
            ("Mcp-Session-Id", &session),
        ],
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    );
    assert_eq!(n.status, 202);
}

#[test]
fn switches_scenes_by_name() {
    let mut s = studio();
    let mut mcp = Mcp::start(0, TOKEN.into()).unwrap();
    let session = connect(&mut mcp, &mut s);
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "switch_scene",
        json!({ "scene": "brb" }),
    );
    assert!(!err, "{text}");
    let p = s.engine.snapshot();
    let brb = p.scenes.iter().find(|x| x.name == "BRB").unwrap().id;
    assert_eq!(p.canvases[0].active_scene, Some(brb));
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "switch_scene",
        json!({ "scene": "Lobby" }),
    );
    assert!(err);
    assert!(text.contains("“Gameplay” and “BRB”"), "{text}");
}

#[test]
fn changes_sources_and_sound() {
    let mut s = studio();
    let mut mcp = Mcp::start(0, TOKEN.into()).unwrap();
    let session = connect(&mut mcp, &mut s);
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_source_visible",
        json!({ "source": "Box", "visible": false }),
    );
    assert!(!err, "{text}");
    let p = s.engine.snapshot();
    let box_id = p.sources.iter().find(|x| x.name == "Box").unwrap().id;
    let item = p.scenes[0]
        .items
        .iter()
        .find(|i| matches!(i.content, estream_project::ItemContent::Source { source } if source == box_id))
        .unwrap();
    assert!(!item.visible);
    let (err, _) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_mute",
        json!({ "source": "Mic", "muted": true }),
    );
    assert!(!err);
    let (err, _) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_volume",
        json!({ "source": "Mic", "volume_db": -6 }),
    );
    assert!(!err);
    let p = s.engine.snapshot();
    let mic = p.sources.iter().find(|x| x.name == "Mic").unwrap();
    assert!(mic.audio.muted);
    assert!((mic.audio.volume_db + 6.0).abs() < 0.01);
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_push_to_talk",
        json!({ "source": "Mic", "mode": "talk", "key": "v", "release_ms": 300 }),
    );
    assert!(!err, "{text}");
    let p = s.engine.snapshot();
    let talk = p
        .sources
        .iter()
        .find(|x| x.name == "Mic")
        .unwrap()
        .audio
        .push_to_talk
        .clone()
        .unwrap();
    assert_eq!((talk.key.as_str(), talk.release_ms), ("V", 300));
    assert_eq!(talk.mode, estream_project::TalkMode::Talk);
    let (err, _) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_push_to_talk",
        json!({ "source": "Mic", "mode": "off" }),
    );
    assert!(!err);
    let p = s.engine.snapshot();
    assert!(
        p.sources
            .iter()
            .find(|x| x.name == "Mic")
            .unwrap()
            .audio
            .push_to_talk
            .is_none()
    );
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_mute",
        json!({ "source": "Box", "muted": true }),
    );
    assert!(err);
    assert!(text.contains("has no sound"), "{text}");
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_text",
        json!({ "source": "Box", "text": "hi" }),
    );
    assert!(err);
    assert!(text.contains("isn't a text source"), "{text}");
}

#[test]
fn plays_and_stops_soundboard_pads() {
    let mut s = studio();
    let mut mcp = Mcp::start(0, TOKEN.into()).unwrap();
    let session = connect(&mut mcp, &mut s);
    let (err, text) = tool(&mut mcp, &mut s, false, &session, "list_sounds", json!({}));
    assert!(!err);
    assert!(text.contains("Bruh") && text.contains("Airhorn"), "{text}");
    // Names match without case, and the pad plays under its own name.
    let (err, _) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "play_sound",
        json!({ "pad": "bruh" }),
    );
    assert!(!err);
    assert_eq!(s.played, ["Bruh"]);
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "play_sound",
        json!({ "pad": "Rimshot" }),
    );
    assert!(err);
    // The error names the pads there are.
    assert!(
        text.contains("Rimshot") && text.contains("Airhorn"),
        "{text}"
    );
    assert_eq!(s.played.len(), 1);
    let (err, _) = tool(&mut mcp, &mut s, false, &session, "stop_sounds", json!({}));
    assert!(!err);
    assert_eq!(s.stops, 1);
}

#[test]
fn outputs_need_permission() {
    let mut s = studio();
    let mut mcp = Mcp::start(0, TOKEN.into()).unwrap();
    let session = connect(&mut mcp, &mut s);
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "start_streaming",
        json!({}),
    );
    assert!(err);
    assert!(
        text.contains("Settings → Remote control → AI assistants"),
        "{text}"
    );
    assert!(!s.active[0]);
    // Starting a recording is allowed; stopping it needs permission.
    let (err, _) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "start_recording",
        json!({}),
    );
    assert!(!err);
    assert!(s.active[1]);
    let (err, _) = tool(&mut mcp, &mut s, false, &session, "add_marker", json!({}));
    assert!(!err);
    assert_eq!(s.markers, 1);
    let (err, _) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "stop_recording",
        json!({}),
    );
    assert!(err);
    assert!(s.active[1]);
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        true,
        &session,
        "stop_recording",
        json!({}),
    );
    assert!(!err);
    assert!(text.contains("out.mkv"));
    let (err, _) = tool(
        &mut mcp,
        &mut s,
        true,
        &session,
        "start_streaming",
        json!({}),
    );
    assert!(!err);
    assert!(s.active[0]);
    let (err, text) = tool(&mut mcp, &mut s, true, &session, "save_replay", json!({}));
    assert!(err);
    assert!(text.contains("replay buffer isn't running"), "{text}");
}

#[test]
fn read_tools_never_return_secrets() {
    let mut s = studio();
    let mut mcp = Mcp::start(0, TOKEN.into()).unwrap();
    let session = connect(&mut mcp, &mut s);
    for (name, args) in [
        ("get_status", json!({})),
        ("list_setups", json!({})),
        ("list_canvases", json!({})),
        ("list_scenes", json!({})),
        ("list_sources", json!({})),
        ("list_sources", json!({ "scene": "Gameplay" })),
        ("get_stats", json!({})),
        ("get_health", json!({})),
    ] {
        let (err, text) = tool(&mut mcp, &mut s, false, &session, name, args);
        assert!(!err, "{name}: {text}");
        assert!(!text.contains(SECRET), "{name} leaked a secret");
        assert!(!text.contains(TOKEN), "{name} leaked the token");
    }
    let (_, status) = tool(&mut mcp, &mut s, false, &session, "get_status", json!({}));
    assert!(status.contains("\"setup\": \"Apex\""), "{status}");
    assert!(status.contains("Frames dropped"));
    let (_, scene) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "list_sources",
        json!({ "scene": "Gameplay" }),
    );
    assert!(scene.contains("\"Overlay\""));
    assert!(scene.contains("\"muted\""));
}

#[test]
fn variables_countdowns_and_page_reloads() {
    let mut s = studio();
    let page = SourceDef::new("Starting Soon", "browser", json!({}));
    let page_id = page.id;
    s.engine
        .execute(estream_engine::Command::AddSource {
            source: page,
            index: usize::MAX,
        })
        .unwrap();
    let mut mcp = Mcp::start(0, TOKEN.into()).unwrap();
    let session = connect(&mut mcp, &mut s);
    let mut call = |s: &mut FakeStudio, name: &str, args: Value| {
        tool(&mut mcp, s, false, &session, name, args)
    };
    for (name, kind) in [
        ("game", "text"),
        ("start", "countdown"),
        ("round", "number"),
    ] {
        let (err, text) = call(
            &mut s,
            "create_variable",
            json!({ "name": name, "type": kind }),
        );
        assert!(!err, "{text}");
    }
    let (err, text) = call(
        &mut s,
        "set_variable",
        json!({ "name": "game", "value": "Apex" }),
    );
    assert!(!err, "{text}");
    let value = |s: &FakeStudio, n: &str| {
        estream_project::variables::named(&s.engine.snapshot().variables, n)
            .unwrap()
            .value
            .clone()
    };
    assert_eq!(
        value(&s, "game"),
        estream_project::VarValue::Text("Apex".into())
    );
    // Values are read as the type, and refused when they don't fit.
    let (err, _) = call(
        &mut s,
        "set_variable",
        json!({ "name": "round", "value": "3" }),
    );
    assert!(!err);
    assert_eq!(value(&s, "round"), estream_project::VarValue::Number(3.0));
    let (err, text) = call(
        &mut s,
        "set_variable",
        json!({ "name": "round", "value": "high" }),
    );
    assert!(err && text.contains("takes a number"), "{text}");
    let (err, text) = call(
        &mut s,
        "start_countdown",
        json!({ "name": "start", "minutes": 5 }),
    );
    assert!(!err, "{text}");
    assert!(text.contains("started"), "{text}");
    let (err, text) = call(&mut s, "list_variables", json!({}));
    assert!(!err);
    let v: Value = serde_json::from_str(&text).unwrap();
    let list = v["variables"].as_array().unwrap();
    let start = list.iter().find(|i| i["name"] == "start").unwrap();
    assert_eq!(start["type"], "countdown");
    assert_eq!(start["running"], true);
    assert!(start["remaining_seconds"].as_f64().unwrap() > 290.0);
    // A countdown can't be set as text.
    let (err, _) = call(
        &mut s,
        "set_variable",
        json!({ "name": "start", "value": "x" }),
    );
    assert!(err);
    let (err, _) = call(&mut s, "stop_countdown", json!({ "name": "start" }));
    assert!(!err);
    assert_eq!(
        value(&s, "start"),
        estream_project::VarValue::Countdown(Default::default())
    );
    // Pages reload by name; other names list the pages there are.
    let (err, _) = call(
        &mut s,
        "reload_browser_source",
        json!({ "source": "starting soon" }),
    );
    assert!(!err);
    assert_eq!(s.reloaded, [page_id]);
    let (err, text) = call(&mut s, "reload_browser_source", json!({ "source": "Box" }));
    assert!(err && text.contains("Starting Soon"), "{text}");
}

#[test]
fn templates_macros_and_the_transition() {
    let mut s = studio();
    let mut mcp = Mcp::start(0, TOKEN.into()).unwrap();
    let session = connect(&mut mcp, &mut s);
    let mut call = |s: &mut FakeStudio, name: &str, args: Value| {
        tool(&mut mcp, s, false, &session, name, args)
    };

    // Templates: listed with the variables they show; values and targets reach the app.
    let (err, text) = call(&mut s, "list_templates", json!({}));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["templates"][0]["name"], "Neon");
    assert_eq!(v["templates"][0]["variables"][0]["name"], "channel");
    let (err, text) = call(
        &mut s,
        "apply_template",
        json!({ "template": "Neon", "values": { "channel": "Destrage", "topic": "Ranked grind" } }),
    );
    assert!(!err, "{text}");
    let (err, _) = call(
        &mut s,
        "apply_template",
        json!({ "template": "Frost", "new_setup": "Cozy", "layout": "both" }),
    );
    assert!(!err);
    let (err, _) = call(
        &mut s,
        "apply_template",
        json!({ "template": "Frost", "new_setup": "Wide", "layout": "ultrawide" }),
    );
    assert!(!err);
    let (err, text) = call(
        &mut s,
        "apply_template",
        json!({ "template": "Frost", "new_setup": "Cozy", "layout": "square" }),
    );
    assert!(err && text.contains("square"), "{text}");
    assert_eq!(s.applied.len(), 3);
    assert_eq!(
        s.applied[0].1,
        estream_api::TemplateTarget::Canvases(Vec::new())
    );
    assert_eq!(s.applied[0].2["topic"], "Ranked grind");
    assert_eq!(
        s.applied[1].1,
        estream_api::TemplateTarget::NewSetup {
            name: "Cozy".into(),
            layout: estream_api::TemplateLayout::Both,
        }
    );
    assert_eq!(
        s.applied[2].1,
        estream_api::TemplateTarget::NewSetup {
            name: "Wide".into(),
            layout: estream_api::TemplateLayout::Wide,
        }
    );

    // A macro written with names: a hotkey, an If on `game`, a scene switch.
    let (err, text) = call(
        &mut s,
        "create_variable",
        json!({ "name": "game", "type": "text", "value": "Apex" }),
    );
    assert!(!err, "{text}");
    let (err, text) = call(
        &mut s,
        "save_macro",
        json!({ "macro": {
            "name": "Break",
            "triggers": [{ "type": "hotkey", "chord": { "ctrl": true, "key": "F9" } }],
            "steps": [{
                "type": "if",
                "when": { "type": "variable", "key": "game", "test": "is", "value": "Apex" },
                "then": [{ "type": "switch_scene", "scene": "brb" }],
                "otherwise": [{ "type": "wait", "ms": 100 }],
            }],
        } }),
    );
    assert!(!err, "{text}");
    let p = s.engine.snapshot();
    let m = &p.automation.macros[0];
    assert_eq!(m.name, "Break");
    let brb = p.scenes.iter().find(|x| x.name == "BRB").unwrap().id;
    match &m.steps[0] {
        estream_project::Step::If { then, .. } => assert_eq!(
            then[0],
            estream_project::Step::SwitchScene {
                scene: brb,
                cut: false
            }
        ),
        other => panic!("{other:?}"),
    }
    let (err, text) = call(&mut s, "list_macros", json!({}));
    assert!(!err);
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["macros"][0]["triggers"][0], "hotkey");
    assert_eq!(v["macros"][0]["steps"], 3);
    // Read back with names for its ids; saving it again replaces it.
    let (err, text) = call(&mut s, "get_macro", json!({ "name": "break" }));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["names"][brb.to_string()], "scene “BRB”");
    let mut again = v["macro"].clone();
    again["enabled"] = json!(false);
    let (err, _) = call(&mut s, "save_macro", json!({ "macro": again }));
    assert!(!err);
    let p = s.engine.snapshot();
    assert_eq!(p.automation.macros.len(), 1);
    assert!(!p.automation.macros[0].enabled);
    // An unknown step is refused by name, and nothing is saved.
    let (err, text) = call(
        &mut s,
        "save_macro",
        json!({ "macro": { "name": "Beam", "steps": [{ "type": "teleport" }] } }),
    );
    assert!(err && text.contains("teleport"), "{text}");
    assert_eq!(s.engine.snapshot().automation.macros.len(), 1);
    let (err, text) = call(
        &mut s,
        "save_macro",
        json!({ "macro": { "name": "Lost", "steps": [{ "type": "switch_scene", "scene": "Nowhere" }] } }),
    );
    assert!(err && text.contains("Nowhere"), "{text}");
    let (err, _) = call(&mut s, "run_macro", json!({ "name": "BREAK" }));
    assert!(!err);
    assert_eq!(s.ran, ["Break"]);
    let (err, _) = call(&mut s, "delete_macro", json!({ "name": "Break" }));
    assert!(!err);
    assert!(s.engine.snapshot().automation.macros.is_empty());

    // The transition: a 600 ms fade moving matching items with a spring.
    let (err, text) = call(
        &mut s,
        "set_transition",
        json!({ "kind": "fade", "duration_ms": 600, "move_matching": true, "ease": "spring" }),
    );
    assert!(!err, "{text}");
    let t = s.engine.snapshot().transition.clone();
    assert_eq!(t.duration_ms, 600);
    assert_eq!(
        t.moves,
        Some(estream_project::MoveSettings {
            ease: estream_project::Ease::Spring,
            curved: false
        })
    );
    let (err, text) = call(
        &mut s,
        "set_transition",
        json!({ "kind": "slide", "kind_settings": { "direction": "up" } }),
    );
    assert!(!err, "{text}");
    let (err, text) = call(&mut s, "get_transition", json!({}));
    assert!(!err);
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["transition"]["kind"]["type"], "slide");
    assert_eq!(v["transition"]["duration_ms"], 600);
    let (err, text) = call(&mut s, "set_transition", json!({ "ease": "bouncy" }));
    assert!(err && text.contains("bouncy"), "{text}");

    // Fading the sound: a length needs the option on; 0 follows the transition again.
    let (err, text) = call(&mut s, "set_transition", json!({ "sound_ms": 800 }));
    assert!(err && text.contains("fade_sound"), "{text}");
    let (err, text) = call(
        &mut s,
        "set_transition",
        json!({ "fade_sound": true, "sound_ms": 800 }),
    );
    assert!(
        !err && text.contains("fading the sound over 800 ms"),
        "{text}"
    );
    assert_eq!(
        s.engine.snapshot().transition.sound,
        Some(estream_project::SoundFade {
            length_ms: Some(800)
        })
    );
    let (err, _) = call(&mut s, "set_transition", json!({ "sound_ms": 0 }));
    assert!(!err);
    assert_eq!(
        s.engine.snapshot().transition.sound,
        Some(estream_project::SoundFade::default())
    );
    let (err, _) = call(&mut s, "set_transition", json!({ "fade_sound": false }));
    assert!(!err);
    assert_eq!(s.engine.snapshot().transition.sound, None);
}

#[test]
fn outputs_details_and_canvas_pictures() {
    let mut s = studio();
    let mut mcp = Mcp::start(0, TOKEN.into()).unwrap();
    let session = connect(&mut mcp, &mut s);

    // Outputs: listed, changed by name (any letter case), unknown names say what there is.
    let (err, text) = tool(&mut mcp, &mut s, false, &session, "list_outputs", json!({}));
    assert!(!err, "{text}");
    assert!(text.contains("\"youtube_feed\": \"horizontal\""), "{text}");
    assert!(text.contains("1080 × 1920"));
    let (err, _) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_output",
        json!({ "name": "twitch", "enabled": true }),
    );
    assert!(!err);
    assert_eq!(s.output_calls, ["set Twitch Some(true) None"]);
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_output",
        json!({ "name": "Kick", "enabled": true }),
    );
    assert!(err);
    assert!(text.contains("“YouTube” and “Twitch”"), "{text}");
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_output",
        json!({ "name": "YouTube" }),
    );
    assert!(err, "{text}");

    // One output at a time needs the permission.
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "restart_output",
        json!({ "name": "YouTube" }),
    );
    assert!(err);
    assert!(text.contains("Allow going live"), "{text}");
    let (err, _) = tool(
        &mut mcp,
        &mut s,
        true,
        &session,
        "restart_output",
        json!({ "name": "YouTube" }),
    );
    assert!(!err);
    assert_eq!(s.output_calls.last().unwrap(), "Restart YouTube");

    // Stream details: read later from another thread; set offline freely, live with permission.
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "get_stream_details",
        json!({ "platform": "twitch" }),
    );
    assert!(!err, "{text}");
    assert!(text.contains("Ranked grind"));
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "get_stream_details",
        json!({ "platform": "facebook" }),
    );
    assert!(err && text.contains("youtube, twitch or kick"), "{text}");
    let (err, _) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_stream_details",
        json!({ "platform": "youtube", "title": "Ranked", "latency": "ultra_low" }),
    );
    assert!(!err);
    assert_eq!(
        s.details_set,
        [(
            "youtube".to_owned(),
            json!({ "title": "Ranked", "latency": "ultra_low" })
        )]
    );
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_stream_details",
        json!({ "platform": "youtube" }),
    );
    assert!(err && text.contains("at least one"), "{text}");
    s.active[0] = true;
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_stream_details",
        json!({ "platform": "kick", "title": "Live now" }),
    );
    assert!(err && text.contains("Clutch is live"), "{text}");
    assert_eq!(s.details_set.len(), 1);
    let (err, _) = tool(
        &mut mcp,
        &mut s,
        true,
        &session,
        "set_stream_details",
        json!({ "platform": "kick", "title": "Live now" }),
    );
    assert!(!err);
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "get_live_outputs",
        json!({}),
    );
    assert!(!err && text.contains("ultra_low"), "{text}");

    // A canvas picture comes back as an image, with its size clamped.
    let r = rpc(
        &mut mcp,
        &mut s,
        false,
        Some(&session),
        "tools/call",
        json!({ "name": "get_canvas_image", "arguments": { "canvas": "Vertical", "max_size": 5000 } }),
    );
    let v = r.json();
    let content = &v["result"]["content"];
    assert_eq!(content[0]["type"], "image");
    assert_eq!(content[0]["mimeType"], "image/jpeg");
    let text = content[1]["text"].as_str().unwrap();
    assert!(text.contains("\"size\": \"1280\""), "{text}");
    assert!(!text.contains("/9j/"), "the picture isn't repeated as text");
}

#[test]
fn chat_recordings_backups_and_channel_variables() {
    let mut s = studio();
    let mut mcp = Mcp::start(0, TOKEN.into()).unwrap();
    let session = connect(&mut mcp, &mut s);

    // Only the platforms with chat are read.
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "read_chat",
        json!({ "platform": "Discord" }),
    );
    assert!(err);
    assert!(text.contains("youtube, twitch, kick or rumble"), "{text}");
    // Restoring settings needs the user's permission; backing up doesn't.
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "restore_settings",
        json!({ "name": "before" }),
    );
    assert!(err);
    assert!(text.contains("Allow going live"), "{text}");
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        true,
        &session,
        "restore_settings",
        json!({ "name": "before" }),
    );
    assert!(err);
    assert!(text.contains("aren't available here"), "{text}");
    // Channel variables are listed apart and can't be set.
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "list_variables",
        json!({}),
    );
    assert!(!err, "{text}");
    assert!(text.contains("\"channel\""), "{text}");
    let (err, text) = tool(
        &mut mcp,
        &mut s,
        false,
        &session,
        "set_variable",
        json!({ "name": "followers.twitch", "value": 3 }),
    );
    assert!(err);
    assert!(text.contains("channel variable"), "{text}");
}
