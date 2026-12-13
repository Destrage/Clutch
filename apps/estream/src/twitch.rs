//! Twitch account: device code sign-in and the Helix API (viewer count, who's in chat).
//!
//! Clutch is a public client: the Client ID ships in the app and there is no client secret.
//! Tokens are saved encrypted (see [`crate::secret`]) and renewed in the background.

use crate::http::{agent, get_bearer, post_form, post_json_bearer, send_json_bearer, text};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const CLIENT_ID: &str = "5t3ur0gkcowdbgst7zo0415yo1quzo";
/// The chatters list, replying from Clutch's chat, follows, subs and cheers in it, and the title
/// and category from the Go live window (viewer counts need no scope).
const SCOPES: &str = "moderator:read:chatters user:write:chat moderator:read:followers channel:read:subscriptions bits:read channel:read:stream_key channel:manage:broadcast";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";

/// A connected Twitch account. The tokens live in memory only; they are saved encrypted.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TwitchAccount {
    pub login: String,
    pub user_id: String,
    #[serde(skip)]
    pub access: String,
    #[serde(skip)]
    pub refresh: String,
    pub access_protected: String,
    pub refresh_protected: String,
}

impl TwitchAccount {
    fn set_tokens(&mut self, access: &str, refresh: &str) {
        self.access = access.to_owned();
        self.refresh = refresh.to_owned();
        self.access_protected = crate::secret::protect(access);
        self.refresh_protected = crate::secret::protect(refresh);
    }

    /// Decrypts the saved tokens (after loading settings).
    pub fn unprotect(&mut self) {
        self.access = crate::secret::unprotect(&self.access_protected);
        self.refresh = crate::secret::unprotect(&self.refresh_protected);
    }
}

/// Who a token belongs to: `(login, user_id)`.
fn validate(access: &str) -> Result<(String, String), String> {
    let mut response = agent()
        .get("https://id.twitch.tv/oauth2/validate")
        .header("Authorization", &format!("OAuth {access}"))
        .call()
        .map_err(|e| e.to_string())?;
    let body: Value = response.body_mut().read_json().map_err(|e| e.to_string())?;
    let login = text(&body, "login");
    if login.is_empty() {
        return Err("Twitch didn't accept the sign-in".into());
    }
    Ok((login, text(&body, "user_id")))
}

// ---- Connecting ----

/// Where a sign-in is.
#[derive(Clone, Debug, PartialEq)]
pub enum Connect {
    Starting,
    /// The user enters `code` at `uri` (which already carries it).
    Code {
        code: String,
        uri: String,
    },
    Done(TwitchAccount),
    Failed(String),
}

/// A sign-in in progress (device code flow), run in the background. Dropping it cancels it.
pub struct Connecting {
    state: Arc<Mutex<Connect>>,
    cancel: Arc<AtomicBool>,
}

impl Connecting {
    pub fn start() -> Self {
        let state = Arc::new(Mutex::new(Connect::Starting));
        let cancel = Arc::new(AtomicBool::new(false));
        let (s, c) = (state.clone(), cancel.clone());
        let _ = std::thread::Builder::new()
            .name("estream-twitch-connect".into())
            .spawn(move || {
                let result = sign_in(&s, &c);
                if !c.load(Ordering::Acquire)
                    && let Ok(mut state) = s.lock()
                {
                    *state = match result {
                        Ok(account) => Connect::Done(account),
                        Err(e) => Connect::Failed(e),
                    };
                }
            });
        Self { state, cancel }
    }

    pub fn state(&self) -> Connect {
        self.state
            .lock()
            .map(|s| s.clone())
            .unwrap_or(Connect::Starting)
    }
}

