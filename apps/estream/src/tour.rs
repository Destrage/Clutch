//! The guided tour's steps: top level first (setups), then canvases, scenes, sources and the
//! controls around them. The overlay (`ui/tour.slint`) highlights each step's part of the
//! studio; this module decides which steps there are and what they say.

/// What the tour needs to know about the studio right now.
#[derive(Clone, Debug, Default)]
pub struct Context {
    /// The open setup's name.
    pub setup: String,
    /// Canvas names, in tab order.
    pub canvases: Vec<String>,
    /// The canvas being edited ("1920 × 1080 · 60 fps").
    pub canvas_info: String,
    /// Sounds in the mixer.
    pub sounds: usize,
    /// The scene items list is on screen.
    pub sources_shown: bool,
    /// The clip hotkey ("" = none).
    pub clip_hotkey: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The part of the studio the overlay highlights (see `tour-rect` in app.slint).
    pub target: &'static str,
    pub title: String,
    pub text: String,
}

fn step(target: &'static str, title: &str, text: String) -> Step {
    Step {
        target,
        title: title.into(),
        text,
    }
}

/// The steps to show, in order: what a new streamer uses first (scenes, sources, sound), then
/// setups and canvases for when they want more, then Go Live. A step whose part isn't on
/// screen is left out, so the step count matches what the user sees.
pub fn steps(ctx: &Context) -> Vec<Step> {
    let setups = step(
        "setups",
        "Setups",
        format!(
            "You're in \u{201c}{}\u{201d}. A setup holds everything for one kind of stream: \
             scenes, sources and audio. Make one per game, like Apex with its capture and \
             overlays, and switch between them here.",
            ctx.setup
        ),
    );
    let canvases = match ctx.canvases.as_slice() {
        [] => "A canvas is one output picture: 16:9 for Twitch or YouTube, 9:16 for TikTok and \
               Shorts. Each canvas has its own scenes."
            .to_owned(),
        [one] => format!(
            "This setup has one canvas, \u{201c}{one}\u{201d} ({}). A canvas is one output \
             picture: 16:9 for Twitch or YouTube, 9:16 for TikTok and Shorts. Add another with \
             Add canvas; each canvas has its own scenes, and both can go live at once.",
            ctx.canvas_info
        ),
        several => format!(
            "This setup has {} canvases: {}. A canvas is one output picture: 16:9 for Twitch or \
             YouTube, 9:16 for TikTok and Shorts. Each canvas has its own scenes, and they can \
             go live at once.",
            several.len(),
            list(several)
        ),
    };
    let canvases = step("canvases", "Canvases", canvases);
    let mut steps = vec![step(
        "scenes",
        "Scenes",
        "Scenes are layouts you switch between: Gameplay, Starting soon, Be right back. Click \
         one to put it on the canvas."
            .into(),
    )];
    if ctx.sources_shown {
        steps.push(step(
            "sources",
            "Sources",
            "Sources are what a scene shows and plays: the game, your webcam, chat, alerts. The \
             top of the list is drawn in front. Add more with +."
                .into(),
        ));
    }
    steps.push(step(
        "preview",
        "Preview",
        "This is the canvas. Drag to move, pull the corners to resize. Items snap to edges and \
         to each other."
            .into(),
    ));
    steps.push(step(
        "inspector",
        "Settings for what you select",
        "Select something in the preview or the list and its settings open here: what it \
         captures, its look, filters."
            .into(),
    ));
    steps.push(step(
        "sound",
        "Sound",
        if ctx.sounds == 0 {
            "Sounds you add, like your microphone or the game, show up here as knobs. The \
             slider button opens the full mixer."
                .into()
        } else {
            "Double-click a knob to mute, drag it up or down for the volume, click the name for \
             its settings. The slider button opens the full mixer."
                .into()
        },
    ));
    let clip_key = if ctx.clip_hotkey.is_empty() {
        "Ctrl+Shift+R".to_owned()
    } else {
        format!("{} or Ctrl+Shift+R", ctx.clip_hotkey)
    };
    steps.push(step(
        "record",
        "Record and clip",
        format!(
            "Record, keep a replay buffer with the circular arrow, and save the last moments as a \
             clip with {clip_key}. Your clips are in Clips on the left."
        ),
    ));
    // For when they want more: one setup per game, a vertical canvas.
    steps.push(setups);
    steps.push(canvases);
    steps.push(step(
        "golive",
        "Go Live",
        "Pick where to stream and go live. Settings \u{2192} Performance tunes Clutch for this PC, \
         and Ctrl+K finds any action. You can take this tour again from Ctrl+K or Settings \
         \u{2192} About."
            .into(),
    ));
    steps
}

