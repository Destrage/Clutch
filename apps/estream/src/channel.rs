//! Channel variables (see `estream_project::variables::CHANNEL`): viewer counts from the Live
//! deck, follower, subscriber and like counts fetched in the background, and the latest
//! supporters, this stream's totals and the current event from the stream events.

use crate::livechat::Platform;
use crate::livechat::event::{StreamEvent, StreamEventKind};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often counts are fetched while live (once at start, and when asked, otherwise). YouTube's
/// calls come out of the daily quota every Clutch shares, so not more often than this.
const EVERY: Duration = Duration::from_secs(300);

/// The accounts the counts are fetched with.
#[derive(Clone)]
pub struct Accounts {
    pub twitch: crate::twitch::Session,
    pub youtube: crate::youtube::Session,
    pub kick: crate::kick::Session,
    pub rumble: crate::rumble::Session,
}

/// What the background fetch asks for and finds.
#[derive(Default)]
struct Shared {
    live: bool,
    /// The YouTube live video, for its likes.
    video: Option<String>,
    /// Counts found by the last fetch, waiting for the app to take them.
    found: Option<Vec<(&'static str, u64)>>,
}

pub struct Channel {
    values: BTreeMap<String, String>,
    /// When each value last changed (shown on the Variables page).
    updated: BTreeMap<String, chrono::DateTime<chrono::Local>>,
    shared: Arc<Mutex<Shared>>,
    wake: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl Channel {
    pub fn start(accounts: Accounts) -> Self {
        let channel = Self {
            values: BTreeMap::new(),
            updated: BTreeMap::new(),
            shared: Arc::new(Mutex::new(Shared::default())),
            wake: Arc::new(AtomicBool::new(true)),
            stop: Arc::new(AtomicBool::new(false)),
        };
        let (shared, wake, stop) = (
            channel.shared.clone(),
            channel.wake.clone(),
            channel.stop.clone(),
        );
        let _ = std::thread::Builder::new()
            .name("estream-channel".into())
            .spawn(move || {
                let mut last: Option<Instant> = None;
                while !stop.load(Ordering::Acquire) {
                    let (live, video) = shared
                        .lock()
                        .map(|s| (s.live, s.video.clone()))
                        .unwrap_or_default();
                    let due = wake.swap(false, Ordering::AcqRel)
                        || (live && last.is_none_or(|at| at.elapsed() >= EVERY));
                    if due {
                        let found = fetch(&accounts, video.as_deref());
                        if let Ok(mut s) = shared.lock() {
                            s.found = Some(found);
                        }
                        last = Some(Instant::now());
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
            });
        channel
    }

    /// Fetches the counts again soon (after connecting an account).
    pub fn refresh(&self) {
        self.wake.store(true, Ordering::Release);
    }

    /// Every value by name (only those known so far).
    pub fn values(&self) -> &BTreeMap<String, String> {
        &self.values
    }

    /// Variable `name`'s value ("" when not known yet).
    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    /// When `name` last changed, as the user reads the clock ("" never).
    pub fn updated(&self, name: &str) -> String {
        self.updated
            .get(name)
            .map(|t| t.format("%-I:%M %p").to_string())
            .unwrap_or_default()
    }

    /// Whether streaming, and the YouTube live video; takes the counts fetched since. A stream
    /// starting sets this stream's totals to 0. Returns the names whose value changed.
    pub fn tick(&mut self, live: bool, video: Option<String>) -> Vec<&'static str> {
        let mut started = false;
        let found = match self.shared.lock() {
            Ok(mut s) => {
                started = live && !s.live;
                if s.live != live || s.video != video {
                    // Fetch at once when a stream starts or its video becomes known.
                    if live && (!s.live || s.video.is_none() && video.is_some()) {
                        self.wake.store(true, Ordering::Release);
                    }
                    s.live = live;
                    s.video = video;
                }
                s.found.take()
            }
            Err(_) => None,
        };
        let mut changed = if started {
            self.new_stream()
        } else {
            Vec::new()
        };
        for (name, n) in found.unwrap_or_default() {
            if self.set(name, n.to_string()) {
                changed.push(name);
            }
        }
        changed
    }

    /// The live viewer counts per platform (`None` where none is live or reported). Returns the
    /// names whose value changed.
    pub fn set_viewers(
        &mut self,
        youtube: Option<u64>,
        twitch: Option<u64>,
        kick: Option<u64>,
        rumble: Option<u64>,
    ) -> Vec<&'static str> {
        let total = [youtube, twitch, kick, rumble]
            .into_iter()
            .flatten()
            .sum::<u64>();
        let any = youtube.or(twitch).or(kick).or(rumble).is_some();
        let mut changed = Vec::new();
        for (name, n) in [
            ("viewers.youtube", youtube),
            ("viewers.twitch", twitch),
            ("viewers.kick", kick),
            ("viewers.rumble", rumble),
            ("viewers.total", any.then_some(total)),
        ] {
            // Off air the count is 0, not the last one seen.
            if self.set(name, n.unwrap_or(0).to_string()) {
                changed.push(name);
            }
        }
        changed
    }

    /// Rumble's counts while streaming there. Returns the names whose value changed.
    pub fn set_rumble(&mut self, data: &crate::rumble::Data) -> Vec<&'static str> {
        rumble_counts(data)
            .filter(|(name, n)| self.set(name, n.to_string()))
            .map(|(name, _)| name)
            .collect()
    }

