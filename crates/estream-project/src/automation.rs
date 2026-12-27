//! Automation: macros (steps) started by triggers (hotkeys, window focus, timers, events).
//! Shared by every setup (see [`shared`]) unless kept to one; macros made before sharing
//! existed stay with their setup.

pub mod shared;

use estream_core::{MacroId, PadId, SceneId, SourceId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Automation {
    pub macros: Vec<Macro>,
}

impl Automation {
    pub fn is_empty(&self) -> bool {
        self.macros.is_empty()
    }

    pub fn find(&self, id: MacroId) -> Option<&Macro> {
        self.macros.iter().find(|m| m.id == id)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Macro {
    pub id: MacroId,
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub triggers: Vec<Trigger>,
    /// Steps of a type this version doesn't know load as [`Step::Unknown`] and save back
    /// unchanged, so a setup from a newer Clutch still opens.
    #[serde(default, with = "lenient_steps")]
    pub steps: Vec<Step>,
    /// Kept with one setup instead of shared. Missing in files saved before sharing, whose
    /// macros point at that setup's scenes, so it reads as `true`.
    #[serde(default = "yes")]
    pub setup_only: bool,
}

fn yes() -> bool {
    true
}

impl Macro {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: MacroId::new(),
            name: name.into(),
            enabled: true,
            triggers: Vec::new(),
            steps: Vec::new(),
            setup_only: false,
        }
    }
}

/// An output a step or trigger refers to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputKind {
    #[default]
    Stream,
    Record,
    ReplayBuffer,
    VirtualCamera,
}

impl OutputKind {
    pub const ALL: [OutputKind; 4] = [
        OutputKind::Stream,
        OutputKind::Record,
        OutputKind::ReplayBuffer,
        OutputKind::VirtualCamera,
    ];

    pub fn label(self) -> &'static str {
        match self {
            OutputKind::Stream => "Stream",
            OutputKind::Record => "Recording",
            OutputKind::ReplayBuffer => "Replay buffer",
            OutputKind::VirtualCamera => "Virtual camera",
        }
    }
}

/// On, off or flip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Toggle {
    On,
    Off,
    #[default]
    Toggle,
}

impl Toggle {
    pub const ALL: [Toggle; 3] = [Toggle::On, Toggle::Off, Toggle::Toggle];

    /// The new state given the current one.
    pub fn apply(self, current: bool) -> bool {
        match self {
            Toggle::On => true,
            Toggle::Off => false,
            Toggle::Toggle => !current,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Trigger {
    /// A global hotkey (works while other apps are focused).
    Hotkey { chord: Chord },
    /// A window becomes the foreground window; `pattern` matches its program file name or
    /// title, case-insensitively.
    WindowFocus { pattern: String },
    /// Every `seconds`.
    Interval { seconds: u32 },
    /// A scene goes on program (on its canvas).
    SceneActivated { scene: SceneId },
    /// An output starts (`started`) or stops.
    Output { output: OutputKind, started: bool },
    /// A game reports an event (kill, win…) or hype is detected. `game` limits it to one
    /// game (by name); `None` is any game.
    GameEvent {
        #[serde(default)]
        game: Option<String>,
        event: GameEventKind,
    },
    /// A countdown variable (by name) reaches zero.
    CountdownFinished { key: String },
    /// A variable (by name) gets a new value.
    VariableChanged { key: String },
    /// A follow, sub, raid… arrives. `platform` ("youtube", "twitch", "kick") limits it to one
    /// platform; `min_amount` to events of at least that amount (raid viewers, bits, gifts…).
    StreamEvent {
        kind: StreamEventKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        platform: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_amount: Option<f64>,
    },
}

/// The kinds of stream event, the same on every platform.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamEventKind {
    #[default]
    Follow,
    /// A new subscription or YouTube membership.
    Sub,
    /// A renewed subscription or a YouTube membership milestone.
    Resub,
    /// Gifted subscriptions or memberships.
    Gift,
    /// Twitch Bits.
    Bits,
    Raid,
    /// A YouTube Super Chat or Super Sticker, or Kick's Kicks.
    Paid,
}

impl StreamEventKind {
    pub const ALL: [StreamEventKind; 7] = [
        StreamEventKind::Follow,
        StreamEventKind::Sub,
        StreamEventKind::Resub,
        StreamEventKind::Gift,
        StreamEventKind::Bits,
        StreamEventKind::Raid,
        StreamEventKind::Paid,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StreamEventKind::Follow => "Follow",
            StreamEventKind::Sub => "New sub or member",
            StreamEventKind::Resub => "Resub or milestone",
            StreamEventKind::Gift => "Gifted subs",
            StreamEventKind::Bits => "Bits",
            StreamEventKind::Raid => "Raid",
            StreamEventKind::Paid => "Super Chat, Sticker, Kicks or rant",
        }
    }
}

/// The kinds of game event a trigger can wait for (see the clip integrations).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameEventKind {
    #[default]
    Kill,
    /// Two or more kills in a row (as the game counts them), including an ace.
    MultiKill,
    Ace,
    Death,
    RoundWin,
    MatchWin,
    Objective,
    /// A loudness spike in game audio or the mic.
    Hype,
    /// An enemy downed but not yet eliminated (battle royales).
    Knock,
    Goal,
}

