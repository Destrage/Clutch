//! What the Live deck shows about the stream at a glance: totals next to the on-air badge, the
//! worst destination when something is wrong, and the microphones' mute state.

/// One running destination, as the stream loop reads it.
pub struct DestReading {
    pub name: String,
    /// `LiveRow.state`: 1 connecting, 2 live, 3 reconnecting, 4 failed.
    pub state: i32,
    /// `LiveRow.health`: 1 good, 2 congested or connecting, 3 failing.
    pub health: i32,
    pub kbps: f64,
    pub dropped: u64,
    pub frames: u64,
    pub attempt: u32,
}

impl DestReading {
    fn percent(&self) -> f64 {
        self.dropped as f64 * 100.0 / self.frames.max(1) as f64
    }
}

pub struct Readout {
    /// "6.0 Mb/s · 0.2% dropped" over the live destinations ("" when none is live).
    pub totals: String,
    /// The worst destination when one is congested or failing ("" when all are healthy).
    pub worst: String,
    /// The highest reconnect attempt (0 when none is reconnecting).
    pub attempt: i32,
}

pub fn readout(list: &[DestReading]) -> Readout {
    let live: Vec<&DestReading> = list.iter().filter(|d| d.state == 2).collect();
    let totals = if live.is_empty() {
        String::new()
    } else {
        let kbps: f64 = live.iter().map(|d| d.kbps).sum();
        let dropped: u64 = live.iter().map(|d| d.dropped).sum();
        let frames: u64 = live.iter().map(|d| d.frames).sum();
        format!(
            "{:.1} Mb/s · {:.1}% dropped",
            kbps / 1000.0,
            dropped as f64 * 100.0 / frames.max(1) as f64
        )
    };
    let troubled: Vec<&DestReading> = list
        .iter()
        .filter(|d| matches!(d.state, 1..=3) && d.health >= 2)
        .collect();
    let worst = troubled
        .iter()
        .max_by(|a, b| {
            a.health
                .cmp(&b.health)
                .then(a.percent().total_cmp(&b.percent()))
        })
        .map_or(String::new(), |d| {
            // Several connecting or reconnecting at once: say how many, not just the last one.
            let alike = troubled.iter().filter(|o| o.state == d.state).count();
            match d.state {
                1 if alike > 1 => format!("{alike} platforms connecting"),
                3 if alike > 1 => format!("{alike} platforms reconnecting"),
                1 => format!("{} connecting", d.name),
                3 => format!("{} reconnecting", d.name),
                _ => format!("{} · {:.1}% dropped", d.name, d.percent()),
            }
        });
    let attempt = list
        .iter()
        .filter(|d| d.state == 3)
        .map(|d| d.attempt)
        .max()
        .unwrap_or(0);
    Readout {
        totals,
        worst,
        attempt: attempt.min(i32::MAX as u32) as i32,
    }
}

/// The microphones in the mix: 0 none, 1 all on, 2 all muted, 3 some muted.
pub fn mic_state(muted: &[bool]) -> i32 {
    match (muted.iter().any(|m| *m), muted.iter().all(|m| *m)) {
        _ if muted.is_empty() => 0,
        (false, _) => 1,
        (true, true) => 2,
        (true, false) => 3,
    }
}

/// What the microphone toggle does: mute every microphone if any is on, else unmute them all.
pub fn mics_mute_to(muted: &[bool]) -> bool {
    muted.iter().any(|m| !*m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dest(name: &str, state: i32, health: i32, dropped: u64) -> DestReading {
        DestReading {
            name: name.into(),
            state,
            health,
            kbps: 6000.0,
            dropped,
            frames: 1000,
            attempt: 0,
        }
    }

    #[test]
    fn healthy_stream_has_totals_and_no_warning() {
        let r = readout(&[dest("Twitch", 2, 1, 0), dest("YouTube", 2, 1, 2)]);
        assert_eq!(r.totals, "12.0 Mb/s · 0.1% dropped");
        assert_eq!(r.worst, "");
    }

    #[test]
    fn worst_is_the_most_dropping_congested_destination() {
        let r = readout(&[
            dest("YouTube", 2, 1, 0),
            dest("Kick", 2, 2, 10),
            dest("Twitch", 2, 2, 42),
        ]);
        assert_eq!(r.worst, "Twitch · 4.2% dropped");
    }

    #[test]
    fn failing_beats_congested() {
        let mut re = dest("Kick", 3, 3, 0);
        re.attempt = 2;
        let r = readout(&[dest("Twitch", 2, 2, 90), re]);
        assert_eq!(r.worst, "Kick reconnecting");
        assert_eq!(r.attempt, 2);
    }

    #[test]
    fn several_reconnecting_are_counted() {
        let r = readout(&[dest("Kick", 3, 3, 0), dest("Twitch", 3, 3, 0)]);
        assert_eq!(r.worst, "2 platforms reconnecting");
    }

    #[test]
    fn nothing_live_has_no_totals() {
        let r = readout(&[dest("Twitch", 1, 2, 0)]);
        assert_eq!(r.totals, "");
        assert_eq!(r.worst, "Twitch connecting");
    }

    #[test]
    fn mic_states() {
        assert_eq!(mic_state(&[]), 0);
        assert_eq!(mic_state(&[false, false]), 1);
        assert_eq!(mic_state(&[true]), 2);
        assert_eq!(mic_state(&[true, false]), 3);
    }

    #[test]
    fn toggle_mutes_all_when_any_is_on() {
        assert!(mics_mute_to(&[true, false]));
        assert!(mics_mute_to(&[false]));
        assert!(!mics_mute_to(&[true, true]));
    }
}
