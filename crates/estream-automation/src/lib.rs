//! Automation runtime: watches triggers and runs macros (see `estream_project::automation`).
//!
//! [`Runner::tick`] is called from the app's UI tick. It never blocks: `Wait` steps schedule a
//! wake-up time. Steps act through the same app surface as the remote API ([`Host`]), so every
//! change goes through the command bus or the app's own actions.

pub mod focus;
pub mod hotkeys;

use estream_api::{Output, Studio};
use estream_core::{CanvasId, MacroId, PadId, SceneId};
use estream_engine::Command;
use estream_project::{
    Automation, Chord, Condition, GameEventKind, Macro, OutputKind, Project, Soundboard, Step,
    StreamEventKind, Transition, Trigger,
};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The app as macros see it.
pub trait Host: Studio {
    /// Runs a command palette action by id; false if there's no such action.
    fn run_action(&mut self, id: &str) -> bool;
    /// A built-in variable's value as text (`title`, `category`, `uptime`, `time`), for If
    /// steps.
    fn built_in_variable(&self, _key: &str) -> Option<String> {
        None
    }
    /// Asks for a clip of `before` seconds before now and `after` seconds after (saved once
    /// the after part is buffered), like the clip hotkey.
    fn save_clip(&mut self, before: Duration, after: Duration) -> Result<(), String>;
    /// A hotkey is about to start a macro that stops `output` while it runs: `true` lets it
    /// start. The app asks for a second press so a stray key can't end a stream.
    fn confirm_key_stop(&mut self, _output: Output) -> bool {
        true
    }
}

/// How often the foreground window is checked.
const FOCUS_EVERY: Duration = Duration::from_millis(250);
/// At most this many starts of one macro per second (damps trigger loops).
const MAX_STARTS_PER_SECOND: usize = 4;

pub fn output_of(kind: OutputKind) -> Output {
    match kind {
        OutputKind::Stream => Output::Stream,
        OutputKind::Record => Output::Record,
        OutputKind::ReplayBuffer => Output::ReplayBuffer,
        OutputKind::VirtualCamera => Output::VirtualCam,
    }
}

/// What a registered hotkey does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HotkeyTarget {
    Macro(MacroId),
    Pad(PadId),
    StopPads,
}

struct Run {
    id: MacroId,
    /// The next step at each level: the macro's own steps, then each If branch entered.
    next: Vec<usize>,
    /// The branch taken at each If entered (`true`: Then).
    branches: Vec<bool>,
    wake: Instant,
}

/// The step list a run is in: the macro's steps, followed down the Ifs it entered. `None` if
/// an edit took the branch away.
fn list_at<'a>(steps: &'a [Step], next: &[usize], branches: &[bool]) -> Option<&'a [Step]> {
    let mut list = steps;
    for (level, then) in branches.iter().enumerate() {
        match list.get(next[level].checked_sub(1)?)? {
            Step::If {
                then: yes,
                otherwise,
                ..
            } => list = if *then { yes } else { otherwise },
            _ => return None,
        }
    }
    Some(list)
}

/// Watches triggers and runs macros.
pub struct Runner {
    hotkeys: Option<Box<dyn hotkeys::GlobalHotkeys>>,
    /// Hotkey registration id → what it does, and its keys.
    hotkey_ids: HashMap<u32, (HotkeyTarget, Chord)>,
    /// The automation the triggers were set up for.
    current: Option<Arc<Project>>,
    automation: Automation,
    /// The soundboard whose pad hotkeys are registered.
    soundboard: Soundboard,
    /// Pads to play (`None`: stop them all) on the next tick, from hotkeys.
    pads: Vec<Option<PadId>>,
    running: Vec<Run>,
    /// Macros a hotkey started this tick, checked in `tick` before they start.
    keyed: Vec<(MacroId, Instant)>,
    starts: HashMap<MacroId, VecDeque<Instant>>,
    errors: HashMap<MacroId, String>,
    focus: Option<focus::Foreground>,
    focus_at: Option<Instant>,
    probe: Box<dyn FnMut() -> Option<focus::Foreground>>,
    intervals: HashMap<(MacroId, usize), Instant>,
    programs: Option<HashMap<CanvasId, Option<SceneId>>>,
    outputs: Option<HashMap<OutputKind, bool>>,
}

