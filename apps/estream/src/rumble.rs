//! Rumble account: the channel's Live Stream API link, a private address the user copies from
//! Rumble once. It gives the live stream's numbers and chat, and the channel's followers and
//! subscribers. Rumble documents no sign-in, no way to send chat and no way to change a stream's
//! title, so this only reads.
//!
//! The link holds a secret: it is saved encrypted and never written to the log.

use crate::livechat::event::{StreamEvent, StreamEventKind};
use crate::livechat::{Message, Platform, name_color};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A connected Rumble channel.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RumbleAccount {
    /// The channel's name, when Rumble gives one.
    pub name: String,
    /// The Live Stream API link (in memory only).
    #[serde(skip)]
    pub link: String,
    pub link_protected: String,
}

/// Leaves the link out.
impl std::fmt::Debug for RumbleAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RumbleAccount")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl RumbleAccount {
    /// Decrypts the saved link (after loading settings).
    pub fn unprotect(&mut self) {
        self.link = crate::secret::unprotect(&self.link_protected);
    }
}

/// Whether `server` is one of Rumble's stream servers.
pub fn is_ingest(server: &str) -> bool {
    let rest = server.split_once("://").map_or(server, |(_, r)| r);
    let host = rest.split(['/', ':']).next().unwrap_or_default();
    let host = host.trim().to_ascii_lowercase();
    host == "rumble.com" || host.ends_with(".rumble.com")
}

/// The Live Stream API link in `text`, or why it isn't one.
pub fn check_link(text: &str) -> Result<String, String> {
    let text = text.trim();
    let wrong = || {
        Err("That isn't a Rumble Live Stream API link. Copy it from the Live Stream API page on Rumble.".to_owned())
    };
    // A local stand-in, for trying this without a Rumble account.
    #[cfg(debug_assertions)]
    if text.starts_with("http://127.0.0.1:") {
        return Ok(text.to_owned());
    }
    let Some(rest) = text.strip_prefix("https://") else {
        return wrong();
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let ours =
        host.eq_ignore_ascii_case("rumble.com") || host.eq_ignore_ascii_case("www.rumble.com");
    if !ours || path.is_empty() || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return wrong();
    }
    Ok(text.to_owned())
}

/// Checks a pasted link with Rumble and makes the account.
pub fn connect(text: &str) -> Result<RumbleAccount, String> {
    let link = check_link(text)?;
    let data = fetch(&link).map_err(|p| p.text().to_owned())?;
    Ok(RumbleAccount {
        name: data.name.clone(),
        link_protected: crate::secret::protect(&link),
        link,
    })
}

/// Why Rumble gave no data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// No link saved.
    NotConnected,
    /// Rumble doesn't accept the link (reset, or mistyped).
    Refused,
    /// No answer, or Rumble is busy.
    Unreachable,
}

impl Problem {
    pub fn text(self) -> &'static str {
        match self {
            Problem::NotConnected => {
                "Add your Rumble Live Stream API link in Settings → Stream to see chat here"
            }
            Problem::Refused => {
                "Rumble doesn't accept this Live Stream API link. Copy it again from Rumble."
            }
            Problem::Unreachable => "Couldn't reach Rumble. Try again in a moment.",
        }
    }
}

/// The live stream's numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Live {
    pub watching: Option<u64>,
    pub likes: Option<u64>,
}

/// A chat message or event, with what tells it apart from the others.
#[derive(Clone, Debug)]
pub struct Entry {
    pub key: String,
    pub at: Option<DateTime<Utc>>,
    pub message: Message,
}

/// What Rumble's Live Stream API returned.
#[derive(Clone, Debug, Default)]
pub struct Data {
    pub name: String,
    pub followers: Option<u64>,
    pub subscribers: Option<u64>,
    /// The stream Rumble shows as live now.
    pub live: Option<Live>,
    /// Recent chat, rants, follows and subscriptions, oldest first.
    pub entries: Vec<Entry>,
}

fn fetch(link: &str) -> Result<Data, Problem> {
    // The error isn't logged: it can hold the link.
    let mut response = crate::http::agent()
        .get(link)
        .header("Accept", "application/json")
        .call()
        .map_err(|_| Problem::Unreachable)?;
    let status = response.status().as_u16();
    let body = response.body_mut().read_json::<Value>().ok();
    match (status, body) {
        (200, Some(body)) if body.get("livestreams").is_some_and(Value::is_array) => {
            Ok(parse(&body))
        }
        (429 | 500..=599, _) => {
            tracing::debug!(status, "Rumble API");
            Err(Problem::Unreachable)
        }
        _ => {
            tracing::debug!(status, "Rumble API link refused");
            Err(Problem::Refused)
        }
    }
}

