//! The YouTube Data API quota every copy of Clutch shares (10,000 units a day unless Google grants
//! more; a new day starts at midnight Pacific time). Clutch counts the units this copy spends,
//! from the published cost of each call, and after Google says the quota is used up it pauses its
//! own polling (chat, viewer counts, channel numbers) until the reset. Calls the user starts still
//! go out and get the plain "used up" message.
//!
//! Costs: <https://developers.google.com/youtube/v3/determine_quota_cost>.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Usage {
    /// The Pacific day `units` belongs to.
    day: Option<NaiveDate>,
    units: u64,
    /// Polling waits until then after Google said the quota is used up.
    #[serde(default)]
    paused_until: Option<DateTime<Utc>>,
}

impl Usage {
    /// Adds `units` spent at `now`, starting over on a new Pacific day.
    fn add(&mut self, units: u64, now: DateTime<Utc>) {
        let day = pacific_day(now);
        if self.day != Some(day) {
            self.day = Some(day);
            self.units = 0;
        }
        self.units += units;
    }

    fn today(&self, now: DateTime<Utc>) -> u64 {
        if self.day == Some(pacific_day(now)) {
            self.units
        } else {
            0
        }
    }

    fn paused(&self, now: DateTime<Utc>) -> bool {
        self.paused_until.is_some_and(|until| now < until)
    }
}

/// Loaded from disk on first use (`None` until then).
static USAGE: Mutex<Option<Usage>> = Mutex::new(None);

fn file() -> PathBuf {
    crate::settings::Paths::new()
        .root
        .join("youtube-usage.json")
}