impl Drop for Connecting {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

fn sign_in(state: &Mutex<Connect>, cancel: &AtomicBool) -> Result<TwitchAccount, String> {
    let (status, body) = post_form(
        "https://id.twitch.tv/oauth2/device",
        &[("client_id", CLIENT_ID), ("scopes", SCOPES)],
    )?;
    let device_code = text(&body, "device_code");
    if status != 200 || device_code.is_empty() {
        return Err(format!("Twitch refused the sign-in ({})", message(&body)));
    }
    let expires = Instant::now()
        + Duration::from_secs(
            body.get("expires_in")
                .and_then(Value::as_u64)
                .unwrap_or(1800),
        );
    let mut interval = body.get("interval").and_then(Value::as_u64).unwrap_or(5);
    if let Ok(mut s) = state.lock() {
        *s = Connect::Code {
            code: text(&body, "user_code"),
            uri: text(&body, "verification_uri"),
        };
    }
    loop {
        // Wait in small steps so cancelling is quick.
        let until = Instant::now() + Duration::from_secs(interval);
        while Instant::now() < until {
            if cancel.load(Ordering::Acquire) {
                return Err("Cancelled".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        if Instant::now() >= expires {
            return Err("The code expired before it was entered. Try again.".into());
        }
        let (status, body) = post_form(
            "https://id.twitch.tv/oauth2/token",
            &[
                ("client_id", CLIENT_ID),
                ("scopes", SCOPES),
                ("device_code", &device_code),
                ("grant_type", DEVICE_GRANT),
            ],
        )?;
        if status == 200 {
            let access = text(&body, "access_token");
            let (login, user_id) = validate(&access)?;
            let mut account = TwitchAccount {
                login,
                user_id,
                ..Default::default()
            };
            account.set_tokens(&access, &text(&body, "refresh_token"));
            return Ok(account);
        }
        match message(&body).as_str() {
            "authorization_pending" => {}
            "slow_down" => interval += 5,
            "access_denied" => return Err("The sign-in was declined on Twitch".into()),
            other => return Err(format!("Twitch sign-in failed ({other})")),
        }
    }
}

fn message(body: &Value) -> String {
    let m = text(body, "message");
    if m.is_empty() { text(body, "error") } else { m }
}

// ---- Using the account ----

/// The account shared by the UI and the background fetches, which renew its token.
pub type Session = crate::account::Session<TwitchAccount>;

impl Session {
    /// GETs a Helix API path, renewing the token once if it has expired.
    fn helix(&self, path: &str) -> Option<Value> {
        let account = self.account()?;
        let url = format!("https://api.twitch.tv/helix/{path}");
        let headers = [("Client-Id", CLIENT_ID)];
        let (mut status, mut body) = get_bearer(&url, &account.access, &headers)?;
        if status == 401 {
            let renewed = self.renew(&account)?;
            (status, body) = get_bearer(&url, &renewed.access, &headers)?;
        }
        if status != 200 {
            tracing::debug!(status, path, "Twitch API");
            return None;
        }
        Some(body)
    }

    fn renew(&self, old: &TwitchAccount) -> Option<TwitchAccount> {
        let (status, body) = post_form(
            "https://id.twitch.tv/oauth2/token",
            &[
                ("client_id", CLIENT_ID),
                ("grant_type", "refresh_token"),
                ("refresh_token", &old.refresh),
            ],
        )
        .ok()?;
        let renewed = if status == 200 {
            let mut account = old.clone();
            account.set_tokens(&text(&body, "access_token"), &text(&body, "refresh_token"));
            Some(account)
        } else {
            tracing::warn!(status, "Twitch sign-in could not be renewed");
            None
        };
        self.renewed(old, renewed)
    }

    /// The live viewer count for a channel (`None` when offline, unknown or not connected).
    pub fn viewers(&self, channel: &str) -> Option<u64> {
        let login = self.channel_login(channel)?;
        let body = self.helix(&format!("streams?user_login={login}"))?;
        stream_viewers(&body)
    }

    /// The connected channel's follower count.
    pub fn followers(&self) -> Option<u64> {
        let id = self.account()?.user_id;
        let body = self.helix(&format!("channels/followers?broadcaster_id={id}&first=1"))?;
        body["total"].as_u64()
    }

    /// The connected channel's subscriber count (affiliates and partners; `None` otherwise).
    pub fn subscribers(&self) -> Option<u64> {
        let id = self.account()?.user_id;
        let body = self.helix(&format!("subscriptions?broadcaster_id={id}&first=1"))?;
        body["total"].as_u64()
    }

    /// Who is in the connected account's own chat: `(total, names)`. Other channels' lists
    /// need moderator rights, so they report nothing.
    pub fn chatters(&self, channel: &str) -> Option<(u64, Vec<String>)> {
        let account = self.account()?;
        let login = self.channel_login(channel)?;
        if !login.eq_ignore_ascii_case(&account.login) {
            return None;
        }
        let id = &account.user_id;
        let body = self.helix(&format!(
            "chat/chatters?broadcaster_id={id}&moderator_id={id}&first=1000"
        ))?;
        chatter_list(&body)
    }

    /// The connected channel's stream key (the server stays Twitch's usual one).
    pub fn stream_key(&self) -> Result<String, String> {
        let account = self
            .account()
            .ok_or("Connect Twitch in Settings → Stream first")?;
        let body = self
            .helix(&format!("streams/key?broadcaster_id={}", account.user_id))
            .ok_or("Connect Twitch again in Settings → Stream to get the stream key")?;
        body.get("data")
            .and_then(|d| d.get(0))
            .map(|d| text(d, "stream_key"))
            .filter(|k| !k.is_empty())
            .ok_or_else(|| "Twitch didn't give a stream key".to_owned())
    }

    /// Sends a message to a channel's chat as the connected account.
    pub fn send_chat(&self, channel: &str, message: &str) -> Result<(), String> {
        let account = self
            .account()
            .ok_or("Connect Twitch in Settings → Stream to reply there")?;
        let login = self
            .channel_login(channel)
            .ok_or("Twitch: no channel set")?;
        let broadcaster = self
            .helix(&format!("users?login={login}"))
            .and_then(|b| Some(text(b.get("data")?.get(0)?, "id")))
            .filter(|id| !id.is_empty())
            .ok_or("Couldn't find the Twitch channel")?;
        let body = serde_json::json!({
            "broadcaster_id": broadcaster,
            "sender_id": account.user_id,
            "message": message,
        });
        let url = "https://api.twitch.tv/helix/chat/messages";
        let headers = [("Client-Id", CLIENT_ID)];
        let (mut status, mut reply) = post_json_bearer(url, &account.access, &headers, &body)
            .ok_or("Couldn't reach Twitch")?;
        if status == 401
            && let Some(renewed) = self.renew(&account)
        {
            (status, reply) = post_json_bearer(url, &renewed.access, &headers, &body)
                .ok_or("Couldn't reach Twitch")?;
        }
        match status {
            200 => {
                // Twitch can accept the call and still hold the message back (AutoMod, rules).
                let sent = reply
                    .get("data")
                    .and_then(|d| d.get(0))
                    .and_then(|d| d.get("is_sent"))
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                if sent {
                    Ok(())
                } else {
                    Err("Twitch held the message back (the channel's chat rules)".into())
                }
            }
            401 | 403 => {
                Err("Connect Twitch again in Settings → Stream to reply from Clutch".into())
            }
            _ => Err(format!(
                "Twitch didn't send it ({})",
                crate::http::error_message(&reply)
            )),
        }
    }

    /// Asks Twitch to send the connected channel's follows, subs, gifts, cheers and raids to an
    /// EventSub WebSocket session. `Err(true)` when the sign-in lacks the permission for them.
    pub fn subscribe_events(&self, session_id: &str) -> Result<(), bool> {
        let account = self.account().ok_or(true)?;
        let id = account.user_id.clone();
        let types = [
            (
                "channel.follow",
                "2",
                serde_json::json!({ "broadcaster_user_id": id, "moderator_user_id": id }),
            ),
            (
                "channel.subscribe",
                "1",
                serde_json::json!({ "broadcaster_user_id": id }),
            ),
            (
                "channel.subscription.message",
                "1",
                serde_json::json!({ "broadcaster_user_id": id }),
            ),
            (
                "channel.subscription.gift",
                "1",
                serde_json::json!({ "broadcaster_user_id": id }),
            ),
            (
                "channel.cheer",
                "1",
                serde_json::json!({ "broadcaster_user_id": id }),
            ),
            (
                "channel.raid",
                "1",
                serde_json::json!({ "to_broadcaster_user_id": id }),
            ),
        ];
        let url = "https://api.twitch.tv/helix/eventsub/subscriptions";
        let headers = [("Client-Id", CLIENT_ID)];
        let mut token = account.access.clone();
        for (kind, version, condition) in types {
            let body = serde_json::json!({
                "type": kind,
                "version": version,
                "condition": condition,
                "transport": { "method": "websocket", "session_id": session_id },
            });
            let (mut status, _) = post_json_bearer(url, &token, &headers, &body).ok_or(false)?;
            if status == 401 {
                token = self.renew(&account).ok_or(true)?.access;
                (status, _) = post_json_bearer(url, &token, &headers, &body).ok_or(false)?;
            }
            match status {
                200..=299 | 409 => {}
                401 | 403 => return Err(true),
                other => tracing::debug!(status = other, kind, "Twitch event subscription"),
            }
        }
        Ok(())
    }

    /// The destination's channel, or the connected account's when none is set.
    fn channel_login(&self, channel: &str) -> Option<String> {
        crate::chat::twitch_login(channel)
            .or_else(|| self.account().map(|a| a.login))
            .filter(|l| !l.is_empty())
            .map(|l| l.to_ascii_lowercase())
    }

    /// The connected channel's title, category, tags and language.
    pub fn channel_details(&self) -> Result<ChannelDetails, String> {
        let account = self
            .account()
            .ok_or("Connect Twitch in Settings → Stream first")?;
        let body = self
            .helix(&format!("channels?broadcaster_id={}", account.user_id))
            .ok_or("Couldn't read your Twitch channel")?;
        details_of(&body).ok_or_else(|| "Couldn't read your Twitch channel".into())
    }

    /// Saves the connected channel's title, category, tags and language.
    pub fn set_channel_details(&self, details: &ChannelDetails) -> Result<(), String> {
        let account = self
            .account()
            .ok_or("Connect Twitch in Settings → Stream first")?;
        if let Some(problem) = details.tags.iter().find_map(|t| tag_problem(t)) {
            return Err(problem);
        }
        let url = format!(
            "https://api.twitch.tv/helix/channels?broadcaster_id={}",
            account.user_id
        );
        let headers = [("Client-Id", CLIENT_ID)];
        let body = channel_update(details);
        let (mut status, mut reply) =
            send_json_bearer("PATCH", &url, &account.access, &headers, &body)
                .ok_or("Couldn't reach Twitch")?;
        if status == 401
            && let Some(renewed) = self.renew(&account)
        {
            (status, reply) = send_json_bearer("PATCH", &url, &renewed.access, &headers, &body)
                .ok_or("Couldn't reach Twitch")?;
        }
        match status {
            200..=299 => Ok(()),
            401 | 403 => Err(
                "Connect Twitch again in Settings → Stream to change your title from Clutch".into(),
            ),
            _ => Err(format!(
                "Twitch didn't save the title ({})",
                crate::http::error_message(&reply)
            )),
        }
    }

    /// Twitch categories (games) matching `query`: (id, name).
    pub fn search_categories(&self, query: &str) -> Result<Vec<(String, String, String)>, String> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let body = self
            .helix(&format!(
                "search/categories?query={}&first=20",
                crate::oauth::encode(query.trim())
            ))
            .ok_or("Couldn't search Twitch's categories")?;
        Ok(categories_of(&body))
    }
}

// ---- Channel details (the Go live window) ----

/// What viewers see about the channel's stream.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelDetails {
    pub title: String,
    /// Twitch's category (game) id and name; "" for none.
    pub category_id: String,
    pub category: String,
    pub tags: Vec<String>,
    /// The broadcaster language, as an ISO 639-1 code ("en"), or "other".
    pub language: String,
}

/// Twitch takes at most 10 tags.
pub const MAX_TAGS: usize = 10;

/// What's wrong with a tag, if anything: at most 25 characters, letters and digits only.
pub fn tag_problem(tag: &str) -> Option<String> {
    if tag.is_empty() {
        Some("A Twitch tag can't be empty".into())
    } else if tag.chars().count() > 25 {
        Some(format!(
            "The Twitch tag \"{tag}\" is longer than 25 characters"
        ))
    } else if !tag.chars().all(char::is_alphanumeric) {
        Some(format!(
            "The Twitch tag \"{tag}\" can only have letters and numbers"
        ))
    } else {
        None
    }
}

fn details_of(body: &Value) -> Option<ChannelDetails> {
    let c = body.get("data")?.get(0)?;
    Some(ChannelDetails {
        title: text(c, "title"),
        category_id: text(c, "game_id"),
        category: text(c, "game_name"),
        tags: c["tags"]
            .as_array()
            .map(|t| {
                t.iter()
                    .filter_map(|t| t.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
        language: text(c, "broadcaster_language"),
    })
}

fn channel_update(details: &ChannelDetails) -> Value {
    let mut body = serde_json::json!({
        "title": details.title,
        "game_id": details.category_id,
        "tags": details.tags.iter().take(MAX_TAGS).collect::<Vec<_>>(),
    });
    if !details.language.is_empty() {
        body["broadcaster_language"] = details.language.clone().into();
    }
    body
}

/// `(id, name, box art address)` for each category found.
fn categories_of(body: &Value) -> Vec<(String, String, String)> {
    body["data"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|c| (text(c, "id"), text(c, "name"), text(c, "box_art_url")))
                .filter(|(id, _, _)| !id.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn stream_viewers(body: &Value) -> Option<u64> {
    body.get("data")?.get(0)?.get("viewer_count")?.as_u64()
}

fn chatter_list(body: &Value) -> Option<(u64, Vec<String>)> {
    let names: Vec<String> = body
        .get("data")?
        .as_array()?
        .iter()
        .filter_map(|c| {
            c.get("user_name")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect();
    let total = body
        .get("total")
        .and_then(Value::as_u64)
        .unwrap_or(names.len() as u64);
    Some((total, names))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewers_come_from_the_live_stream() {
        let live = serde_json::json!({ "data": [{ "user_login": "x", "viewer_count": 41 }] });
        assert_eq!(stream_viewers(&live), Some(41));
        let offline = serde_json::json!({ "data": [] });
        assert_eq!(stream_viewers(&offline), None);
    }

    #[test]
    fn chatters_have_names_and_a_total() {
        let body = serde_json::json!({
            "data": [{ "user_login": "a", "user_name": "A" }, { "user_login": "b", "user_name": "B" }],
            "total": 7
        });
        assert_eq!(chatter_list(&body), Some((7, vec!["A".into(), "B".into()])));
    }

    #[test]
    fn tokens_are_not_saved_in_plain_text() {
        let mut account = TwitchAccount {
            login: "me".into(),
            ..Default::default()
        };
        account.set_tokens("access-token", "refresh-token");
        let json = serde_json::to_string(&account).unwrap();
        assert!(!json.contains("access-token") && !json.contains("refresh-token"));
    }

    #[test]
    fn channel_details_are_read_and_written() {
        let body = serde_json::json!({ "data": [{
            "broadcaster_id": "1", "title": "Ranked", "game_id": "509658",
            "game_name": "Just Chatting", "tags": ["English", "Chill"],
            "broadcaster_language": "en"
        }]});
        let details = details_of(&body).unwrap();
        assert_eq!(
            details,
            ChannelDetails {
                title: "Ranked".into(),
                category_id: "509658".into(),
                category: "Just Chatting".into(),
                tags: vec!["English".into(), "Chill".into()],
                language: "en".into(),
            }
        );
        let update = channel_update(&details);
        assert_eq!(update["game_id"], "509658");
        assert_eq!(update["tags"][1], "Chill");
        assert_eq!(update["broadcaster_language"], "en");
        assert!(update.get("game_name").is_none());
    }

    #[test]
    fn tags_are_checked() {
        assert_eq!(tag_problem("English"), None);
        assert_eq!(tag_problem("日本語"), None);
        assert!(tag_problem("two words").is_some());
        assert!(tag_problem("no-dash").is_some());
        assert!(tag_problem(&"a".repeat(26)).is_some());
        assert!(tag_problem("").is_some());
    }

    #[test]
    fn categories_come_from_the_search() {
        let body = serde_json::json!({ "data": [
            { "id": "32982", "name": "Grand Theft Auto V",
              "box_art_url": "https://static-cdn.jtvnw.net/ttv-boxart/32982-52x72.jpg" },
            { "id": "", "name": "broken" }
        ]});
        assert_eq!(
            categories_of(&body),
            vec![(
                "32982".into(),
                "Grand Theft Auto V".into(),
                "https://static-cdn.jtvnw.net/ttv-boxart/32982-52x72.jpg".into()
            )]
        );
    }
}
