//! Page inputs: the settings a page lists in a `clutch.json` next to its HTML file. Clutch
//! shows them in the Inspector, where each can hold a value or be bound to a stream variable,
//! and sends their values to the page (see the overlay server).
//!
//! ```json
//! { "inputs": [
//!     { "id": "game", "type": "text", "label": "Game tonight", "variable": "game" },
//!     { "id": "tips", "type": "list", "label": "Ticker lines" } ] }
//! ```
//!
//! Values are kept in the source settings as `field_<id>`, so they save with the setup like
//! every other setting.

use estream_core::Rgba8;
use estream_engine::project::{
    Countdown, FileFilter, VarKind, VarValue, Variable, variables::named,
};
use estream_engine::{PropKind, Property, SelectOption};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// The file a page lists its fields in, next to the page.
pub const MANIFEST: &str = "clutch.json";
/// The settings key prefix of field values.
pub const PREFIX: &str = "field_";

/// One field as written in `clutch.json`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Field {
    pub id: String,
    #[serde(rename = "type", default = "text_type")]
    pub kind: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub default: Value,
    #[serde(default)]
    pub hint: String,
    /// The variable this input suggests binding to (`"variable": "game"`).
    #[serde(default, alias = "info")]
    pub variable: Option<String>,
    /// `number`: range and step.
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    /// `select`: the choices, as plain strings or `{ "value", "label" }`.
    #[serde(default)]
    pub options: Vec<Value>,
}

fn text_type() -> String {
    "text".into()
}

/// A page's `clutch.json`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub name: String,
    /// The page's inputs (`"inputs"`, or `"fields"` as first written).
    #[serde(default, rename = "inputs", alias = "fields")]
    pub fields: Vec<Field>,
    /// Sound levels and a spectrum the page wants (`"audio": { "source": "Music" }`).
    #[serde(default)]
    pub audio: Option<AudioAsk>,
}

/// What sound a page wants analysed: a source by name, or a canvas's mix (by name; the first
/// canvas when neither is given).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct AudioAsk {
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub canvas: Option<String>,
    /// Spectrum bands, 4 to 64 (32 when not given).
    #[serde(default)]
    pub bands: Option<u32>,
}

impl AudioAsk {
    pub fn band_count(&self) -> usize {
        self.bands.unwrap_or(32).clamp(4, 64) as usize
    }
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, String> {
        let m: Manifest = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut seen = std::collections::HashSet::new();
        for f in &m.fields {
            if f.id.trim().is_empty() {
                return Err("a field has no id".into());
            }
            if !seen.insert(f.id.as_str()) {
                return Err(format!("the id \"{}\" is used twice", f.id));
            }
        }
        Ok(m)
    }

    /// The Inspector settings for the page's inputs: each can hold a value or be bound to a
    /// variable, like any setting.
    pub fn properties(&self) -> Vec<Property> {
        self.fields.iter().map(Field::property).collect()
    }

    /// The input values to send to the page, from the source settings (with bound inputs
    /// already holding their variables' values): defaults where unset, colors as CSS, lists
    /// as arrays, images as addresses `asset` gives (empty without one), countdowns as
    /// `{ ends_at_ms, paused_left_ms }` from the countdown variable they are bound to.
    pub fn values(
        &self,
        settings: &Value,
        vars: &[Variable],
        asset: &dyn Fn(&Path) -> String,
    ) -> Value {
        let mut out = serde_json::Map::new();
        for f in &self.fields {
            let v = settings
                .get(f.key())
                .cloned()
                .unwrap_or_else(|| f.property().default);
            let v = if f.kind == "countdown" {
                countdown(&v, vars)
            } else {
                f.page_value(v, asset)
            };
            out.insert(f.id.clone(), v);
        }
        Value::Object(out)
    }
}

/// The countdown a countdown input shows: the variable its value names (`{start}`, as a bound
/// text setting gets it), or one that isn't running.
fn countdown(v: &Value, vars: &[Variable]) -> Value {
    let name = v.as_str().unwrap_or_default().trim();
    let name = name.strip_prefix('{').and_then(|n| n.strip_suffix('}'));
    let name = name.map(|n| n.strip_prefix("countdown:").unwrap_or(n).trim());
    match name.and_then(|n| named(vars, n)).map(|v| &v.value) {
        Some(VarValue::Countdown(c)) => c.to_json(),
        _ => Countdown::default().to_json(),
    }
}

