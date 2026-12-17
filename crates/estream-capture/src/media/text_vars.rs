//! Placeholders in text sources: `{game}` and any other stream variable by name, `{start}` (or
//! `{countdown:start}`) as a countdown's time left, the built-in `{uptime}`, `{time}`,
//! `{title}` and `{category}`, and channel values such as `{latest.follower}`. `{{` and `}}` write a
//! brace. Unknown names stay as typed, so a typo shows.
//!
//! The app keeps the values current with [`set`]; text sources read them when they redraw.

use estream_engine::project::{
    Variable,
    variables::{clock, is_channel, named},
};
use std::sync::RwLock;

/// What placeholders show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vars {
    pub variables: Vec<Variable>,
    /// The setup's saved stream title and category.
    pub title: String,
    pub category: String,
    /// When the stream started (ms since 1970), `None` while offline.
    pub stream_started_ms: Option<i64>,
    /// The clock as the user reads it (e.g. "9:05 PM").
    pub time: String,
    /// The channel variables (`followers.twitch`, `latest.follower`…) by name.
    pub channel: std::collections::BTreeMap<String, String>,
}

static VARS: RwLock<Option<Vars>> = RwLock::new(None);

/// Sets what placeholders show.
pub fn set(vars: Vars) {
    if let Ok(mut v) = VARS.write()
        && v.as_ref() != Some(&vars)
    {
        *v = Some(vars);
    }
}

/// Whether `text` may hold a placeholder (so it should be filled again as time passes).
pub fn has_placeholders(text: &str) -> bool {
    text.contains('{')
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// `text` with its placeholders filled in from the current values.
pub fn fill(text: &str) -> String {
    if !has_placeholders(text) && !text.contains('}') {
        return text.to_owned();
    }
    let vars = VARS.read().ok().and_then(|v| v.clone()).unwrap_or_default();
    fill_with(text, &vars, now_ms())
}

pub fn fill_with(text: &str, vars: &Vars, now_ms: i64) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if let Some(after) = tail.strip_prefix("{{") {
            out.push('{');
            rest = after;
            continue;
        }
        if let Some(after) = tail.strip_prefix("}}") {
            out.push('}');
            rest = after;
            continue;
        }
        if let Some(after) = tail.strip_prefix('}') {
            out.push('}');
            rest = after;
            continue;
        }
        let Some(end) = tail.find('}') else {
            out.push_str(tail);
            return out;
        };
        let name = tail[1..end].trim();
        match value(name, vars, now_ms) {
            Some(v) => out.push_str(&v),
            None => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

fn value(name: &str, vars: &Vars, now_ms: i64) -> Option<String> {
    match name {
        "uptime" => Some(
            vars.stream_started_ms
                .map(|start| clock(now_ms - start))
                .unwrap_or_default(),
        ),
        "time" => Some(vars.time.clone()),
        "title" => Some(vars.title.clone()),
        "category" => Some(vars.category.clone()),
        // Every channel name is known, empty until its first value arrives.
        _ if is_channel(name) => Some(vars.channel.get(name).cloned().unwrap_or_default()),
        _ => {
            let key = name.strip_prefix("countdown:").unwrap_or(name).trim();
            named(&vars.variables, key).map(|v| v.value.display(now_ms))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use estream_engine::project::{Countdown, VarValue};

    fn vars() -> Vars {
        Vars {
            variables: vec![
                Variable::new("game", VarValue::Text("Apex".into())),
                Variable::new("start", VarValue::Countdown(Countdown::ending_at(65_000))),
            ],
            title: "Ranked grind".into(),
            category: String::new(),
            stream_started_ms: Some(0),
            time: "9:05 PM".into(),
            channel: [("latest.follower".to_owned(), "Destro".to_owned())].into(),
        }
    }

    #[test]
    fn placeholders_fill_from_variables() {
        let v = vars();
        assert_eq!(fill_with("Playing {game}", &v, 0), "Playing Apex");
        assert_eq!(
            fill_with("Starting in {countdown:start}", &v, 5_000),
            "Starting in 01:00"
        );
        assert_eq!(fill_with("{start}", &v, 5_000), "01:00");
        assert_eq!(
            fill_with("Live {uptime} · {time}", &v, 3_725_000),
            "Live 1:02:05 · 9:05 PM"
        );
        // Unknown names, braces and unfinished placeholders stay as typed.
        assert_eq!(fill_with("{gmae}", &v, 0), "{gmae}");
        assert_eq!(fill_with("{{game}} {", &v, 0), "{game} {");
        assert_eq!(fill_with("a } b", &v, 0), "a } b");
        assert_eq!(fill_with("{ game }", &v, 0), "Apex");
        assert_eq!(fill_with("{title}", &v, 0), "Ranked grind");
        assert_eq!(
            fill_with("Thanks {latest.follower}!", &v, 0),
            "Thanks Destro!"
        );
        // A channel value that hasn't arrived yet is empty, not left as typed.
        assert_eq!(fill_with("[{followers.kick}]", &v, 0), "[]");
    }

    #[test]
    fn uptime_is_empty_offline() {
        let v = Vars::default();
        assert_eq!(fill_with("[{uptime}]", &v, 99), "[]");
    }
}