impl Runner {
    /// `global_hotkeys`: register hotkeys with the system (off in tests).
    pub fn new(global_hotkeys: bool) -> Self {
        Self {
            hotkeys: global_hotkeys.then(hotkeys::start).flatten(),
            hotkey_ids: HashMap::new(),
            current: None,
            automation: Automation::default(),
            soundboard: Soundboard::default(),
            pads: Vec::new(),
            running: Vec::new(),
            keyed: Vec::new(),
            starts: HashMap::new(),
            errors: HashMap::new(),
            focus: None,
            focus_at: None,
            probe: Box::new(focus::foreground),
            intervals: HashMap::new(),
            programs: None,
            outputs: None,
        }
    }

    /// Replaces the foreground-window probe (tests).
    pub fn set_focus_probe(&mut self, probe: impl FnMut() -> Option<focus::Foreground> + 'static) {
        self.probe = Box::new(probe);
    }

    /// Hotkeys another program already holds (or the system refused).
    pub fn conflicts(&self) -> Vec<Chord> {
        let failed = self
            .hotkeys
            .as_ref()
            .map(|h| h.failed())
            .unwrap_or_default();
        failed
            .iter()
            .filter_map(|id| self.hotkey_ids.get(id).map(|(_, c)| c.clone()))
            .collect()
    }

    /// How far macro hotkeys reach: without system hotkeys, the app passes its own key
    /// presses to [`Runner::press`].
    pub fn hotkey_reach(&self) -> hotkeys::Reach {
        if self.hotkeys.is_some() {
            hotkeys::Reach::Global
        } else {
            hotkeys::Reach::InApp
        }
    }

    /// The last error of a macro's steps, if any.
    pub fn last_error(&self, id: MacroId) -> Option<&str> {
        self.errors.get(&id).map(String::as_str)
    }

    pub fn is_running(&self, id: MacroId) -> bool {
        self.running.iter().any(|r| r.id == id)
    }

    /// Runs a macro now (Run now, remote `TriggerHotkeyByName`); disabled macros run too.
    pub fn run(&mut self, host: &mut dyn Host, id: MacroId, now: Instant) {
        self.sync(host, now);
        if self.automation.find(id).is_some() {
            self.start(id, now, true);
            self.advance(host, now);
        }
    }

    /// Runs the macro with this name (or id).
    pub fn run_by_name(
        &mut self,
        host: &mut dyn Host,
        name: &str,
        now: Instant,
    ) -> Result<(), String> {
        self.sync(host, now);
        let id = self
            .automation
            .macros
            .iter()
            .find(|m| m.name == name || m.id.to_string() == name)
            .map(|m| m.id)
            .ok_or_else(|| format!("no macro named “{name}”"))?;
        self.run(host, id, now);
        Ok(())
    }

    /// Fires the macros bound to `chord` (in-app key presses, tests).
    /// Fires the macros with this hotkey; `false` if none has it.
    pub fn press(&mut self, chord: &Chord, now: Instant) -> bool {
        let mut any = false;
        for pad in self.soundboard.pads().filter(|p| &p.hotkey == chord) {
            self.pads.push(Some(pad.id));
            any = true;
        }
        if !self.soundboard.stop_hotkey.is_empty() && &self.soundboard.stop_hotkey == chord {
            self.pads.push(None);
            any = true;
        }
        let ids: Vec<MacroId> = self
            .automation
            .macros
            .iter()
            .filter(|m| {
                m.triggers
                    .iter()
                    .any(|t| matches!(t, Trigger::Hotkey { chord: c } if c == chord))
            })
            .map(|m| m.id)
            .collect();
        any |= !ids.is_empty();
        for id in ids {
            self.keyed.push((id, now));
        }
        any
    }

    /// Fires the macros waiting for this game event (`game` is the game's name).
    pub fn game_event(&mut self, game: &str, event: GameEventKind, now: Instant) {
        let ids: Vec<MacroId> = self
            .automation
            .macros
            .iter()
            .filter(|m| {
                m.triggers.iter().any(|t| match t {
                    Trigger::GameEvent { game: g, event: e } => {
                        // An ace is also a multi-kill.
                        let kind_matches = *e == event
                            || (*e == GameEventKind::MultiKill && event == GameEventKind::Ace);
                        kind_matches && g.as_ref().is_none_or(|g| g.eq_ignore_ascii_case(game))
                    }
                    _ => false,
                })
            })
            .map(|m| m.id)
            .collect();
        for id in ids {
            self.start(id, now, false);
        }
    }