impl Field {
    /// The variable this input suggests binding to: its `variable` name; a countdown without
    /// one suggests its id, since it only counts with a countdown variable.
    pub fn suggested(&self) -> Option<&str> {
        match self.variable.as_deref().map(str::trim) {
            Some(k) if !k.is_empty() => Some(k),
            _ => (self.kind == "countdown").then_some(self.id.as_str()),
        }
    }

    /// A new variable named `name` that fits this input, holding its default.
    pub fn new_variable(&self, name: &str) -> Variable {
        let kind = VarKind::from_id(&self.kind).unwrap_or(VarKind::Text);
        let default = self.property().default;
        let value = VarValue::from_json(kind, &default).unwrap_or_else(|| VarValue::empty(kind));
        let mut var = Variable::new(name, value);
        match self.kind.as_str() {
            "image" => var.filter = FileFilter::Image,
            "video" => var.filter = FileFilter::Video,
            "audio" => var.filter = FileFilter::Audio,
            _ => {}
        }
        if kind == VarKind::Choice {
            var.options = self
                .options
                .iter()
                .filter_map(|o| match o {
                    Value::Object(m) => m.get("value").and_then(Value::as_str),
                    o => o.as_str(),
                })
                .map(str::to_owned)
                .collect();
        }
        if kind == VarKind::Countdown {
            var.value = VarValue::Countdown(Countdown::default());
        }
        var
    }

    /// The label to show for the input.
    pub fn title(&self) -> &str {
        self.label()
    }

    /// The settings key holding the input's value.
    pub fn key(&self) -> String {
        format!("{PREFIX}{}", self.id)
    }

    fn label(&self) -> &str {
        if self.label.is_empty() {
            &self.id
        } else {
            &self.label
        }
    }

    /// The Inspector setting. Unknown types show as text.
    pub fn property(&self) -> Property {
        let (key, label) = (self.key(), self.label());
        let text = |d: &Value| d.as_str().unwrap_or_default().to_owned();
        let p = match self.kind.as_str() {
            "number" => {
                let (min, max) = (self.min.unwrap_or(-1e9), self.max.unwrap_or(1e9));
                let d = self.default.as_f64().unwrap_or(min.max(0.0).min(max));
                Property::float(&key, label, min, max, self.step.unwrap_or(1.0), d)
            }
            "bool" | "toggle" => {
                Property::bool(&key, label, self.default.as_bool().unwrap_or(false))
            }
            "color" => Property::new(
                &key,
                label,
                PropKind::Color,
                serde_json::to_value(parse_css_color(&text(&self.default))).unwrap_or_default(),
            ),
            "image" => Property::new(
                &key,
                label,
                PropKind::Path {
                    filters: ["png", "jpg", "jpeg", "webp", "gif", "svg"]
                        .map(String::from)
                        .to_vec(),
                },
                "",
            ),
            "file" => Property::new(&key, label, PropKind::Path { filters: vec![] }, ""),
            "select" => {
                let options: Vec<SelectOption> = self
                    .options
                    .iter()
                    .filter_map(|o| match o {
                        Value::String(s) => Some(SelectOption::new(s.clone(), s.clone())),
                        Value::Object(m) => {
                            let v = m.get("value")?.clone();
                            let l = m
                                .get("label")
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                                .unwrap_or_else(|| v.as_str().unwrap_or_default().to_owned());
                            Some(SelectOption::new(v, l))
                        }
                        _ => None,
                    })
                    .collect();
                let d = if self.default.is_null() {
                    options.first().map(|o| o.value.clone()).unwrap_or_default()
                } else {
                    self.default.clone()
                };
                Property::select(&key, label, options, d)
            }
            "list" => {
                let d = match &self.default {
                    Value::Array(a) => a
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join("\n"),
                    d => text(d),
                };
                Property::text(&key, label, true, &d).hint("One per line")
            }
            "multiline" => Property::text(&key, label, true, &text(&self.default)),
            "countdown" => {
                Property::text(&key, label, false, "").hint("Bind to a countdown variable")
            }
            _ => Property::text(&key, label, false, &text(&self.default)),
        };
        if self.hint.is_empty() {
            p
        } else {
            p.hint(&self.hint)
        }
    }