/// "A", "A and B", "A, B and C" with quotes.
fn list(names: &[String]) -> String {
    let quoted: Vec<String> = names
        .iter()
        .map(|n| format!("\u{201c}{n}\u{201d}"))
        .collect();
    match quoted.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// Where the tour is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Asking a new user whether they want the tour.
    Offer,
    /// Showing step `n` (0-based).
    Step(usize),
}

/// What a button or key in the overlay does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Show this state.
    Show(State),
    /// Close the tour; `true` when it was finished or skipped (remembered).
    Close { done: bool },
}

/// The overlay's `nav` callback: "start", "decline", "next", "back" or "skip".
pub fn nav(state: State, action: &str, count: usize) -> Outcome {
    match (state, action) {
        (State::Offer, "start") => Outcome::Show(State::Step(0)),
        (State::Offer, _) => Outcome::Close { done: true },
        (State::Step(i), "next") if i + 1 < count => Outcome::Show(State::Step(i + 1)),
        (State::Step(_), "next") => Outcome::Close { done: true },
        (State::Step(i), "back") => Outcome::Show(State::Step(i.saturating_sub(1))),
        (State::Step(_), "skip") => Outcome::Close { done: true },
        (s, _) => Outcome::Show(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Context {
        Context {
            setup: "Apex".into(),
            canvases: vec!["Main".into()],
            canvas_info: "1920 × 1080 · 60 fps".into(),
            sounds: 2,
            sources_shown: true,
            clip_hotkey: String::new(),
        }
    }

    #[test]
    fn scenes_first_setups_later_with_the_setup_name() {
        let s = steps(&ctx());
        assert_eq!(s[0].target, "scenes");
        let order: Vec<_> = s.iter().map(|s| s.target).collect();
        assert_eq!(
            order,
            [
                "scenes",
                "sources",
                "preview",
                "inspector",
                "sound",
                "record",
                "setups",
                "canvases",
                "golive"
            ]
        );
        let setups = s.iter().find(|s| s.target == "setups").unwrap();
        assert!(setups.text.contains("\u{201c}Apex\u{201d}"));
        assert!(setups.text.contains("one per game"));
    }

    #[test]
    fn canvas_text_follows_the_canvases() {
        let canvas = |s: &[Step]| {
            s.iter()
                .find(|s| s.target == "canvases")
                .unwrap()
                .text
                .clone()
        };
        let one = steps(&ctx());
        assert!(canvas(&one).contains("one canvas, \u{201c}Main\u{201d} (1920 × 1080"));
        let mut two = ctx();
        two.canvases = vec!["Main".into(), "Vertical".into()];
        let two = steps(&two);
        assert!(
            canvas(&two).contains("2 canvases: \u{201c}Main\u{201d} and \u{201c}Vertical\u{201d}")
        );
        assert_eq!(
            list(&["A".into(), "B".into(), "C".into()]),
            "\u{201c}A\u{201d}, \u{201c}B\u{201d} and \u{201c}C\u{201d}"
        );
    }

    #[test]
    fn hidden_parts_are_left_out_of_the_count() {
        let mut c = ctx();
        c.sources_shown = false;
        let s = steps(&c);
        assert_eq!(s.len(), 8);
        assert!(s.iter().all(|s| s.target != "sources"));
    }

    #[test]
    fn clip_hotkey_is_named() {
        let mut c = ctx();
        c.clip_hotkey = "F9".into();
        let s = steps(&c);
        let record = s.iter().find(|s| s.target == "record").unwrap();
        assert!(record.text.contains("F9 or Ctrl+Shift+R"));
    }

    #[test]
    fn navigation() {
        assert_eq!(nav(State::Offer, "start", 9), Outcome::Show(State::Step(0)));
        assert_eq!(
            nav(State::Offer, "decline", 9),
            Outcome::Close { done: true }
        );
        assert_eq!(
            nav(State::Step(0), "back", 9),
            Outcome::Show(State::Step(0))
        );
        assert_eq!(
            nav(State::Step(3), "back", 9),
            Outcome::Show(State::Step(2))
        );
        assert_eq!(
            nav(State::Step(3), "next", 9),
            Outcome::Show(State::Step(4))
        );
        assert_eq!(
            nav(State::Step(8), "next", 9),
            Outcome::Close { done: true }
        );
        assert_eq!(
            nav(State::Step(4), "skip", 9),
            Outcome::Close { done: true }
        );
    }
}