    /// Fires the macros waiting for this stream event (`platform`: "youtube", "twitch" or
    /// "kick"). The caller sets the `event.*` values before. Returns whether any fired.
    pub fn stream_event(
        &mut self,
        kind: StreamEventKind,
        platform: &str,
        amount: Option<f64>,
        now: Instant,
    ) -> bool {
        let ids: Vec<MacroId> = self
            .automation
            .macros
            .iter()
            .filter(|m| {
                m.triggers
                    .iter()
                    .any(|t| stream_event_matches(t, kind, platform, amount))
            })
            .map(|m| m.id)
            .collect();
        let any = !ids.is_empty();
        for id in ids {
            self.start(id, now, false);
        }
        any
    }

    /// Fires the macros waiting for variable `key` to change.
    pub fn variable_changed(&mut self, key: &str, now: Instant) {
        let ids: Vec<MacroId> = self
            .automation
            .macros
            .iter()
            .filter(|m| {
                m.triggers
                    .iter()
                    .any(|t| matches!(t, Trigger::VariableChanged { key: k } if k.trim() == key))
            })
            .map(|m| m.id)
            .collect();
        for id in ids {
            self.start(id, now, false);
        }
    }

    /// Fires the macros waiting for countdown variable `key` to finish.
    pub fn countdown_finished(&mut self, key: &str, now: Instant) {
        let ids: Vec<MacroId> = self
            .automation
            .macros
            .iter()
            .filter(|m| {
                m.triggers
                    .iter()
                    .any(|t| matches!(t, Trigger::CountdownFinished { key: k } if k.trim() == key))
            })
            .map(|m| m.id)
            .collect();
        for id in ids {
            self.start(id, now, false);
        }
    }

    pub fn tick(&mut self, host: &mut dyn Host, now: Instant) {
        self.sync(host, now);
        self.collect_triggers(host, now);
        for (id, at) in std::mem::take(&mut self.keyed) {
            if let Some(output) = self.stops_running(host, id)
                && !host.confirm_key_stop(output)
            {
                continue;
            }
            self.start(id, at, false);
        }
        self.advance(host, now);
        for pad in std::mem::take(&mut self.pads) {
            match pad {
                Some(pad) => {
                    if let Err(e) = host.play_pad(&pad.to_string()) {
                        tracing::warn!(error = %e, "soundboard hotkey");
                    }
                }
                None => host.stop_pads(),
            }
        }
    }

    /// Picks up automation edits (and collection switches).
    fn sync(&mut self, host: &dyn Host, now: Instant) {
        let Some(engine) = host.engine() else {
            self.current = None;
            return;
        };
        let snapshot = engine.snapshot();
        if self
            .current
            .as_ref()
            .is_some_and(|c| Arc::ptr_eq(c, &snapshot))
        {
            return;
        }
        let changed = snapshot.automation != self.automation;
        let board_changed = snapshot.soundboard != self.soundboard;
        self.current = Some(snapshot.clone());
        if board_changed {
            self.soundboard = snapshot.soundboard.clone();
            if !changed {
                self.register_hotkeys();
            }
        }
        if !changed {
            return;
        }
        self.automation = snapshot.automation.clone();
        self.running
            .retain(|r| self.automation.find(r.id).is_some());
        self.intervals
            .retain(|(id, _), _| self.automation.find(*id).is_some());
        for m in &self.automation.macros {
            for (i, t) in m.triggers.iter().enumerate() {
                if let Trigger::Interval { seconds } = t {
                    self.intervals
                        .entry((m.id, i))
                        .or_insert(now + Duration::from_secs((*seconds).max(1) as u64));
                }
            }
        }
        self.register_hotkeys();
    }

