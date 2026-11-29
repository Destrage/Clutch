//! The soundboard at run time: pad sounds decoded ahead (on a helper thread), what is playing,
//! and the two places a pad's sound goes: the Soundboard mixer source (the stream) and the
//! monitoring device (the streamer). Visuals are sent by the app to the effects layers.

use estream_core::PadId;
use estream_media::audio_file::RATE;
use estream_media::soundboard::{self as audio, PadCommand};
use estream_media::sounds::SoundPlayer;
use estream_project::{Again, Hear, Pad, Soundboard};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// A picture stays this long when its pad sets no time; a video this long before its length
/// is known (the page itself shows it to its end).
const PICTURE_SECONDS: f32 = 3.0;
/// Commands for a Soundboard source that is still starting are retried this long.
const RETRY_FOR: Duration = Duration::from_millis(1500);

enum Sound {
    Loading,
    Ready(Arc<Vec<f32>>),
    Failed,
}

/// What pressing a pad does now.
#[derive(Debug, PartialEq, Eq)]
pub enum Press {
    /// It is playing and set to stop when pressed again.
    Stop,
    /// Play it, after stopping what of it still plays (`restart`).
    Play { restart: bool },
}

/// A pad video the browser can't play, being made into a WebM it can.
enum Video {
    Converting,
    Ready(PathBuf),
    Failed,
}

/// Where a pad's visual stands for the effects page.
#[derive(Debug, PartialEq, Eq)]
pub enum VisualFile {
    Ready(PathBuf),
    Preparing,
    Failed,
}

pub struct Runtime {
    sounds: HashMap<String, Sound>,
    tx: Sender<(String, Option<Arc<Vec<f32>>>)>,
    rx: Receiver<(String, Option<Arc<Vec<f32>>>)>,
    videos: HashMap<String, Video>,
    video_tx: Sender<(String, Option<PathBuf>)>,
    video_rx: Receiver<(String, Option<PathBuf>)>,
    /// Pads playing, and until when.
    playing: HashMap<PadId, Instant>,
    monitor: Option<SoundPlayer>,
    /// Stream commands sent before the Soundboard source was running.
    waiting: Vec<(PadCommand, Instant)>,
}

impl Default for Runtime {
    fn default() -> Self {
        let (tx, rx) = channel();
        let (video_tx, video_rx) = channel();
        Self {
            sounds: HashMap::new(),
            tx,
            rx,
            videos: HashMap::new(),
            video_tx,
            video_rx,
            playing: HashMap::new(),
            monitor: None,
            waiting: Vec::new(),
        }
    }
}

fn key(pad: PadId) -> u128 {
    pad.0.as_u128()
}

impl Runtime {
    /// Decodes the board's sounds that aren't decoded yet, and forgets ones no pad uses.
    pub fn preload(&mut self, board: &Soundboard) {
        let files: Vec<String> = board
            .pads()
            .filter_map(|p| p.sound.as_ref())
            .map(|s| s.file.clone())
            .filter(|f| !f.is_empty())
            .collect();
        self.sounds.retain(|f, _| files.contains(f));
        for file in files {
            if self.sounds.contains_key(&file) {
                continue;
            }
            self.sounds.insert(file.clone(), Sound::Loading);
            let tx = self.tx.clone();
            let spawned = std::thread::Builder::new()
                .name("clutch-soundboard-decode".into())
                .spawn(move || {
                    let samples = decode(&file);
                    let _ = tx.send((file, samples));
                });
            if spawned.is_err() {
                tracing::warn!("soundboard sounds couldn't be decoded ahead");
            }
        }
    }

