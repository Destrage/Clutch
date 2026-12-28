//! Stream variables: named, typed values a setup keeps in one place ("game", "logo", a
//! countdown), which any source setting can be bound to, so one edit shows everywhere.

use estream_core::{Rgba8, VariableId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Names the app provides itself (read-only, never stored).
pub const BUILT_IN: [&str; 4] = ["uptime", "time", "title", "category"];

/// Read-only variables Clutch keeps from the connected channels: counts, the latest supporters,
/// this stream's totals, and the event a Stream event macro is running for.
pub const CHANNEL: [&str; 35] = [
    "viewers.total",
    "viewers.youtube",
    "viewers.twitch",
    "viewers.kick",
    "viewers.rumble",
    "followers.twitch",
    "followers.kick",
    "followers.rumble",
    "subscribers.youtube",
    "subscribers.twitch",
    "subscribers.rumble",
    "likes.youtube",
    "likes.rumble",
    "latest.follower",
    "latest.subscriber",
    "latest.gifter",
    "latest.gifter.amount",
    "latest.cheer",
    "latest.cheer.amount",
    "latest.raider",
    "latest.raider.amount",
    "latest.superchat",
    "latest.superchat.amount",
    "session.follows",
    "session.subs",
    "session.gifts",
    "session.bits",
    "session.raids",
    "session.superchats",
    "event.kind",
    "event.name",
    "event.amount",
    "event.months",
    "event.platform",
    "event.message",
];

/// Whether `name` is one of the [`CHANNEL`] variables.
pub fn is_channel(name: &str) -> bool {
    CHANNEL.contains(&name.trim())
}

/// One variable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Variable {
    /// Stable: bindings refer to it, so renaming keeps them.
    pub id: VariableId,
    /// Unique in the setup; used by `{name}` placeholders, pages and the API.
    pub name: String,
    pub value: VarValue,
    /// The options of a choice.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// Which files a file variable takes.
    #[serde(default, skip_serializing_if = "FileFilter::is_any")]
    pub filter: FileFilter,
    /// Kept the same in every setup.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
}

impl Variable {
    pub fn new(name: impl Into<String>, value: VarValue) -> Self {
        Self {
            id: VariableId::new(),
            name: name.into(),
            value,
            options: Vec::new(),
            filter: FileFilter::Any,
            shared: false,
        }
    }

    pub fn kind(&self) -> VarKind {
        self.value.kind()
    }

    /// `value` if it fits this variable (a choice must be one of its options).
    pub fn accepts(&self, value: &VarValue) -> bool {
        value.kind() == self.kind()
            && match value {
                VarValue::Choice(c) => self.options.is_empty() || self.options.contains(c),
                VarValue::Number(n) => n.is_finite(),
                _ => true,
            }
    }

    /// The value one step on (one back with `back`): a choice's next option, wrapping
    /// around (the first, or the last going back, when its value isn't one of them), or an
    /// on/off flipped. Says why for other types and choices without options.
    pub fn cycled(&self, back: bool) -> Result<VarValue, String> {
        match &self.value {
            VarValue::Toggle(on) => Ok(VarValue::Toggle(!on)),
            VarValue::Choice(now) => {
                let n = self.options.len();
                if n == 0 {
                    return Err(format!("“{}” has no options to cycle through", self.name));
                }
                let i = match (self.options.iter().position(|o| o == now), back) {
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                    (None, false) => 0,
                    (None, true) => n - 1,
                };
                Ok(VarValue::Choice(self.options[i].clone()))
            }
            other => Err(format!(
                "“{}” is {}: only choices and on/off variables can be cycled",
                self.name,
                other.kind().label().to_lowercase()
            )),
        }
    }
}

/// What a variable holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VarKind {
    Text,
    Number,
    Toggle,
    Color,
    File,
    Choice,
    List,
    Countdown,
}