    fn register_hotkeys(&mut self) {
        self.hotkey_ids.clear();
        let mut list = Vec::new();
        for m in self.automation.macros.iter().filter(|m| m.enabled) {
            for t in &m.triggers {
                if let Trigger::Hotkey { chord } = t
                    && !chord.is_empty()
                {
                    let id = list.len() as u32 + 1;
                    self.hotkey_ids
                        .insert(id, (HotkeyTarget::Macro(m.id), chord.clone()));
                    list.push(hotkeys::Hotkey {
                        id,
                        chord: chord.clone(),
                        label: m.name.clone(),
                    });
                }
            }
        }
        let pads = self
            .soundboard
            .pads()
            .filter(|p| !p.hotkey.is_empty())
            .map(|p| (HotkeyTarget::Pad(p.id), &p.hotkey, p.name.clone()));
        let stop = Some(&self.soundboard.stop_hotkey)
            .filter(|c| !c.is_empty())
            .map(|c| (HotkeyTarget::StopPads, c, "Stop all sounds".to_owned()));
        for (target, chord, label) in pads.chain(stop) {
            let id = list.len() as u32 + 1;
            self.hotkey_ids.insert(id, (target, chord.clone()));
            list.push(hotkeys::Hotkey {
                id,
                chord: chord.clone(),
                label,
            });
        }
        if let Some(listener) = &self.hotkeys {
            listener.register(list);
        }
    }

    fn collect_triggers(&mut self, host: &dyn Host, now: Instant) {
        let mut fired: Vec<MacroId> = Vec::new();

        if let Some(listener) = &self.hotkeys {
            while let Some(id) = listener.try_press() {
                match self.hotkey_ids.get(&id) {
                    Some((HotkeyTarget::Macro(m), _)) => self.keyed.push((*m, now)),
                    Some((HotkeyTarget::Pad(p), _)) => self.pads.push(Some(*p)),
                    Some((HotkeyTarget::StopPads, _)) => self.pads.push(None),
                    None => {}
                }
            }
        }

        let wants_focus = self.automation.macros.iter().any(|m| {
            m.enabled
                && m.triggers
                    .iter()
                    .any(|t| matches!(t, Trigger::WindowFocus { .. }))
        });
        if wants_focus
            && self
                .focus_at
                .is_none_or(|t| now.duration_since(t) >= FOCUS_EVERY)
        {
            self.focus_at = Some(now);
            let current = (self.probe)();
            if current != self.focus {
                let before = self.focus.take();
                for m in &self.automation.macros {
                    let hit = m.triggers.iter().any(|t| match t {
                        Trigger::WindowFocus { pattern } => {
                            current.as_ref().is_some_and(|f| f.matches(pattern))
                                && !before.as_ref().is_some_and(|f| f.matches(pattern))
                        }
                        _ => false,
                    });
                    if hit {
                        fired.push(m.id);
                    }
                }
                self.focus = current;
            }
        }

        for ((id, _), due) in self.intervals.iter_mut() {
            if now >= *due {
                fired.push(*id);
                let period = self
                    .automation
                    .find(*id)
                    .and_then(|m| {
                        m.triggers.iter().find_map(|t| match t {
                            Trigger::Interval { seconds } => Some(*seconds),
                            _ => None,
                        })
                    })
                    .unwrap_or(60)
                    .max(1);
                *due = now + Duration::from_secs(period as u64);
            }
        }

        if let Some(project) = &self.current {
            let programs: HashMap<CanvasId, Option<SceneId>> = project
                .canvases
                .iter()
                .map(|c| (c.id, c.active_scene))
                .collect();
            if let Some(before) = &self.programs {
                for (canvas, scene) in &programs {
                    if before.get(canvas) != Some(scene)
                        && let Some(scene) = scene
                    {
                        for m in &self.automation.macros {
                            if m.triggers.iter().any(
                                |t| matches!(t, Trigger::SceneActivated { scene: s } if s == scene),
                            ) {
                                fired.push(m.id);
                            }
                        }
                    }
                }
            }
            self.programs = Some(programs);
        }

        let outputs: HashMap<OutputKind, bool> = OutputKind::ALL
            .iter()
            .map(|k| (*k, host.output_status(output_of(*k)).active))
            .collect();
        if let Some(before) = &self.outputs {
            for (kind, active) in &outputs {
                if before.get(kind) != Some(active) {
                    for m in &self.automation.macros {
                        if m.triggers.iter().any(|t| {
                            matches!(t, Trigger::Output { output, started } if output == kind && started == active)
                        }) {
                            fired.push(m.id);
                        }
                    }
                }
            }
        }
        self.outputs = Some(outputs);

        for id in fired {
            self.start(id, now, false);
        }
    }

    /// The running output (stream first, then recording) that macro `id` would stop.
    fn stops_running(&self, host: &dyn Host, id: MacroId) -> Option<Output> {
        let m = self.automation.find(id)?;
        [Output::Stream, Output::Record]
            .into_iter()
            .find(|o| host.output_status(*o).active && steps_stop(&m.steps, *o))
    }

