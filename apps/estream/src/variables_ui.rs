//! The Variables panel and setting binding: which variables fit which settings, turning a
//! setting into a variable, the panel's rows, and countdown times typed as `5` or `21:00`.

use chrono::{NaiveDateTime, NaiveTime, TimeDelta};
use estream_core::VariableId;
use estream_engine::{PropKind, Property};
use estream_project::{FileFilter, Project, VarKind, VarValue, Variable};
use serde_json::Value;

/// The panel's type names, in `VarKind::ALL` order (a row's `kind` indexes it).
pub fn kind_labels() -> Vec<&'static str> {
    VarKind::ALL.iter().map(|k| k.label()).collect()
}

pub fn kind_index(kind: VarKind) -> i32 {
    VarKind::ALL.iter().position(|k| *k == kind).unwrap_or(0) as i32
}

/// Whether variable `var` can feed a setting of kind `prop`.
pub fn fits(prop: &PropKind, var: &Variable) -> bool {
    use VarKind as V;
    match prop {
        PropKind::Bool => var.kind() == V::Toggle,
        PropKind::Int { .. } | PropKind::Float { .. } => var.kind() == V::Number,
        PropKind::Text { .. } => matches!(
            var.kind(),
            V::Text | V::Number | V::Choice | V::List | V::Countdown | V::Toggle
        ),
        PropKind::Color | PropKind::Gradient => var.kind() == V::Color,
        PropKind::Path { filters } => {
            var.kind() == V::File
                && (filters.is_empty()
                    || var.filter == FileFilter::Any
                    || var
                        .filter
                        .extensions()
                        .iter()
                        .any(|e| filters.iter().any(|f| f.eq_ignore_ascii_case(e))))
        }
        PropKind::Select { .. } => matches!(var.kind(), V::Choice | V::Text),
        PropKind::Font => var.kind() == V::Text,
        PropKind::Button { .. } => false,
    }
}

/// Whether a setting of kind `prop` can be bound at all.
pub fn bindable(prop: &PropKind) -> bool {
    !matches!(prop, PropKind::Button { .. })
}

/// A new variable holding a setting's current value `value`, of the type that fits it.
pub fn from_setting(name: &str, prop: &Property, value: &Value) -> Variable {
    let kind = match &prop.kind {
        PropKind::Bool => VarKind::Toggle,
        PropKind::Int { .. } | PropKind::Float { .. } => VarKind::Number,
        PropKind::Color | PropKind::Gradient => VarKind::Color,
        PropKind::Path { .. } => VarKind::File,
        PropKind::Select { .. } => VarKind::Choice,
        PropKind::Text { .. } | PropKind::Font | PropKind::Button { .. } => VarKind::Text,
    };
    let value = VarValue::from_json(kind, value).unwrap_or_else(|| VarValue::empty(kind));
    let mut var = Variable::new(name, value);
    match &prop.kind {
        PropKind::Select { options } => {
            var.options = options
                .iter()
                .map(|o| match &o.value {
                    Value::String(s) => s.clone(),
                    v => v.to_string(),
                })
                .collect();
        }
        PropKind::Path { filters } => {
            let takes = |f: FileFilter| {
                filters
                    .iter()
                    .any(|e| f.extensions().contains(&e.to_lowercase().as_str()))
            };
            var.filter = [FileFilter::Image, FileFilter::Video, FileFilter::Audio]
                .into_iter()
                .find(|f| takes(*f))
                .unwrap_or(FileFilter::Any);
        }
        _ => {}
    }
    var
}

/// `wanted` as a variable name nobody in `project` uses: lower case, with a number added when
/// taken (`game`, `game 2`).
pub fn free_name(project: &Project, wanted: &str) -> String {
    let base: String = wanted
        .trim()
        .chars()
        .filter(|c| !matches!(c, '{' | '}' | ':'))
        .collect::<String>()
        .to_lowercase();
    let base = if base.trim().is_empty() || estream_project::variables::check_name(&base).is_err() {
        "variable".to_owned()
    } else {
        base.trim().to_owned()
    };
    let taken = |n: &str| project.variables.iter().any(|v| v.name == n);
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|i| format!("{base} {i}"))
        .find(|n| !taken(n))
        .unwrap_or(base)
}

