//! Camera avatars in the studio: asking before one is turned off on air, and noticing another
//! source that shows the same camera without one.

use estream_capture::camera::has_avatar;
use estream_core::SourceId;
use estream_project::{Project, SourceDef};

/// Something that would show the plain camera, waiting for the user's answer.
#[derive(Clone, Debug)]
pub enum Pending {
    Settings(SourceId, serde_json::Value),
    Undo,
    Redo,
}

fn cameras(project: &Project) -> impl Iterator<Item = &SourceDef> {
    project.sources.iter().filter(|s| s.kind == "camera")
}

fn device(source: &SourceDef) -> &str {
    let device = source.settings.get("device");
    device.and_then(|d| d.as_str()).unwrap_or_default()
}

/// The first camera whose avatar is on in `before` and off in `after`.
pub fn uncovered(before: &Project, after: &Project) -> Option<(SourceId, String)> {
    cameras(before)
        .filter(|s| has_avatar(&s.settings))
        .find(|s| {
            let now = after.source(s.id);
            now.is_some_and(|now| !has_avatar(&now.settings))
        })
        .map(|s| (s.id, s.name.clone()))
}

/// Pairs of sources on one camera: the first has an avatar, the second doesn't.
pub fn bare_twins(project: &Project) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for covered in cameras(project).filter(|s| has_avatar(&s.settings)) {
        for bare in cameras(project).filter(|s| !has_avatar(&s.settings)) {
            if !device(covered).is_empty() && device(covered) == device(bare) {
                pairs.push((covered.name.clone(), bare.name.clone()));
            }
        }
    }
    pairs
}

pub fn twin_warning((covered, bare): &(String, String)) -> String {
    format!("“{bare}” shows the same camera as “{covered}”, but without an avatar")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn project(cameras: &[(&str, &str, &str)]) -> Project {
        let mut p = Project::new_default(320, 180, estream_core::Rational::fps(30));
        p.sources = cameras
            .iter()
            .map(|(name, device, avatar)| {
                SourceDef::new(
                    *name,
                    "camera",
                    json!({ "device": device, "avatar": avatar }),
                )
            })
            .collect();
        p
    }

    #[test]
    fn only_turning_an_avatar_off_uncovers() {
        let before = project(&[("Cam", "a", "mask"), ("Plain", "b", "off")]);
        let with = |avatar: serde_json::Value| {
            let mut after = before.clone();
            after.sources[0].settings["avatar"] = avatar;
            uncovered(&before, &after).map(|c| c.1)
        };
        assert_eq!(with(json!("off")).as_deref(), Some("Cam"));
        assert_eq!(with(json!("")).as_deref(), Some("Cam"));
        assert_eq!(with(json!("avatar")), None);
        let mut after = before.clone();
        after.sources[0].settings = json!({ "device": "a" });
        assert_eq!(
            uncovered(&before, &after).map(|c| c.1).as_deref(),
            Some("Cam")
        );
        after.sources.clear();
        assert_eq!(uncovered(&before, &after), None, "removed, not shown");
    }

    #[test]
    fn the_same_camera_without_an_avatar_is_noticed() {
        let p = project(&[
            ("Cam", "a", "avatar"),
            ("Desk", "b", "off"),
            ("Big", "a", "off"),
        ]);
        let pairs = bare_twins(&p);
        assert_eq!(pairs, [("Cam".to_owned(), "Big".to_owned())]);
        assert!(twin_warning(&pairs[0]).starts_with("“Big”"));
        assert!(bare_twins(&project(&[("A", "", "mask"), ("B", "", "off")])).is_empty());
        assert!(bare_twins(&project(&[("A", "a", "mask"), ("B", "a", "mask")])).is_empty());
    }
}