    /// Starts a macro unless it's disabled (for triggers), already running or looping.
    fn start(&mut self, id: MacroId, now: Instant, manual: bool) {
        let Some(m) = self.automation.find(id) else {
            return;
        };
        if (!m.enabled && !manual) || self.is_running(id) {
            return;
        }
        let starts = self.starts.entry(id).or_default();
        while starts
            .front()
            .is_some_and(|t| now.duration_since(*t) > Duration::from_secs(1))
        {
            starts.pop_front();
        }
        if starts.len() >= MAX_STARTS_PER_SECOND {
            tracing::warn!(name = %m.name, "macro triggered too often; skipped");
            return;
        }
        starts.push_back(now);
        tracing::info!(name = %m.name, "macro started");
        if m.steps.iter().any(Step::has_unknown) {
            self.errors.insert(
                id,
                "it has a step from a newer version of Clutch, so it doesn't run here".into(),
            );
            return;
        }
        self.errors.remove(&id);
        self.running.push(Run {
            id,
            next: vec![0],
            branches: Vec::new(),
            wake: now,
        });
    }

    /// Runs steps of every running macro that's due, up to its next wait.
    fn advance(&mut self, host: &mut dyn Host, now: Instant) {
        let mut i = 0;
        while i < self.running.len() {
            if self.running[i].wake > now {
                i += 1;
                continue;
            }
            let Some(m) = self.automation.find(self.running[i].id).cloned() else {
                self.running.remove(i);
                continue;
            };
            let mut waiting = false;
            loop {
                let run = &mut self.running[i];
                let Some(list) = list_at(&m.steps, &run.next, &run.branches) else {
                    break;
                };
                let level = run.next.len() - 1;
                let Some(step) = list.get(run.next[level]) else {
                    if level == 0 {
                        break;
                    }
                    // The end of a branch: back to the steps after its If.
                    run.next.pop();
                    run.branches.pop();
                    continue;
                };
                run.next[level] += 1;
                match step {
                    Step::If { when, .. } => {
                        let holds = check(host, when).unwrap_or_else(|e| {
                            tracing::warn!(name = %m.name, error = %e, "macro condition failed");
                            self.errors.insert(m.id, e);
                            false
                        });
                        let run = &mut self.running[i];
                        run.next.push(0);
                        run.branches.push(holds);
                    }
                    Step::Wait { ms: 0 } => {}
                    Step::Wait { ms } => {
                        self.running[i].wake = now + Duration::from_millis(*ms as u64);
                        waiting = true;
                        break;
                    }
                    _ => {
                        if let Err(e) = execute(host, step) {
                            tracing::warn!(name = %m.name, error = %e, "macro step failed");
                            self.errors.insert(m.id, e);
                        }
                    }
                }
            }
            if waiting {
                i += 1;
            } else {
                self.running.remove(i);
            }
        }
    }
}

