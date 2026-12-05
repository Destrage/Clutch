//! Stream info: named values a setup shares with every page and text source on its canvases
//! ("game", "next_stream", countdowns), so one edit shows everywhere.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// One shared value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InfoValue {
    Text {
        value: String,
    },
    Number {
        value: f64,
    },
    /// Counts down to `ends_at_ms` (milliseconds since 1970, UTC), or is paused with
    /// `paused_left_ms` left. Neither: not running.
    Countdown {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ends_at_ms: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        paused_left_ms: Option<i64>,
    },
}

impl InfoValue {
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text {
            value: value.into(),
        }
    }

    /// A countdown that isn't running.
    pub fn stopped() -> Self {
        Self::Countdown {
            ends_at_ms: None,
            paused_left_ms: None,
        }
    }

    /// A countdown ending at `ends_at_ms`.
    pub fn ending_at(ends_at_ms: i64) -> Self {
        Self::Countdown {
            ends_at_ms: Some(ends_at_ms),
            paused_left_ms: None,
        }
    }

    /// Milliseconds a countdown has left at `now_ms` (0 when done, stopped or not a countdown).
    pub fn remaining_ms(&self, now_ms: i64) -> i64 {
        match self {
            Self::Countdown {
                paused_left_ms: Some(left),
                ..
            } => (*left).max(0),
            Self::Countdown {
                ends_at_ms: Some(end),
                ..
            } => (end - now_ms).max(0),
            _ => 0,
        }
    }

    /// The value as pages see it: text and numbers as themselves, countdowns as
    /// `{ ends_at_ms, paused_left_ms }`.
    pub fn to_page(&self) -> Value {
        match self {
            Self::Text { value } => Value::String(value.clone()),
            Self::Number { value } => serde_json::json!(value),
            Self::Countdown {
                ends_at_ms,
                paused_left_ms,
            } => serde_json::json!({ "ends_at_ms": ends_at_ms, "paused_left_ms": paused_left_ms }),
        }
    }

    /// The value as text sources show it: countdowns as `m:ss` (or `h:mm:ss`).
    pub fn display(&self, now_ms: i64) -> String {
        match self {
            Self::Text { value } => value.clone(),
            Self::Number { value } if value.fract() == 0.0 && value.abs() < 1e15 => {
                format!("{}", *value as i64)
            }
            Self::Number { value } => value.to_string(),
            Self::Countdown { .. } => clock(self.remaining_ms(now_ms)),
        }
    }
}

/// `ms` as `mm:ss`, or `h:mm:ss` from an hour, rounding up so a countdown shows 00:00 only
/// when it's done.
pub fn clock(ms: i64) -> String {
    let s = (ms.max(0) + 999) / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// The setup's shared values by name.
pub type Info = BTreeMap<String, InfoValue>;

/// All values as pages see them.
pub fn to_page(info: &Info) -> Value {
    Value::Object(info.iter().map(|(k, v)| (k.clone(), v.to_page())).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_round_trip() {
        let mut info = Info::new();
        info.insert("game".into(), InfoValue::text("Apex"));
        info.insert("start".into(), InfoValue::ending_at(1_000));
        info.insert("brb".into(), InfoValue::stopped());
        info.insert("round".into(), InfoValue::Number { value: 3.0 });
        let json = serde_json::to_string(&info).unwrap();
        assert_eq!(serde_json::from_str::<Info>(&json).unwrap(), info);
        assert!(json.contains(r#""brb":{"type":"countdown"}"#), "{json}");
    }

    #[test]
    fn countdowns_count_and_show() {
        let c = InfoValue::ending_at(10_000);
        assert_eq!(c.remaining_ms(4_000), 6_000);
        assert_eq!(c.remaining_ms(20_000), 0);
        assert_eq!(c.display(4_500), "00:06");
        assert_eq!(c.display(10_000), "00:00");
        let paused = InfoValue::Countdown {
            ends_at_ms: None,
            paused_left_ms: Some(90_000),
        };
        assert_eq!(paused.display(0), "01:30");
        assert_eq!(InfoValue::stopped().display(0), "00:00");
        assert_eq!(clock(3_725_000), "1:02:05");
        assert_eq!(InfoValue::Number { value: 3.0 }.display(0), "3");
        assert_eq!(InfoValue::Number { value: 2.5 }.display(0), "2.5");
    }

    #[test]
    fn pages_get_plain_values() {
        let mut info = Info::new();
        info.insert("game".into(), InfoValue::text("Apex"));
        info.insert("start".into(), InfoValue::ending_at(5));
        let v = to_page(&info);
        assert_eq!(v["game"], "Apex");
        assert_eq!(v["start"]["ends_at_ms"], 5);
        assert!(v["start"]["paused_left_ms"].is_null());
    }
}
