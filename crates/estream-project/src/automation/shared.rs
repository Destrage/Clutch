//! Macros shared by every setup: the macros not kept to one setup, saved in one file of their
//! own. Setups have their own scenes and sources, so the file also keeps the name of every scene
//! and source the macros point at; when a setup opens, ids it doesn't have are matched by name.
//! A setup file keeps a copy of the shared macros (so older versions still open it with them),
//! which the shared file replaces when the setup opens.

use super::{Automation, Condition, Macro, Step, Trigger, walk_steps, walk_steps_mut};
use crate::model::Project;
use crate::persist::{PersistError, write_atomic};
use estream_core::{SceneId, SourceId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The shared file's contents.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SharedMacros {
    pub macros: Vec<Macro>,
    /// Names of the scenes the macros point at (from the setup that last saved them).
    pub scenes: BTreeMap<SceneId, String>,
    /// Names of the sources the macros point at.
    pub sources: BTreeMap<SourceId, String>,
}

/// The scenes `m` points at (steps and triggers).
pub fn scenes_of(m: &Macro) -> Vec<SceneId> {
    let mut steps = Vec::new();
    walk_steps(&m.steps, &mut |s| match s {
        Step::SwitchScene { scene, .. }
        | Step::If {
            when: Condition::SceneOnProgram { scene },
            ..
        } => steps.push(*scene),
        _ => {}
    });
    let triggers = m.triggers.iter().filter_map(|t| match t {
        Trigger::SceneActivated { scene } => Some(*scene),
        _ => None,
    });
    steps.into_iter().chain(triggers).collect()
}

/// The sources `m` points at.
pub fn sources_of(m: &Macro) -> Vec<SourceId> {
    let mut sources = Vec::new();
    walk_steps(&m.steps, &mut |s| match s {
        Step::SourceVisible { source, .. }
        | Step::SourceMute { source, .. }
        | Step::ReloadSource { source } => sources.push(*source),
        _ => {}
    });
    sources
}