/// Why `name` can't name a new (or renamed) variable: the project rules, or another variable
/// (other than `except`) already called that, ignoring case, since `{Game}` and `{game}` side
/// by side are easy to mix up.
pub fn check_new_name(
    project: &Project,
    name: &str,
    except: Option<VariableId>,
) -> Result<(), String> {
    estream_project::variables::check_name(name)?;
    let lower = name.to_lowercase();
    match project
        .variables
        .iter()
        .find(|v| Some(v.id) != except && v.name.to_lowercase() == lower)
    {
        Some(v) => Err(format!("There's already a variable called “{}”", v.name)),
        None => Ok(()),
    }
}

/// A choice option as the panel shows it. A window picked for a capture is stored as
/// program, window class and title joined by an invisible separator: shown as
/// "Title (program.exe)".
pub fn option_label(option: &str) -> String {
    let mut parts = option.splitn(3, '\u{1f}');
    let (Some(exe), Some(_class), Some(title)) = (parts.next(), parts.next(), parts.next()) else {
        return option.to_owned();
    };
    match (exe.trim(), title.trim()) {
        ("", title) => title.to_owned(),
        (exe, "") => exe.to_owned(),
        (exe, title) => format!("{title} ({exe})"),
    }
}

/// The variable names scene `scene` uses: settings of its sources bound to a variable, and
/// `{placeholders}` in its text sources' text (built-in and channel names included).
pub fn used_in_scene(
    project: &Project,
    scene: estream_core::SceneId,
) -> std::collections::HashSet<String> {
    let mut used = std::collections::HashSet::new();
    let Some(scene) = project.scene(scene) else {
        return used;
    };
    scene.walk(&mut |item| {
        let Some(source) = item.source_id().and_then(|id| project.source(id)) else {
            return;
        };
        for id in source.bindings.values() {
            if let Some(v) = estream_project::variables::by_id(&project.variables, *id) {
                used.insert(v.name.clone());
            }
        }
        if source.kind == "text"
            && let Some(text) = source.settings.get("text").and_then(Value::as_str)
        {
            for (_, name) in crate::var_hints::placeholders(text) {
                used.insert(crate::var_hints::variable_name(name).to_owned());
            }
        }
    });
    used
}

/// How many source settings are bound to `id`.
pub fn uses(project: &Project, id: VariableId) -> usize {
    project
        .sources
        .iter()
        .map(|s| s.bindings.values().filter(|v| **v == id).count())
        .sum()
}

