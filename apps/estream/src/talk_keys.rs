//! Watches the push to talk keys: a small thread checks every few milliseconds whether each
//! source's key is held and tells the mixer. Checking the key's state (rather than catching
//! the key press) works while a game has focus and leaves the key to the game as well.
//!
//! Windows reads the key state system-wide. Elsewhere the keys are followed only while Clutch
//! is in front, through [`TalkKeys::app_key`].

use estream_core::SourceId;
use estream_engine::audio_engine::talk::{self, Holder};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The keys being watched: each source and its key's virtual-key code.
type Watched = Arc<Mutex<Vec<(SourceId, String, u32)>>>;

pub struct TalkKeys {
    watched: Watched,
}

impl TalkKeys {
    pub fn start() -> Self {
        let watched: Watched = Default::default();
        #[cfg(windows)]
        {
            let w = watched.clone();
            let _ = std::thread::Builder::new()
                .name("clutch-talk-keys".into())
                .spawn(move || poll(w));
        }
        Self { watched }
    }

    /// Watches exactly these sources' keys (by key name); releases the ones no longer listed.
    pub fn set(&self, keys: Vec<(SourceId, String)>) {
        let mut w = self.watched.lock().unwrap_or_else(|e| e.into_inner());
        for (id, _, _) in w.iter() {
            if !keys.iter().any(|(k, _)| k == id) {
                talk::set(*id, Holder::Key, false);
            }
        }
        *w = keys
            .into_iter()
            .filter_map(|(id, key)| {
                let vk = estream_automation::hotkeys::key_vk(&key)?;
                Some((id, key, vk))
            })
            .collect();
    }

    /// A key went down or up inside Clutch (where keys aren't read system-wide).
    #[cfg_attr(windows, allow(dead_code))]
    pub fn app_key(&self, key: &str, down: bool) {
        if cfg!(windows) {
            return;
        }
        let w = self.watched.lock().unwrap_or_else(|e| e.into_inner());
        for (id, name, _) in w.iter() {
            if name.eq_ignore_ascii_case(key) {
                talk::set(*id, Holder::Key, down);
            }
        }
    }
}

#[cfg(windows)]
fn poll(watched: Watched) {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    loop {
        let keys: Vec<(SourceId, u32)> = watched
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(id, _, vk)| (*id, *vk))
            .collect();
        let idle = keys.is_empty();
        for (id, vk) in keys {
            // SAFETY: reads the key's state; no pointers involved.
            let down = unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0;
            talk::set(id, Holder::Key, down);
        }
        std::thread::sleep(Duration::from_millis(if idle { 100 } else { 5 }));
    }
}