    /// A new stream: this stream's totals start again at 0.
    pub fn new_stream(&mut self) -> Vec<&'static str> {
        SESSION
            .iter()
            .copied()
            .filter(|name| self.set(name, "0".into()))
            .collect()
    }

    /// A stream event: the latest supporter, this stream's totals and the `event.*` values.
    /// Returns the names whose value changed.
    pub fn event(&mut self, e: &StreamEvent, platform: Platform) -> Vec<&'static str> {
        let amount = e.amount.map(number).unwrap_or_default();
        let shown = e.amount_text.clone().unwrap_or_else(|| amount.clone());
        let mut set: Vec<(&'static str, String)> = vec![
            ("event.kind", kind_key(e.kind).into()),
            ("event.name", e.name.clone()),
            ("event.amount", shown.clone()),
            (
                "event.months",
                e.months.map(|m| m.to_string()).unwrap_or_default(),
            ),
            ("event.platform", platform.name().into()),
            ("event.message", e.message.clone().unwrap_or_default()),
        ];
        let (latest, total, by): (&str, &str, f64) = match e.kind {
            StreamEventKind::Follow => ("latest.follower", "session.follows", 1.0),
            StreamEventKind::Sub | StreamEventKind::Resub => {
                ("latest.subscriber", "session.subs", 1.0)
            }
            StreamEventKind::Gift => ("latest.gifter", "session.gifts", e.amount.unwrap_or(1.0)),
            StreamEventKind::Bits => ("latest.cheer", "session.bits", e.amount.unwrap_or(0.0)),
            StreamEventKind::Raid => ("latest.raider", "session.raids", 1.0),
            StreamEventKind::Paid => ("latest.superchat", "session.superchats", 1.0),
        };
        set.push((latest, e.name.clone()));
        if let Some(amount_name) = CHANNEL_AMOUNTS.iter().find(|n| n.starts_with(latest)) {
            set.push((amount_name, shown));
        }
        let before: f64 = self.get(total).and_then(|v| v.parse().ok()).unwrap_or(0.0);
        set.push((total, number(before + by)));
        set.into_iter()
            .filter(|(name, value)| self.set(name, value.clone()))
            .map(|(name, _)| name)
            .collect()
    }

    /// Sets `name` to `value`: whether it changed.
    fn set(&mut self, name: &str, value: String) -> bool {
        if self.values.get(name) == Some(&value) {
            return false;
        }
        self.values.insert(name.to_owned(), value);
        self.updated.insert(name.to_owned(), chrono::Local::now());
        true
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// This stream's totals.
const SESSION: [&str; 6] = [
    "session.follows",
    "session.subs",
    "session.gifts",
    "session.bits",
    "session.raids",
    "session.superchats",
];

/// The `latest.*.amount` values.
const CHANNEL_AMOUNTS: [&str; 4] = [
    "latest.gifter.amount",
    "latest.cheer.amount",
    "latest.raider.amount",
    "latest.superchat.amount",
];

/// The event kind as triggers and pages name it ("follow", "raid"…).
fn kind_key(kind: StreamEventKind) -> &'static str {
    match kind {
        StreamEventKind::Follow => "follow",
        StreamEventKind::Sub => "sub",
        StreamEventKind::Resub => "resub",
        StreamEventKind::Gift => "gift",
        StreamEventKind::Bits => "bits",
        StreamEventKind::Raid => "raid",
        StreamEventKind::Paid => "paid",
    }
}

/// A count as text: whole numbers without a decimal point.
fn number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n:.2}")
    }
}

/// The counts in Rumble's answer, by variable name.
fn rumble_counts(data: &crate::rumble::Data) -> impl Iterator<Item = (&'static str, u64)> {
    [
        ("followers.rumble", data.followers),
        ("subscribers.rumble", data.subscribers),
        ("likes.rumble", data.live.and_then(|l| l.likes)),
    ]
    .into_iter()
    .filter_map(|(name, n)| Some((name, n?)))
}

