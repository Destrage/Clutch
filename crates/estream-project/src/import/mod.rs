//! Importing setups from other apps. Their files are read as data only.

pub mod obs;

/// What an import brought over, and what it changed or left out (each with its reason).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// One line each, e.g. "4 scenes", "12 sources".
    pub imported: Vec<String>,
    /// Brought over, but not exactly as it was.
    pub changed: Vec<Note>,
    /// Left out (a placeholder keeps a skipped source's place in its scenes).
    pub skipped: Vec<Note>,
}

/// One thing in a [`Report`]: what (a source, filter or setting) and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub what: String,
    pub reason: String,
}

impl Report {
    pub fn changed(&mut self, what: impl Into<String>, reason: impl Into<String>) {
        push(&mut self.changed, what.into(), reason.into());
    }

    pub fn skipped(&mut self, what: impl Into<String>, reason: impl Into<String>) {
        push(&mut self.skipped, what.into(), reason.into());
    }

    pub fn is_clean(&self) -> bool {
        self.changed.is_empty() && self.skipped.is_empty()
    }
}

fn push(list: &mut Vec<Note>, what: String, reason: String) {
    if !list.iter().any(|n| n.what == what && n.reason == reason) {
        list.push(Note { what, reason });
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("couldn't read {0}: {1}")]
    Read(String, std::io::Error),
    #[error("this isn't an OBS scene collection ({0})")]
    NotACollection(String),
}
