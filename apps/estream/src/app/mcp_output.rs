//! What AI assistants (MCP) can do with outputs: list and change destinations, start, stop or
//! reconnect one, read what went live, read and set stream details, and take a picture of a
//! canvas. Network and GPU work runs in the background; its answer arrives on a channel that
//! the MCP server passes on (see `estream_api::mcp::tools::Answer`).

use super::App;
use crate::golive::{Outcome, Window};
use crossbeam_channel::{Sender, bounded};
use estream_api::studio::{Later, OutputAction, OutputInfo};
use estream_media::{OutputSize, Service, StreamState};
use serde_json::{Map, Value, json};
use std::time::{Duration, Instant};

type R = Result<Value, String>;

/// How long a stream details job may take: the MCP endpoint gives up on a call after 20 s.
const DETAILS_TIMEOUT: Duration = Duration::from_secs(18);

/// Reading or setting one platform's stream details, with a Go live window that isn't shown.
pub(super) struct DetailsJob {
    window: Window,
    platform: String,
    /// `None`: only reading.
    values: Option<Map<String, Value>>,
    step: Step,
    started: Instant,
    reply: Sender<R>,
}

enum Step {
    /// Waiting for the platform's section to load.
    Loading,
    /// Waiting for the category search for this name.
    Searching(String),
    /// Waiting for the platform to take the details (while live).
    Applying,
}

/// "Twitch" for "twitch".
fn label(platform: &str) -> &'static str {
    match platform {
        "youtube" => "YouTube",
        "twitch" => "Twitch",
        _ => "Kick",
    }
}

/// A destination's platform as assistants read it ("Custom" for any other server).
fn platform_label(service: Service) -> &'static str {
    match service {
        Service::Custom => "Custom",
        s => s.label(),
    }
}

fn service_of(platform: &str) -> Service {
    match platform {
        "youtube" => Service::YouTube,
        "twitch" => Service::Twitch,
        _ => Service::Kick,
    }
}

fn state_name(state: StreamState) -> &'static str {
    match state {
        StreamState::Connecting => "connecting",
        StreamState::Live => "live",
        StreamState::Reconnecting => "reconnecting",
        StreamState::Stopped => "offline",
    }
}

/// The size sent for a `width` × `height` canvas at `size` (never larger than the canvas).
fn sent_size(width: u32, height: u32, size: OutputSize) -> (u32, u32) {
    let short = width.min(height);
    match size.short_side() {
        Some(s) if s < short && short > 0 => {
            let scale = |v: u32| ((u64::from(v) * u64::from(s) / u64::from(short)) as u32) & !1;
            (scale(width), scale(height))
        }
        _ => (width, height),
    }
}

/// The JPEG of an RGBA picture, scaled so its long side is at most `long_side`, as base64.
fn jpeg_base64(
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    long_side: u32,
) -> Result<(String, u32, u32), String> {
    use base64::Engine as _;
    let picture = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or("The canvas picture came back the wrong size")?;
    let long = width.max(height).max(1);
    let picture = if long > long_side {
        let (w, h) = (
            (u64::from(width) * u64::from(long_side) / u64::from(long)).max(1) as u32,
            (u64::from(height) * u64::from(long_side) / u64::from(long)).max(1) as u32,
        );
        image::imageops::resize(&picture, w, h, image::imageops::FilterType::Triangle)
    } else {
        picture
    };
    let (w, h) = picture.dimensions();
    let rgb = image::DynamicImage::ImageRgba8(picture).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&rgb)
        .map_err(|e| format!("Couldn't make the picture: {e}"))?;
    Ok((base64::engine::general_purpose::STANDARD.encode(out), w, h))
}

impl App {
    /// Destination `name`'s settings index (exact name, else ignoring letter case).
    fn dest_index(&self, name: &str) -> Result<usize, String> {
        let dests = &self.settings.destinations;
        dests
            .iter()
            .position(|d| d.name == name)
            .or_else(|| dests.iter().position(|d| d.name.eq_ignore_ascii_case(name)))
            .ok_or_else(|| format!("There's no destination named “{name}”"))
    }

    /// Destination `config`'s place in the running stream, if it's running.
    fn running_index(&self, config: usize) -> Option<usize> {
        let k = self.stream_dests.iter().position(|d| d.config == config)?;
        let state = self.stream.as_ref()?.destinations().get(k)?.state();
        (state != StreamState::Stopped).then_some(k)
    }