impl GameEventKind {
    pub const ALL: [GameEventKind; 10] = [
        GameEventKind::Kill,
        GameEventKind::MultiKill,
        GameEventKind::Ace,
        GameEventKind::Death,
        GameEventKind::RoundWin,
        GameEventKind::MatchWin,
        GameEventKind::Objective,
        GameEventKind::Hype,
        GameEventKind::Knock,
        GameEventKind::Goal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GameEventKind::Kill => "Kill",
            GameEventKind::MultiKill => "Multi-kill",
            GameEventKind::Ace => "Ace",
            GameEventKind::Death => "Death",
            GameEventKind::RoundWin => "Round win",
            GameEventKind::MatchWin => "Match win",
            GameEventKind::Objective => "Objective",
            GameEventKind::Hype => "Hype",
            GameEventKind::Knock => "Knock",
            GameEventKind::Goal => "Goal",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Step {
    /// Puts `scene` on program (its canvas) with the current transition, or cuts.
    SwitchScene {
        scene: SceneId,
        #[serde(default)]
        cut: bool,
    },
    /// Shows/hides the items of `source` in the program scenes.
    SourceVisible {
        source: SourceId,
        mode: Toggle,
    },
    /// Mutes/unmutes `source` (`On` = muted).
    SourceMute {
        source: SourceId,
        mode: Toggle,
    },
    Output {
        output: OutputKind,
        mode: Toggle,
    },
    SaveReplay,
    /// Saves a clip of `before` seconds before now and `after` seconds after (waits for the
    /// after part), through the same path as the clip hotkey.
    SaveClip {
        before: u32,
        after: u32,
    },
    /// Studio mode: send the Preview to Program.
    StudioTransition,
    /// Any command palette action, by id (e.g. `"studio.toggle"`).
    Action {
        id: String,
    },
    /// Plays a soundboard pad, as if it had been clicked.
    PlayPad {
        pad: PadId,
    },
    /// Stops every soundboard sound and visual.
    StopSounds,
    Wait {
        ms: u32,
    },
    /// Sets a variable (by name) to a value typed as text, read as the variable's type.
    #[serde(alias = "set_info")]
    SetVariable {
        key: String,
        value: String,
    },
    /// Starts a countdown variable: minutes (`5`) or a clock time to count to (`21:00`).
    StartCountdown {
        key: String,
        spec: String,
    },
    StopCountdown {
        key: String,
    },
    /// Moves a choice variable to its next option (its previous with `back`), wrapping
    /// around, or flips an on/off variable.
    CycleVariable {
        key: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        back: bool,
    },
    /// Reloads a browser source's page.
    ReloadSource {
        source: SourceId,
    },
    /// Runs `then` when `when` holds, else `otherwise`.
    If {
        when: Condition,
        #[serde(default, with = "lenient_steps")]
        then: Vec<Step>,
        #[serde(default, skip_serializing_if = "Vec::is_empty", with = "lenient_steps")]
        otherwise: Vec<Step>,
    },
    /// A step this version doesn't know (from a newer Clutch), kept as it was. A macro with
    /// one doesn't run.
    #[serde(skip)]
    Unknown(serde_json::Value),
}

impl Step {
    /// Whether this step, or one inside it, is [`Step::Unknown`].
    pub fn has_unknown(&self) -> bool {
        match self {
            Step::Unknown(_) => true,
            Step::If {
                then, otherwise, ..
            } => then.iter().chain(otherwise).any(Step::has_unknown),
            _ => false,
        }
    }
}

/// Calls `f` on every step in `steps`, the steps inside Ifs too (each If before its branches).
pub fn walk_steps<'a>(steps: &'a [Step], f: &mut impl FnMut(&'a Step)) {
    for step in steps {
        f(step);
        if let Step::If {
            then, otherwise, ..
        } = step
        {
            walk_steps(then, f);
            walk_steps(otherwise, f);
        }
    }
}

/// [`walk_steps`], changing them.
pub fn walk_steps_mut(steps: &mut [Step], f: &mut impl FnMut(&mut Step)) {
    for step in steps {
        f(step);
        if let Step::If {
            then, otherwise, ..
        } = step
        {
            walk_steps_mut(then, f);
            walk_steps_mut(otherwise, f);
        }
    }
}

/// What an If step checks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Condition {
    /// A variable (by name) compared with `value` (unused by tests that take none).
    Variable {
        key: String,
        test: Test,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        value: String,
    },
    /// `scene` is on program on its canvas.
    SceneOnProgram { scene: SceneId },
    /// `output` is running.
    OutputRunning { output: OutputKind },
}

impl Default for Condition {
    fn default() -> Self {
        Condition::Variable {
            key: String::new(),
            test: Test::Is,
            value: String::new(),
        }
    }
}

/// How a variable is compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    #[default]
    Is,
    IsNot,
    Contains,
    Empty,
    NotEmpty,
    More,
    Less,
    On,
    Off,
    Running,
    Stopped,
}

