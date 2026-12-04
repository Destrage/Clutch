//! Macros shared by every setup: read when a setup opens, written when they change.

use super::App;
use estream_project::automation::shared;
use estream_project::{Project, SharedMacros};
use std::sync::Arc;

/// The shared macros as last read or written, and the snapshot they were checked against.
#[derive(Default)]
pub(super) struct SharedMacrosState {
    pub(super) written: Option<SharedMacros>,
    seen: Option<Arc<Project>>,
}

impl App {
    /// The automation `project` opens with: the shared macros, matched to its scenes and sources
    /// by name, then its own setup-only macros.
    pub(super) fn with_shared_macros(&mut self, mut project: Project) -> Project {
        let path = self.paths.macros();
        let shared = match shared::read(&path) {
            Ok(Some(s)) => s,
            Ok(None) => SharedMacros::default(),
            Err(e) => {
                // Kept aside; the setup's own copy of the shared macros is used instead.
                tracing::warn!(error = %e, "shared macros couldn't be read");
                let _ = std::fs::rename(&path, path.with_extension("broken.json"));
                shared::shared_part(&project.automation, &project, &SharedMacros::default())
            }
        };
        project.automation = shared::combine(&shared, &project);
        self.macros_shared.written = Some(shared);
        self.macros_shared.seen = None;
        project
    }

    /// Saves the shared macros when they (or the names of what they point at) changed: edits,
    /// undo, renamed scenes.
    pub(super) fn tick_shared_macros(&mut self) {
        let Some(snapshot) = self.engine.as_ref().map(|e| e.snapshot()) else {
            return;
        };
        if self
            .macros_shared
            .seen
            .as_ref()
            .is_some_and(|seen| Arc::ptr_eq(seen, &snapshot))
        {
            return;
        }
        self.macros_shared.seen = Some(snapshot.clone());
        let previous = self.macros_shared.written.clone().unwrap_or_default();
        let part = shared::shared_part(&snapshot.automation, &snapshot, &previous);
        if part == previous && self.macros_shared.written.is_some() {
            return;
        }
        match shared::write(&self.paths.macros(), &part) {
            Ok(()) => self.macros_shared.written = Some(part),
            Err(e) => {
                self.macros_shared.written = Some(part);
                self.toast(format!("Shared macros couldn't be saved: {e}"), true);
            }
        }
    }

    /// What a macro needs that the open setup doesn't have ("Needs scene “BRB”").
    pub(super) fn macro_needs(&self, m: &estream_project::Macro, project: &Project) -> String {
        let empty = SharedMacros::default();
        let names = self.macros_shared.written.as_ref().unwrap_or(&empty);
        shared::needs(m, project, names).unwrap_or_default()
    }
}
