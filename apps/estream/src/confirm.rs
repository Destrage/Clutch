//! Two-step confirmation for stopping an output (ending the stream, stopping a recording) from
//! inside the app, so a stray click or key press can't end it.

use std::time::{Duration, Instant};

/// Where a stop request came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// A button in the app: a second click 400 ms to 4 s after the first stops.
    Button,
    /// A hotkey or the command palette: a second press within 3 s stops.
    Key,
    /// Macros, the remote API and the MCP server: stop at once.
    Now,
}

/// A second click sooner than this is a reflex double-click, not a confirmation.
const BUTTON_MIN: Duration = Duration::from_millis(400);
const BUTTON_MAX: Duration = Duration::from_secs(4);
const KEY_MAX: Duration = Duration::from_secs(3);

/// The pending first step of one output's stop.
#[derive(Default)]
pub struct StopArm {
    armed: Option<(Origin, Instant)>,
}

impl StopArm {
    /// A stop request: `true` means stop now, `false` means it's armed (or still armed) and
    /// waits for the second step.
    pub fn press(&mut self, origin: Origin, now: Instant) -> bool {
        let max = |o: Origin| match o {
            Origin::Button => BUTTON_MAX,
            Origin::Key => KEY_MAX,
            Origin::Now => Duration::ZERO,
        };
        if origin == Origin::Now {
            self.armed = None;
            return true;
        }
        if let Some((by, at)) = self.armed
            && by == origin
        {
            let since = now.saturating_duration_since(at);
            if origin == Origin::Button && since < BUTTON_MIN {
                return false;
            }
            if since <= max(origin) {
                self.armed = None;
                return true;
            }
        }
        self.armed = Some((origin, now));
        false
    }

    /// Armed by a button and still waiting (for "Click again" labels).
    pub fn button_armed(&self, now: Instant) -> bool {
        self.armed.is_some_and(|(by, at)| {
            by == Origin::Button && now.saturating_duration_since(at) <= BUTTON_MAX
        })
    }

    /// Forgets an expired arm; `true` if that changed anything.
    pub fn expire(&mut self, now: Instant) -> bool {
        let expired = self.armed.is_some_and(|(by, at)| {
            let max = if by == Origin::Button {
                BUTTON_MAX
            } else {
                KEY_MAX
            };
            now.saturating_duration_since(at) > max
        });
        if expired {
            self.armed = None;
        }
        expired
    }

    pub fn clear(&mut self) {
        self.armed = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn one_click_only_arms() {
        let mut arm = StopArm::default();
        let t = Instant::now();
        assert!(!arm.press(Origin::Button, t));
        assert!(arm.button_armed(t + ms(100)));
    }

    #[test]
    fn second_click_in_the_window_stops() {
        let mut arm = StopArm::default();
        let t = Instant::now();
        arm.press(Origin::Button, t);
        assert!(arm.press(Origin::Button, t + ms(1500)));
        assert!(!arm.button_armed(t + ms(1600)));
    }

    #[test]
    fn reflex_double_click_does_not_stop() {
        let mut arm = StopArm::default();
        let t = Instant::now();
        arm.press(Origin::Button, t);
        assert!(!arm.press(Origin::Button, t + ms(150)));
        // Still armed from the first click, so a real second click stops.
        assert!(arm.press(Origin::Button, t + ms(900)));
    }

    #[test]
    fn arm_expires() {
        let mut arm = StopArm::default();
        let t = Instant::now();
        arm.press(Origin::Button, t);
        assert!(arm.expire(t + ms(4100)));
        assert!(!arm.press(Origin::Button, t + ms(4200)));
    }

    #[test]
    fn key_needs_a_second_press_within_three_seconds() {
        let mut arm = StopArm::default();
        let t = Instant::now();
        assert!(!arm.press(Origin::Key, t));
        assert!(arm.press(Origin::Key, t + ms(200)));
        assert!(!arm.press(Origin::Key, t + ms(5000)));
        assert!(!arm.press(Origin::Key, t + ms(8100)));
    }

    #[test]
    fn button_and_key_do_not_confirm_each_other() {
        let mut arm = StopArm::default();
        let t = Instant::now();
        arm.press(Origin::Key, t);
        assert!(!arm.press(Origin::Button, t + ms(1000)));
    }

    #[test]
    fn remote_stops_at_once() {
        let mut arm = StopArm::default();
        assert!(arm.press(Origin::Now, Instant::now()));
    }
}
