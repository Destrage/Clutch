//! Macros and the scene transition, for the MCP tools. Macros are read and written as the JSON
//! the setup file uses, except that scenes, sources and reactions may be given by name. Changes
//! go through the command bus like an edit on the Automation page.

use crate::studio::Studio;
use estream_core::{MacroId, PadId, SceneId, SourceId};
use estream_engine::Command;
use estream_project::{
    Ease, Macro, MoveSettings, Project, SoundFade, Step, Transition, Trigger, walk_steps,
};
use serde_json::{Value, json};

fn snapshot(studio: &dyn Studio) -> Result<std::sync::Arc<Project>, String> {
    Ok(studio.engine().ok_or("no setup is open")?.snapshot())
}

fn execute(studio: &dyn Studio, command: Command) -> Result<(), String> {
    studio
        .engine()
        .ok_or("no setup is open")?
        .execute(command)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn find<'p>(p: &'p Project, name: &str) -> Result<&'p Macro, String> {
    let name = name.trim();
    p.automation
        .macros
        .iter()
        .find(|m| m.name == name)
        .or_else(|| {
            p.automation
                .macros
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(name))
        })
        .ok_or_else(|| {
            let all: Vec<_> = p
                .automation
                .macros
                .iter()
                .map(|m| format!("“{}”", m.name))
                .collect();
            format!(
                "There's no macro named “{name}”. Macros: {}.",
                if all.is_empty() {
                    "none".into()
                } else {
                    all.join(", ")
                }
            )
        })
}

