//! Stream variables (the setup's typed values: game, logo, countdowns) and page reloads, for
//! the vendor requests and MCP tools. Changes go through the command bus like a click.

use crate::studio::Studio;
use estream_engine::Command;
use estream_project::{Project, VarKind, VarValue, Variable, variables};
use serde_json::{Value, json};

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// The open setup's variables: name, type, value as pages get it and as text shows it;
/// countdowns with their time left and whether they run; choices with their options. Then the
/// read-only channel variables (`channel`: name, value) Clutch keeps itself.
pub fn list(p: &Project, channel: &[(String, String)]) -> Value {
    let now = now_ms();
    let vars: Vec<Value> = p
        .variables
        .iter()
        .map(|v| {
            let mut out = json!({
                "name": v.name,
                "type": v.kind().id(),
                "value": v.value.to_page(),
                "shows": v.value.display(now),
                "shared": v.shared,
            });
            if let VarValue::Countdown(c) = &v.value {
                out["running"] = json!(c.running());
                out["remaining_seconds"] = json!(c.remaining_ms(now) as f64 / 1000.0);
            }
            if !v.options.is_empty() {
                out["options"] = json!(v.options);
            }
            out
        })
        .collect();
    let channel: serde_json::Map<String, Value> = channel
        .iter()
        .map(|(name, value)| (name.clone(), json!(value)))
        .collect();
    json!({
        "variables": vars,
        "built_in": variables::BUILT_IN,
        "channel": channel,
        "channel_note": "Channel variables are read-only: Clutch keeps them up to date from the \
            connected accounts and stream events. Use them as {name} in text, in pages and in \
            macro conditions.",
    })
}

/// The refusal for setting a channel variable.
fn channel_refusal(name: &str) -> String {
    format!("“{name}” is a channel variable: Clutch keeps it up to date, so it can't be set")
}

fn execute(studio: &dyn Studio, command: Command) -> Result<(), String> {
    studio
        .engine()
        .ok_or("no setup is open")?
        .execute(command)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Sets variable `name` to `value`, read as the variable's type.
pub fn set(studio: &dyn Studio, name: &str, value: &Value) -> Result<String, String> {
    if variables::is_channel(name) {
        return Err(channel_refusal(name.trim()));
    }
    let p = studio.engine().ok_or("no setup is open")?.snapshot();
    if variables::named(&p.variables, name.trim()).is_some_and(|v| v.kind() == VarKind::Countdown) {
        return Err(format!(
            "“{}” is a countdown: start or stop it instead",
            name.trim()
        ));
    }
    execute(studio, Command::set_variable(&p, name, value)?)?;
    let p = studio.engine().ok_or("no setup is open")?.snapshot();
    let shows = variables::named(&p.variables, name.trim())
        .map(|v| v.value.display(now_ms()))
        .unwrap_or_default();
    Ok(format!(
        "“{}” is now “{shows}” everywhere it is used",
        name.trim()
    ))
}

/// Sets several variables at once (`{ "game": "Apex", "round": 2 }`), as one change.
pub fn set_many(studio: &dyn Studio, values: &Value) -> Result<String, String> {
    let values = values
        .as_object()
        .filter(|o| !o.is_empty())
        .ok_or("give the values as an object, e.g. { \"game\": \"Apex\" }")?;
    let p = studio.engine().ok_or("no setup is open")?.snapshot();
    if let Some(name) = values.keys().find(|n| variables::is_channel(n)) {
        return Err(channel_refusal(name.trim()));
    }
    let mut set = Vec::new();
    for (name, value) in values {
        match Command::set_variable(&p, name, value)? {
            Command::SetVariables { set: one } => set.extend(one),
            _ => unreachable!("set_variable makes SetVariables"),
        }
    }
    execute(studio, Command::SetVariables { set })?;
    Ok(format!("{} variables set", values.len()))
}

/// Creates variable `name` of type `kind` (`text`, `number`, `toggle`, `color`, `file`,
/// `choice`, `list`, `countdown`), with `value` (empty when not given).
pub fn create(
    studio: &dyn Studio,
    name: &str,
    kind: &str,
    value: Option<&Value>,
    options: &[String],
    shared: bool,
) -> Result<String, String> {
    let kind = VarKind::from_id(kind.trim()).ok_or_else(|| {
        format!(
            "“{kind}” isn't a variable type. Types: {}",
            VarKind::ALL.map(VarKind::id).join(", ")
        )
    })?;
    let value = match value {
        Some(v) => VarValue::from_json(kind, v)
            .ok_or_else(|| format!("that value doesn't fit a {} variable", kind.id()))?,
        None if kind == VarKind::Choice => {
            VarValue::Choice(options.first().cloned().unwrap_or_default())
        }
        None => VarValue::empty(kind),
    };
    let mut var = Variable::new(name.trim(), value);
    var.options = options.to_vec();
    var.shared = shared;
    if !var.accepts(&var.value) {
        return Err(format!(
            "“{}” isn't one of the options",
            var.value.display(0)
        ));
    }
    execute(
        studio,
        Command::AddVariable {
            variable: var,
            index: usize::MAX,
        },
    )?;
    Ok(format!("Variable “{}” created", name.trim()))
}

/// Starts countdown `name` for `minutes`, or to the local clock time `until` (`21:00`).
pub fn start(
    studio: &mut dyn Studio,
    name: &str,
    minutes: Option<f64>,
    until: Option<&str>,
) -> Result<String, String> {
    let name = name.trim().to_owned();
    let spec = match (until.map(str::trim).filter(|u| !u.is_empty()), minutes) {
        (Some(u), _) => u.to_owned(),
        (None, Some(m)) => m.to_string(),
        (None, None) => "5".into(),
    };
    studio.start_countdown(&name, &spec)?;
    let p = studio.engine().ok_or("no setup is open")?.snapshot();
    let shows = variables::named(&p.variables, &name)
        .map(|v| v.value.display(now_ms()))
        .unwrap_or_default();
    Ok(format!("Countdown “{name}” started: {shows} to go"))
}

pub fn stop(studio: &dyn Studio, name: &str) -> Result<String, String> {
    let name = name.trim();
    let p = studio.engine().ok_or("no setup is open")?.snapshot();
    if !variables::named(&p.variables, name).is_some_and(|v| v.kind() == VarKind::Countdown) {
        return Err(format!("there's no countdown “{name}”"));
    }
    execute(studio, Command::set_variable(&p, name, &Value::Null)?)?;
    Ok(format!("Countdown “{name}” stopped"))
}

/// Reloads every web page (browser) source in the open setup, e.g. after a setup switch left
/// pages blank.
pub fn reload_all(studio: &mut dyn Studio) -> Result<Value, String> {
    let p = studio.engine().ok_or("no setup is open")?.snapshot();
    let pages: Vec<_> = p
        .sources
        .iter()
        .filter(|s| s.kind == "browser")
        .map(|s| (s.id, s.name.clone()))
        .collect();
    let mut reloaded = Vec::new();
    let mut failed = Vec::new();
    for (id, name) in pages {
        match studio.reload_source(id) {
            Ok(()) => reloaded.push(name),
            Err(e) => failed.push(json!({ "source": name, "error": e })),
        }
    }
    Ok(json!({
        "ok": failed.is_empty(),
        "message": format!("{} web page sources reloaded", reloaded.len()),
        "reloaded": reloaded,
        "failed": failed,
    }))
}

/// Reloads the web page (browser) source named `source`.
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