    /// Makes WebM copies (in `cache`) of the board's videos the browser can't play, on helper
    /// threads; forgets ones no pad uses.
    pub fn prepare_videos(&mut self, board: &Soundboard, cache: &Path) {
        let files: Vec<String> = board
            .pads()
            .filter_map(|p| p.visual.as_ref())
            .map(|v| v.file.clone())
            .filter(|f| is_video(f) && !estream_media::webm::browser_plays(Path::new(f)))
            .collect();
        self.videos.retain(|f, _| files.contains(f));
        for file in files {
            if self.videos.contains_key(&file) {
                continue;
            }
            let Some(target) = webm_copy(cache, &file) else {
                self.videos.insert(file, Video::Failed);
                continue;
            };
            if target.is_file() {
                self.videos.insert(file, Video::Ready(target));
                continue;
            }
            self.videos.insert(file.clone(), Video::Converting);
            let tx = self.video_tx.clone();
            let spawned = std::thread::Builder::new()
                .name("clutch-soundboard-webm".into())
                .spawn(move || {
                    let done = match estream_media::webm::to_webm(Path::new(&file), &target) {
                        Ok(()) => Some(target),
                        Err(e) => {
                            tracing::warn!(file, error = %e, "soundboard video couldn't be converted");
                            None
                        }
                    };
                    let _ = tx.send((file, done));
                });
            if spawned.is_err() {
                tracing::warn!("soundboard videos couldn't be converted");
            }
        }
    }

    /// The file the effects page shows for a pad visual.
    pub fn visual_file(&self, file: &str) -> VisualFile {
        match self.videos.get(file) {
            Some(Video::Ready(p)) => VisualFile::Ready(p.clone()),
            Some(Video::Converting) => VisualFile::Preparing,
            Some(Video::Failed) => VisualFile::Failed,
            None => VisualFile::Ready(PathBuf::from(file)),
        }
    }

    /// Takes finished decodes, retries stream commands, forgets pads that ended. Returns
    /// whether which pads play changed.
    pub fn poll(&mut self, now: Instant) -> bool {
        while let Ok((file, samples)) = self.rx.try_recv() {
            if let Some(slot) = self.sounds.get_mut(&file) {
                *slot = samples.map_or(Sound::Failed, Sound::Ready);
            }
        }
        while let Ok((file, done)) = self.video_rx.try_recv() {
            if let Some(slot) = self.videos.get_mut(&file) {
                *slot = done.map_or(Video::Failed, Video::Ready);
            }
        }
        if !self.waiting.is_empty() {
            let waiting = std::mem::take(&mut self.waiting);
            for (command, since) in waiting {
                if !audio::send(command.clone()) && now.duration_since(since) < RETRY_FOR {
                    self.waiting.push((command, since));
                }
            }
        }
        let before = self.playing.len();
        self.playing.retain(|_, until| *until > now);
        before != self.playing.len()
    }

    pub fn is_playing(&self, pad: PadId) -> bool {
        self.playing.contains_key(&pad)
    }

    /// What pressing `pad` does now.
    pub fn press(&self, pad: &Pad) -> Press {
        let playing = self.is_playing(pad.id);
        match pad.again {
            Again::Stop if playing => Press::Stop,
            Again::Restart => Press::Play { restart: playing },
            _ => Press::Play { restart: false },
        }
    }

    /// The decoded sound of `file`, decoding it now if it isn't ready.
    fn samples(&mut self, file: &str) -> Option<Arc<Vec<f32>>> {
        if let Some(Sound::Ready(s)) = self.sounds.get(file) {
            return Some(s.clone());
        }
        if let Some(Sound::Failed) = self.sounds.get(file) {
            return None;
        }
        let samples = decode(file);
        self.sounds.insert(
            file.to_owned(),
            samples.clone().map_or(Sound::Failed, Sound::Ready),
        );
        samples
    }

    /// Plays `pad`'s sound where its listeners hear it. Returns its length in seconds.
    pub fn start_sound(
        &mut self,
        pad: &Pad,
        monitor_device: &str,
        now: Instant,
    ) -> Result<f32, String> {
        let Some(sound) = pad.sound.as_ref() else {
            return Ok(0.0);
        };
        let samples = self
            .samples(&sound.file)
            .ok_or_else(|| format!("“{}” can't be played", file_name(&sound.file)))?;
        let frames = samples.len() / 2;
        let start = ((sound.start.max(0.0) * RATE as f32) as usize).min(frames);
        let end = if sound.end > sound.start {
            ((sound.end * RATE as f32) as usize).min(frames)
        } else {
            frames
        };
        let command = PadCommand::Play {
            key: key(pad.id),
            samples,
            start,
            end,
            volume: sound.volume,
        };
        if pad.hear != Hear::Me && !audio::send(command.clone()) {
            self.waiting.push((command.clone(), now));
        }
        if pad.hear != Hear::Stream {
            self.monitor(monitor_device).pad(command);
        }
        Ok(end.saturating_sub(start) as f32 / RATE as f32)
    }

