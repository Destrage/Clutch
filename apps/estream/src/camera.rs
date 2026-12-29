//! Turning a camera off and on. It counts for the camera, so every source in the setup that shows
//! it changes with it.

use estream_capture::camera::{OFF_SETTING, is_off};
use estream_core::SourceId;
use estream_engine::Command;
use estream_project::{Project, SourceDef};
use serde_json::Value;

pub const KIND: &str = "camera";

fn device(settings: &Value) -> &str {
    let device = settings.get("device");
    device.and_then(Value::as_str).unwrap_or_default()
}

/// The sources that show the camera chosen in `settings`.
fn sources_of<'a>(
    project: &'a Project,
    settings: &'a Value,
) -> impl Iterator<Item = &'a SourceDef> {
    let wanted = device(settings);
    let cameras = project.sources.iter().filter(|s| s.kind == KIND);
    cameras.filter(move |s| !wanted.is_empty() && device(&s.settings) == wanted)
}

/// Whether the camera of `source` is off, through its own settings or those of another source.
pub fn turned_off(project: &Project, source: &SourceDef) -> bool {
    source.kind == KIND
        && (is_off(&source.settings)
            || sources_of(project, &source.settings).any(|s| is_off(&s.settings)))
}

fn set(settings: &mut Value, off: bool) {
    if !settings.is_object() {
        *settings = serde_json::json!({});
    }
    settings[OFF_SETTING] = off.into();
}

/// Turns the camera of `source` off, or on again, as one undo step.
pub fn switch(project: &Project, source: SourceId) -> Option<Command> {
    let source = project.source(source).filter(|s| s.kind == KIND)?;
    let off = !turned_off(project, source);
    let change = |s: &SourceDef| {
        let mut settings = s.settings.clone();
        set(&mut settings, off);
        Command::SetSourceSettings {
            source: s.id,
            settings,
        }
    };
    let others = sources_of(project, &source.settings).filter(|s| s.id != source.id);
    let commands = std::iter::once(source).chain(others).map(change).collect();
    Some(Command::Batch { commands })
}

/// Settings about to be used for a camera source: they take over that the chosen camera is off.
pub fn join(project: &Project, settings: &mut Value) {
    if !is_off(settings) && sources_of(project, settings).any(|s| is_off(&s.settings)) {
        set(settings, true);
    }
}

/// [`join`] for the sources that `command` adds.
pub fn join_added(project: &Project, command: &mut Command) {
    match command {
        Command::AddSource { source, .. } if source.kind == KIND => {
            join(project, &mut source.settings);
        }
        Command::Batch { commands } => commands.iter_mut().for_each(|c| join_added(project, c)),
        _ => {}
    }
}

/// The first camera that is off in `before` and on in `after`.
pub fn turned_on(before: &Project, after: &Project) -> Option<(SourceId, String)> {
    let mut cameras = after.sources.iter().filter(|s| s.kind == KIND);
    cameras
        .find(|s| {
            let was_off = match before.source(s.id) {
                Some(old) => turned_off(before, old),
                // Back after it was deleted, with its camera off for the others.
                None => sources_of(before, &s.settings).any(|s| is_off(&s.settings)),
            };
            was_off && !turned_off(after, s)
        })
        .map(|s| (s.id, s.name.clone()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Two sources on camera "a", one on "b".
    fn project() -> Project {
        let mut p = Project::new_default(320, 180, estream_core::Rational::fps(30));
        p.sources = [("Cam", "a"), ("Big", "a"), ("Desk", "b")]
            .map(|(name, d)| SourceDef::new(name, KIND, json!({ "device": d, "avatar": "mask" })))
            .to_vec();
        p
    }

    fn off(p: &Project) -> Vec<bool> {
        p.sources.iter().map(|s| is_off(&s.settings)).collect()
    }

    #[test]
    fn a_camera_goes_off_and_on_in_every_source_and_undo_is_one_step() {
        let mut p = project();
        let id = p.sources[1].id;
        let undo = switch(&p, id).unwrap().apply(&mut p).unwrap().inverse;
        assert_eq!(off(&p), [true, true, false]);
        assert_eq!(p.sources[0].settings["avatar"], "mask", "the rest is kept");
        undo.apply(&mut p).unwrap();
        assert_eq!(off(&p), [false; 3]);

        // Only one of them says so (set from outside): the camera is off all the same.
        p.sources[0].settings[OFF_SETTING] = true.into();
        assert!(turned_off(&p, &p.sources[1]) && !turned_off(&p, &p.sources[2]));
        switch(&p, id).unwrap().apply(&mut p).unwrap();
        assert_eq!(off(&p), [false; 3]);
    }

    #[test]
    fn a_source_without_a_camera_switches_alone() {
        let mut p = project();
        p.sources[0].settings = Value::Null;
        p.sources[1].settings = json!({});
        let id = p.sources[0].id;
        switch(&p, id).unwrap().apply(&mut p).unwrap();
        assert_eq!(off(&p), [true, false, false]);
        assert!(switch(&p, SourceId::new()).is_none());
    }

    #[test]
    fn added_sources_join_a_camera_that_is_off() {
        let mut p = project();
        switch(&p, p.sources[0].id).unwrap().apply(&mut p).unwrap();
        let add = |d: &str| {
            let source = SourceDef::new("New", KIND, json!({ "device": d }));
            let index = usize::MAX;
            let mut command = Command::Batch {
                commands: vec![Command::AddSource { source, index }],
            };
            join_added(&p, &mut command);
            let mut p = p.clone();
            command.apply(&mut p).unwrap();
            is_off(&p.sources[3].settings)
        };
        assert!(add("a"));
        assert!(!add("b"));
    }

    #[test]
    fn undo_that_turns_a_camera_on_is_noticed() {
        let on = project();
        let mut off = on.clone();
        switch(&on, on.sources[0].id)
            .unwrap()
            .apply(&mut off)
            .unwrap();
        assert_eq!(turned_on(&off, &on).unwrap().1, "Cam");
        assert!(turned_on(&on, &off).is_none());
        assert!(turned_on(&off, &off).is_none());
        let mut gone = on.clone();
        gone.sources.clear();
        assert!(turned_on(&off, &gone).is_none(), "deleted, not on");
    }
}
