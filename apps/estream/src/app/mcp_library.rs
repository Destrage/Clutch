//! What AI assistants (MCP) can read and keep: live numbers, the combined chat (read only),
//! recordings and clips with their markers, and settings backups (also in Settings → General).

use super::App;
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

type R = Result<Value, String>;

/// `seconds` as `m:ss` or `h:mm:ss`.
fn at(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// When a file was last written, as local time.
fn modified(path: &Path) -> Option<chrono::DateTime<chrono::Local>> {
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()
        .map(Into::into)
}

/// The entry's own title, else the strongest marker's label, else the file name (never the
/// generic "Clip").
fn title(clip: &estream_clips::Clip) -> String {
    let meta = &clip.meta;
    let named = meta.title.as_deref().is_some_and(|t| !t.trim().is_empty());
    if named || !meta.events.is_empty() {
        return meta.display_title();
    }
    clip.path.file_stem().map_or_else(
        || meta.display_title(),
        |s| s.to_string_lossy().into_owned(),
    )
}

/// One library entry (a recording or a clip) for the assistant.
fn entry(kind: &str, clip: &estream_clips::Clip) -> (chrono::DateTime<chrono::Local>, Value) {
    let meta = &clip.meta;
    let made = Some(meta.created)
        .filter(|c| c.timestamp() > 0)
        .map(|c| c.with_timezone(&chrono::Local))
        .or_else(|| modified(&clip.path))
        .unwrap_or_else(chrono::Local::now);
    // A recording's markers are in its own file; a clip's in its sidecar.
    let mut markers: Vec<Value> = estream_clips::markers::Markers::load(&clip.path)
        .map(|m| {
            m.markers
                .iter()
                .map(|m| {
                    json!({
                        "at": at(m.at),
                        "at_seconds": (m.at * 10.0).round() / 10.0,
                        "kind": m.kind.label(),
                        "game": m.game,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    if markers.is_empty() {
        markers = meta
            .events
            .iter()
            .map(|m| {
                json!({
                    "at": at(m.at),
                    "at_seconds": (m.at * 10.0).round() / 10.0,
                    "kind": m.kind.label(),
                })
            })
            .collect();
    }
    let mut v = json!({
        "kind": kind,
        "file": clip.path.to_string_lossy(),
        "title": title(clip),
        "made": made.to_rfc3339(),
        "size_mb": (clip.size as f64 / 1_048_576.0 * 10.0).round() / 10.0,
        "markers": markers,
    });
    if meta.duration > 0.0 {
        v["length"] = json!(at(meta.duration));
    }
    if let Some(game) = &meta.game {
        v["game"] = json!(game);
    }
    (made, v)
}

impl App {
    /// Counts chat messages from when a stream starts (`None` while off air).
    pub(super) fn count_chat(&mut self, messages: usize) {
        match (&self.stream, &mut self.chat_count) {
            (Some(_), None) => self.chat_count = Some(messages as u64),
            (Some(_), Some(n)) => *n += messages as u64,
            (None, Some(_)) => self.chat_count = None,
            (None, None) => {}
        }
    }

    pub(super) fn mcp_live_numbers(&self) -> R {
        if self.stream.is_none() {
            return Ok(json!({
                "live": false,
                "message": "Clutch isn't live. Channel counts (followers, subscribers) are in \
                    list_variables under `channel`.",
            }));
        }
        let outputs: Vec<Value> = self
            .mcp_outputs()
            .into_iter()
            .filter(|o| o.state == "live")
            .map(|o| {
                let viewers = self.viewers.get(&o.name);
                json!({ "name": o.name, "platform": o.platform, "viewers": viewers })
            })
            .collect();
        let total: u64 = outputs.iter().filter_map(|o| o["viewers"].as_u64()).sum();
        Ok(json!({
            "live": true,
            "uptime": self
                .stream
                .as_ref()
                .map(|s| at(s.elapsed().as_secs_f64())),
            "viewers_total": total,
            "destinations": outputs,
            "chat_messages": self.chat_count.unwrap_or(0),
            "note": "Viewers come from each platform every 30 s; a platform that doesn't \
                report a count shows null.",
        }))
    }

    pub(super) fn mcp_read_chat(
        &self,
        limit: usize,
        since: Option<&str>,
        platform: Option<&str>,
    ) -> R {
        let since = since
            .map(|s| {
                chrono::DateTime::parse_from_rfc3339(s.trim())
                    .map_err(|_| format!("“{s}” isn't a time like 2026-12-13T21:05:00+05:30"))
            })
            .transpose()?;
        let (all, _) = self.livechat.feed().since(0);
        let picked: Vec<&crate::livechat::Message> = all
            .iter()
            .filter(|m| m.removal.is_none())
            .filter(|m| platform.is_none_or(|p| m.platform.key() == p))
            .filter(|m| since.is_none_or(|s| m.time > s))
            .collect();
        let start = picked.len().saturating_sub(limit);
        let messages: Vec<Value> = picked[start..]
            .iter()
            .map(|m| {
                let mut v = json!({
                    "platform": m.platform.name(),
                    "author": m.author,
                    "text": m.text,
                    "time": m.time.to_rfc3339(),
                });
                if let Some(e) = &m.event {
                    v["event"] = json!(e.kind.label());
                    if let Some(amount) = &e.amount_text {
                        v["amount"] = json!(amount);
                    } else if let Some(amount) = e.amount {
                        v["amount"] = json!(amount);
                    }
                }
                v
            })
            .collect();
        let readers: Vec<Value> = self
            .livechat
            .feed()
            .states()
            .into_iter()
            .map(|(name, platform, state)| {
                json!({ "destination": name, "platform": platform.name(), "state": format!("{state:?}") })
            })
            .collect();
        Ok(json!({
            "messages": messages,
            "readers": readers,
            "note": "Read only: Clutch keeps the latest 300 lines of the combined chat.",
        }))
    }

    pub(super) fn mcp_recordings(&mut self, limit: usize) -> R {
        self.recordings.refresh();
        self.clipper.library.refresh();
        let mut all: Vec<(chrono::DateTime<chrono::Local>, Value)> = self
            .recordings
            .clips()
            .iter()
            .map(|c| entry("recording", c))
            .chain(
                self.clipper
                    .library
                    .clips()
                    .iter()
                    .map(|c| entry("clip", c)),
            )
            .collect();
        all.sort_by_key(|e| std::cmp::Reverse(e.0));
        all.truncate(limit);
        let recording_now = self.markers.as_ref().map(|(path, started, m)| {
            json!({
                "file": path.to_string_lossy(),
                "running_for": at(started.elapsed().as_secs_f64()),
                "markers_so_far": m.markers.len(),
            })
        });
        Ok(json!({
            "items": all.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
            "recording_now": recording_now,
            "recording_folder": self.settings.recording.folder.to_string_lossy(),
        }))
    }

    pub(super) fn mcp_settings_backups(&self) -> R {
        let list: Vec<Value> = crate::backups::list(&self.paths.backups())
            .into_iter()
            .map(|b| json!({ "name": b.name, "made": b.made.to_rfc3339() }))
            .collect();
        Ok(json!({ "backups": list }))
    }

    pub(super) fn mcp_backup_settings(&mut self, name: &str) -> R {
        let b = self.backup_settings_now(name)?;
        Ok(json!({ "ok": true, "message": format!("Settings backed up as “{}”", b.name) }))
    }

    pub(super) fn mcp_restore_settings(&mut self, name: &str) -> R {
        let (restored, before) = self.restore_backup(name)?;
        Ok(json!({
            "ok": true,
            "message": format!(
                "Restored “{restored}”. The settings from before are kept as “{before}”. \
                 Audio devices, hotkeys and the remote control servers follow the restored \
                 settings once Clutch restarts."
            ),
        }))
    }

    /// Saves the settings as they are now, then copies them to a backup named `name`.
    pub(super) fn backup_settings_now(
        &mut self,
        name: &str,
    ) -> Result<crate::backups::Backup, String> {
        self.settings.save(&self.paths.settings());
        crate::backups::save(&self.paths.backups(), &self.paths.settings(), name)
    }

    /// Puts backup `name` in place of the settings, after backing up the current ones. Refused
    /// while live or recording. Returns the restored backup's name and the one made before.
    pub(super) fn restore_backup(&mut self, name: &str) -> Result<(String, String), String> {
        if self.stream.is_some() {
            return Err("Clutch is live: end the stream first, then restore the backup".into());
        }
        if self.recording.is_some() {
            return Err(
                "Clutch is recording: stop the recording first, then restore the backup".into(),
            );
        }
        let dir = self.paths.backups();
        let backup = crate::backups::find(&dir, name)?;
        let before =
            self.backup_settings_now(&crate::backups::before_restore_name(&backup.name))?;
        let restored = crate::settings::Settings::load(&backup.path);
        self.settings = restored;
        self.twitch.set(self.settings.twitch.clone());
        self.youtube.set(self.settings.youtube.clone());
        self.kick.set(self.settings.kick.clone());
        self.rumble.set(self.settings.rumble.clone());
        self.settings.save(&self.paths.settings());
        self.refresh_settings_form();
        self.refresh();
        self.channel.refresh();
        self.viewers.refresh();
        // The AI assistant endpoint follows its restored settings after this answer is sent.
        self.mcp_restart_at = Some(Instant::now() + Duration::from_secs(1));
        Ok((backup.name, before.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_in_a_file_read_as_minutes_and_seconds() {
        assert_eq!(at(0.0), "0:00");
        assert_eq!(at(83.4), "1:23");
        assert_eq!(at(3725.0), "1:02:05");
    }
}
