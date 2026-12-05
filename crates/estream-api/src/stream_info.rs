//! Stream info (the setup's shared values: game, next stream, countdowns) and page reloads,
//! for the vendor requests and MCP tools. Changes go through the command bus like a click.

use crate::studio::Studio;
use estream_engine::Command;
use estream_project::{InfoValue, Project};
use serde_json::{Value, json};

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// The open setup's stream info: each value with its name and type; countdowns with their
/// time left (`remaining_seconds`) and whether they run.
pub fn list(p: &Project) -> Value {
    let now = now_ms();
    let values: Vec<Value> = p
        .info
        .iter()
        .map(|(name, v)| match v {
            InfoValue::Text { value } => json!({ "name": name, "type": "text", "value": value }),
            InfoValue::Number { value } => {
                json!({ "name": name, "type": "number", "value": value })
            }
            InfoValue::Countdown {
                ends_at_ms,
                paused_left_ms,
            } => json!({
                "name": name,
                "type": "countdown",
                "running": ends_at_ms.is_some() || paused_left_ms.is_some(),
                "remaining_seconds": v.remaining_ms(now) as f64 / 1000.0,
                "shows": v.display(now),
            }),
        })
        .collect();
    json!({ "stream_info": values })
}

fn execute(studio: &dyn Studio, key: &str, value: InfoValue) -> Result<(), String> {
    let engine = studio.engine().ok_or("no setup is open")?;
    engine
        .execute(Command::SetInfo {
            key: key.to_owned(),
            value: Some(value),
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn name(key: &str) -> Result<&str, String> {
    let key = key.trim();
    if key.is_empty() {
        Err("give the stream info a name, e.g. game".into())
    } else {
        Ok(key)
    }
}

/// Sets `key` to `value`: a number when it holds one, text otherwise.
pub fn set(studio: &dyn Studio, key: &str, value: &str) -> Result<String, String> {
    let key = name(key)?;
    let p = studio.engine().ok_or("no setup is open")?.snapshot();
    let v = match p.info.get(key) {
        Some(InfoValue::Number { .. }) => InfoValue::Number {
            value: value
                .trim()
                .replace(',', ".")
                .parse()
                .map_err(|_| format!("“{key}” holds a number, and “{value}” isn't one"))?,
        },
        Some(InfoValue::Countdown { .. }) => {
            return Err(format!("“{key}” is a countdown: start or stop it instead"));
        }
        _ => InfoValue::text(value),
    };
    execute(studio, key, v)?;
    Ok(format!(
        "“{key}” is now “{value}” on every page that shows it"
    ))
}

/// Starts countdown `key` for `minutes`, or to the local clock time `until` (`21:00`).
pub fn start(
    studio: &mut dyn Studio,
    key: &str,
    minutes: Option<f64>,
    until: Option<&str>,
) -> Result<String, String> {
    let key = name(key)?.to_owned();
    let spec = match (until.map(str::trim).filter(|u| !u.is_empty()), minutes) {
        (Some(u), _) => u.to_owned(),
        (None, Some(m)) => m.to_string(),
        (None, None) => "5".into(),
    };
    studio.start_countdown(&key, &spec)?;
    let p = studio.engine().ok_or("no setup is open")?.snapshot();
    let shows = p
        .info
        .get(&key)
        .map(|v| v.display(now_ms()))
        .unwrap_or_default();
    Ok(format!("Countdown “{key}” started: {shows} to go"))
}

pub fn stop(studio: &dyn Studio, key: &str) -> Result<String, String> {
    let key = name(key)?;
    execute(studio, key, InfoValue::stopped())?;
    Ok(format!("Countdown “{key}” stopped"))
}

/// Reloads the page of the browser source named `source`.
pub fn reload(studio: &mut dyn Studio, source: &str) -> Result<String, String> {
    let p = studio.engine().ok_or("no setup is open")?.snapshot();
    let pages: Vec<_> = p.sources.iter().filter(|s| s.kind == "browser").collect();
    let Some(s) = pages
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(source.trim()))
    else {
        let names: Vec<&str> = pages.iter().map(|s| s.name.as_str()).collect();
        return Err(format!(
            "There's no web page source named “{source}”. Web page sources: {}.",
            if names.is_empty() {
                "none".to_owned()
            } else {
                names.join(", ")
            }
        ));
    };
    let (id, name) = (s.id, s.name.clone());
    studio.reload_source(id)?;
    Ok(format!("“{name}” reloaded"))
}
