//! Recording a source to a file of its own: starting and stopping it from the source list and the
//! inspector, the question when the graphics card may not keep up, and what the studio shows.

use super::*;
use crate::confirm::Origin;
use crate::encode_load::SourceLoad;
use estream_media::{MAX_SOURCE_RECORDINGS, SourceRecording};

/// Sources recorded on their own, besides those that started with a recording.
#[derive(Default)]
pub(super) struct SourceRecs {
    alone: Vec<SourceRecording>,
    /// Files being finished in the background.
    finishing: Vec<Finishing>,
    /// The first of the two steps to stop one.
    arm: crate::confirm::StopArm,
    armed: Option<SourceId>,
    /// Waiting for the answer to "may not keep up".
    asked: Option<Asked>,
}

struct Finishing {
    name: String,
    path: PathBuf,
    /// When the recording started that ended with this source.
    last_of: Option<Instant>,
    done: std::sync::mpsc::Receiver<Result<PathBuf, estream_media::MediaError>>,
}

#[derive(Clone, Copy, Debug)]
struct Asked {
    source: SourceId,
    /// Turn on "Record with every recording" rather than start now.
    with_every: bool,
    /// The smaller settings that fit.
    smaller: Option<(estream_media::SourceSize, bool)>,
}

/// What the source list and the inspector show about recording a source.
#[derive(Clone, Copy, Default)]
pub(super) struct SourceMarks {
    pub recordable: bool,
    pub recording: bool,
    pub armed: bool,
}

impl App {
    /// Whether anything is being recorded, a canvas or a source.
    pub(super) fn recording_any(&self) -> bool {
        self.recording.is_some() || !self.source_recs.alone.is_empty()
    }

    /// Every source being recorded to a file of its own.
    pub(super) fn recorded_sources(&self) -> impl Iterator<Item = &SourceRecording> {
        let along = self.recording.iter().flat_map(|r| &r.sources);
        along.chain(&self.source_recs.alone)
    }

    pub(super) fn records_source(&self, source: SourceId) -> bool {
        self.recorded_sources().any(|r| r.source == source)
    }

    /// Whether a source recording is still writing or finishing `path`.
    pub(super) fn source_file_open(&self, path: &std::path::Path) -> bool {
        self.recorded_sources().any(|r| r.path == path)
            || self
                .source_recs
                .finishing
                .iter()
                .any(|f| f.path == path || f.path.with_extension("mp4") == path)
    }

    pub(super) fn source_marks(&self, source: &estream_project::SourceDef) -> SourceMarks {
        let kind = self.engine.as_ref().map(|e| e.registry());
        let kind = kind.and_then(|r| r.get(&source.kind));
        SourceMarks {
            recordable: kind.is_some_and(|t| t.has_video() && t.is_available()),
            recording: self.records_source(source.id),
            armed: self.source_recs.armed == Some(source.id),
        }
    }

    /// The marked sources a recording takes along now, and why others stay out.
    pub(super) fn sources_to_take_along(&self) -> (Vec<SourceId>, Vec<(String, String)>) {
        let Some(engine) = &self.engine else {
            return Default::default();
        };
        let snapshot = engine.snapshot();
        let marked = snapshot
            .sources
            .iter()
            .filter(|s| s.record && self.source_marks(s).recordable && !self.records_source(s.id));
        let mut free = MAX_SOURCE_RECORDINGS.saturating_sub(self.source_recs.alone.len());
        let (mut along, mut out) = (Vec::new(), Vec::new());
        for s in marked {
            if free > 0 {
                free -= 1;
                along.push(s.id);
            } else {
                let why = format!("at most {MAX_SOURCE_RECORDINGS} sources are recorded at once");
                out.push((s.name.clone(), why));
            }
        }
        (along, out)
    }