fn with_usage<T>(f: impl FnOnce(&mut Usage) -> T) -> T {
    let mut guard = USAGE.lock().unwrap_or_else(|e| e.into_inner());
    let usage = guard.get_or_insert_with(|| {
        std::fs::read(file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    });
    f(usage)
}

fn save(usage: &Usage) {
    if let Ok(json) = serde_json::to_vec_pretty(usage) {
        let _ = std::fs::write(file(), json);
    }
}

/// Whether `url` is a YouTube Data API call (the only ones that count).
pub fn is_youtube_api(url: &str) -> bool {
    url.contains("googleapis.com/youtube/v3/") || url.contains("googleapis.com/upload/youtube/v3/")
}

/// The units a call costs: reading chat 5, sending a chat message 20, changing a video or its
/// thumbnail 50, uploading a video 1,600,
/// everything else Clutch uses 1.
pub fn cost(method: &str, url: &str) -> u64 {
    let path = url
        .split("/youtube/v3/")
        .nth(1)
        .unwrap_or_default()
        .split('?')
        .next()
        .unwrap_or_default();
    match (method, path) {
        (_, "liveChat/messages/stream") | ("GET", "liveChat/messages") => 5,
        ("POST", "liveChat/messages") => 20,
        ("PUT", "videos") | ("POST", "thumbnails/set") => 50,
        // Uploading a video.
        ("POST", "videos") => 1600,
        _ => 1,
    }
}

/// Counts a call to `url` that YouTube answered with `status`, and pauses polling when the
/// reply says the quota is used up. Other URLs are ignored.
pub fn record(method: &str, url: &str, status: u16, quota_exceeded: bool) {
    if !is_youtube_api(url) {
        return;
    }
    let now = Utc::now();
    let units = cost(method, url);
    with_usage(|usage| {
        let before = usage.today(now);
        usage.add(units, now);
        // A line in the log for every 500 units, for real per-stream numbers.
        if before / 500 != usage.units / 500 {
            tracing::info!(units = usage.units, "YouTube API units used today");
        }
        if quota_exceeded {
            pause_until_reset(usage, now, status);
        }
        save(usage);
    });
}

/// Google said the quota is used up (for a call already counted): pause polling until the reset.
pub fn used_up() {
    let now = Utc::now();
    with_usage(|usage| {
        pause_until_reset(usage, now, 403);
        save(usage);
    });
}

fn pause_until_reset(usage: &mut Usage, now: DateTime<Utc>, status: u16) {
    if !usage.paused(now) {
        let until = crate::http::pacific_midnight_after(now);
        usage.paused_until = Some(until);
        tracing::warn!(%until, status, "YouTube quota used up: polling paused until the reset");
    }
}

/// Another Google project is in use now: its quota isn't the one that ran out.
pub fn project_changed() {
    with_usage(|usage| {
        usage.paused_until = None;
        save(usage);
    });
}

/// Whether Clutch's own YouTube polling should wait (the quota is used up until the reset).
pub fn paused() -> bool {
    with_usage(|usage| usage.paused(Utc::now()))
}

/// When polling may start again, while it is paused.
pub fn paused_until() -> Option<DateTime<Utc>> {
    let now = Utc::now();
    with_usage(|usage| usage.paused_until.filter(|until| now < *until))
}

/// Units this copy of Clutch spent today (Pacific day).
pub fn today() -> u64 {
    with_usage(|usage| usage.today(Utc::now()))
}

/// The line under Connect YouTube: today's units, or when a used-up quota starts again. `own`:
/// the user's own Google project is in use (its quota isn't shared).
pub fn summary(own: bool) -> String {
    let whose = if own {
        "your Google project's"
    } else {
        "Clutch's"
    };
    if let Some(until) = paused_until() {
        return format!(
            "{} daily YouTube limit is used up. Chat, viewer counts and channel numbers wait until {}.",
            capitalized(whose),
            until.with_timezone(&chrono::Local).format("%-I:%M %p")
        );
    }
    let limit = if own {
        "of your project's 10,000 a day"
    } else {
        "the daily limit is shared by every Clutch"
    };
    match today() {
        0 => String::new(),
        1 => format!("YouTube API use today from this PC: 1 unit ({limit})."),
        units => format!(
            "YouTube API use today from this PC: about {} units ({limit}).",
            thousands(units)
        ),
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// `1240` as "1,240".
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The Pacific calendar day at `now`.
fn pacific_day(now: DateTime<Utc>) -> NaiveDate {
    // The day ends at the next Pacific midnight; the day before it is today.
    let next = crate::http::pacific_midnight_after(now);
    (next - chrono::Duration::hours(12)).date_naive()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    const API: &str = "https://www.googleapis.com/youtube/v3";

    #[test]
    fn costs_follow_the_published_table() {
        assert_eq!(
            cost("GET", &format!("{API}/liveChat/messages?liveChatId=x")),
            5
        );
        assert_eq!(
            cost(
                "GET",
                "https://youtube.googleapis.com/youtube/v3/liveChat/messages/stream?x=1"
            ),
            5
        );
        assert_eq!(
            cost("POST", &format!("{API}/liveChat/messages?part=snippet")),
            20
        );
        assert_eq!(cost("PUT", &format!("{API}/videos?part=snippet")), 50);
        assert_eq!(
            cost(
                "POST",
                "https://www.googleapis.com/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status"
            ),
            1600
        );
        assert_eq!(
            cost(
                "POST",
                "https://www.googleapis.com/upload/youtube/v3/thumbnails/set?videoId=x"
            ),
            50
        );
        assert_eq!(
            cost("POST", &format!("{API}/liveBroadcasts?part=snippet")),
            1
        );
        assert_eq!(
            cost("GET", &format!("{API}/videos?part=liveStreamingDetails")),
            1
        );
        assert!(!is_youtube_api("https://api.twitch.tv/helix/streams"));
    }

    #[test]
    fn the_count_starts_over_on_a_new_pacific_day() {
        let at = |d, h| Utc.with_ymd_and_hms(2026, 12, d, h, 0, 0).unwrap();
        let mut usage = Usage::default();
        // 11 PM PST on Dec 13 is 07:00 UTC on Dec 14; midnight PST is 08:00 UTC.
        usage.add(100, at(14, 7));
        assert_eq!(usage.today(at(14, 7)), 100);
        usage.add(5, at(14, 9));
        assert_eq!(usage.today(at(14, 9)), 5);
        assert_eq!(usage.today(at(15, 9)), 0);
    }

    #[test]
    fn units_read_with_commas() {
        assert_eq!(thousands(5), "5");
        assert_eq!(thousands(1240), "1,240");
        assert_eq!(thousands(1_000_000), "1,000,000");
    }

    #[test]
    fn the_pause_ends_at_the_reset() {
        let at = |d, h| Utc.with_ymd_and_hms(2026, 12, d, h, 0, 0).unwrap();
        let usage = Usage {
            paused_until: Some(at(14, 8)),
            ..Default::default()
        };
        assert!(usage.paused(at(14, 7)));
        assert!(!usage.paused(at(14, 8)));
    }
}
