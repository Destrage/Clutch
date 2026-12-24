//! Exports slow down while the user streams or records, so the stream keeps the GPU, the
//! encoder and the browser helper it needs (overlay pages of shorts share the helper with
//! browser sources on air).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static LIVE: AtomicBool = AtomicBool::new(false);
/// While live, a frame takes at least this long (20 frames a second).
const FRAME: Duration = Duration::from_millis(50);

/// Whether a stream or a recording is running (the app keeps this current).
pub fn set_live(live: bool) {
    LIVE.store(live, Ordering::Relaxed);
}

pub fn is_live() -> bool {
    LIVE.load(Ordering::Relaxed)
}

/// How long to rest after a frame that took `worked`: at least as long as the work, and long
/// enough for the frame rate limit.
fn rest(worked: Duration) -> Duration {
    worked.max(FRAME.saturating_sub(worked))
}

/// Paces one export: call [`Pace::frame`] after every frame.
pub struct Pace {
    started: Instant,
}

impl Pace {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
        }
    }

    pub fn frame(&mut self) {
        if is_live() {
            // Capped, so Cancel answers soon after one slow frame.
            std::thread::sleep(rest(self.started.elapsed()).min(Duration::from_millis(250)));
        }
        self.started = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_live_export_rests_at_least_half_the_time() {
        let ms = Duration::from_millis;
        assert_eq!(rest(ms(5)), ms(45));
        assert_eq!(rest(ms(25)), ms(25));
        assert_eq!(rest(ms(80)), ms(80));
    }
}