/// The counts the connected accounts give, by variable name.
fn fetch(accounts: &Accounts, video: Option<&str>) -> Vec<(&'static str, u64)> {
    let mut found = Vec::new();
    if accounts.twitch.account().is_some() {
        if let Some(n) = accounts.twitch.followers() {
            found.push(("followers.twitch", n));
        }
        if let Some(n) = accounts.twitch.subscribers() {
            found.push(("subscribers.twitch", n));
        }
    }
    // Not while the daily YouTube quota is used up (it starts again at the reset).
    if accounts.youtube.account().is_some() && !crate::youtube_quota::paused() {
        if let Some(n) = accounts.youtube.subscribers() {
            found.push(("subscribers.youtube", n));
        }
        if let Some(n) = video.and_then(|v| accounts.youtube.likes(v)) {
            found.push(("likes.youtube", n));
        }
    }
    if let Some(account) = accounts.kick.account()
        && let Some(n) = crate::viewers::kick_followers(&account.name)
    {
        found.push(("followers.kick", n));
    }
    if let Ok(data) = accounts.rumble.data(Duration::from_secs(5)) {
        found.extend(rumble_counts(&data));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel() -> Channel {
        // No background fetch: the tests feed values in by hand.
        Channel {
            values: BTreeMap::new(),
            updated: BTreeMap::new(),
            shared: Arc::new(Mutex::new(Shared::default())),
            wake: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(true)),
        }
    }

    #[test]
    fn rumble_counts_become_variables() {
        let mut c = channel();
        let mut data = crate::rumble::Data {
            followers: Some(120),
            live: Some(crate::rumble::Live {
                watching: Some(3),
                likes: Some(4),
            }),
            ..Default::default()
        };
        assert_eq!(c.set_rumble(&data), ["followers.rumble", "likes.rumble"]);
        data.followers = Some(121);
        assert_eq!(c.set_rumble(&data), ["followers.rumble"]);
        assert_eq!(c.get("followers.rumble"), Some("121"));
    }

    #[test]
    fn events_set_the_latest_supporter_and_this_streams_totals() {
        let mut c = channel();
        c.new_stream();
        let follow = StreamEvent::new(StreamEventKind::Follow, "Destro");
        let changed = c.event(&follow, Platform::Twitch);
        assert!(changed.contains(&"latest.follower"));
        assert_eq!(c.get("latest.follower"), Some("Destro"));
        assert_eq!(c.get("session.follows"), Some("1"));
        assert_eq!(c.get("event.platform"), Some("Twitch"));
        let raid = StreamEvent::new(StreamEventKind::Raid, "Big").amount(25.0);
        c.event(&raid, Platform::Kick);
        assert_eq!(c.get("latest.raider"), Some("Big"));
        assert_eq!(c.get("latest.raider.amount"), Some("25"));
        assert_eq!(c.get("event.amount"), Some("25"));
        assert_eq!(c.get("event.kind"), Some("raid"));
        let gift = StreamEvent::new(StreamEventKind::Gift, "Kind").amount(5.0);
        c.event(&gift, Platform::Twitch);
        c.event(&gift, Platform::Twitch);
        assert_eq!(c.get("session.gifts"), Some("10"));
        assert_eq!(c.get("latest.gifter.amount"), Some("5"));
    }

    #[test]
    fn a_new_stream_starts_the_totals_at_zero() {
        let mut c = channel();
        c.event(
            &StreamEvent::new(StreamEventKind::Follow, "A"),
            Platform::YouTube,
        );
        assert_eq!(c.get("session.follows"), Some("1"));
        let changed = c.new_stream();
        assert!(changed.contains(&"session.follows"));
        for name in SESSION {
            assert_eq!(c.get(name), Some("0"), "{name}");
        }
        assert_eq!(c.get("latest.follower"), Some("A"), "the latest stays");
    }

    #[test]
    fn viewers_add_up_and_drop_to_zero_off_air() {
        let mut c = channel();
        c.set_viewers(Some(12), None, Some(3), None);
        assert_eq!(c.get("viewers.total"), Some("15"));
        assert_eq!(c.get("viewers.twitch"), Some("0"));
        c.set_viewers(None, None, None, None);
        assert_eq!(c.get("viewers.total"), Some("0"));
    }

    #[test]
    fn every_value_is_a_channel_variable() {
        let mut c = channel();
        c.new_stream();
        c.set_viewers(Some(1), Some(1), Some(1), None);
        for kind in StreamEventKind::ALL {
            c.event(&StreamEvent::new(kind, "x").amount(2.0), Platform::Twitch);
        }
        for name in c.values().keys() {
            assert!(
                estream_project::variables::is_channel(name),
                "{name} isn't listed in CHANNEL"
            );
        }
    }
}
