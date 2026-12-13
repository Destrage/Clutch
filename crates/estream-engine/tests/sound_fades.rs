#![allow(clippy::unwrap_used, clippy::expect_used)]
//! "Fade the sound": which sources fade on a scene change, when, and from what level.

use estream_core::{CanvasId, Rational, SceneId, SourceId, Timestamp};
use estream_engine::graph::{RenderGraph, SoundRun, ViewState};
use estream_project::{
    Canvas, Project, Scene, SceneItem, SoundFade, SourceDef, Transition, TransitionKind,
};

const MS: u64 = 1_000_000;
const START: Timestamp = Timestamp(10_000 * MS);

struct Setup {
    project: Project,
    canvas: CanvasId,
    a: SceneId,
    b: SceneId,
    /// Only in A.
    intro: SourceId,
    /// Only in B.
    live: SourceId,
    /// In both.
    shared: SourceId,
    /// Global (microphone).
    mic: SourceId,
}

/// Scene A (intro music, shared music) on program and scene B (live music, shared music),
/// plus a global microphone.
fn setup() -> Setup {
    let mut p = Project::new_default(64, 36, Rational::fps(30));
    p.sources.clear();
    let canvas = p.canvases[0].id;
    let music = |name: &str| SourceDef::new(name, "media", serde_json::json!({ "file": name }));
    let (intro, live, shared) = (music("intro"), music("live"), music("shared"));
    let mut mic = SourceDef::new("Mic", "audio_input", serde_json::json!({}));
    mic.audio.global = true;
    let a = p.scenes[0].id;
    p.scenes[0].items = vec![SceneItem::source(intro.id), SceneItem::source(shared.id)];
    let mut b = Scene::new("B", canvas);
    b.items = vec![SceneItem::source(live.id), SceneItem::source(shared.id)];
    let b_id = b.id;
    p.scenes.push(b);
    let s = Setup {
        project: Project::new_default(64, 36, Rational::fps(30)),
        canvas,
        a,
        b: b_id,
        intro: intro.id,
        live: live.id,
        shared: shared.id,
        mic: mic.id,
    };
    p.sources = vec![intro, live, shared, mic];
    Setup { project: p, ..s }
}

fn fade(kind: TransitionKind, duration_ms: u32, length_ms: Option<u32>) -> Transition {
    Transition {
        kind,
        duration_ms,
        moves: None,
        sound: Some(SoundFade { length_ms }),
    }
}

impl Setup {
    /// Switches the program to B with `t` at START and builds the graph at `now`.
    fn switch(&mut self, t: &Transition, now: Timestamp) -> (SoundRun, RenderGraph) {
        let run = SoundRun::new(
            &self.project,
            self.canvas,
            Some(self.a),
            Some(self.b),
            t,
            START,
            None,
        )
        .expect("sound fades");
        self.project.canvas_mut(self.canvas).unwrap().active_scene = Some(self.b);
        let mut view = ViewState::default();
        view.sound.insert(self.canvas, run.clone());
        (run, RenderGraph::build_with(&self.project, 1, &view, now))
    }
}

fn at(ms: u64) -> Timestamp {
    Timestamp(START.0 + ms * MS)
}

