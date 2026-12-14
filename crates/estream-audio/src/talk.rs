//! Push to talk: which sources' talk keys (or Talk buttons) are held right now. The app's key
//! poller and the Talk buttons write here; the mixer reads it every block without locking (the
//! table's lock is taken only when a source's flag is first made, outside the audio block).

use estream_core::SourceId;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Who is holding a source open: its key, its Talk button, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    Key = 1,
    Button = 2,
}

/// Held flags, one bit per [`Holder`].
pub type Held = Arc<AtomicU8>;

fn table() -> &'static Mutex<HashMap<SourceId, Held>> {
    static TABLE: OnceLock<Mutex<HashMap<SourceId, Held>>> = OnceLock::new();
    TABLE.get_or_init(Default::default)
}

/// The held flags of a source (made on first use).
pub fn flag(source: SourceId) -> Held {
    table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(source)
        .or_default()
        .clone()
}

/// Sets whether `holder` holds `source`'s talk key.
pub fn set(source: SourceId, holder: Holder, held: bool) {
    let f = flag(source);
    if held {
        f.fetch_or(holder as u8, Ordering::Release);
    } else {
        f.fetch_and(!(holder as u8), Ordering::Release);
    }
}

/// Whether anything holds `source`'s talk key.
pub fn is_held(source: SourceId) -> bool {
    flag(source).load(Ordering::Acquire) != 0
}

/// Whether the gate of `source` is open now (for the UI: the Talk button and the deck pill).
/// Set by the mixer every block.
pub fn is_open(source: SourceId) -> bool {
    open_table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&source)
        .is_some_and(|f| f.load(Ordering::Acquire) != 0)
}

pub(crate) fn open_flag(source: SourceId) -> Held {
    open_table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(source)
        .or_default()
        .clone()
}

fn open_table() -> &'static Mutex<HashMap<SourceId, Held>> {
    static TABLE: OnceLock<Mutex<HashMap<SourceId, Held>>> = OnceLock::new();
    TABLE.get_or_init(Default::default)
}

/// The push to talk gate of one source, run by the mixer once per block.
#[derive(Debug)]
pub(crate) struct Gate {
    held: Held,
    open: Held,
    /// The level at the end of the last block (0 closed, 1 open).
    pub level: f32,
    /// Blocks left before a released key closes the gate.
    hold: u32,
}

impl Gate {
    pub fn new(source: SourceId) -> Self {
        Self {
            held: flag(source),
            open: open_flag(source),
            level: 0.0,
            hold: 0,
        }
    }

    /// The gate's level for the coming block (`talk`: heard while held; else heard unless
    /// held), with `release_blocks` of delay before closing. Returns (start, end) levels.
    pub fn step(&mut self, talk: bool, release_blocks: u32) -> (f32, f32) {
        let held = self.held.load(Ordering::Acquire) != 0;
        let want = held == talk;
        // Released: stay open for `release_blocks` more blocks.
        let open = want || self.hold > 0;
        if want {
            self.hold = release_blocks;
        } else {
            self.hold = self.hold.saturating_sub(1);
        }
        self.open.store(open as u8, Ordering::Release);
        let start = self.level;
        self.level = if open { 1.0 } else { 0.0 };
        (start, self.level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn talk_opens_while_held_and_closes_after_the_delay() {
        let id = SourceId::new();
        let mut gate = Gate::new(id);
        assert_eq!(gate.step(true, 2), (0.0, 0.0));
        set(id, Holder::Key, true);
        assert_eq!(gate.step(true, 2), (0.0, 1.0));
        assert!(is_open(id));
        set(id, Holder::Key, false);
        // Two blocks of release delay, then it ramps shut.
        assert_eq!(gate.step(true, 2), (1.0, 1.0));
        assert_eq!(gate.step(true, 2), (1.0, 1.0));
        assert_eq!(gate.step(true, 2), (1.0, 0.0));
        assert!(!is_open(id));
    }

    #[test]
    fn push_to_mute_is_open_unless_held_and_both_holders_count() {
        let id = SourceId::new();
        let mut gate = Gate::new(id);
        assert_eq!(gate.step(false, 0).1, 1.0);
        set(id, Holder::Button, true);
        assert_eq!(gate.step(false, 0).1, 0.0);
        set(id, Holder::Key, true);
        set(id, Holder::Button, false);
        assert!(is_held(id));
        assert_eq!(gate.step(false, 0).1, 0.0);
        set(id, Holder::Key, false);
        assert_eq!(gate.step(false, 0).1, 1.0);
    }
}
