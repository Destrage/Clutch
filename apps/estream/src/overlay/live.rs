//! Live state for pages: where a page is on air, and the messages that say so.

use estream_core::{CanvasId, SceneId, SourceId};
use estream_project::{ItemContent, Project, SceneItem};
use serde_json::{Value, json};

/// Whether `items` show `source` (visible items, inside groups too).
fn shows(items: &[SceneItem], source: SourceId) -> bool {
    items.iter().any(|i| {
        i.visible
            && match &i.content {
                ItemContent::Source { source: s } => *s == source,
                ItemContent::Group { items } => shows(items, source),
            }
    })
}

/// Whether scene `scene` shows `source`.
pub fn scene_shows(project: &Project, scene: SceneId, source: SourceId) -> bool {
    project
        .scenes
        .iter()
        .find(|s| s.id == scene)
        .is_some_and(|s| shows(&s.items, source))
}

/// The canvases whose on-air scene shows `source`, in canvas order.
pub fn on_air(project: &Project, source: SourceId) -> Vec<CanvasId> {
    project
        .canvases
        .iter()
        .filter(|c| {
            c.active_scene
                .is_some_and(|s| scene_shows(project, s, source))
        })
        .map(|c| c.id)
        .collect()
}

/// The `air` message body: on air or not, and the (first) canvas with its size.
pub fn air_message(project: &Project, canvases: &[CanvasId]) -> Value {
    let all: Vec<_> = canvases
        .iter()
        .filter_map(|id| project.canvas(*id))
        .collect();
    match all.first() {
        Some(c) => json!({
            "on": true,
            "canvas": c.name,
            "width": c.width,
            "height": c.height,
            "canvases": all.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        }),
        None => json!({ "on": false, "canvas": null, "width": 0, "height": 0, "canvases": [] }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use estream_core::Rational;
    use estream_project::{Canvas, Scene, SourceDef};

    #[test]
    fn pages_are_on_air_where_their_scene_is() {
        let mut p = Project::new_default(1920, 1080, Rational::fps(60));
        let main = p.canvases[0].id;
        let mut vertical = Canvas::new("Vertical", 1080, 1920, Rational::fps(60));
        let page = SourceDef::new("Page", "browser", json!({}));
        let other = SourceDef::new("Other", "color", json!({}));
        let (page_id, other_id) = (page.id, other.id);
        p.sources.extend([page, other]);
        // Main shows the page inside a group; Vertical's live scene shows it hidden.
        let group = SceneItem {
            content: ItemContent::Group {
                items: vec![SceneItem::source(page_id)],
            },
            ..SceneItem::source(other_id)
        };
        p.scenes[0].items.push(group);
        let mut v_scene = Scene::new("Live", vertical.id);
        let mut hidden = SceneItem::source(page_id);
        hidden.visible = false;
        v_scene.items.push(hidden);
        vertical.active_scene = Some(v_scene.id);
        let v_id = vertical.id;
        p.canvases.push(vertical);
        p.scenes.push(v_scene);

        assert_eq!(on_air(&p, page_id), vec![main]);
        let msg = air_message(&p, &on_air(&p, page_id));
        assert_eq!(msg["on"], true);
        assert_eq!(msg["canvas"], "Main");
        assert_eq!(msg["width"], 1920);
        // Shown on Vertical too once visible.
        p.scenes[1].items[0].visible = true;
        assert_eq!(on_air(&p, page_id), vec![main, v_id]);
        assert_eq!(
            air_message(&p, &on_air(&p, page_id))["canvases"],
            json!(["Main", "Vertical"])
        );
        // Off air everywhere.
        p.canvases[0].active_scene = None;
        p.canvases[1].active_scene = None;
        assert_eq!(air_message(&p, &on_air(&p, page_id))["on"], false);
    }
}