/// The last answer, shared by chat, viewers and variables so they don't each ask Rumble.
type Latest = Option<(String, Instant, Result<Arc<Data>, Problem>)>;
static LATEST: Mutex<Latest> = Mutex::new(None);

/// The connected channel, shared by the UI and the background work.
pub type Session = crate::account::Session<RumbleAccount>;

impl Session {
    /// The channel's data, at most `max_age` old. Asks Rumble (waiting for it) when what is kept
    /// is older, so never call this from the UI thread.
    pub fn data(&self, max_age: Duration) -> Result<Arc<Data>, Problem> {
        let link = self
            .account()
            .map(|a| a.link)
            .filter(|l| !l.is_empty())
            .ok_or(Problem::NotConnected)?;
        // Held while asking: a second caller waits for the same answer.
        let mut latest = LATEST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((of, at, data)) = latest.as_ref()
            && *of == link
            && at.elapsed() < max_age
        {
            return data.clone();
        }
        let data = fetch(&link).map(Arc::new);
        *latest = Some((link, Instant::now(), data.clone()));
        data
    }
}

// ---- Reading the answer ----

fn string(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn number(v: &Value, key: &str) -> Option<u64> {
    v.get(key)?.as_u64()
}

fn list<'a>(v: &'a Value, group: &str, key: &str) -> &'a [Value] {
    v.get(group)
        .and_then(|g| g.get(key))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn time(v: &Value, key: &str) -> Option<DateTime<Utc>> {
    let text = v.get(key)?.as_str()?;
    Some(DateTime::parse_from_rfc3339(text).ok()?.with_timezone(&Utc))
}

fn entry(key: String, at: Option<DateTime<Utc>>, author: String, text: String) -> Entry {
    Entry {
        message: Message {
            platform: Platform::Rumble,
            color: name_color(&author),
            author,
            text,
            parts: Vec::new(),
            time: at.map_or_else(chrono::Local::now, |t| t.with_timezone(&chrono::Local)),
            event: None,
            id: key.clone(),
            removal: None,
        },
        key,
        at,
    }
}

/// The viewer's name in `v` ("Someone" when Rumble gives none).
fn who(v: &Value, key: &str) -> String {
    Some(string(v, key))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Someone".into())
}

fn parse(body: &Value) -> Data {
    let mut entries = Vec::new();
    for f in list(body, "followers", "recent_followers") {
        let name = who(f, "username");
        let key = format!("follow|{name}|{}", string(f, "followed_on"));
        let mut e = entry(key, time(f, "followed_on"), name.clone(), "followed".into());
        e.message.event = Some(StreamEvent::new(StreamEventKind::Follow, name));
        entries.push(e);
    }
    for s in list(body, "subscribers", "recent_subscribers") {
        let name = who(s, "username");
        let key = format!("sub|{name}|{}", string(s, "subscribed_on"));
        let mut e = entry(
            key,
            time(s, "subscribed_on"),
            name.clone(),
            "subscribed".into(),
        );
        e.message.event = Some(StreamEvent::new(StreamEventKind::Sub, name));
        entries.push(e);
    }
    for g in list(body, "gifted_subs", "recent_gifted_subs") {
        let name = who(g, "purchased_by");
        let count = number(g, "total_gifts").unwrap_or(1).max(1);
        // Rumble gives gifts no time; `remaining_gifts` changes as they are claimed.
        let key = format!(
            "gift|{name}|{count}|{}|{}",
            string(g, "gift_type"),
            g.get("video_id").map(Value::to_string).unwrap_or_default()
        );
        let subs = if count == 1 { "sub" } else { "subs" };
        let mut e = entry(key, None, name.clone(), format!("gifted {count} {subs}"));
        e.message.event = Some(StreamEvent::new(StreamEventKind::Gift, name).amount(count as f64));
        entries.push(e);
    }
    let mut live = None;
    let streams = body.get("livestreams").and_then(Value::as_array);
    for s in streams.into_iter().flatten() {
        if s.get("is_live").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        live.get_or_insert(Live {
            watching: number(s, "watching_now"),
            likes: number(s, "likes"),
        });
        let rants = list(s, "chat", "recent_rants");
        let same = |a: &Value, b: &Value| {
            ["username", "text", "created_on"]
                .iter()
                .all(|k| a.get(k) == b.get(k))
        };
        for m in list(s, "chat", "recent_messages") {
            // A rant can be among the messages too.
            if rants.iter().any(|r| same(r, m)) {
                continue;
            }
            let (name, text) = (who(m, "username"), string(m, "text"));
            let key = format!("chat|{name}|{}|{text}", string(m, "created_on"));
            entries.push(entry(key, time(m, "created_on"), name, text));
        }
        for r in rants {
            let (name, text) = (who(r, "username"), string(r, "text"));
            let dollars = number(r, "amount_cents")
                .map(|c| c as f64 / 100.0)
                .or_else(|| r.get("amount_dollars").and_then(Value::as_f64))
                .unwrap_or(0.0);
            let amount = format!("${dollars:.2}");
            let key = format!("rant|{name}|{}|{amount}|{text}", string(r, "created_on"));
            let said = if text.is_empty() {
                format!("sent a {amount} rant")
            } else {
                format!("sent a {amount} rant: {text}")
            };
            let mut e = entry(key, time(r, "created_on"), name.clone(), said);
            e.message.event = Some(
                StreamEvent::new(StreamEventKind::Paid, name)
                    .amount(dollars)
                    .amount_text(amount)
                    .message(text),
            );
            entries.push(e);
        }
    }
    // Two of the same (someone sending "GG" twice in a second) are told apart by a count.
    let mut seen: HashMap<String, u32> = HashMap::new();
    for e in &mut entries {
        let n = seen.entry(e.key.clone()).or_default();
        *n += 1;
        if *n > 1 {
            e.key = format!("{}|{n}", e.key);
            e.message.id = e.key.clone();
        }
    }
    entries.sort_by_key(|e| e.at);
    Data {
        name: Some(string(body, "channel_name"))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| string(body, "username")),
        followers: body
            .get("followers")
            .and_then(|f| number(f, "num_followers")),
        subscribers: body
            .get("subscribers")
            .and_then(|s| number(s, "num_subscribers")),
        live,
        entries,
    }
}