    /// Why the Record button has nothing to record while it records only sources.
    pub(super) fn no_source_to_record(&self) -> String {
        let snapshot = self.engine.as_ref().map(|e| e.snapshot());
        let marked = snapshot.is_some_and(|s| {
            let mut marked = s.sources.iter().filter(|s| s.record);
            marked.any(|s| self.records_source(s.id))
        });
        if marked {
            "The sources to record are being recorded already".into()
        } else {
            "Nothing to record: Record takes only sources, and none has “Record with every \
             recording” on. Right-click a source to turn it on, or pick the canvas in Settings → \
             Recording"
                .into()
        }
    }

    /// The source of a row in the source list (`id` of its item), or of the selected item.
    fn source_of_item(&self, id: &str) -> Option<SourceId> {
        let (snapshot, _, scene) = self.canvas_and_scene()?;
        let item = match id {
            "" => self.selection?,
            id => ItemId(parse_id(id)?),
        };
        snapshot.scene(scene?)?.find_item(item)?.source_id()
    }

    /// Turns the camera of a row in the source list, or of the selected item, off or on.
    pub fn camera_switch(&mut self, item: &str) {
        let Some(source) = self.source_of_item(item) else {
            return;
        };
        let snapshot = self.engine.as_ref().map(|e| e.snapshot());
        if let Some(command) = snapshot.and_then(|s| crate::camera::switch(&s, source)) {
            self.exec(command);
        }
    }

    /// Record this source, or stop it (which takes two steps).
    pub fn source_record(&mut self, item: &str) {
        let Some(source) = self.source_of_item(item) else {
            return;
        };
        if !self.records_source(source) {
            self.ask_or_record(source, false);
            return;
        }
        if self.source_recs.armed != Some(source) {
            self.source_recs.arm.clear();
        }
        if self.source_recs.arm.press(Origin::Button, Instant::now()) {
            self.source_recs.armed = None;
            self.stop_source(source, None);
        } else {
            self.source_recs.armed = Some(source);
        }
        self.refresh();
    }

    /// "Record with every recording", on or off.
    pub fn source_record_always(&mut self, item: &str) {
        let Some(source) = self.source_of_item(item) else {
            return;
        };
        let snapshot = self.engine.as_ref().map(|e| e.snapshot());
        let Some(on) = snapshot.and_then(|s| s.source(source).map(|s| s.record)) else {
            return;
        };
        if on {
            self.exec(Command::SetSourceRecord {
                source,
                record: false,
            });
        } else {
            self.ask_or_record(source, true);
        }
    }

    /// Does it, or asks first when the graphics card may not keep up with one more video.
    fn ask_or_record(&mut self, source: SourceId, with_every: bool) {
        let Some(w) = self.window() else { return };
        let mut context = self.encode_context();
        let mut settings = self.settings.clone();
        if with_every {
            // Together with everything a recording starts.
            context.also.recording = true;
            context.sources.extend(self.marked_source_loads());
        } else if self.stream.is_none() {
            // Only what runs now.
            settings
                .destinations
                .iter_mut()
                .for_each(|d| d.enabled = false);
        }
        let advice = self
            .source_load(source)
            .and_then(|load| context.with_source(&settings, load));
        let Some(advice) = advice else {
            self.do_record(source, with_every);
            return;
        };
        w.set_source_load_text(advice.text.into());
        w.set_source_load_fix(advice.fix.into());
        w.set_source_load_go(
            if with_every {
                "Turn on anyway"
            } else {
                "Record anyway"
            }
            .into(),
        );
        w.set_source_load_open(true);
        self.source_recs.asked = Some(Asked {
            source,
            with_every,
            smaller: advice.smaller,
        });
    }

    /// The answer: 0 don't, 1 as it is, 2 with the smaller settings.
    pub fn source_load_answer(&mut self, answer: i32) {
        if let Some(w) = self.window() {
            w.set_source_load_open(false);
        }
        let Some(asked) = self.source_recs.asked.take().filter(|_| answer > 0) else {
            return;
        };
        if let Some((size, half)) = asked.smaller.filter(|_| answer == 2) {
            self.settings.recording.source_size = size;
            self.settings.recording.source_half_fps = half;
            self.settings.save(&self.paths.settings());
            self.refresh_settings_form();
        }
        self.do_record(asked.source, asked.with_every);
    }