impl VarKind {
    pub const ALL: [Self; 8] = [
        Self::Text,
        Self::Number,
        Self::Toggle,
        Self::Color,
        Self::File,
        Self::Choice,
        Self::List,
        Self::Countdown,
    ];

    /// The name the API and pages use (`"text"`, `"countdown"`…).
    pub fn id(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::Toggle => "toggle",
            Self::Color => "color",
            Self::File => "file",
            Self::Choice => "choice",
            Self::List => "list",
            Self::Countdown => "countdown",
        }
    }

    /// The kind named `id`; page input types (`bool`, `image`, `select`) map to their kinds.
    pub fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "text" | "string" | "datetime" => Self::Text,
            "number" | "int" | "float" => Self::Number,
            "toggle" | "bool" | "boolean" => Self::Toggle,
            "color" => Self::Color,
            "file" | "image" | "video" | "audio" => Self::File,
            "choice" | "select" | "enum" => Self::Choice,
            "list" => Self::List,
            "countdown" => Self::Countdown,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Number => "Number",
            Self::Toggle => "On/off",
            Self::Color => "Color",
            Self::File => "File",
            Self::Choice => "Choice",
            Self::List => "List",
            Self::Countdown => "Countdown",
        }
    }
}

/// Which files a file variable takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileFilter {
    #[default]
    Any,
    Image,
    Video,
    Audio,
}

impl FileFilter {
    pub fn is_any(&self) -> bool {
        *self == Self::Any
    }

    /// File extensions it takes (empty: any).
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Any => &[],
            Self::Image => &["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"],
            Self::Video => &["mp4", "mov", "mkv", "webm", "avi", "gif"],
            Self::Audio => &["mp3", "wav", "ogg", "flac", "m4a", "opus"],
        }
    }
}

/// A countdown: counts down to `ends_at_ms` (milliseconds since 1970, UTC), or is paused with
/// `paused_left_ms` left. Neither: not running.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Countdown {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_left_ms: Option<i64>,
}

impl Countdown {
    pub fn ending_at(ms: i64) -> Self {
        Self {
            ends_at_ms: Some(ms),
            paused_left_ms: None,
        }
    }

    /// Milliseconds left at `now_ms` (0 when done or stopped).
    pub fn remaining_ms(&self, now_ms: i64) -> i64 {
        match (self.paused_left_ms, self.ends_at_ms) {
            (Some(left), _) => left.max(0),
            (None, Some(end)) => (end - now_ms).max(0),
            _ => 0,
        }
    }

    pub fn running(&self) -> bool {
        self.ends_at_ms.is_some()
    }

    pub fn to_json(self) -> Value {
        serde_json::json!({ "ends_at_ms": self.ends_at_ms, "paused_left_ms": self.paused_left_ms })
    }
}

/// A variable's value; its variant is the variable's kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VarValue {
    Text(String),
    Number(f64),
    Toggle(bool),
    Color(Rgba8),
    File(String),
    Choice(String),
    List(Vec<String>),
    Countdown(Countdown),
}

impl VarValue {
    pub fn kind(&self) -> VarKind {
        match self {
            Self::Text(_) => VarKind::Text,
            Self::Number(_) => VarKind::Number,
            Self::Toggle(_) => VarKind::Toggle,
            Self::Color(_) => VarKind::Color,
            Self::File(_) => VarKind::File,
            Self::Choice(_) => VarKind::Choice,
            Self::List(_) => VarKind::List,
            Self::Countdown(_) => VarKind::Countdown,
        }
    }

    /// The empty value of `kind`.
    pub fn empty(kind: VarKind) -> Self {
        match kind {
            VarKind::Text => Self::Text(String::new()),
            VarKind::Number => Self::Number(0.0),
            VarKind::Toggle => Self::Toggle(false),
            VarKind::Color => Self::Color(Rgba8::new(255, 255, 255, 255)),
            VarKind::File => Self::File(String::new()),
            VarKind::Choice => Self::Choice(String::new()),
            VarKind::List => Self::List(Vec::new()),
            VarKind::Countdown => Self::Countdown(Countdown::default()),
        }
    }