    /// Destination `config`'s canvas name and the size it sends.
    fn dest_canvas(&self, config: usize) -> (String, String) {
        let (Some(engine), Some(d)) = (&self.engine, self.settings.destinations.get(config)) else {
            return (String::new(), String::new());
        };
        let snapshot = engine.snapshot();
        match Self::resolve_canvas(&snapshot, d.stream.canvas).and_then(|c| snapshot.canvas(c)) {
            Some(c) => {
                let (w, h) = sent_size(c.width, c.height, d.stream.size);
                (c.name.clone(), format!("{w} × {h}"))
            }
            None => (String::new(), String::new()),
        }
    }

    pub(super) fn mcp_outputs(&self) -> Vec<OutputInfo> {
        self.settings
            .destinations
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let (canvas, size) = self.dest_canvas(i);
                let running = self
                    .stream_dests
                    .iter()
                    .position(|l| l.config == i)
                    .and_then(|k| self.stream.as_ref()?.destinations().get(k));
                let state = running.map_or(StreamState::Stopped, |r| r.state());
                OutputInfo {
                    name: d.name.clone(),
                    platform: platform_label(d.stream.service).into(),
                    enabled: d.enabled,
                    feed: (d.stream.service == Service::YouTube).then(|| {
                        if d.is_vertical_feed() {
                            "vertical"
                        } else {
                            "horizontal"
                        }
                        .to_owned()
                    }),
                    canvas,
                    size,
                    state: state_name(state).into(),
                    error: running
                        .filter(|_| state != StreamState::Stopped)
                        .and_then(|r| r.error()),
                }
            })
            .collect()
    }

    pub(super) fn mcp_set_output(
        &mut self,
        name: &str,
        enabled: Option<bool>,
        canvas: Option<&str>,
    ) -> Result<String, String> {
        let config = self.dest_index(name)?;
        let canvas_id = match canvas {
            Some(wanted) => {
                let engine = self.engine.as_ref().ok_or("Clutch has no setup open yet")?;
                let snapshot = engine.snapshot();
                let found = snapshot
                    .canvases
                    .iter()
                    .find(|c| c.name.eq_ignore_ascii_case(wanted.trim()))
                    .ok_or_else(|| {
                        let names: Vec<&str> =
                            snapshot.canvases.iter().map(|c| c.name.as_str()).collect();
                        format!(
                            "There's no canvas named “{wanted}”. Canvases: {}",
                            names.join(", ")
                        )
                    })?;
                Some((found.id, found.name.clone()))
            }
            None => None,
        };
        let running = self.running_index(config).is_some();
        let d = &mut self.settings.destinations[config];
        let mut said = Vec::new();
        if let Some(on) = enabled {
            d.enabled = on;
            said.push(if on {
                format!("{} is on for the next Go live", d.name)
            } else {
                format!("{} is off for the next Go live", d.name)
            });
        }
        if let Some((id, canvas)) = canvas_id {
            d.stream.canvas = Some(id);
            said.push(if running {
                format!(
                    "{} sends “{canvas}” from its next start (it keeps its canvas while live)",
                    d.name
                )
            } else {
                format!("{} sends “{canvas}”", d.name)
            });
        }
        self.settings.save(&self.paths.settings());
        self.refresh_settings_form();
        self.refresh();
        Ok(said.join("; "))
    }

    pub(super) fn mcp_output_action(
        &mut self,
        name: &str,
        action: OutputAction,
    ) -> Result<String, String> {
        let config = self.dest_index(name)?;
        let name = self.settings.destinations[config].name.clone();
        let running = self.running_index(config);
        match action {
            OutputAction::Start => {
                if running.is_some() {
                    return Err(format!("{name} is already live"));
                }
                if self.details.is_some() {
                    return Err("The Stream details window is open in Clutch: the user needs to finish or close it first".into());
                }
                self.live_start(vec![config], false);
                Ok(format!("Starting {name} with the setup's stream details"))
            }
            OutputAction::Stop => {
                if running.is_none() {
                    return Err(format!("{name} isn't live"));
                }
                self.stop_destination(config);
                Ok(format!(
                    "Ended the stream on {name}; the others keep streaming"
                ))
            }
            OutputAction::Restart => {
                let Some(k) = running else {
                    return Err(format!("{name} isn't live, so there's nothing to restart"));
                };
                let dest = self.settings.destinations[config].to_destination();
                if let (Some(engine), Some(stream)) = (&self.engine, &mut self.stream) {
                    stream.restart_destination(engine, k, &dest);
                    self.stream_dests[k] = super::LiveDest::new(config);
                }
                self.update_outputs();
                Ok(format!("Reconnecting {name}; the others keep streaming"))
            }
        }
    }

    /// The running destinations, with YouTube's broadcast read back from YouTube.
    pub(super) fn mcp_live_outputs(&mut self) -> Result<Later, String> {
        let mut list = Vec::new();
        // (place in `list`, stream key) of each YouTube broadcast to read back.
        let mut youtube = Vec::new();
        for (k, live) in self.stream_dests.iter().enumerate() {
            let Some(d) = self.settings.destinations.get(live.config) else {
                continue;
            };
            let Some(running) = self.stream.as_ref().and_then(|s| s.destinations().get(k)) else {
                continue;
            };
            let state = running.state();
            if state == StreamState::Stopped {
                continue;
            }
            let (canvas, size) = self.dest_canvas(live.config);
            let mut v = json!({
                "name": d.name,
                "platform": platform_label(d.stream.service),
                "state": state_name(state),
                "canvas": canvas,
                "size": size,
                "seconds": live.started.elapsed().as_secs(),
            });
            if let Some(e) = running.error() {
                v["error"] = json!(e);
            }
            if d.stream.service == Service::YouTube {
                if d.is_vertical_feed() {
                    v["youtube_feed"] = json!("vertical");
                } else {
                    youtube.push((list.len(), d.stream.key.clone()));
                }
            }
            list.push(v);
        }
        let (tx, rx) = bounded(1);
        if youtube.is_empty() || !self.youtube.account().is_some() {
            let _ = tx.send(Ok(
                json!({ "streaming": !list.is_empty(), "outputs": list }),
            ));
            return Ok(rx);
        }
        let session = self.youtube.clone();
        std::thread::Builder::new()
            .name("estream-mcp-live".into())
            .spawn(move || {
                let mut list = list;
                match session.broadcasts() {
                    Ok(broadcasts) => {
                        for (at, key) in youtube {
                            let on_key = |b: &&crate::youtube::Broadcast| {
                                b.stream.as_ref().is_some_and(|(_, s)| s.key == key)
                            };
                            let found = broadcasts
                                .iter()
                                .filter(|b| b.status == "live" || b.status == "testing")
                                .find(on_key)
                                .or_else(|| broadcasts.iter().find(on_key));
                            list[at]["youtube"] = match found {
                                Some(b) => json!({
                                    "broadcast_id": b.id,
                                    "watch_link": format!("https://www.youtube.com/watch?v={}", b.id),
                                    "status": b.status,
                                    "title": b.details.title,
                                    "privacy": b.details.privacy,
                                    "latency": match b.details.latency {
                                        crate::youtube::Latency::Normal => "normal",
                                        crate::youtube::Latency::Low => "low",
                                        crate::youtube::Latency::UltraLow => "ultra_low",
                                    },
                                    "vertical_canvas": "Not readable through YouTube's API: check it in YouTube Studio",
                                }),
                                None => json!({
                                    "note": "YouTube has no live or upcoming broadcast on this destination's stream key",
                                }),
                            };
                        }
                    }
                    Err(e) => {
                        for (at, _) in youtube {
                            list[at]["youtube_error"] = json!(e);
                        }
                    }
                }
                let _ = tx.send(Ok(json!({ "streaming": true, "outputs": list })));
            })
            .map_err(|e| e.to_string())?;
        Ok(rx)
    }

    /// A JPEG of a canvas's current picture.
    pub(super) fn mcp_canvas_image(
        &mut self,
        canvas: Option<&str>,
        long_side: u32,
    ) -> Result<Later, String> {
        let engine = self.engine.as_ref().ok_or("Clutch has no setup open yet")?;
        let snapshot = engine.snapshot();
        let found = match canvas {
            Some(name) => snapshot
                .canvases
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(name.trim()))
                .ok_or_else(|| {
                    let names: Vec<&str> =
                        snapshot.canvases.iter().map(|c| c.name.as_str()).collect();
                    format!(
                        "There's no canvas named “{name}”. Canvases: {}",
                        names.join(", ")
                    )
                })?,
            None => snapshot
                .canvases
                .first()
                .ok_or("This setup has no canvas")?,
        };
        let scene = found
            .active_scene
            .and_then(|s| snapshot.scene(s))
            .map(|s| s.name.clone());
        let name = found.name.clone();
        let label = name.clone();
        self.read_canvas(found.id, &name, move |picture| {
            picture
                .and_then(|(width, height, rgba)| jpeg_base64(width, height, rgba, long_side))
                .map(|(data, w, h)| {
                    json!({
                        "_image": data,
                        "canvas": label,
                        "scene_on_air": scene,
                        "size": format!("{w} × {h}"),
                    })
                })
        })
    }

    /// Reads canvas `id`'s latest picture back from the GPU on a worker thread and hands it
    /// (width, height, RGBA) to `then` there; what `then` returns arrives on the channel.
    pub(super) fn read_canvas<T: Send + 'static>(
        &self,
        id: estream_core::CanvasId,
        name: &str,
        then: impl FnOnce(Result<(u32, u32, Vec<u8>), String>) -> T + Send + 'static,
    ) -> Result<crossbeam_channel::Receiver<T>, String> {
        let engine = self.engine.as_ref().ok_or("Clutch has no setup open yet")?;
        let output = engine
            .canvas_output(id)
            .ok_or_else(|| format!("“{name}” isn't drawing yet"))?;
        let frame = output
            .latest()
            .ok_or_else(|| format!("“{name}” hasn't drawn a picture yet"))?;
        let size = frame.preview.size();
        let texture = estream_gpu::create_preview_texture(&self.gpu, size.width, size.height);
        if !output.copy_preview(&self.gpu, &frame, &texture) {
            return Err(format!("“{name}”'s picture wasn't ready: try again"));
        }
        let gpu = self.gpu.clone();
        let (tx, rx) = bounded(1);
        std::thread::Builder::new()
            .name("estream-canvas-picture".into())
            .spawn(move || {
                let picture = estream_gpu::readback::read_texture(&gpu, &texture)
                    .map_err(|e| format!("Couldn't read the picture: {e}"))
                    .map(|rgba| (size.width, size.height, rgba));
                let _ = tx.send(then(picture));
            })
            .map_err(|e| e.to_string())?;
        Ok(rx)
    }

    /// Starts reading (`values` `None`) or setting a platform's stream details.
    pub(super) fn mcp_details(
        &mut self,
        platform: &str,
        values: Option<Map<String, Value>>,
    ) -> Result<Later, String> {
        let service = service_of(platform);
        let sessions = self.golive_sessions();
        if !sessions.connected(service) {
            return Err(format!(
                "{} isn't connected in Clutch. The user can connect it in Settings → Stream.",
                label(platform)
            ));
        }
        let of_platform = |d: &crate::settings::DestinationConfig| {
            d.stream.service == service && !d.is_vertical_feed()
        };
        // While live on this platform: what it has now. Otherwise the open setup's details, with
        // every enabled destination as Go live has them (YouTube may take Kick's title).
        let running: Vec<usize> = self
            .stream_dests
            .iter()
            .map(|d| d.config)
            .filter(|&c| self.running_index(c).is_some())
            .filter(|&c| self.settings.destinations.get(c).is_some_and(of_platform))
            .collect();
        let live = !running.is_empty();
        let configs: Vec<usize> = if live {
            running
        } else {
            let mut list: Vec<usize> = self
                .settings
                .destinations
                .iter()
                .enumerate()
                .filter(|(_, d)| d.enabled && !d.is_vertical_feed())
                .map(|(i, _)| i)
                .collect();
            // A platform that's off for the next Go live still has details to read and set.
            if !list
                .iter()
                .any(|&c| of_platform(&self.settings.destinations[c]))
            {
                list.extend(self.settings.destinations.iter().position(of_platform));
            }
            list
        };
        let dests: Vec<(usize, &crate::settings::DestinationConfig)> = configs
            .iter()
            .filter_map(|&c| Some((c, self.settings.destinations.get(c)?)))
            .collect();
        if !dests.iter().any(|(_, d)| of_platform(d)) {
            return Err(format!(
                "There's no {} destination. The user can add one in Settings → Stream.",
                label(platform)
            ));
        }
        let setup = self.collection_name();
        let set = self.settings.chosen_set(&setup);
        let window = if live {
            Window::edit_live(&dests, sessions)
        } else {
            Window::saving(&dests, sessions, &setup, &set)
        };
        let (tx, rx) = bounded(1);
        self.mcp_details.push(DetailsJob {
            window,
            platform: platform.to_owned(),
            values,
            step: Step::Loading,
            started: Instant::now(),
            reply: tx,
        });
        Ok(rx)
    }

    /// Moves the stream details jobs along (every UI tick).
    pub(super) fn tick_mcp_details(&mut self) {
        if self.mcp_details.is_empty() {
            return;
        }
        let mut jobs = std::mem::take(&mut self.mcp_details);
        jobs.retain_mut(|job| match self.step_details(job) {
            Some(result) => {
                let _ = job.reply.send(result);
                false
            }
            None => true,
        });
        self.mcp_details.extend(jobs);
    }

    /// One step of `job`; its answer once it's done.
    fn step_details(&mut self, job: &mut DetailsJob) -> Option<R> {
        let platform = label(&job.platform);
        if job.started.elapsed() > DETAILS_TIMEOUT {
            return Some(Err(format!(
                "{platform} took too long to answer: try again"
            )));
        }
        let outcome = job.window.poll();
        let Some(i) = job.window.section_of_platform(platform) else {
            return Some(Err(format!("{platform} isn't connected in Clutch")));
        };
        if let Some(e) = job.window.load_error(i) {
            return Some(Err(e));
        }
        match &job.step {
            Step::Loading => {
                if !job.window.is_ready(i) {
                    return None;
                }
                let Some(values) = job.values.clone() else {
                    return Some(Ok(self.details_answer(job, i, None)));
                };
                match job.window.set_values(i, &values) {
                    Err(e) => Some(Err(e)),
                    Ok(Some(category)) => {
                        job.step = Step::Searching(category);
                        None
                    }
                    Ok(None) => self.finish_details(job, i),
                }
            }
            Step::Searching(name) => match job.window.pick_category(i, name) {
                None => None,
                Some(false) => Some(Err(format!("{platform} found no category called “{name}”"))),
                Some(true) => self.finish_details(job, i),
            },
            Step::Applying => match outcome {
                Some(Outcome::Done(applied)) => {
                    let set = self.settings.chosen_set(&self.collection_name());
                    let (lines, _) = self.remember_applied(applied, &set);
                    let message = format!("{} Saved in the open setup too.", lines.join(" "));
                    Some(Ok(self.details_answer(job, i, Some(message))))
                }
                _ => job.window.apply_error(i).map(Err),
            },
        }
    }

    /// Checks section `i`'s filled-in form, then saves it in the open setup (offline) or sends
    /// it to the platform (live).
    fn finish_details(&mut self, job: &mut DetailsJob, i: usize) -> Option<R> {
        if let Some(problem) = job.window.text_problem(i) {
            return Some(Err(problem));
        }
        if job.window.live {
            job.window.only(i);
            job.window.apply();
            job.step = Step::Applying;
            return None;
        }
        let config = job.window.config_of(i);
        let setup = self.collection_name();
        let set = self.settings.chosen_set(&setup);
        for (c, details) in job.window.to_save() {
            if Some(c) == config
                && let Some(dest) = self.settings.destinations.get_mut(c)
            {
                dest.keep_setup_details(&setup, &set, details);
            }
        }
        self.settings.save(&self.paths.settings());
        let message =
            format!("Saved in the “{setup}” setup (details “{set}”); the next Go live uses them");
        Some(Ok(self.details_answer(job, i, Some(message))))
    }

    fn details_answer(&self, job: &DetailsJob, i: usize, message: Option<String>) -> Value {
        let mut v = job.window.details_json(i);
        let setup = self.collection_name();
        v["live"] = json!(job.window.live);
        v["setup"] = json!(setup);
        v["details_set"] = json!(self.settings.chosen_set(&setup));
        if let Some(m) = message {
            v["message"] = json!(m);
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sent_size_follows_the_output_size() {
        assert_eq!(sent_size(1920, 1080, OutputSize::Canvas), (1920, 1080));
        assert_eq!(sent_size(1920, 1080, OutputSize::P720), (1280, 720));
        assert_eq!(sent_size(1080, 1920, OutputSize::P720), (720, 1280));
        // Never larger than the canvas.
        assert_eq!(sent_size(854, 480, OutputSize::P720), (854, 480));
    }

    #[test]
    fn a_picture_is_scaled_to_its_long_side() {
        let rgba = vec![200u8; 400 * 200 * 4];
        let (data, w, h) = jpeg_base64(400, 200, rgba, 160).unwrap();
        assert_eq!((w, h), (160, 80));
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .unwrap();
        assert_eq!(&bytes[..2], &[0xFF, 0xD8], "a JPEG");
        let small = jpeg_base64(100, 50, vec![0u8; 100 * 50 * 4], 1280).unwrap();
        assert_eq!((small.1, small.2), (100, 50));
    }
}