impl Test {
    pub const ALL: [Test; 11] = [
        Test::Is,
        Test::IsNot,
        Test::Contains,
        Test::Empty,
        Test::NotEmpty,
        Test::More,
        Test::Less,
        Test::On,
        Test::Off,
        Test::Running,
        Test::Stopped,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Test::Is => "is",
            Test::IsNot => "is not",
            Test::Contains => "contains",
            Test::Empty => "is empty",
            Test::NotEmpty => "is not empty",
            Test::More => "is more than",
            Test::Less => "is less than",
            Test::On => "is on",
            Test::Off => "is off",
            Test::Running => "is running",
            Test::Stopped => "is stopped",
        }
    }

    /// Whether the test compares with a value.
    pub fn takes_value(self) -> bool {
        matches!(
            self,
            Test::Is | Test::IsNot | Test::Contains | Test::More | Test::Less
        )
    }

    /// Checks `value` (of variable `key`) against `against`. A test that doesn't fit the
    /// value's type is an error that says why.
    pub fn check(
        self,
        key: &str,
        value: &crate::VarValue,
        against: &str,
        now_ms: i64,
    ) -> Result<bool, String> {
        use crate::VarValue as V;
        let same = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
        let number = |s: &str| -> Result<f64, String> {
            s.trim()
                .replace(',', ".")
                .parse::<f64>()
                .map_err(|_| format!("“{}” isn't a number", against.trim()))
        };
        let wrong = || {
            Err(format!(
                "“{key}” is {}: it can't be checked with “{}”",
                value.kind().label().to_lowercase(),
                self.label()
            ))
        };
        let negate = |r: Result<bool, String>| r.map(|b| !b);
        match (self, value) {
            (Test::IsNot, _) => negate(Test::Is.check(key, value, against, now_ms)),
            (Test::NotEmpty, _) => negate(Test::Empty.check(key, value, against, now_ms)),
            (Test::Off, _) => negate(Test::On.check(key, value, against, now_ms)),
            (Test::Stopped, _) => negate(Test::Running.check(key, value, against, now_ms)),
            (Test::Is, V::Text(s) | V::Choice(s) | V::File(s)) => Ok(same(s, against)),
            (Test::Is, V::Number(n)) => Ok((n - number(against)?).abs() < 1e-9),
            (Test::Is, V::Toggle(b)) => {
                match crate::VarValue::from_json(
                    crate::VarKind::Toggle,
                    &serde_json::Value::String(against.into()),
                ) {
                    Some(V::Toggle(x)) => Ok(*b == x),
                    _ => Err(format!("“{}” isn't on or off", against.trim())),
                }
            }
            (Test::Is, V::Color(c)) => {
                crate::variables::color_from_json(&serde_json::Value::String(against.into()))
                    .map(|x| x == *c)
                    .ok_or_else(|| format!("“{}” isn't a color like #ff0000", against.trim()))
            }
            (Test::Is, V::List(items)) => {
                let wanted: Vec<&str> = against.lines().map(str::trim).collect();
                Ok(items.len() == wanted.len()
                    && items.iter().zip(&wanted).all(|(a, b)| same(a, b)))
            }
            (Test::Contains, V::Text(s) | V::Choice(s) | V::File(s)) => {
                Ok(s.to_lowercase().contains(&against.trim().to_lowercase()))
            }
            (Test::Contains, V::List(items)) => Ok(items.iter().any(|i| same(i, against))),
            (Test::Empty, V::Text(s) | V::Choice(s) | V::File(s)) => Ok(s.trim().is_empty()),
            (Test::Empty, V::List(items)) => Ok(items.iter().all(|i| i.trim().is_empty())),
            (Test::More, V::Number(n)) => Ok(*n > number(against)?),
            (Test::Less, V::Number(n)) => Ok(*n < number(against)?),
            (Test::On, V::Toggle(b)) => Ok(*b),
            (Test::Running, V::Countdown(c)) => Ok(c.running() && c.remaining_ms(now_ms) > 0),
            _ => wrong(),
        }
    }
}

