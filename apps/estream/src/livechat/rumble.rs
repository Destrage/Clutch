//! Reading Rumble chat, rants, follows and subscriptions from the channel's Live Stream API link
//! (see `crate::rumble`). Rumble has no feed to listen to: the link returns the latest 50, so it
//! is asked every few seconds and what was already shown is left out.

use super::{Context, Message, State, backoff};
use crate::rumble::{Data, Problem};
use chrono::{DateTime, Utc};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

/// How often Rumble is asked while it shows the stream, and before that.
const LIVE_GAP: Duration = Duration::from_secs(3);
const WAITING_GAP: Duration = Duration::from_secs(10);
/// Entries remembered as shown (several times what one answer can hold).
const REMEMBER: usize = 1000;

/// What was shown already.
#[derive(Default)]
struct Shown {
    keys: HashSet<String>,
    order: VecDeque<String>,
    /// The newest entry of the first answer: nothing older is new (an unfollow brings an older
    /// follower back into the list). `None` before the first answer.
    start: Option<Option<DateTime<Utc>>>,
}

impl Shown {
    /// The messages in `data` not returned before. The first answer's are all from before.
    fn new_in(&mut self, data: &Data) -> Vec<Message> {
        let first = self.start.is_none();
        let start = *self
            .start
            .get_or_insert_with(|| data.entries.iter().filter_map(|e| e.at).max());
        let mut new = Vec::new();
        for e in &data.entries {
            if !self.keys.insert(e.key.clone()) {
                continue;
            }
            self.order.push_back(e.key.clone());
            let old = matches!((e.at, start), (Some(at), Some(start)) if at < start);
            if !first && !old {
                new.push(e.message.clone());
            }
        }
        while self.order.len() > REMEMBER {
            if let Some(k) = self.order.pop_front() {
                self.keys.remove(&k);
            }
        }
        new
    }
}

pub fn read(cx: &Context<'_>, session: &crate::rumble::Session) {
    read_from(cx, |max_age| session.data(max_age), LIVE_GAP, WAITING_GAP);
}

fn read_from(
    cx: &Context<'_>,
    data: impl Fn(Duration) -> Result<Arc<Data>, Problem>,
    live_gap: Duration,
    waiting_gap: Duration,
) {
    let mut shown = Shown::default();
    let mut failures = 0;
    while !cx.stopped() {
        let gap = match data(live_gap / 2) {
            Ok(data) => {
                failures = 0;
                for message in shown.new_in(&data) {
                    cx.push(message);
                }
                if data.live.is_some() {
                    cx.state(State::Reading);
                    live_gap
                } else {
                    cx.state(State::Waiting(
                        "Waiting for Rumble to show your live stream".into(),
                    ));
                    waiting_gap
                }
            }
            Err(problem) => {
                cx.state(State::Waiting(match problem {
                    Problem::Unreachable => "Couldn't reach Rumble. Trying again…".into(),
                    p => p.text().into(),
                }));
                // Connecting starts a new reader.
                if problem == Problem::NotConnected {
                    return;
                }
                failures += 1;
                backoff(failures).max(waiting_gap)
            }
        };
        if !cx.pause(gap) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::livechat::{Feed, Platform};
    use crate::rumble::{Entry, Live};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn entry(key: &str, second: i64) -> Entry {
        let at = DateTime::from_timestamp(1_766_900_000 + second, 0).unwrap();
        Entry {
            key: key.into(),
            at: Some(at),
            message: Message {
                platform: Platform::Rumble,
                author: "a".into(),
                color: String::new(),
                text: key.into(),
                parts: Vec::new(),
                time: at.with_timezone(&chrono::Local),
                event: None,
                id: key.into(),
                removal: None,
            },
        }
    }

    fn data(entries: Vec<Entry>) -> Data {
        Data {
            live: Some(Live::default()),
            entries,
            ..Default::default()
        }
    }

    fn texts(m: Vec<Message>) -> Vec<String> {
        m.into_iter().map(|m| m.text).collect()
    }

    #[test]
    fn each_message_is_shown_once_and_none_from_before() {
        let mut s = Shown::default();
        assert!(s.new_in(&data(vec![entry("before", 0)])).is_empty());
        let next = data(vec![entry("before", 0), entry("one", 1), entry("two", 2)]);
        assert_eq!(texts(s.new_in(&next)), ["one", "two"]);
        assert!(s.new_in(&next).is_empty());
        // An older follower coming back into the list isn't new.
        assert!(s.new_in(&data(vec![entry("older", -500)])).is_empty());
    }

    #[test]
    fn a_quiet_start_then_the_first_message() {
        let mut s = Shown::default();
        assert!(s.new_in(&Data::default()).is_empty());
        assert_eq!(texts(s.new_in(&data(vec![entry("hi", 5)]))), ["hi"]);
    }

    #[test]
    fn what_is_remembered_stays_bounded() {
        let mut s = Shown::default();
        s.new_in(&Data::default());
        for i in 0..REMEMBER as i64 + 200 {
            s.new_in(&data(vec![entry(&i.to_string(), i)]));
        }
        assert_eq!((s.keys.len(), s.order.len()), (REMEMBER, REMEMBER));
    }

    #[test]
    fn the_reader_follows_the_stream() {
        let feed = Feed::default();
        feed.0
            .lock()
            .unwrap()
            .states
            .push(("Rumble".into(), Platform::Rumble, State::Connecting));
        let stop = AtomicBool::new(false);
        let cx = Context {
            name: "Rumble",
            feed: &feed,
            stop: &stop,
        };
        let answers = Mutex::new(VecDeque::from([
            Ok(Data::default()),
            Ok(data(vec![entry("one", 1)])),
            Ok(data(vec![entry("one", 1), entry("two", 2)])),
        ]));
        let ms = Duration::from_millis(1);
        read_from(
            &cx,
            |_| {
                let mut a = answers.lock().unwrap();
                let next = a.pop_front().unwrap();
                if a.is_empty() {
                    stop.store(true, Ordering::Release);
                }
                next.map(Arc::new)
            },
            ms,
            ms,
        );
        assert_eq!(texts(feed.since(0).0), ["one", "two"]);
        assert_eq!(feed.states()[0].2, State::Reading);
    }
}