    fn page_value(&self, v: Value, asset: &dyn Fn(&Path) -> String) -> Value {
        match self.kind.as_str() {
            "color" => serde_json::from_value::<Rgba8>(v.clone())
                .map(|c| Value::String(css_color(c)))
                .unwrap_or(v),
            "list" => Value::Array(
                v.as_str()
                    .unwrap_or_default()
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(|l| Value::String(l.to_owned()))
                    .collect(),
            ),
            "image" | "file" => {
                let p = v.as_str().unwrap_or_default().trim();
                Value::String(if p.is_empty() {
                    String::new()
                } else {
                    asset(Path::new(p))
                })
            }
            _ => v,
        }
    }
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa`; white otherwise.
fn parse_css_color(s: &str) -> Rgba8 {
    let h = s.trim().trim_start_matches('#');
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    let nib = |i: usize| {
        u8::from_str_radix(h.get(i..i + 1)?, 16)
            .ok()
            .map(|n| n * 17)
    };
    let parsed = match h.len() {
        3 => (|| Some(Rgba8::new(nib(0)?, nib(1)?, nib(2)?, 255)))(),
        6 => (|| Some(Rgba8::new(byte(0)?, byte(2)?, byte(4)?, 255)))(),
        8 => (|| Some(Rgba8::new(byte(0)?, byte(2)?, byte(4)?, byte(6)?)))(),
        _ => None,
    };
    parsed.unwrap_or(Rgba8::new(255, 255, 255, 255))
}

fn css_color(c: Rgba8) -> String {
    if c.a == 255 {
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    } else {
        format!(
            "rgba({}, {}, {}, {:.3})",
            c.r,
            c.g,
            c.b,
            f32::from(c.a) / 255.0
        )
    }
}

/// A local page file that names a page of a template Clutch ships (`template:neon/live/index.html`),
/// so setups keep working on other computers and pages update with Clutch.
pub const TEMPLATE_PREFIX: &str = "template:";

static TEMPLATE_ROOT: OnceLock<PathBuf> = OnceLock::new();

/// Where the shipped templates are on this computer (set once, by the app).
pub fn set_template_root(root: PathBuf) {
    let _ = TEMPLATE_ROOT.set(root);
}

/// The shipped templates folder, once the app has set it.
pub fn template_root() -> Option<&'static Path> {
    TEMPLATE_ROOT.get().map(PathBuf::as_path)
}

/// The file a browser source's `file` setting means: a `template:` reference resolved to the
/// shipped templates folder, else the path as written (trimmed).
pub fn resolve(file: &str) -> PathBuf {
    let file = file.trim();
    match (file.strip_prefix(TEMPLATE_PREFIX), TEMPLATE_ROOT.get()) {
        (Some(rest), Some(root)) => root.join(rest.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(file),
    }
}

/// The `clutch.json` next to `page`.
pub fn manifest_path(page: &Path) -> Option<PathBuf> {
    Some(page.parent()?.join(MANIFEST))
}

/// The manifest next to `page`: `None` without one, the error text for one that can't be read.
/// Read again only when the file changes.
pub fn load(page: &Path) -> Option<Result<Arc<Manifest>, String>> {
    type Cached = (SystemTime, Result<Arc<Manifest>, String>);
    static CACHE: Mutex<Option<HashMap<PathBuf, Cached>>> = Mutex::new(None);
    let path = manifest_path(page)?;
    let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
    let mut cache = CACHE.lock().ok()?;
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some((when, m)) = cache.get(&path)
        && *when == modified
    {
        return Some(m.clone());
    }
    let m = std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|t| Manifest::parse(&t))
        .map(Arc::new);
    if let Err(e) = &m {
        tracing::warn!(path = %path.display(), error = %e, "page fields can't be read");
    }
    cache.insert(path, (modified, m.clone()));
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"{ "name": "Starting Soon", "fields": [
        { "id": "game", "label": "Game tonight", "default": "Apex" },
        { "id": "accent", "type": "color", "default": "#8ec5ff" },
        { "id": "tips", "type": "list", "default": ["Say hi", "Follow"] },
        { "id": "volume", "type": "number", "min": 0, "max": 1, "step": 0.05, "default": 0.5 },
        { "id": "logo", "type": "image" },
        { "id": "style", "type": "select", "options": ["dark", {"value": "light", "label": "Light"}] },
        { "id": "weird", "type": "hologram" } ] }"##;

    #[test]
    fn fields_become_settings_with_defaults() {
        let m = Manifest::parse(SAMPLE).unwrap();
        let props = m.properties();
        assert_eq!(props[0].key, "field_game");
        assert_eq!(props[0].label, "Game tonight");
        assert_eq!(props[0].default, "Apex");
        assert_eq!(props[1].kind, PropKind::Color);
        assert_eq!(props[2].default, "Say hi\nFollow");
        assert!(matches!(props[3].kind, PropKind::Float { .. }));
        assert_eq!(props[5].default, "dark");
        // Unknown types are text, labelled by id.
        assert_eq!(props[6].kind, PropKind::Text { multiline: false });
        assert_eq!(props[6].label, "weird");
    }

    #[test]
    fn page_values_resolve_defaults_and_convert() {
        let m = Manifest::parse(SAMPLE).unwrap();
        let settings = serde_json::json!({
            "field_game": "PUBG",
            "field_tips": "one\n\n two \n",
            "field_logo": "C:/logo.png",
            "field_accent": { "r": 255, "g": 0, "b": 0, "a": 128 },
        });
        let v = m.values(&settings, &[], &|p| format!("/asset/{}", p.display()));
        assert_eq!(v["game"], "PUBG");
        assert_eq!(v["tips"], serde_json::json!(["one", "two"]));
        assert_eq!(v["logo"], "/asset/C:/logo.png");
        assert_eq!(v["accent"], "rgba(255, 0, 0, 0.502)");
        assert_eq!(v["volume"], 0.5);
        let v = m.values(&serde_json::json!({}), &[], &|_| String::new());
        assert_eq!(v["accent"], "#8ec5ff");
        assert_eq!(v["tips"], serde_json::json!(["Say hi", "Follow"]));
        assert_eq!(v["logo"], "");
    }

    #[test]
    fn inputs_suggest_variables_and_read_countdowns() {
        let m = Manifest::parse(
            r#"{ "inputs": [
                { "id": "game", "label": "Game tonight", "default": "PUBG", "variable": "game" },
                { "id": "start", "type": "countdown", "label": "Starting in" },
                { "id": "logo", "type": "image", "variable": "logo" },
                { "id": "mode", "type": "select", "options": ["chill", "ranked"], "variable": "mode" },
                { "id": "tips", "type": "list" } ] }"#,
        )
        .unwrap();
        // Every input is a setting, countdowns too.
        let keys: Vec<_> = m.properties().into_iter().map(|p| p.key).collect();
        assert_eq!(
            keys,
            [
                "field_game",
                "field_start",
                "field_logo",
                "field_mode",
                "field_tips"
            ]
        );
        let s: Vec<_> = m.fields.iter().map(Field::suggested).collect();
        assert_eq!(
            s,
            [
                Some("game"),
                Some("start"),
                Some("logo"),
                Some("mode"),
                None
            ]
        );
        // New variables fit the input.
        let game = m.fields[0].new_variable("game");
        assert_eq!(game.value, VarValue::Text("PUBG".into()));
        assert_eq!(m.fields[1].new_variable("start").kind(), VarKind::Countdown);
        assert_eq!(m.fields[2].new_variable("logo").filter, FileFilter::Image);
        let mode = m.fields[3].new_variable("mode");
        assert_eq!(mode.options, ["chill", "ranked"]);
        assert_eq!(mode.value, VarValue::Choice("chill".into()));
        // A countdown input bound to a countdown variable gets its end time.
        let vars = [Variable::new(
            "start",
            VarValue::Countdown(Countdown::ending_at(9)),
        )];
        let settings = serde_json::json!({ "field_start": "{start}" });
        let v = m.values(&settings, &vars, &|_| String::new());
        assert_eq!(v["start"]["ends_at_ms"], 9);
        assert_eq!(v["game"], "PUBG");
        let v = m.values(&serde_json::json!({}), &vars, &|_| String::new());
        assert!(v["start"]["ends_at_ms"].is_null());
    }

    #[test]
    fn broken_manifests_say_why() {
        assert!(Manifest::parse("{ nope").is_err());
        let dup = r#"{ "fields": [ { "id": "a" }, { "id": "a" } ] }"#;
        assert!(Manifest::parse(dup).unwrap_err().contains("twice"));
        assert!(Manifest::parse(r#"{ "fields": [ { "id": " " } ] }"#).is_err());
    }

    #[test]
    fn manifest_is_read_again_when_it_changes() {
        let dir = std::env::temp_dir().join(format!("clutch-fields-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = dir.join("index.html");
        assert!(load(&page).is_none());
        std::fs::write(dir.join(MANIFEST), r#"{ "fields": [ { "id": "a" } ] }"#).unwrap();
        assert_eq!(load(&page).unwrap().unwrap().fields.len(), 1);
        // Make sure the change gets a later modification time.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(dir.join(MANIFEST), "{ broken").unwrap();
        assert!(load(&page).unwrap().is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