    fn do_record(&mut self, source: SourceId, with_every: bool) {
        if with_every {
            self.exec(Command::SetSourceRecord {
                source,
                record: true,
            });
            return;
        }
        let Some(engine) = &self.engine else { return };
        if self.recorded_sources().count() >= MAX_SOURCE_RECORDINGS {
            self.toast(
                format!("At most {MAX_SOURCE_RECORDINGS} sources can be recorded at once"),
                true,
            );
            return;
        }
        self.settings.recording.setup = self.collection_name();
        match SourceRecording::start(engine, source, &self.settings.recording) {
            Ok(rec) => {
                self.toast(format!("Recording “{}”", rec.name), false);
                self.source_recs.alone.push(rec);
            }
            Err(e) => self.toast(format!("Couldn't record this source: {}", plain(&e)), true),
        }
        self.update_outputs();
        self.refresh();
    }

    /// Ends one source's file; it is finished in the background. `why`: it ended by itself.
    fn stop_source(&mut self, source: SourceId, why: Option<String>) {
        let take = |list: &mut Vec<SourceRecording>| {
            let i = list.iter().position(|r| r.source == source)?;
            Some(list.remove(i))
        };
        let along = self.recording.as_mut().and_then(|r| take(&mut r.sources));
        let rec = along.or_else(|| take(&mut self.source_recs.alone));
        let (Some(engine), Some(rec)) = (&self.engine, rec) else {
            return;
        };
        let (name, path) = (rec.name.clone(), rec.path.clone());
        // Without a canvas, the recording ends with its last source.
        let mut last_of = None;
        if self.recording.as_ref().is_some_and(|r| r.file_count() == 0) {
            self.recording = None;
            self.record_arm.clear();
            last_of = self.markers.take().map(|(_, started, _)| started);
        }
        if self.source_recs.armed == Some(source) {
            self.source_recs.armed = None;
        }
        self.source_recs.finishing.push(Finishing {
            name: name.clone(),
            path,
            last_of,
            done: rec.stop_in_background(engine),
        });
        if let Some(why) = why {
            self.toast(format!("“{name}” is no longer recorded: {why}"), true);
        }
    }

    /// Ends the files of deleted and failed sources, reports finished ones and shows the time.
    pub(super) fn tick_source_recs(&mut self, w: &AppWindow) {
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let mut ended = Vec::new();
        for rec in self.recorded_sources() {
            rec.poll(engine);
            let error = rec.stats().error.lock().ok().and_then(|e| e.clone());
            if snapshot.source(rec.source).is_none() {
                ended.push((rec.source, "it was deleted".to_owned()));
            } else if let Some(error) = error {
                ended.push((rec.source, error));
            }
        }
        let mut changed = !ended.is_empty();
        for (source, why) in ended {
            self.stop_source(source, Some(why));
        }

        let mut done = Vec::new();
        self.source_recs.finishing.retain(|f| {
            let result = match f.done.try_recv() {
                Ok(result) => result.map_err(|e| e.to_string()),
                Err(std::sync::mpsc::TryRecvError::Empty) => return true,
                Err(_) => Err("it ended unexpectedly".into()),
            };
            done.push((f.name.clone(), f.last_of, result));
            false
        });
        for (name, last_of, result) in done {
            match result {
                Ok(path) => {
                    if let Some(started) = last_of {
                        self.last_recording = Some(path.clone());
                        self.finished_recordings
                            .push((path.clone(), started, Instant::now()));
                        if self.finished_recordings.len() > 8 {
                            self.finished_recordings.remove(0);
                        }
                    }
                    self.toast(format!("Saved {}", path.display()), false);
                    self.last_output = Some(path);
                    self.refresh_recordings();
                }
                Err(e) => self.toast(format!("Recording “{name}” failed: {e}"), true),
            }
        }

        let now = Instant::now();
        self.source_recs.arm.expire(now);
        if self.source_recs.armed.is_some() && !self.source_recs.arm.button_armed(now) {
            self.source_recs.armed = None;
            changed = true;
        }
        let selected = self.source_of_item("");
        let time = self
            .recorded_sources()
            .find(|r| Some(r.source) == selected)
            .map_or_else(String::new, |r| clock_time(r.elapsed()));
        if w.get_source_record_time() != time.as_str() {
            w.set_source_record_time(time.into());
        }
        if changed {
            self.refresh();
        }
    }