/// Reads steps one by one, keeping the ones this version doesn't know as [`Step::Unknown`];
/// writes them back as they were.
mod lenient_steps {
    use super::Step;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    struct One<'a>(&'a Step);

    impl Serialize for One<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            match self.0 {
                Step::Unknown(v) => v.serialize(s),
                step => step.serialize(s),
            }
        }
    }

    pub fn serialize<S: Serializer>(steps: &[Step], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(steps.iter().map(One))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Step>, D::Error> {
        let raw = Vec::<serde_json::Value>::deserialize(d)?;
        Ok(raw
            .into_iter()
            .map(|v| Step::deserialize(&v).unwrap_or(Step::Unknown(v)))
            .collect())
    }
}

/// A key combination, e.g. Ctrl+Shift+F9. `key` is a key name: `A`–`Z`, `0`–`9`, `F1`–`F24`,
/// `Num0`–`Num9`, `Space`, `Enter`, `PageUp`, `MediaPlayPause`, … (see the hotkey module).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: String,
}

impl Chord {
    pub fn is_empty(&self) -> bool {
        self.key.is_empty()
    }

    /// Parses `"Ctrl+Shift+F9"` (modifier names are case-insensitive).
    pub fn parse(text: &str) -> Option<Self> {
        let mut chord = Chord::default();
        for part in text.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => chord.ctrl = true,
                "alt" => chord.alt = true,
                "shift" => chord.shift = true,
                "win" | "super" | "meta" => chord.win = true,
                "" => return None,
                _ if chord.key.is_empty() => chord.key = part.to_owned(),
                _ => return None,
            }
        }
        (!chord.key.is_empty()).then_some(chord)
    }
}