// ---- Is the stream showing? ----

/// How long Clutch sends before asking whether Rumble shows the stream.
pub const SHOWING_AFTER: Duration = Duration::from_secs(60);

/// Where a creator sees their live streams and ends them.
pub const STREAMS_PAGE: &str = "https://rumble.com/account/live-streaming";

/// Whether Rumble still showed no live stream once Clutch had been sending for a minute.
/// `status`: whether Rumble showed one, and when it said so.
pub fn not_showing(since: Instant, status: Option<(bool, Instant)>) -> bool {
    status.is_some_and(|(live, at)| !live && at >= since + SHOWING_AFTER)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};

    pub fn sample() -> Value {
        json!({
            "now": 1766900000, "type": "channel", "user_id": "_abc", "max_num_results": 50,
            "followers": {
                "num_followers": 120, "num_followers_total": 150,
                "recent_followers": [{ "username": "newfan", "followed_on": "2026-12-28T02:51:00-05:00" }]
            },
            "subscribers": {
                "num_subscribers": 7,
                "recent_subscribers": [{ "username": "patron", "user": "patron", "amount_cents": 500,
                    "amount_dollars": 5, "subscribed_on": "2026-12-28T02:52:00-05:00" }]
            },
            "gifted_subs": { "num_gifted_subs": 5, "recent_gifted_subs": [
                { "total_gifts": 5, "gift_type": "rumble", "remaining_gifts": 3, "video_id": 99, "purchased_by": "santa" }
            ] },
            "livestreams": [{
                "id": "abc", "title": "Test", "is_live": true, "stream_key": "secret",
                "likes": 4, "dislikes": 0, "watching_now": 33,
                "chat": {
                    "recent_messages": [
                        { "username": "bob", "badges": [], "text": "GG", "created_on": "2026-12-28T02:50:02-05:00" },
                        { "username": "bob", "badges": [], "text": "GG", "created_on": "2026-12-28T02:50:02-05:00" },
                        { "username": "al", "badges": ["admin"], "text": "hello", "created_on": "2026-12-28T02:50:00-05:00" },
                        { "username": "rich", "badges": [], "text": "nice", "created_on": "2026-12-28T02:50:05-05:00" }
                    ],
                    "recent_rants": [
                        { "username": "rich", "badges": [], "text": "nice", "created_on": "2026-12-28T02:50:05-05:00",
                          "amount_cents": 250, "amount_dollars": 2.5 }
                    ]
                }
            }]
        })
    }

    #[test]
    fn numbers_chat_and_events_are_read() {
        let d = parse(&sample());
        assert_eq!((d.followers, d.subscribers), (Some(120), Some(7)));
        assert_eq!(
            d.live,
            Some(Live {
                watching: Some(33),
                likes: Some(4)
            })
        );
        let chat: Vec<&str> = d
            .entries
            .iter()
            .filter(|e| e.message.event.is_none())
            .map(|e| e.message.text.as_str())
            .collect();
        assert_eq!(
            chat,
            ["hello", "GG", "GG"],
            "oldest first, the rant left out"
        );
        let keys: std::collections::HashSet<&str> =
            d.entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys.len(), d.entries.len(), "every entry has its own key");
        let event = |k: StreamEventKind| {
            d.entries
                .iter()
                .find_map(|e| e.message.event.clone().filter(|x| x.kind == k))
                .unwrap()
        };
        let rant = event(StreamEventKind::Paid);
        assert_eq!(rant.amount_text.as_deref(), Some("$2.50"));
        assert_eq!(rant.message.as_deref(), Some("nice"));
        assert_eq!(event(StreamEventKind::Follow).name, "newfan");
        assert_eq!(event(StreamEventKind::Sub).name, "patron");
        assert_eq!(event(StreamEventKind::Gift).amount, Some(5.0));
    }

    #[test]
    fn claimed_gifts_are_the_same_gift() {
        let mut later = sample();
        later["gifted_subs"]["recent_gifted_subs"][0]["remaining_gifts"] = json!(0);
        let gift = |v: &Value| {
            parse(v)
                .entries
                .into_iter()
                .find(|e| e.key.starts_with("gift"))
                .unwrap()
                .key
        };
        assert_eq!(gift(&sample()), gift(&later));
    }

    #[test]
    fn missing_parts_are_fine() {
        let d = parse(&json!({ "livestreams": [] }));
        assert!(d.live.is_none() && d.entries.is_empty() && d.followers.is_none());
        let off = parse(
            &json!({ "livestreams": [{ "is_live": false, "watching_now": 3 }], "followers": null }),
        );
        assert!(off.live.is_none());
    }

    #[test]
    fn only_rumble_links_are_taken() {
        assert!(check_link(" https://rumble.com/-livestream-api/get-data?key=x ").is_ok());
        for bad in [
            "",
            "https://rumble.com",
            "http://rumble.com/-livestream-api/get-data?key=x",
            "https://rumble.com.evil.example/api?key=x",
            "https://rumble.com@evil.example/api?key=x",
            "https://evil.example/https://rumble.com/",
            "https://rumble.com/a b",
        ] {
            assert!(check_link(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rumble_servers_are_recognised() {
        assert!(is_ingest("rtmp://studio-rtmp.rumble.com/live"));
        assert!(is_ingest("rtmp://rtmp.rumble.com:1935/live/"));
        assert!(!is_ingest("rtmp://notrumble.com/live"));
        assert!(!is_ingest("rtmp://live.twitch.tv/rumble.com"));
        assert!(!is_ingest(""));
    }

    #[test]
    fn the_link_stays_out_of_debug_text() {
        let a = RumbleAccount {
            link: "https://rumble.com/x?key=SECRET".into(),
            ..Default::default()
        };
        assert!(!format!("{a:?}").contains("SECRET"));
        assert!(!serde_json::to_string(&a).unwrap().contains("SECRET"));
    }

    /// Answers one request with `status` and `body`.
    fn serve(status: &str, body: String) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/api?key=x", listener.local_addr().unwrap());
        let status = status.to_owned();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.read(&mut [0u8; 4096]);
            let _ = write!(
                s,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        });
        url
    }

    #[test]
    fn answers_become_data_or_a_reason() {
        let good = fetch(&serve("200 OK", sample().to_string())).unwrap();
        assert!(good.live.is_some());
        let of = |status: &str, body: &str| fetch(&serve(status, body.into())).unwrap_err();
        assert_eq!(of("403 Forbidden", "{}"), Problem::Refused);
        assert_eq!(of("200 OK", "<html>"), Problem::Refused);
        assert_eq!(of("200 OK", "{}"), Problem::Refused);
        assert_eq!(of("503 Busy", "{}"), Problem::Unreachable);
        assert_eq!(of("429 Slow down", "{}"), Problem::Unreachable);
    }

    #[test]
    fn a_stream_rumble_does_not_show_is_noticed_after_a_minute() {
        let since = Instant::now();
        let at = |s: u64| since + Duration::from_secs(s);
        assert!(!not_showing(since, None), "not connected, or no answer");
        assert!(!not_showing(since, Some((false, at(30)))), "too soon");
        assert!(!not_showing(since, Some((true, at(70)))));
        assert!(not_showing(since, Some((false, at(61)))));
    }
}