    /// `v` read as a value of `kind`: from the API, a page, or a setting being turned into a
    /// variable. Strings convert where they make sense (`"3"` to a number, lines to a list).
    pub fn from_json(kind: VarKind, v: &Value) -> Option<Self> {
        Some(match kind {
            VarKind::Text => Self::Text(plain_text(v)?),
            VarKind::Choice => Self::Choice(plain_text(v)?),
            VarKind::File => Self::File(v.as_str()?.to_owned()),
            VarKind::Number => Self::Number(match v {
                Value::Number(n) => n.as_f64()?,
                Value::String(s) => s.trim().replace(',', ".").parse().ok()?,
                Value::Bool(b) => f64::from(u8::from(*b)),
                _ => return None,
            })
            .filter_finite()?,
            VarKind::Toggle => Self::Toggle(match v {
                Value::Bool(b) => *b,
                Value::Number(n) => n.as_f64()? != 0.0,
                Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
                    "true" | "on" | "yes" | "1" => true,
                    "false" | "off" | "no" | "0" | "" => false,
                    _ => return None,
                },
                _ => return None,
            }),
            VarKind::Color => Self::Color(color_from_json(v)?),
            VarKind::List => Self::List(match v {
                Value::Array(items) => items.iter().map(plain_text).collect::<Option<_>>()?,
                Value::String(s) => lines(s),
                _ => return None,
            }),
            VarKind::Countdown => Self::Countdown(match v {
                Value::Null => Countdown::default(),
                Value::Number(n) => Countdown::ending_at(n.as_i64()?),
                v => serde_json::from_value(v.clone()).ok()?,
            }),
        })
    }

    fn filter_finite(self) -> Option<Self> {
        match self {
            Self::Number(n) if !n.is_finite() => None,
            v => Some(v),
        }
    }

    /// The value as text: numbers without a needless `.0`, colors as `#rrggbb` (`#rrggbbaa`
    /// when see-through), lists one per line, countdowns as `mm:ss`.
    pub fn display(&self, now_ms: i64) -> String {
        match self {
            Self::Text(s) | Self::File(s) | Self::Choice(s) => s.clone(),
            Self::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", *n as i64),
            Self::Number(n) => n.to_string(),
            Self::Toggle(b) => if *b { "on" } else { "off" }.into(),
            Self::Color(c) => hex(*c),
            Self::List(items) => items.join("\n"),
            Self::Countdown(c) => clock(c.remaining_ms(now_ms)),
        }
    }

    /// The value as pages get it: plain JSON, colors as CSS hex, lists as arrays, countdowns
    /// as `{ ends_at_ms, paused_left_ms }`.
    pub fn to_page(&self) -> Value {
        match self {
            Self::Text(s) | Self::File(s) | Self::Choice(s) => Value::String(s.clone()),
            Self::Number(n) => serde_json::json!(n),
            Self::Toggle(b) => Value::Bool(*b),
            Self::Color(c) => Value::String(hex(*c)),
            Self::List(items) => serde_json::json!(items),
            Self::Countdown(c) => c.to_json(),
        }
    }

    /// The value for a setting bound to variable `name`, shaped like the setting's own value
    /// `like` (so a text setting gets text and a number setting a number). A countdown in a
    /// text setting becomes the placeholder `{name}`, which text sources keep counting.
    pub fn for_setting(&self, name: &str, like: Option<&Value>) -> Value {
        let natural = || match self {
            Self::Color(c) => serde_json::to_value(c).unwrap_or(Value::Null),
            Self::List(items) => Value::String(items.join("\n")),
            Self::Countdown(_) => Value::String(format!("{{{name}}}")),
            v => v.to_page(),
        };
        match (like, self) {
            (Some(Value::String(_)), Self::Countdown(_)) => Value::String(format!("{{{name}}}")),
            (Some(Value::String(_)), Self::Color(c)) => Value::String(hex(*c)),
            (Some(Value::String(_)), v) => Value::String(v.display(0)),
            (Some(Value::Number(_)), Self::Toggle(b)) => Value::from(u8::from(*b)),
            (Some(Value::Number(n)), v) => match Self::from_json(VarKind::Number, &v.to_page()) {
                Some(Self::Number(x)) if n.is_i64() || n.is_u64() => Value::from(x.round() as i64),
                Some(Self::Number(x)) => serde_json::json!(x),
                _ => natural(),
            },
            (Some(Value::Bool(_)), v) => match Self::from_json(VarKind::Toggle, &v.to_page()) {
                Some(Self::Toggle(b)) => Value::Bool(b),
                _ => natural(),
            },
            (Some(Value::Array(_)), Self::List(items)) => serde_json::json!(items),
            // A solid paint (`{ "kind": "solid", "color": … }`) takes a color.
            (Some(Value::Object(o)), Self::Color(c)) if o.get("kind").is_some() => {
                serde_json::json!({ "kind": "solid", "color": c })
            }
            _ => natural(),
        }
    }
}

