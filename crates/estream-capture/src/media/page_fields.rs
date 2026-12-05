//! Page fields: the settings a page lists in a `clutch.json` next to its HTML file. Clutch
//! shows them in the Inspector and sends their values to the page (see the overlay server).
//!
//! ```json
//! { "fields": [
//!     { "id": "game", "type": "text", "label": "Game tonight", "default": "Apex" },
//!     { "id": "tips", "type": "list", "label": "Ticker lines" } ] }
//! ```
//!
//! Values are kept in the source settings as `field_<id>`, so they save with the setup like
//! every other setting.

use estream_core::Rgba8;
use estream_engine::{PropKind, Property, SelectOption};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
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
    /// Shared stream info this field shows (`add-clutch-pages` section 3).
    #[serde(default)]
    pub info: Option<String>,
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
    #[serde(default)]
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

    /// The Inspector settings for the fields the page keeps itself (shared ones are edited in
    /// Stream info).
    pub fn properties(&self) -> Vec<Property> {
        self.fields
            .iter()
            .filter(|f| f.shared_key().is_none())
            .map(Field::property)
            .collect()
    }

    /// The fields that show shared stream info.
    pub fn shared(&self) -> impl Iterator<Item = &Field> {
        self.fields.iter().filter(|f| f.shared_key().is_some())
    }

    /// The field values to send to the page, from the source settings: defaults where unset,
    /// colors as CSS, lists as arrays, images as addresses `asset` gives (empty without one).
    /// Shared fields take their value from `info` (stream info as pages see it), or their
    /// default.
    pub fn values(&self, settings: &Value, info: &Value, asset: &dyn Fn(&Path) -> String) -> Value {
        let mut out = serde_json::Map::new();
        for f in &self.fields {
            if let Some(key) = f.shared_key() {
                let v = info.get(key).cloned().unwrap_or_else(|| f.shared_default());
                out.insert(f.id.clone(), v);
                continue;
            }
            let v = settings
                .get(format!("{PREFIX}{}", f.id))
                .cloned()
                .unwrap_or_else(|| f.property().default);
            out.insert(f.id.clone(), f.page_value(v, asset));
        }
        Value::Object(out)
    }
}

impl Field {
    /// The stream info this field shows: its `info` name, and every countdown (by id unless it
    /// names one), since countdowns are started from Stream info.
    pub fn shared_key(&self) -> Option<&str> {
        match self.info.as_deref().map(str::trim) {
            Some(k) if !k.is_empty() => Some(k),
            _ => (self.kind == "countdown").then_some(self.id.as_str()),
        }
    }

    /// How a shared field shows before Stream info has its value.
    pub fn shared_default(&self) -> Value {
        match self.kind.as_str() {
            "countdown" => serde_json::json!({ "ends_at_ms": null, "paused_left_ms": null }),
            _ if self.default.is_null() => Value::String(String::new()),
            _ => self.default.clone(),
        }
    }

    /// The label to show for the field.
    pub fn title(&self) -> &str {
        self.label()
    }

    fn key(&self) -> String {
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
            "bool" => Property::bool(&key, label, self.default.as_bool().unwrap_or(false)),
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
        let v = m.values(&settings, &Value::Null, &|p| {
            format!("/asset/{}", p.display())
        });
        assert_eq!(v["game"], "PUBG");
        assert_eq!(v["tips"], serde_json::json!(["one", "two"]));
        assert_eq!(v["logo"], "/asset/C:/logo.png");
        assert_eq!(v["accent"], "rgba(255, 0, 0, 0.502)");
        assert_eq!(v["volume"], 0.5);
        let v = m.values(&serde_json::json!({}), &Value::Null, &|_| String::new());
        assert_eq!(v["accent"], "#8ec5ff");
        assert_eq!(v["tips"], serde_json::json!(["Say hi", "Follow"]));
        assert_eq!(v["logo"], "");
    }

    #[test]
    fn shared_fields_come_from_stream_info() {
        let m = Manifest::parse(
            r#"{ "fields": [
                { "id": "game", "label": "Game tonight", "default": "PUBG", "info": "game" },
                { "id": "start", "type": "countdown", "label": "Starting in" },
                { "id": "tips", "type": "list" } ] }"#,
        )
        .unwrap();
        // Only the page's own field shows in the Inspector.
        let keys: Vec<_> = m.properties().into_iter().map(|p| p.key).collect();
        assert_eq!(keys, ["field_tips"]);
        let shared: Vec<_> = m.shared().filter_map(Field::shared_key).collect();
        assert_eq!(shared, ["game", "start"]);
        // Values from stream info, defaults without it; a per-source value is ignored.
        let settings = serde_json::json!({ "field_game": "ignored" });
        let info = serde_json::json!({ "game": "Apex", "start": { "ends_at_ms": 9 } });
        let v = m.values(&settings, &info, &|_| String::new());
        assert_eq!(v["game"], "Apex");
        assert_eq!(v["start"]["ends_at_ms"], 9);
        let v = m.values(&settings, &Value::Null, &|_| String::new());
        assert_eq!(v["game"], "PUBG");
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