#[test]
fn only_what_changes_fades_and_the_old_music_stays_until_silent() {
    let mut s = setup();
    let (run, graph) = s.switch(&fade(TransitionKind::Fade, 1000, None), at(500));
    let half = run.level(s.intro, at(500)).unwrap();
    assert!(
        (half - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3,
        "about -3 dB: {half}"
    );
    assert!(
        run.level(s.intro, at(1000)).unwrap() < 1e-6,
        "silent at 1 s"
    );
    assert!((run.level(s.live, at(500)).unwrap() - half).abs() < 1e-3);
    assert_eq!(run.level(s.shared, at(500)), None, "in both scenes: no dip");
    assert_eq!(run.level(s.mic, at(500)), None, "global sources never fade");
    assert_eq!(run.end(), at(1000));

    // Half-way, the old scene's music is still mixed (on this canvas only) with its fade.
    let node = |id| graph.audio.nodes.iter().find(|n| n.source == id);
    let intro = node(s.intro).expect("still heard while it fades");
    assert_eq!(intro.canvases, vec![s.canvas]);
    assert_eq!(intro.fades.len(), 1);
    assert_eq!(intro.fades[0].to, 0.0);
    assert!(node(s.shared).unwrap().fades.is_empty());
    assert!(node(s.mic).unwrap().fades.is_empty());

    // Once the fade is over, it's gone from the mix.
    let mut view = ViewState::default();
    view.sound.insert(s.canvas, run);
    let after = RenderGraph::build_with(&s.project, 2, &view, at(1000));
    assert!(after.audio.nodes.iter().all(|n| n.source != s.intro));
    assert!(after.audio.nodes.iter().all(|n| n.fades.is_empty()));
}

#[test]
fn option_off_changes_nothing() {
    let s = setup();
    let t = Transition::default();
    assert_eq!(t.sound, None);
    let run = SoundRun::new(&s.project, s.canvas, Some(s.a), Some(s.b), &t, START, None);
    assert_eq!(run, None);
}

#[test]
fn a_cut_fades_the_old_sound_over_500_ms_and_starts_the_new_at_once() {
    let mut s = setup();
    let cut = Transition {
        sound: Some(SoundFade::default()),
        ..Transition::CUT
    };
    let (run, graph) = s.switch(&cut, at(250));
    assert!(run.level(s.intro, at(250)).unwrap() > 0.5);
    assert!(run.level(s.intro, at(500)).unwrap() < 1e-6);
    assert_eq!(run.level(s.live, at(0)), None, "new sound starts at once");
    assert!(
        graph.audio.nodes.iter().any(|n| n.source == s.intro),
        "heard, not seen"
    );
    assert!(graph.canvases[0].transition.is_none(), "the picture cuts");
}

#[test]
fn a_stinger_fades_out_before_its_point_and_in_after_it() {
    let mut s = setup();
    let stinger = fade(
        TransitionKind::Stinger {
            file: "s.webm".into(),
            point_ms: 440,
        },
        1200,
        None,
    );
    let (run, _) = s.switch(&stinger, at(0));
    assert!(
        run.level(s.intro, at(440)).unwrap() < 1e-6,
        "silent by the point"
    );
    assert_eq!(
        run.level(s.live, at(440)).unwrap(),
        0.0,
        "rises only after it"
    );
    assert!(run.level(s.live, at(800)).unwrap() > 0.1);
    assert!((run.level(s.live, at(1200)).unwrap() - 1.0).abs() < 1e-6);
}

#[test]
fn a_second_change_mid_fade_carries_on_from_each_level() {
    let s = setup();
    let t = fade(TransitionKind::Fade, 1000, None);
    let first = SoundRun::new(&s.project, s.canvas, Some(s.a), Some(s.b), &t, START, None).unwrap();
    // Half-way, the program goes back to A.
    let back_at = at(500);
    let (intro_then, live_then) = (
        first.level(s.intro, back_at).unwrap(),
        first.level(s.live, back_at).unwrap(),
    );
    let second = SoundRun::new(
        &s.project,
        s.canvas,
        Some(s.b),
        Some(s.a),
        &t,
        back_at,
        Some(&first),
    )
    .unwrap();
    // No jump: each starts where it was, and heads the other way.
    assert!((second.level(s.intro, back_at).unwrap() - intro_then).abs() < 1e-4);
    assert!((second.level(s.live, back_at).unwrap() - live_then).abs() < 1e-4);
    let end = Timestamp(back_at.0 + 1000 * MS);
    assert!((second.level(s.intro, end).unwrap() - 1.0).abs() < 1e-6);
    assert!(second.level(s.live, end).unwrap() < 1e-6);
    assert_eq!(second.level(s.shared, back_at), None);
}

#[test]
fn a_source_on_two_canvases_fades_only_where_the_scene_changed() {
    let mut s = setup();
    let mut other = Canvas::new("Vertical", 36, 64, Rational::fps(30));
    let mut v = Scene::new("V", other.id);
    v.items = vec![SceneItem::source(s.intro)];
    other.active_scene = Some(v.id);
    let other_id = other.id;
    s.project.canvases.push(other);
    s.project.scenes.push(v);
    let (_, graph) = s.switch(&fade(TransitionKind::Fade, 1000, None), at(500));
    let intro = graph
        .audio
        .nodes
        .iter()
        .find(|n| n.source == s.intro)
        .unwrap();
    assert!(intro.canvases.contains(&s.canvas) && intro.canvases.contains(&other_id));
    assert!(intro.fades.iter().all(|f| f.canvas == s.canvas));
}

#[test]
fn a_muted_source_fades_without_changing_its_settings() {
    let mut s = setup();
    let intro = s.intro;
    let def = s
        .project
        .sources
        .iter_mut()
        .find(|d| d.id == intro)
        .unwrap();
    def.audio.muted = true;
    def.audio.volume_db = -9.0;
    let (_, graph) = s.switch(&fade(TransitionKind::Fade, 1000, None), at(500));
    let node = graph
        .audio
        .nodes
        .iter()
        .find(|n| n.source == intro)
        .unwrap();
    assert!(
        node.config.muted,
        "still muted (the mixer keeps it silent under the fade)"
    );
    assert_eq!(node.config.volume_db, -9.0);
    let saved = s.project.sources.iter().find(|d| d.id == intro).unwrap();
    assert!(saved.audio.muted && saved.audio.volume_db == -9.0);
}