fn plain_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Null => Some(String::new()),
        _ => None,
    }
}

fn lines(s: &str) -> Vec<String> {
    s.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

fn hex(c: Rgba8) -> String {
    if c.a == 255 {
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    } else {
        format!("#{:02x}{:02x}{:02x}{:02x}", c.r, c.g, c.b, c.a)
    }
}

/// A color from `#rgb`, `#rrggbb`, `#rrggbbaa`, an `Rgba8` object or a solid paint.
pub fn color_from_json(v: &Value) -> Option<Rgba8> {
    match v {
        Value::String(s) => {
            let h = s.trim().strip_prefix('#')?;
            let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
            match h.len() {
                3 => {
                    let n = |i: usize| {
                        u8::from_str_radix(h.get(i..i + 1)?, 16)
                            .ok()
                            .map(|d| d * 17)
                    };
                    Some(Rgba8::new(n(0)?, n(1)?, n(2)?, 255))
                }
                6 => Some(Rgba8::new(byte(0)?, byte(2)?, byte(4)?, 255)),
                8 => Some(Rgba8::new(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
                _ => None,
            }
        }
        Value::Object(o) if o.contains_key("color") => color_from_json(&o["color"]),
        Value::Object(_) => serde_json::from_value(v.clone()).ok(),
        _ => None,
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

/// Why `name` can't name a variable: empty, built in, or with characters placeholders use.
pub fn check_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("A variable needs a name".into());
    }
    if name.trim() != name {
        return Err("A variable name can't start or end with a space".into());
    }
    if BUILT_IN.contains(&name) {
        return Err(format!("\"{name}\" is built in"));
    }
    if is_channel(name) {
        return Err(format!(
            "\"{name}\" is a channel variable: Clutch keeps it up to date"
        ));
    }
    if name.contains(['{', '}', ':']) {
        return Err("A variable name can't hold { } or :".into());
    }
    Ok(())
}

/// The variable named `name`.
pub fn named<'a>(vars: &'a [Variable], name: &str) -> Option<&'a Variable> {
    vars.iter().find(|v| v.name == name)
}

/// The variable `id`.
pub fn by_id(vars: &[Variable], id: VariableId) -> Option<&Variable> {
    vars.iter().find(|v| v.id == id)
}

/// Every variable as pages get it, by name.
pub fn to_page(vars: &[Variable]) -> serde_json::Map<String, Value> {
    vars.iter()
        .map(|v| (v.name.clone(), v.value.to_page()))
        .collect()
}

/// A source's settings with each bound key replaced by its variable's value. Bindings to
/// variables that no longer exist keep the setting's own value.
pub fn resolve(
    settings: &Value,
    bindings: &BTreeMap<String, VariableId>,
    vars: &[Variable],
) -> Value {
    let mut out = match settings {
        Value::Object(_) => settings.clone(),
        _ => Value::Object(Default::default()),
    };
    for (key, id) in bindings {
        if let Some(var) = by_id(vars, *id) {
            let value = var.value.for_setting(&var.name, settings.get(key));
            out[key.as_str()] = value;
        }
    }
    out
}

/// Variables shared by every setup, kept in a file of their own (like shared macros). A setup
/// keeps a copy (so older versions still open it); the file replaces it when the setup opens.
pub mod shared {
    use super::Variable;
    use crate::persist::{PersistError, write_atomic};
    use std::path::Path;

    /// The shared variables of `vars`, in their order.
    pub fn shared_part(vars: &[Variable]) -> Vec<Variable> {
        vars.iter().filter(|v| v.shared).cloned().collect()
    }

    /// The variables a setup opens with: its own, with each shared one taken from `shared`
    /// (matched by id, then by name, keeping the setup's id so its bindings hold), then the
    /// shared ones it doesn't have.
    pub fn combine(shared: &[Variable], own: &[Variable]) -> Vec<Variable> {
        let mut out: Vec<Variable> = own.to_vec();
        for s in shared {
            let at = out
                .iter()
                .position(|v| v.id == s.id)
                .or_else(|| out.iter().position(|v| v.name == s.name));
            match at {
                Some(i) => {
                    let id = out[i].id;
                    out[i] = Variable { id, ..s.clone() };
                }
                None => out.push(s.clone()),
            }
        }
        // A name taken twice (a shared one matched by id, another by name) keeps the first.
        let mut seen = std::collections::HashSet::new();
        out.retain(|v| seen.insert(v.name.clone()));
        out
    }

    /// Reads the shared file (`None` when there is none).
    pub fn read(path: &Path) -> Result<Option<Vec<Variable>>, PersistError> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(PersistError::Io {
                    path: path.to_owned(),
                    source,
                });
            }
        };
        Ok(Some(serde_json::from_str(&text)?))
    }

    pub fn write(path: &Path, vars: &[Variable]) -> Result<(), PersistError> {
        let json = serde_json::to_string_pretty(vars)?;
        write_atomic(path, json.as_bytes())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::{VarValue, Variable};

        fn shared(name: &str, value: &str) -> Variable {
            let mut v = Variable::new(name, VarValue::Text(value.into()));
            v.shared = true;
            v
        }

        #[test]
        fn shared_variables_replace_the_setups_copy() {
            let handle = shared("handle", "@new");
            let mut old_copy = handle.clone();
            old_copy.value = VarValue::Text("@old".into());
            let own = Variable::new("game", VarValue::Text("Apex".into()));
            // Same name, other id (made in this setup before it was shared): keeps its id.
            let local_logo = Variable::new("logo", VarValue::Text(String::new()));
            let logo = shared("logo", "C:/logo.png");
            let socials = shared("socials", "x");
            let out = combine(
                &[handle.clone(), logo, socials],
                &[old_copy, own.clone(), local_logo.clone()],
            );
            let names: Vec<_> = out.iter().map(|v| v.name.as_str()).collect();
            assert_eq!(names, ["handle", "game", "logo", "socials"]);
            assert_eq!(out[0], handle);
            assert_eq!(out[1], own);
            assert_eq!(out[2].id, local_logo.id);
            assert_eq!(out[2].value, VarValue::Text("C:/logo.png".into()));
            assert!(out[2].shared);
            assert_eq!(shared_part(&out).len(), 3);
        }

        #[test]
        fn file_round_trip() {
            let dir = std::env::temp_dir().join(format!("clutch-vars-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("variables.json");
            assert_eq!(read(&path).unwrap(), None);
            let vars = vec![shared("handle", "@me")];
            write(&path, &vars).unwrap();
            assert_eq!(read(&path).unwrap(), Some(vars));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

/// Reads the `info` map of setups saved by test builds before variables into `variables`.
pub(crate) fn upgrade_info(project: &mut Value) {
    let Some(obj) = project.as_object_mut() else {
        return;
    };
    let Some(Value::Object(info)) = obj.remove("info") else {
        return;
    };
    if obj.contains_key("variables") {
        return;
    }
    let vars: Vec<Variable> = info
        .into_iter()
        .filter(|(name, _)| check_name(name).is_ok())
        .filter_map(|(name, v)| {
            let value = match v.get("type").and_then(Value::as_str)? {
                "text" => VarValue::Text(v.get("value")?.as_str()?.to_owned()),
                "number" => VarValue::Number(v.get("value")?.as_f64()?),
                "countdown" => VarValue::Countdown(serde_json::from_value(v).ok()?),
                _ => return None,
            };
            Some(Variable::new(name, value))
        })
        .collect();
    if let Ok(v) = serde_json::to_value(vars) {
        obj.insert("variables".into(), v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn choices_cycle_and_toggles_flip() {
        let mut game = Variable::new("game", VarValue::Choice("Valorant".into()));
        game.options = vec!["Apex".into(), "PUBG".into(), "Valorant".into()];
        assert_eq!(game.cycled(false), Ok(VarValue::Choice("Apex".into())));
        assert_eq!(game.cycled(true), Ok(VarValue::Choice("PUBG".into())));
        game.value = VarValue::Choice("gone".into());
        assert_eq!(game.cycled(false), Ok(VarValue::Choice("Apex".into())));
        assert_eq!(game.cycled(true), Ok(VarValue::Choice("Valorant".into())));
        game.options.clear();
        assert!(game.cycled(false).is_err());
        let live = Variable::new("live", VarValue::Toggle(false));
        assert_eq!(live.cycled(false), Ok(VarValue::Toggle(true)));
        let title = Variable::new("title", VarValue::Text("x".into()));
        assert_eq!(
            title.cycled(false).unwrap_err(),
            "“title” is text: only choices and on/off variables can be cycled"
        );
    }

    #[test]
    fn serde_round_trip() {
        let mut logo = Variable::new("logo", VarValue::File("C:/logo.png".into()));
        logo.filter = FileFilter::Image;
        logo.shared = true;
        let mut mode = Variable::new("mode", VarValue::Choice("chill".into()));
        mode.options = vec!["chill".into(), "ranked".into()];
        let vars = vec![
            Variable::new("game", VarValue::Text("Apex".into())),
            Variable::new("start", VarValue::Countdown(Countdown::ending_at(5))),
            Variable::new("brb", VarValue::Countdown(Countdown::default())),
            Variable::new("accent", VarValue::Color(Rgba8::new(255, 0, 0, 255))),
            Variable::new("tips", VarValue::List(vec!["a".into(), "b".into()])),
            logo,
            mode,
        ];
        let json = serde_json::to_string(&vars).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Variable>>(&json).unwrap(), vars);
        assert!(json.contains(r#""value":{"text":"Apex"}"#), "{json}");
        assert!(json.contains(r#""value":{"countdown":{}}"#), "{json}");
    }

    #[test]
    fn countdowns_count_and_show() {
        let c = VarValue::Countdown(Countdown::ending_at(10_000));
        assert_eq!(c.display(4_500), "00:06");
        assert_eq!(c.display(20_000), "00:00");
        let paused = Countdown {
            ends_at_ms: None,
            paused_left_ms: Some(90_000),
        };
        assert_eq!(VarValue::Countdown(paused).display(0), "01:30");
        assert_eq!(clock(3_725_000), "1:02:05");
    }

    #[test]
    fn values_read_from_json() {
        use VarKind::*;
        assert_eq!(
            VarValue::from_json(Number, &json!(" 2,5 ")),
            Some(VarValue::Number(2.5))
        );
        assert_eq!(VarValue::from_json(Number, &json!("high")), None);
        assert_eq!(
            VarValue::from_json(Toggle, &json!("on")),
            Some(VarValue::Toggle(true))
        );
        assert_eq!(
            VarValue::from_json(Color, &json!("#f80")),
            Some(VarValue::Color(Rgba8::new(255, 136, 0, 255)))
        );
        assert_eq!(
            VarValue::from_json(Color, &json!({ "r": 1, "g": 2, "b": 3, "a": 4 })),
            Some(VarValue::Color(Rgba8::new(1, 2, 3, 4)))
        );
        assert_eq!(
            VarValue::from_json(List, &json!("one\n\n two ")),
            Some(VarValue::List(vec!["one".into(), "two".into()]))
        );
        assert_eq!(VarValue::from_json(Text, &json!([1])), None);
    }

    #[test]
    fn settings_get_values_in_their_own_shape() {
        let n = VarValue::Number(3.6);
        assert_eq!(n.for_setting("n", Some(&json!("x"))), json!("3.6"));
        assert_eq!(n.for_setting("n", Some(&json!(1))), json!(4));
        assert_eq!(n.for_setting("n", Some(&json!(1.5))), json!(3.6));
        let t = VarValue::Text("12".into());
        assert_eq!(t.for_setting("t", Some(&json!(0))), json!(12));
        let c = VarValue::Countdown(Countdown::ending_at(1));
        assert_eq!(c.for_setting("start", Some(&json!(""))), json!("{start}"));
        let red = VarValue::Color(Rgba8::new(255, 0, 0, 255));
        assert_eq!(red.for_setting("c", Some(&json!("#000"))), json!("#ff0000"));
        assert_eq!(
            red.for_setting("c", None),
            json!({ "r": 255, "g": 0, "b": 0, "a": 255 })
        );
        assert_eq!(
            red.for_setting("c", Some(&json!({ "kind": "linear" }))),
            json!({ "kind": "solid", "color": { "r": 255, "g": 0, "b": 0, "a": 255 } })
        );
        let l = VarValue::List(vec!["a".into(), "b".into()]);
        assert_eq!(l.for_setting("l", Some(&json!(""))), json!("a\nb"));
        assert_eq!(l.for_setting("l", Some(&json!([]))), json!(["a", "b"]));
    }

    #[test]
    fn resolve_replaces_bound_keys() {
        let game = Variable::new("game", VarValue::Text("Apex".into()));
        let mut bindings = BTreeMap::new();
        bindings.insert("text".into(), game.id);
        bindings.insert("gone".into(), VariableId::new());
        let s = json!({ "text": "PUBG", "size": 40, "gone": "kept" });
        let r = resolve(&s, &bindings, std::slice::from_ref(&game));
        assert_eq!(r, json!({ "text": "Apex", "size": 40, "gone": "kept" }));
    }

    #[test]
    fn names() {
        assert!(check_name("game").is_ok());
        assert!(check_name("next stream").is_ok());
        assert!(check_name("").is_err());
        assert!(check_name("uptime").is_err());
        assert!(
            check_name("followers.twitch").is_err(),
            "a channel variable"
        );
        assert!(check_name("followers").is_ok());
        assert!(check_name("a:b").is_err());
        assert!(check_name(" x").is_err());
    }

    #[test]
    fn old_info_becomes_variables() {
        let mut p = json!({ "info": {
            "game": { "type": "text", "value": "Apex" },
            "round": { "type": "number", "value": 2.0 },
            "start": { "type": "countdown", "ends_at_ms": 9 } } });
        upgrade_info(&mut p);
        assert!(p.get("info").is_none());
        let vars: Vec<Variable> = serde_json::from_value(p["variables"].clone()).unwrap();
        let got: Vec<_> = vars
            .iter()
            .map(|v| (v.name.as_str(), v.value.clone()))
            .collect();
        assert_eq!(
            got,
            [
                ("game", VarValue::Text("Apex".into())),
                ("round", VarValue::Number(2.0)),
                ("start", VarValue::Countdown(Countdown::ending_at(9))),
            ]
        );
    }
}
