//! Variables shared by every setup: read when a setup opens, written when they change.

use super::App;
use estream_project::variables::shared;
use estream_project::{Project, Variable};
use std::sync::Arc;

/// The shared variables as last read or written, and the snapshot they were checked against.
#[derive(Default)]
pub(super) struct SharedVariablesState {
    written: Option<Vec<Variable>>,
    seen: Option<Arc<Project>>,
}

impl App {
    /// The variables `project` opens with: its own, with the shared ones from the shared file.
    pub(super) fn with_shared_variables(&mut self, mut project: Project) -> Project {
        let path = self.paths.variables();
        let from_file = match shared::read(&path) {
            Ok(v) => v.unwrap_or_default(),
            Err(e) => {
                // Kept aside; the setup's own copy of the shared variables is used instead.
                tracing::warn!(error = %e, "shared variables couldn't be read");
                let _ = std::fs::rename(&path, path.with_extension("broken.json"));
                shared::shared_part(&project.variables)
            }
        };
        project.variables = shared::combine(&from_file, &project.variables);
        self.vars_shared.written = Some(shared::shared_part(&project.variables));
        self.vars_shared.seen = None;
        project
    }

    /// Saves the shared variables when they changed (edits, undo, sharing switched).
    pub(super) fn tick_shared_variables(&mut self) {
        let Some(snapshot) = self.engine.as_ref().map(|e| e.snapshot()) else {
            return;
        };
        if self
            .vars_shared
            .seen
            .as_ref()
            .is_some_and(|seen| Arc::ptr_eq(seen, &snapshot))
        {
            return;
        }
        self.vars_shared.seen = Some(snapshot.clone());
        let part = shared::shared_part(&snapshot.variables);
        if self.vars_shared.written.as_ref() == Some(&part) {
            return;
        }
        // Countdowns run in one setup at a time: the file keeps a shared countdown's end too.
        let result = shared::write(&self.paths.variables(), &part);
        self.vars_shared.written = Some(part);
        if let Err(e) = result {
            self.toast(format!("Shared variables couldn't be saved: {e}"), true);
        }
    }
}