impl std::fmt::Display for Chord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mods = [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.win, "Win"),
        ];
        for (on, name) in mods {
            if on {
                write!(f, "{name}+")?;
            }
        }
        f.write_str(&self.key)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_event_trigger_saves_only_what_it_limits() {
        let t = Trigger::StreamEvent {
            kind: StreamEventKind::Raid,
            platform: None,
            min_amount: Some(10.0),
        };
        let saved = serde_json::to_value(&t).unwrap();
        assert_eq!(
            saved,
            serde_json::json!({ "type": "stream_event", "kind": "raid", "min_amount": 10.0 })
        );
        let read: Trigger =
            serde_json::from_value(serde_json::json!({ "type": "stream_event", "kind": "follow" }))
                .unwrap();
        assert_eq!(
            read,
            Trigger::StreamEvent {
                kind: StreamEventKind::Follow,
                platform: None,
                min_amount: None,
            }
        );
    }

    #[test]
    fn chords_round_trip_through_text() {
        let c = Chord::parse("ctrl+Shift+F9").unwrap();
        assert!(c.ctrl && c.shift && !c.alt && !c.win);
        assert_eq!(c.key, "F9");
        assert_eq!(c.to_string(), "Ctrl+Shift+F9");
        assert_eq!(Chord::parse(&c.to_string()), Some(c));
        assert_eq!(Chord::parse("Ctrl+"), None);
        assert_eq!(Chord::parse("A+B"), None);
    }

    #[test]
    fn macros_serialize_readably() {
        let mut m = Macro::new("BRB");
        m.triggers.push(Trigger::Hotkey {
            chord: Chord::parse("Ctrl+F9").unwrap(),
        });
        m.steps.push(Step::SwitchScene {
            scene: SceneId::new(),
            cut: false,
        });
        m.steps.push(Step::Wait { ms: 500 });
        m.steps.push(Step::Output {
            output: OutputKind::ReplayBuffer,
            mode: Toggle::On,
        });
        let a = Automation { macros: vec![m] };
        let json = serde_json::to_string(&a).unwrap();
        assert!(json.contains("\"type\":\"switch_scene\""), "{json}");
        assert!(json.contains("\"output\":\"replay_buffer\""), "{json}");
        assert_eq!(serde_json::from_str::<Automation>(&json).unwrap(), a);
    }

    #[test]
    fn ifs_round_trip_and_unknown_steps_stay_as_they_were() {
        let mut m = Macro::new("Game look");
        m.steps.push(Step::If {
            when: Condition::Variable {
                key: "game".into(),
                test: Test::Is,
                value: "Apex".into(),
            },
            then: vec![Step::SetVariable {
                key: "accent".into(),
                value: "#ff0000".into(),
            }],
            otherwise: vec![],
        });
        let json = serde_json::to_value(&m).unwrap();
        assert_eq!(json["steps"][0]["type"], "if");
        assert_eq!(json["steps"][0]["when"]["test"], "is");
        assert!(json["steps"][0].get("otherwise").is_none(), "{json}");
        assert_eq!(serde_json::from_value::<Macro>(json).unwrap(), m);

        // A step from a newer version, at the top and inside a branch.
        let future = serde_json::json!({ "type": "launch_rocket", "fuel": 3 });
        let mut json = serde_json::to_value(&m).unwrap();
        json["steps"].as_array_mut().unwrap().push(future.clone());
        json["steps"][0]["then"]
            .as_array_mut()
            .unwrap()
            .push(future.clone());
        let read: Macro = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(read.steps[1], Step::Unknown(future));
        assert!(read.steps[0].has_unknown() && read.steps[1].has_unknown());
        assert_eq!(serde_json::to_value(&read).unwrap(), json);
    }

    #[test]
    fn variable_tests() {
        use crate::{Countdown, VarValue as V};
        let t = |test: Test, v: &V, against: &str| test.check("x", v, against, 1_000);
        let apex = V::Text("Apex".into());
        assert_eq!(t(Test::Is, &apex, " apex "), Ok(true));
        assert_eq!(t(Test::IsNot, &apex, "PUBG"), Ok(true));
        assert_eq!(t(Test::Contains, &apex, "PE"), Ok(true));
        assert_eq!(t(Test::NotEmpty, &apex, ""), Ok(true));
        assert_eq!(t(Test::Is, &V::Number(2.0), "2,0"), Ok(true));
        assert_eq!(t(Test::More, &V::Number(3.0), "2"), Ok(true));
        assert_eq!(t(Test::Less, &V::Number(3.0), "2"), Ok(false));
        assert!(t(Test::More, &V::Number(3.0), "lots").is_err());
        assert_eq!(t(Test::On, &V::Toggle(true), ""), Ok(true));
        assert_eq!(t(Test::Is, &V::Toggle(false), "off"), Ok(true));
        let lines = V::List(vec!["a".into(), "B".into()]);
        assert_eq!(t(Test::Contains, &lines, "b"), Ok(true));
        assert_eq!(t(Test::Is, &lines, "a\nb"), Ok(true));
        let running = V::Countdown(Countdown::ending_at(5_000));
        assert_eq!(t(Test::Running, &running, ""), Ok(true));
        assert_eq!(
            t(Test::Stopped, &V::Countdown(Countdown::default()), ""),
            Ok(true)
        );
        let err = t(Test::More, &apex, "3").unwrap_err();
        assert!(err.contains("is text"), "{err}");
    }

    #[test]
    fn toggles() {
        assert!(Toggle::On.apply(false));
        assert!(!Toggle::Off.apply(true));
        assert!(Toggle::Toggle.apply(false));
    }
}