    fn monitor(&mut self, device: &str) -> &SoundPlayer {
        if self.monitor.as_ref().is_none_or(|p| p.device() != device) {
            self.monitor = Some(SoundPlayer::start(device));
        }
        self.monitor
            .get_or_insert_with(|| SoundPlayer::start(device))
    }

    /// Notes `pad` playing for `seconds` (a picture without a time: a few seconds).
    pub fn mark(&mut self, pad: &Pad, sound_seconds: f32, now: Instant) {
        let visual = pad.visual.as_ref().map_or(0.0, |v| {
            if v.seconds > 0.0 {
                v.seconds
            } else {
                PICTURE_SECONDS
            }
        });
        let seconds = sound_seconds.max(visual).max(0.2);
        self.playing
            .insert(pad.id, now + Duration::from_secs_f32(seconds));
    }

    /// Stops `pad`'s sound everywhere.
    pub fn stop(&mut self, pad: PadId) {
        self.playing.remove(&pad);
        self.waiting
            .retain(|(c, _)| !matches!(c, PadCommand::Play { key: k, .. } if *k == key(pad)));
        audio::send(PadCommand::Stop(key(pad)));
        if let Some(m) = &self.monitor {
            m.pad(PadCommand::Stop(key(pad)));
        }
    }

    /// Stops every pad's sound.
    pub fn stop_all(&mut self) {
        self.playing.clear();
        self.waiting.clear();
        audio::send(PadCommand::StopAll);
        if let Some(m) = &self.monitor {
            m.pad(PadCommand::StopAll);
        }
    }
}

fn decode(file: &str) -> Option<Arc<Vec<f32>>> {
    match estream_media::audio_file::decode_stereo(std::path::Path::new(file)) {
        Ok(s) if !s.is_empty() => Some(Arc::new(s)),
        Ok(_) => None,
        Err(e) => {
            tracing::warn!(file, error = %e, "soundboard sound couldn't be decoded");
            None
        }
    }
}

fn is_video(file: &str) -> bool {
    Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["mp4", "webm"].contains(&e.to_ascii_lowercase().as_str()))
}

/// Where the WebM copy of `file` goes: named by its path, size and change time, so an edited
/// file gets a new copy.
fn webm_copy(cache: &Path, file: &str) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let meta = std::fs::metadata(file).ok()?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    file.hash(&mut h);
    meta.len().hash(&mut h);
    meta.modified().ok().hash(&mut h);
    let stem = Path::new(file).file_stem()?.to_string_lossy().into_owned();
    Some(cache.join(format!("{stem}-{:016x}.webm", h.finish())))
}

pub fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use estream_project::{PadSound, PadVisual};

    #[test]
    fn pressing_again_follows_the_pad() {
        let mut rt = Runtime::default();
        let now = Instant::now();
        let mut pad = Pad::new("Horn");
        pad.visual = Some(PadVisual::new("x.png"));
        assert_eq!(rt.press(&pad), Press::Play { restart: false });
        rt.mark(&pad, 0.0, now);
        assert!(rt.is_playing(pad.id));
        assert_eq!(rt.press(&pad), Press::Play { restart: true });
        pad.again = Again::Stop;
        assert_eq!(rt.press(&pad), Press::Stop);
        pad.again = Again::Layer;
        assert_eq!(rt.press(&pad), Press::Play { restart: false });
        // A picture without a time stays a few seconds.
        assert!(!rt.poll(now + Duration::from_secs(2)));
        assert!(rt.poll(now + Duration::from_secs(4)));
        assert!(!rt.is_playing(pad.id));
    }

    #[test]
    fn a_sound_that_cant_be_decoded_is_reported() {
        let mut rt = Runtime::default();
        let mut pad = Pad::new("Gone");
        pad.sound = Some(PadSound::new("Z:/no/such/sound.ogg"));
        pad.hear = Hear::Stream;
        let err = rt.start_sound(&pad, "", Instant::now()).unwrap_err();
        assert!(err.contains("sound.ogg"), "{err}");
    }
}