/// Runs one (non-wait) step.
pub fn execute(host: &mut dyn Host, step: &Step) -> Result<(), String> {
    let engine_cmd = |host: &dyn Host, command: Command| -> Result<(), String> {
        let engine = host.engine().ok_or("no scene collection is open")?;
        engine
            .execute(command)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    match step {
        Step::SwitchScene { scene, cut } => {
            let engine = host.engine().ok_or("no scene collection is open")?;
            let canvas = engine
                .snapshot()
                .scene(*scene)
                .map(|s| s.canvas)
                .ok_or("the scene no longer exists")?;
            engine
                .transition_to(canvas, *scene, cut.then_some(Transition::CUT))
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        Step::SourceVisible { source, mode } => {
            let p = host
                .engine()
                .ok_or("no scene collection is open")?
                .snapshot();
            if p.source(*source).is_none() {
                return Err("the source no longer exists".into());
            }
            let mut commands = Vec::new();
            for canvas in &p.canvases {
                let Some(scene) = canvas.active_scene.and_then(|s| p.scene(s)) else {
                    continue;
                };
                scene.walk(&mut |item| {
                    if item.source_id() == Some(*source) {
                        commands.push(Command::UpdateItem {
                            scene: scene.id,
                            item: item.id,
                            patch: estream_engine::ItemPatch {
                                visible: Some(mode.apply(item.visible)),
                                ..Default::default()
                            },
                        });
                    }
                });
            }
            if commands.is_empty() {
                return Err("the source isn't in the program scene".into());
            }
            engine_cmd(host, Command::Batch { commands })
        }
        Step::SourceMute { source, mode } => {
            let p = host
                .engine()
                .ok_or("no scene collection is open")?
                .snapshot();
            let s = p.source(*source).ok_or("the source no longer exists")?;
            let mut audio = s.audio.clone();
            audio.muted = mode.apply(audio.muted);
            engine_cmd(
                host,
                Command::UpdateSourceAudio {
                    source: s.id,
                    audio,
                },
            )
        }
        Step::Output { output, mode } => {
            let o = output_of(*output);
            let current = host.output_status(o).active;
            let want = mode.apply(current);
            if want != current {
                host.set_output_active(o, want)?;
            }
            Ok(())
        }
        Step::SaveReplay => host.save_replay(),
        Step::SaveClip { before, after } => host.save_clip(
            Duration::from_secs(*before as u64),
            Duration::from_secs(*after as u64),
        ),
        Step::StudioTransition => {
            if !host.studio_mode() {
                return Err("studio mode is off".into());
            }
            host.trigger_studio_transition()
        }
        Step::Action { id } => {
            if host.run_action(id) {
                Ok(())
            } else {
                Err(format!("there's no action “{id}”"))
            }
        }
        Step::PlayPad { pad } => host.play_pad(&pad.to_string()),
        Step::StopSounds => {
            host.stop_pads();
            Ok(())
        }
        Step::Wait { .. } => Ok(()),
        Step::SetVariable { key, value } => {
            let p = host
                .engine()
                .ok_or("no scene collection is open")?
                .snapshot();
            let command =
                Command::set_variable(&p, key, &serde_json::Value::String(value.clone()))?;
            engine_cmd(host, command)
        }
        Step::StartCountdown { key, spec } => host.start_countdown(key.trim(), spec),
        Step::StopCountdown { key } => {
            let p = host
                .engine()
                .ok_or("no scene collection is open")?
                .snapshot();
            let is_countdown = estream_project::variables::named(&p.variables, key.trim())
                .is_some_and(|v| v.kind() == estream_project::VarKind::Countdown);
            if !is_countdown {
                return Err(format!("there's no countdown “{}”", key.trim()));
            }
            engine_cmd(
                host,
                Command::set_variable(&p, key, &serde_json::Value::Null)?,
            )
        }
        Step::CycleVariable { key, back } => {
            let p = host
                .engine()
                .ok_or("no scene collection is open")?
                .snapshot();
            let key = key.trim();
            let var = estream_project::variables::named(&p.variables, key)
                .ok_or_else(|| format!("there's no variable “{key}”"))?;
            let value = var.cycled(*back)?;
            engine_cmd(
                host,
                Command::SetVariables {
                    set: vec![(var.id, value)],
                },
            )
        }
        Step::ReloadSource { source } => host.reload_source(*source),
        // The runner enters Ifs itself; run alone, an If only checks its condition.
        Step::If { when, .. } => check(host, when).map(|_| ()),
        Step::Unknown(_) => Err("this step is from a newer version of Clutch".into()),
    }
}

/// Whether an If step's condition holds now. A condition that can't be checked (a missing
/// variable, a test that doesn't fit its type) is an error that says why.
pub fn check(host: &dyn Host, when: &Condition) -> Result<bool, String> {
    match when {
        Condition::Variable { key, test, value } => {
            let key = key.trim();
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as i64);
            let p = host
                .engine()
                .ok_or("no scene collection is open")?
                .snapshot();
            if let Some(v) = estream_project::variables::named(&p.variables, key) {
                return test.check(key, &v.value, value, now_ms);
            }
            match host.built_in_variable(key) {
                Some(text) => {
                    test.check(key, &estream_project::VarValue::Text(text), value, now_ms)
                }
                None => Err(format!("there's no variable “{key}”")),
            }
        }
        Condition::SceneOnProgram { scene } => {
            let p = host
                .engine()
                .ok_or("no scene collection is open")?
                .snapshot();
            let s = p.scene(*scene).ok_or("the scene no longer exists")?;
            Ok(p.canvases
                .iter()
                .any(|c| c.id == s.canvas && c.active_scene == Some(*scene)))
        }
        Condition::OutputRunning { output } => Ok(host.output_status(output_of(*output)).active),
    }
}

/// A condition in words: `“game” is Apex`, `“Live” is on program`, `the stream is running`.
pub fn condition_summary(when: &Condition, project: &Project) -> String {
    match when {
        Condition::Variable { key, test, value } if test.takes_value() => {
            format!("“{}” {} {}", key.trim(), test.label(), value.trim())
        }
        Condition::Variable { key, test, .. } => format!("“{}” {}", key.trim(), test.label()),
        Condition::SceneOnProgram { scene } => format!(
            "“{}” is on program",
            project.scene(*scene).map_or("?", |s| s.name.as_str())
        ),
        Condition::OutputRunning { output } => {
            format!("the {} is running", output.label().to_lowercase())
        }
    }
}

/// A one-line description of a macro's triggers (for lists).
/// Whether trigger `t` waits for this stream event: the kind, the platform when it names one,
/// and at least its minimum amount when it has one (an event without an amount doesn't reach a
/// minimum).
pub fn stream_event_matches(
    t: &Trigger,
    kind: StreamEventKind,
    platform: &str,
    amount: Option<f64>,
) -> bool {
    let Trigger::StreamEvent {
        kind: k,
        platform: p,
        min_amount,
    } = t
    else {
        return false;
    };
    *k == kind
        && p.as_ref().is_none_or(|p| p.eq_ignore_ascii_case(platform))
        && min_amount.is_none_or(|min| amount.is_some_and(|a| a >= min))
}

/// A platform key ("youtube", "twitch", "kick") as people write it.
fn platform_label(key: &str) -> &str {
    match key {
        "youtube" => "YouTube",
        "twitch" => "Twitch",
        "kick" => "Kick",
        "rumble" => "Rumble",
        other => other,
    }
}

pub fn trigger_summary(m: &Macro, project: &Project) -> String {
    let parts: Vec<String> = m
        .triggers
        .iter()
        .map(|t| match t {
            Trigger::Hotkey { chord } if chord.is_empty() => "Hotkey (not set)".into(),
            Trigger::Hotkey { chord } => chord.to_string(),
            Trigger::WindowFocus { pattern } => format!("When “{pattern}” is focused"),
            Trigger::Interval { seconds } if seconds % 60 == 0 => {
                format!("Every {} min", seconds / 60)
            }
            Trigger::Interval { seconds } => format!("Every {seconds} s"),
            Trigger::SceneActivated { scene } => format!(
                "When “{}” goes live",
                project.scene(*scene).map_or("?", |s| s.name.as_str())
            ),
            Trigger::Output { output, started } => format!(
                "When {} {}",
                output.label().to_lowercase(),
                if *started { "starts" } else { "stops" }
            ),
            Trigger::GameEvent { game, event } => match game {
                Some(g) => format!("On {} in {g}", event.label().to_lowercase()),
                None => format!("On {}", event.label().to_lowercase()),
            },
            Trigger::CountdownFinished { key } => format!("When countdown “{key}” ends"),
            Trigger::VariableChanged { key } => format!("When “{key}” changes"),
            Trigger::StreamEvent {
                kind,
                platform,
                min_amount,
            } => {
                let mut s = format!("On {}", kind.label().to_lowercase());
                if let Some(n) = min_amount {
                    s.push_str(&format!(" of {n} or more"));
                }
                if let Some(p) = platform {
                    s.push_str(&format!(" on {}", platform_label(p)));
                }
                s
            }
        })
        .collect();
    if parts.is_empty() {
        "Run manually".into()
    } else {
        parts.join(" · ")
    }
}

/// Whether any of `steps` (into If branches) can stop `output`: an Output step that turns it off
/// or toggles it, or the palette action that toggles it.
fn steps_stop(steps: &[Step], output: Output) -> bool {
    let action = match output {
        Output::Stream => "stream.toggle",
        Output::Record => "record.toggle",
        _ => return false,
    };
    steps.iter().any(|s| match s {
        Step::Output { output: o, mode } => {
            output_of(*o) == output && *mode != estream_project::automation::Toggle::On
        }
        Step::Action { id } => id == action,
        Step::If {
            then, otherwise, ..
        } => steps_stop(then, output) || steps_stop(otherwise, output),
        _ => false,
    })
}