/// The value as the panel's text field shows it.
pub fn edit_text(value: &VarValue, now_ms: i64) -> String {
    match value {
        VarValue::Toggle(b) => b.to_string(),
        v => v.display(now_ms),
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
    use estream_engine::SelectOption;
    use serde_json::json;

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
    fn variables_fit_settings_of_their_kind() {
        let text = Variable::new("game", VarValue::Text("Apex".into()));
        let start = Variable::new("start", VarValue::Countdown(Default::default()));
        let mut logo = Variable::new("logo", VarValue::File(String::new()));
        logo.filter = FileFilter::Image;
        let images = PropKind::Path {
            filters: vec!["png".into(), "jpg".into()],
        };
        let sounds = PropKind::Path {
            filters: vec!["mp3".into()],
        };
        assert!(fits(&PropKind::Text { multiline: false }, &text));
        assert!(fits(&PropKind::Text { multiline: false }, &start));
        assert!(!fits(&PropKind::Bool, &text));
        assert!(fits(&images, &logo));
        assert!(!fits(&sounds, &logo));
        assert!(!fits(&images, &text));
        assert!(!bindable(&PropKind::Button { text: "Go".into() }));
    }

    #[test]
    fn settings_become_variables_of_the_fitting_type() {
        let p = Property::text("text", "Text", true, "");
        let v = from_setting("caption", &p, &json!("Hello"));
        assert_eq!(v.value, VarValue::Text("Hello".into()));
        let p = Property::new(
            "file",
            "Image",
            PropKind::Path {
                filters: vec!["png".into()],
            },
            "",
        );
        let v = from_setting("logo", &p, &json!("C:/a.png"));
        assert_eq!(v.value, VarValue::File("C:/a.png".into()));
        assert_eq!(v.filter, FileFilter::Image);
        let p = Property::select(
            "mode",
            "Mode",
            vec![SelectOption::new("a", "A"), SelectOption::new(2, "Two")],
            "a",
        );
        let v = from_setting("mode", &p, &json!("a"));
        assert_eq!(v.options, ["a", "2"]);
        let p = Property::float("size", "Size", 0.0, 10.0, 0.5, 1.0);
        assert_eq!(
            from_setting("s", &p, &json!(2.5)).value,
            VarValue::Number(2.5)
        );
    }

    #[test]
    fn new_names_are_free() {
        let mut p = Project::new_default(1920, 1080, estream_core::Rational::fps(60));
        assert_eq!(free_name(&p, "Game tonight"), "game tonight");
        p.variables
            .push(Variable::new("game", VarValue::Text(String::new())));
        assert_eq!(free_name(&p, "Game"), "game 2");
        assert_eq!(free_name(&p, "uptime"), "variable");
        assert_eq!(free_name(&p, "{}"), "variable");
    }

    #[test]
    fn a_name_in_use_is_refused_whatever_its_case() {
        let mut p = Project::new_default(1920, 1080, estream_core::Rational::fps(60));
        let game = Variable::new("game", VarValue::Text(String::new()));
        let id = game.id;
        p.variables.push(game);
        assert!(
            check_new_name(&p, "Game", None)
                .unwrap_err()
                .contains("“game”")
        );
        assert!(check_new_name(&p, "game", None).is_err());
        assert!(check_new_name(&p, "uptime", None).is_err(), "built in");
        assert!(check_new_name(&p, "topic", None).is_ok());
        // Renaming a variable to itself in another case is fine.
        assert!(check_new_name(&p, "Game", Some(id)).is_ok());
    }

    #[test]
    fn a_picked_window_reads_as_its_title_and_program() {
        assert_eq!(
            option_label("r5apex_dx12.exe\u{1f}Respawn001\u{1f}Apex Legends"),
            "Apex Legends (r5apex_dx12.exe)"
        );
        assert_eq!(option_label("game.exe\u{1f}Cls\u{1f} "), "game.exe");
        assert_eq!(option_label("\u{1f}Cls\u{1f}Title"), "Title");
        assert_eq!(option_label("Apex Legends"), "Apex Legends");
    }

    #[test]
    fn scene_uses_bound_and_placeholder_names() {
        use estream_project::{SceneItem, SourceDef};
        let mut p = Project::new_default(1920, 1080, estream_core::Rational::fps(60));
        let logo = Variable::new("logo", VarValue::Text(String::new()));
        let (logo_id, scene) = (logo.id, p.scenes[0].id);
        p.variables = vec![
            logo,
            Variable::new("game", VarValue::Text("Apex".into())),
            Variable::new("unused", VarValue::Text(String::new())),
        ];
        let text = SourceDef::new(
            "Title",
            "text",
            serde_json::json!({ "text": "{game} · {followers.twitch} {{x}}" }),
        );
        let mut image = SourceDef::new("Logo", "image", serde_json::json!({}));
        image.bindings.insert("file".into(), logo_id);
        p.scenes[0].items = vec![
            SceneItem::source(text.id),
            SceneItem::group("Group", vec![SceneItem::source(image.id)]),
        ];
        p.sources = vec![text, image];
        let mut used: Vec<_> = used_in_scene(&p, scene).into_iter().collect();
        used.sort();
        assert_eq!(used, ["followers.twitch", "game", "logo"]);
    }
}