fn trigger_type(t: &Trigger) -> String {
    serde_json::to_value(t)
        .ok()
        .and_then(|v| v.get("type").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_default()
}

/// Every macro: its name, whether it is on and shared, its trigger types and step count.
pub fn list(p: &Project) -> Value {
    let macros: Vec<Value> = p
        .automation
        .macros
        .iter()
        .map(|m| {
            let mut steps = 0;
            walk_steps(&m.steps, &mut |_| steps += 1);
            json!({
                "name": m.name,
                "enabled": m.enabled,
                "shared": !m.setup_only,
                "triggers": m.triggers.iter().map(trigger_type).collect::<Vec<_>>(),
                "steps": steps,
            })
        })
        .collect();
    json!({ "macros": macros })
}

/// The names of the scenes, sources and reactions a macro's JSON refers to, by id.
fn id_names(p: &Project) -> serde_json::Map<String, Value> {
    let mut names = serde_json::Map::new();
    for s in &p.scenes {
        names.insert(s.id.to_string(), json!(format!("scene “{}”", s.name)));
    }
    for s in &p.sources {
        names.insert(s.id.to_string(), json!(format!("source “{}”", s.name)));
    }
    for pad in p.soundboard.pads() {
        names.insert(
            pad.id.to_string(),
            json!(format!("reaction “{}”", pad.name)),
        );
    }
    names
}

/// One macro as the setup file stores it, with what its ids name.
pub fn get(p: &Project, name: &str) -> Result<Value, String> {
    let m = find(p, name)?;
    let value = serde_json::to_value(m).map_err(|e| e.to_string())?;
    let mut used = serde_json::Map::new();
    let names = id_names(p);
    collect_ids(&value, &names, &mut used);
    Ok(json!({ "macro": value, "names": used }))
}

fn collect_ids(
    v: &Value,
    names: &serde_json::Map<String, Value>,
    out: &mut serde_json::Map<String, Value>,
) {
    match v {
        Value::String(s) => {
            if let Some(n) = names.get(s) {
                out.insert(s.clone(), n.clone());
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_ids(x, names, out)),
        Value::Object(o) => o.values().for_each(|x| collect_ids(x, names, out)),
        _ => {}
    }
}

/// Swaps a scene, source or reaction given by name for its id, so an agent can write
/// `"scene": "Live"`.
fn resolve_names(v: &mut Value, p: &Project) -> Result<(), String> {
    match v {
        Value::Array(a) => a.iter_mut().try_for_each(|x| resolve_names(x, p)),
        Value::Object(o) => {
            for (key, x) in o.iter_mut() {
                if let Value::String(s) = x
                    && uuid::Uuid::parse_str(s).is_err()
                {
                    let id = match key.as_str() {
                        "scene" => scene_id(p, s)?.to_string(),
                        "source" => source_id(p, s)?.to_string(),
                        "pad" => pad_id(p, s)?.to_string(),
                        _ => continue,
                    };
                    *s = id;
                } else {
                    resolve_names(x, p)?;
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn scene_id(p: &Project, name: &str) -> Result<SceneId, String> {
    p.scenes
        .iter()
        .find(|s| s.name == name)
        .or_else(|| p.scenes.iter().find(|s| s.name.eq_ignore_ascii_case(name)))
        .map(|s| s.id)
        .ok_or_else(|| format!("There's no scene named “{name}”"))
}

fn source_id(p: &Project, name: &str) -> Result<SourceId, String> {
    p.sources
        .iter()
        .find(|s| s.name == name)
        .or_else(|| p.sources.iter().find(|s| s.name.eq_ignore_ascii_case(name)))
        .map(|s| s.id)
        .ok_or_else(|| format!("There's no source named “{name}”"))
}

fn pad_id(p: &Project, name: &str) -> Result<PadId, String> {
    p.soundboard
        .pads()
        .find(|x| x.name.eq_ignore_ascii_case(name))
        .map(|x| x.id)
        .ok_or_else(|| format!("There's no reaction named “{name}”"))
}

const STEP_TYPES: &str = "switch_scene, source_visible, source_mute, output, save_replay, \
    save_clip, studio_transition, action, play_pad, stop_sounds, wait, set_variable, \
    start_countdown, stop_countdown, cycle_variable, reload_source, if";

/// Checks what a macro points at: unknown step types and missing scenes or sources.
fn check(p: &Project, m: &Macro) -> Result<(), String> {
    let mut problem = None;
    walk_steps(&m.steps, &mut |step| {
        if problem.is_some() {
            return;
        }
        problem = match step {
            Step::Unknown(v) => {
                let kind = v.get("type").and_then(Value::as_str).unwrap_or("(no type)");
                Some(format!(
                    "“{kind}” isn't a step Clutch knows. Steps: {STEP_TYPES}."
                ))
            }
            Step::SwitchScene { scene, .. } if p.scene(*scene).is_none() => {
                Some(format!("The scene {scene} isn't in this setup"))
            }
            Step::SourceVisible { source, .. }
            | Step::SourceMute { source, .. }
            | Step::ReloadSource { source }
                if p.source(*source).is_none() =>
            {
                Some(format!("The source {source} isn't in this setup"))
            }
            _ => None,
        };
    });
    match problem {
        Some(p) => Err(p),
        None => Ok(()),
    }
}

/// Creates or replaces (by name) a macro from its setup-file JSON. `id` may be left out.
pub fn save(studio: &dyn Studio, value: &Value) -> Result<String, String> {
    let p = snapshot(studio)?;
    let mut value = value.clone();
    let obj = value
        .as_object_mut()
        .ok_or("give the macro as an object, as get_macro returns it")?;
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .ok_or("the macro needs a `name`")?
        .to_owned();
    let existing = p
        .automation
        .macros
        .iter()
        .find(|m| m.name.eq_ignore_ascii_case(&name));
    if !obj.contains_key("id") {
        let id = existing.map_or_else(MacroId::new, |m| m.id);
        obj.insert("id".into(), json!(id));
    }
    resolve_names(&mut value, &p)?;
    let m: Macro = serde_json::from_value(value).map_err(|e| format!("not a macro: {e}"))?;
    check(&p, &m)?;
    let mut automation = p.automation.clone();
    let replaced = match automation.macros.iter_mut().find(|x| x.id == m.id) {
        Some(slot) => {
            *slot = m;
            true
        }
        None => {
            automation.macros.push(m);
            false
        }
    };
    execute(studio, Command::SetAutomation { automation })?;
    Ok(if replaced {
        format!("Saved “{name}”")
    } else {
        format!("Added “{name}”; it shows on the Automation page")
    })
}

pub fn delete(studio: &dyn Studio, name: &str) -> Result<String, String> {
    let p = snapshot(studio)?;
    let m = find(&p, name)?;
    let (id, name) = (m.id, m.name.clone());
    let mut automation = p.automation.clone();
    automation.macros.retain(|m| m.id != id);
    execute(studio, Command::SetAutomation { automation })?;
    Ok(format!("Deleted “{name}”"))
}

/// The scene transition (one for the whole setup).
pub fn transition(p: &Project) -> Value {
    json!({
        "transition": p.transition,
        "label": p.transition.kind.label(),
    })
}

/// Changes the parts of the scene transition given: `kind` (a type such as "fade", or an
/// object like `{ "type": "slide", "direction": "left" }`), `duration_ms`, `move_matching`,
/// `ease` and `curved`.
pub fn set_transition(studio: &dyn Studio, args: &Value) -> Result<String, String> {
    let p = snapshot(studio)?;
    let mut t: Transition = p.transition.clone();
    if let Some(kind) = args.get("kind").filter(|k| !k.is_null()) {
        let kind = match kind {
            Value::String(s) => {
                let mut k = json!({ "type": s.trim().to_lowercase().replace([' ', '-'], "_") });
                if let Some(Value::Object(extra)) = args.get("kind_settings") {
                    for (key, v) in extra {
                        k[key] = v.clone();
                    }
                }
                k
            }
            other => other.clone(),
        };
        t.kind = serde_json::from_value(kind).map_err(|e| {
            format!(
                "not a transition kind ({e}). Kinds: cut, fade, fade_to_color (color), slide \
                 and swipe (direction), wipe (direction, softness), stinger (file, point_ms)"
            )
        })?;
    }
    if let Some(ms) = args.get("duration_ms").and_then(Value::as_u64) {
        t.duration_ms = u32::try_from(ms.min(20_000)).unwrap_or(20_000);
    }
    let ease = match args.get("ease").and_then(Value::as_str) {
        Some(e) => Some(
            serde_json::from_value::<Ease>(json!(e.trim().to_lowercase()))
                .map_err(|_| format!("“{e}” isn't an ease. Eases: smooth, spring, linear"))?,
        ),
        None => None,
    };
    let curved = args.get("curved").and_then(Value::as_bool);
    match args.get("move_matching").and_then(Value::as_bool) {
        Some(false) => t.moves = None,
        Some(true) => {
            t.moves.get_or_insert_with(MoveSettings::default);
        }
        None => {}
    }
    if let Some(m) = t.moves.as_mut() {
        if let Some(e) = ease {
            m.ease = e;
        }
        if let Some(c) = curved {
            m.curved = c;
        }
    } else if ease.is_some() || curved == Some(true) {
        return Err("Move matching items is off: set `move_matching` to true as well".into());
    }
    match args.get("fade_sound").and_then(Value::as_bool) {
        Some(false) => t.sound = None,
        Some(true) => {
            t.sound.get_or_insert_with(SoundFade::default);
        }
        None => {}
    }
    if let Some(ms) = args.get("sound_ms").filter(|v| !v.is_null()) {
        let Some(sound) = t.sound.as_mut() else {
            return Err("Fade the sound is off: set `fade_sound` to true as well".into());
        };
        sound.length_ms = match ms.as_u64() {
            Some(0) => None,
            Some(ms) => Some(u32::try_from(ms.min(10_000)).unwrap_or(10_000)),
            None => return Err("`sound_ms` is a number of ms (0 = same as the transition)".into()),
        };
    }
    execute(
        studio,
        Command::SetTransition {
            transition: t.clone(),
        },
    )?;
    let moves = match t.moves {
        Some(m) => format!(
            ", moving matching items ({}{})",
            m.ease.label().to_lowercase(),
            if m.curved { ", curved" } else { "" }
        ),
        None => String::new(),
    };
    let sound = match t.sound {
        Some(SoundFade {
            length_ms: Some(ms),
        }) => format!(", fading the sound over {ms} ms"),
        Some(_) => ", fading the sound with it".to_owned(),
        None => String::new(),
    };
    Ok(format!(
        "Scenes change with {} ({} ms){moves}{sound}",
        t.kind.label(),
        t.duration_ms
    ))
}