/// The shared part of `automation` in `project`: its macros not kept to one setup, with the
/// names of what they point at. Names `project` doesn't have come from `previous` (a step
/// waiting for a scene this setup lacks keeps the name it was made with).
pub fn shared_part(
    automation: &Automation,
    project: &Project,
    previous: &SharedMacros,
) -> SharedMacros {
    let macros: Vec<Macro> = automation
        .macros
        .iter()
        .filter(|m| !m.setup_only)
        .cloned()
        .collect();
    let mut shared = SharedMacros {
        macros,
        ..Default::default()
    };
    for m in &shared.macros {
        for id in scenes_of(m) {
            let name = project
                .scene(id)
                .map(|s| s.name.clone())
                .or_else(|| previous.scenes.get(&id).cloned());
            if let Some(name) = name {
                shared.scenes.insert(id, name);
            }
        }
        for id in sources_of(m) {
            let name = project
                .source(id)
                .map(|s| s.name.clone())
                .or_else(|| previous.sources.get(&id).cloned());
            if let Some(name) = name {
                shared.sources.insert(id, name);
            }
        }
    }
    shared
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// `m` with the scenes and sources `project` doesn't have swapped for its own ones of the same
/// name, where there are.
fn resolve(mut m: Macro, shared: &SharedMacros, project: &Project) -> Macro {
    let scene = |id: SceneId| -> SceneId {
        if project.scene(id).is_some() {
            return id;
        }
        shared
            .scenes
            .get(&id)
            .and_then(|name| project.scenes.iter().find(|s| same_name(&s.name, name)))
            .map_or(id, |s| s.id)
    };
    let source = |id: SourceId| -> SourceId {
        if project.source(id).is_some() {
            return id;
        }
        shared
            .sources
            .get(&id)
            .and_then(|name| project.sources.iter().find(|s| same_name(&s.name, name)))
            .map_or(id, |s| s.id)
    };
    walk_steps_mut(&mut m.steps, &mut |step| match step {
        Step::SwitchScene { scene: id, .. }
        | Step::If {
            when: Condition::SceneOnProgram { scene: id },
            ..
        } => *id = scene(*id),
        Step::SourceVisible { source: id, .. }
        | Step::SourceMute { source: id, .. }
        | Step::ReloadSource { source: id } => *id = source(*id),
        _ => {}
    });
    for trigger in &mut m.triggers {
        if let Trigger::SceneActivated { scene: id } = trigger {
            *id = scene(*id);
        }
    }
    m
}

/// The automation `project` opens with: the shared macros (matched to its scenes and sources),
/// then its own setup-only macros. A setup-only copy of a shared macro (left by an older
/// version) is dropped.
pub fn combine(shared: &SharedMacros, project: &Project) -> Automation {
    let mut macros: Vec<Macro> = shared
        .macros
        .iter()
        .filter(|m| !m.setup_only)
        .map(|m| resolve(m.clone(), shared, project))
        .collect();
    let own = project
        .automation
        .macros
        .iter()
        .filter(|m| m.setup_only && !macros.iter().any(|s| s.id == m.id))
        .cloned()
        .collect::<Vec<_>>();
    macros.extend(own);
    Automation { macros }
}

/// What `m` needs that `project` doesn't have, for the macro list: "Needs scene “BRB”".
pub fn needs(m: &Macro, project: &Project, shared: &SharedMacros) -> Option<String> {
    if let Some(id) = scenes_of(m)
        .into_iter()
        .find(|id| project.scene(*id).is_none())
    {
        return Some(match shared.scenes.get(&id) {
            Some(name) => format!("Needs scene “{name}”"),
            None => "Needs a scene that was removed".into(),
        });
    }
    let id = sources_of(m)
        .into_iter()
        .find(|id| project.source(*id).is_none())?;
    Some(match shared.sources.get(&id) {
        Some(name) => format!("Needs source “{name}”"),
        None => "Needs a source that was removed".into(),
    })
}

/// Reads the shared file (`None` when there is none yet).
pub fn read(path: &Path) -> Result<Option<SharedMacros>, PersistError> {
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

/// Writes the shared file.
pub fn write(path: &Path, shared: &SharedMacros) -> Result<(), PersistError> {
    let json = serde_json::to_string_pretty(shared)?;
    write_atomic(path, json.as_bytes())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::automation::{OutputKind, Toggle};
    use crate::model::{Scene, SourceDef};

    fn setup(scenes: &[&str], sources: &[&str]) -> Project {
        let mut p = Project::new_default(1280, 720, estream_core::Rational::fps(30));
        let canvas = p.canvases[0].id;
        p.scenes = scenes.iter().map(|n| Scene::new(*n, canvas)).collect();
        p.sources = sources
            .iter()
            .map(|n| SourceDef::new(*n, "color", serde_json::json!({})))
            .collect();
        p
    }

    fn brb(p: &Project) -> Macro {
        let mut m = Macro::new("BRB");
        m.steps.push(Step::SwitchScene {
            scene: p.scenes[0].id,
            cut: false,
        });
        m.steps.push(Step::SourceMute {
            source: p.sources[0].id,
            mode: Toggle::On,
        });
        m.triggers.push(Trigger::SceneActivated {
            scene: p.scenes[0].id,
        });
        m
    }

    #[test]
    fn shared_macros_find_scenes_and_sources_by_name() {
        let mut general = setup(&["BRB"], &["Mic"]);
        general.automation.macros.push(brb(&general));
        let shared = shared_part(&general.automation, &general, &SharedMacros::default());
        assert_eq!(shared.scenes.values().collect::<Vec<_>>(), ["BRB"]);
        assert_eq!(shared.sources.values().collect::<Vec<_>>(), ["Mic"]);

        // Another setup with its own "brb" and "Mic": the macro points at those.
        let apex = setup(&["Game", "brb "], &["Mic"]);
        let auto = combine(&shared, &apex);
        let m = &auto.macros[0];
        assert_eq!(scenes_of(m), [apex.scenes[1].id, apex.scenes[1].id]);
        assert_eq!(sources_of(m), [apex.sources[0].id]);
        assert_eq!(needs(m, &apex, &shared), None);
    }

    #[test]
    fn a_missing_scene_is_reported_and_keeps_its_name() {
        let mut general = setup(&["BRB"], &["Mic"]);
        general.automation.macros.push(brb(&general));
        let shared = shared_part(&general.automation, &general, &SharedMacros::default());
        let other = setup(&["Game"], &["Mic"]);
        let auto = combine(&shared, &other);
        assert_eq!(
            needs(&auto.macros[0], &other, &shared).as_deref(),
            Some("Needs scene “BRB”")
        );
        // Saved again from the other setup: the name is still known.
        let again = shared_part(&auto, &other, &shared);
        assert_eq!(again.scenes.values().collect::<Vec<_>>(), ["BRB"]);
    }

    #[test]
    fn setup_only_macros_stay_with_their_setup() {
        let mut p = setup(&["Scene"], &[]);
        let mut own = Macro::new("Own");
        own.setup_only = true;
        let mut both = Macro::new("Both");
        both.steps.push(Step::Output {
            output: OutputKind::ReplayBuffer,
            mode: Toggle::On,
        });
        p.automation.macros = vec![own.clone(), both.clone()];
        let shared = shared_part(&p.automation, &p, &SharedMacros::default());
        assert_eq!(shared.macros, [both.clone()]);

        let other = setup(&["Scene"], &[]);
        let names: Vec<_> = combine(&shared, &other)
            .macros
            .into_iter()
            .map(|m| m.name)
            .collect();
        assert_eq!(names, ["Both"]);
        // In its own setup the macro is listed after the shared ones, once.
        let mut stale = both;
        stale.setup_only = true;
        p.automation.macros.push(stale);
        let names: Vec<_> = combine(&shared, &p)
            .macros
            .into_iter()
            .map(|m| m.name)
            .collect();
        assert_eq!(names, ["Both", "Own"]);
    }

    #[test]
    fn macros_saved_before_sharing_are_setup_only() {
        let json = r#"{"macros":[{"id":"0190f0c4-6a1e-7c4b-8d5e-0a1b2c3d4e5f","name":"Old"}]}"#;
        let a: Automation = serde_json::from_str(json).unwrap();
        assert!(a.macros[0].setup_only);
        assert!(!Macro::new("New").setup_only);
    }

    #[test]
    fn the_shared_file_round_trips() {
        let dir = std::env::temp_dir().join(format!("clutch-macros-{}", uuid::Uuid::now_v7()));
        let path = dir.join("macros.json");
        assert!(read(&path).unwrap().is_none());
        let mut p = setup(&["BRB"], &["Mic"]);
        p.automation.macros.push(brb(&p));
        let shared = shared_part(&p.automation, &p, &SharedMacros::default());
        write(&path, &shared).unwrap();
        assert_eq!(read(&path).unwrap(), Some(shared));
        let _ = std::fs::remove_dir_all(dir);
    }
}