    /// The status bar while only sources are recorded ("" when none is).
    pub(super) fn source_recs_status(&self) -> String {
        use std::sync::atomic::Ordering::Relaxed;
        let recs = &self.source_recs.alone;
        let Some(first) = recs.first() else {
            return String::new();
        };
        let bytes: u64 = recs.iter().map(|r| r.stats().bytes.load(Relaxed)).sum();
        let dropped: u64 = recs.iter().map(|r| r.stats().dropped.load(Relaxed)).sum();
        let what = match recs.len() {
            1 => format!("“{}” {}", first.name, clock_time(first.elapsed())),
            n => format!("{n} sources"),
        };
        format!(
            "● REC {what} · {:.1} MB · {dropped} dropped",
            bytes as f64 / 1e6
        )
    }

    /// Finishes every source's file before the engine goes away.
    pub(super) fn shutdown_source_recs(&mut self) {
        if let Some(engine) = &self.engine {
            for rec in std::mem::take(&mut self.source_recs.alone) {
                self.source_recs.finishing.push(Finishing {
                    name: rec.name.clone(),
                    path: rec.path.clone(),
                    last_of: None,
                    done: rec.stop_in_background(engine),
                });
            }
        }
        for f in std::mem::take(&mut self.source_recs.finishing) {
            if let Ok(Err(e)) = f.done.recv() {
                tracing::error!(source = %f.name, error = %e, "source recording failed");
            }
        }
    }

    /// What encoding a source to its own file would take (`None` without a picture).
    fn source_load(&self, source: SourceId) -> Option<SourceLoad> {
        let engine = self.engine.as_ref()?;
        let snapshot = engine.snapshot();
        let info = engine.source_infos().get(&source).cloned()?;
        let size = info.drawn?;
        let canvas = self.settings.recording.canvas;
        let canvas = canvas.and_then(|id| snapshot.canvas(id));
        let fps = canvas.or(snapshot.canvases.first())?.fps.as_f64();
        Some(SourceLoad {
            source,
            name: snapshot.source(source)?.name.clone(),
            width: size.width.round() as u32,
            height: size.height.round() as u32,
            fps,
            slow: info.frame_rate.is_some_and(|r| r <= fps * 0.5 + 0.5),
        })
    }

    /// The sources encoded now, for the load on the graphics card.
    pub(super) fn source_loads(&self) -> Vec<SourceLoad> {
        self.recorded_sources()
            .filter_map(|r| self.source_load(r.source))
            .collect()
    }

    /// The marked sources that a recording started now would add.
    pub(super) fn marked_source_loads(&self) -> Vec<SourceLoad> {
        let (along, _) = self.sources_to_take_along();
        along
            .into_iter()
            .filter_map(|id| self.source_load(id))
            .collect()
    }
}

/// `0:42`, `1:02:03`.
fn clock_time(t: Duration) -> String {
    let s = t.as_secs();
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

/// The reason without the "engine error" in front of it.
pub(super) fn plain(e: &estream_media::MediaError) -> String {
    match e {
        estream_media::MediaError::Engine(why) => why.clone(),
        e => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_like_a_clock() {
        assert_eq!(clock_time(Duration::from_secs(42)), "0:42");
        assert_eq!(clock_time(Duration::from_secs(3723)), "1:02:03");
    }
}
