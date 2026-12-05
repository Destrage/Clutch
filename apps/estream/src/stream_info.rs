//! Stream info in the live panel: which shared values the setup's pages use, and turning what
//! the user types into values (`5` minutes, `21:00`).

use chrono::{NaiveDateTime, NaiveTime, TimeDelta};
use estream_capture::media::page_fields;
use estream_project::{InfoValue, Project};
use std::path::Path;

/// One shared value as the live panel lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub key: String,
    pub label: String,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Number,
    Countdown,
}

impl Kind {
    fn of_field(kind: &str) -> Self {
        match kind {
            "countdown" => Self::Countdown,
            "number" => Self::Number,
            _ => Self::Text,
        }
    }

    fn of_value(v: &InfoValue) -> Self {
        match v {
            InfoValue::Text { .. } => Self::Text,
            InfoValue::Number { .. } => Self::Number,
            InfoValue::Countdown { .. } => Self::Countdown,
        }
    }
}

/// The shared values of `project`: those its pages ask for (in page order, first label wins),
/// then any others it keeps.
pub fn entries(project: &Project) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for def in project.sources.iter().filter(|d| d.kind == "browser") {
        let file = def.settings.get("file").and_then(serde_json::Value::as_str);
        let Some(file) = file.map(str::trim).filter(|f| !f.is_empty()) else {
            continue;
        };
        let Some(Ok(m)) = page_fields::load(Path::new(file)) else {
            continue;
        };
        for f in m.shared() {
            let Some(key) = f.shared_key() else { continue };
            if out.iter().any(|e| e.key == key) {
                continue;
            }
            out.push(Entry {
                key: key.to_owned(),
                label: f.title().to_owned(),
                kind: Kind::of_field(&f.kind),
            });
        }
    }
    for (key, v) in &project.info {
        if !out.iter().any(|e| e.key == *key) {
            out.push(Entry {
                key: key.clone(),
                label: key.clone(),
                kind: Kind::of_value(v),
            });
        }
    }
    out
}

/// The value typed into a text or number entry (`None` for a number that isn't one).
pub fn typed(kind: Kind, text: &str) -> Option<InfoValue> {
    match kind {
        Kind::Number => {
            let t = text.trim().replace(',', ".");
            let value = if t.is_empty() { 0.0 } else { t.parse().ok()? };
            Some(InfoValue::Number { value })
        }
        _ => Some(InfoValue::text(text)),
    }
}

/// How long a countdown typed as `spec` runs from `now` (local time): minutes (`5`, `2.5`,
/// empty for 5), or a clock time to count to (`21:00`, `9:30`), tomorrow when it has passed.
pub fn countdown_length(spec: &str, now: NaiveDateTime) -> Result<TimeDelta, String> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Ok(TimeDelta::minutes(5));
    }
    if spec.contains(':') {
        let time = NaiveTime::parse_from_str(spec, "%H:%M")
            .map_err(|_| format!("\"{spec}\" isn't a time like 21:00"))?;
        let mut at = now.date().and_time(time);
        if at <= now {
            at += TimeDelta::days(1);
        }
        return Ok(at - now);
    }
    let minutes: f64 = spec
        .replace(',', ".")
        .parse()
        .map_err(|_| format!("\"{spec}\" isn't a number of minutes or a time like 21:00"))?;
    if !(minutes > 0.0 && minutes <= 24.0 * 60.0) {
        return Err("A countdown runs from a few seconds to 24 hours".into());
    }
    Ok(TimeDelta::milliseconds((minutes * 60_000.0).round() as i64))
}

/// Milliseconds since 1970 (UTC), as countdowns store their end.
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 5)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    #[test]
    fn countdowns_from_minutes_or_a_time() {
        let now = at(20, 52);
        assert_eq!(countdown_length("", now), Ok(TimeDelta::minutes(5)));
        assert_eq!(countdown_length("10", now), Ok(TimeDelta::minutes(10)));
        assert_eq!(countdown_length("2,5", now), Ok(TimeDelta::seconds(150)));
        assert_eq!(countdown_length("21:00", now), Ok(TimeDelta::minutes(8)));
        // A time that has passed means tomorrow.
        assert_eq!(
            countdown_length("9:30", now),
            Ok(TimeDelta::minutes(12 * 60 + 38))
        );
        assert!(countdown_length("soon", now).is_err());
        assert!(countdown_length("25:00", now).is_err());
        assert!(countdown_length("0", now).is_err());
        assert!(countdown_length("-3", now).is_err());
    }

    #[test]
    fn typed_values() {
        assert_eq!(typed(Kind::Text, "Apex"), Some(InfoValue::text("Apex")));
        assert_eq!(
            typed(Kind::Number, " 2,5 "),
            Some(InfoValue::Number { value: 2.5 })
        );
        assert_eq!(typed(Kind::Number, "x"), None);
    }

    #[test]
    fn entries_list_kept_values_without_pages() {
        let mut p = Project::new_default(1920, 1080, estream_core::Rational::fps(60));
        p.info.insert("start".into(), InfoValue::stopped());
        p.info.insert("game".into(), InfoValue::text("Apex"));
        let e = entries(&p);
        assert_eq!(
            e,
            [
                Entry {
                    key: "game".into(),
                    label: "game".into(),
                    kind: Kind::Text
                },
                Entry {
                    key: "start".into(),
                    label: "start".into(),
                    kind: Kind::Countdown
                },
            ]
        );
    }

    #[test]
    fn entries_follow_the_pages() {
        let dir = std::env::temp_dir().join(format!("clutch-info-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("clutch.json"),
            r#"{ "fields": [
                { "id": "start", "type": "countdown", "label": "Starting in" },
                { "id": "g", "label": "Game tonight", "info": "game" },
                { "id": "tips", "type": "list" } ] }"#,
        )
        .unwrap();
        let mut p = Project::new_default(1920, 1080, estream_core::Rational::fps(60));
        let page = dir.join("index.html");
        for _ in 0..2 {
            // Two pages (horizontal and vertical) asking for the same values list them once.
            p.sources.push(estream_project::SourceDef::new(
                "Page",
                "browser",
                serde_json::json!({ "file": page.to_string_lossy() }),
            ));
        }
        p.info
            .insert("extra".into(), InfoValue::Number { value: 1.0 });
        let e = entries(&p);
        let keys: Vec<_> = e
            .iter()
            .map(|e| (e.key.as_str(), e.label.as_str(), e.kind))
            .collect();
        assert_eq!(
            keys,
            [
                ("start", "Starting in", Kind::Countdown),
                ("game", "Game tonight", Kind::Text),
                ("extra", "extra", Kind::Number),
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
