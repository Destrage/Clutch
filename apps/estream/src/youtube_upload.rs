//! Uploading a video to the connected YouTube channel (the `add-quick-shorts` change): YouTube's
//! resumable upload, sent in chunks on the caller's (background) thread, with progress and
//! cancel between chunks. A dropped connection resumes where YouTube says it stopped.
//!
//! An upload costs about 1,600 of the daily quota units every Clutch shares (see
//! [`crate::youtube_quota`]); users with their own Google client have their own.

use crate::youtube::Session;
use estream_montage::short::Privacy;
use serde_json::{Value, json};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

const UPLOAD: &str = "https://www.googleapis.com/upload/youtube/v3/videos";
/// A multiple of 256 KiB, as YouTube requires for every chunk but the last.
const CHUNK: usize = 8 * 1024 * 1024;
/// Tries per chunk when the connection drops or YouTube has a moment.
const TRIES: u32 = 5;
/// Where to upload by hand when Clutch can't.
pub const STUDIO_UPLOAD: &str = "https://www.youtube.com/upload";
/// YouTube's limits on the text of a video.
const TITLE_MAX: usize = 100;
const DESCRIPTION_MAX: usize = 5000;
const TAGS_MAX: usize = 500;

/// What the video is posted with.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoDetails {
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub privacy: Privacy,
    /// YouTube's category id ("20" Gaming, "22" People & Blogs).
    pub category: &'static str,
}

/// Why an upload didn't happen.
#[derive(Clone, Debug, PartialEq)]
pub enum UploadError {
    /// No YouTube account connected.
    NotConnected,
    /// The sign-in expired or was taken back.
    SignedOut,
    /// The day's API quota is used up.
    QuotaUsedUp,
    /// The channel hit YouTube's own daily upload limit.
    ChannelLimit,
    /// YouTube couldn't be reached.
    Network,
    Cancelled,
    /// YouTube refused it; its reason.
    Refused(String),
    /// The file couldn't be read.
    File(String),
}

impl UploadError {
    /// In plain words, for the short panel.
    pub fn message(&self) -> String {
        match self {
            UploadError::NotConnected => {
                "Connect YouTube in Settings → Stream to upload from Clutch".into()
            }
            UploadError::SignedOut => {
                "YouTube signed Clutch out: connect it again in Settings → Stream".into()
            }
            UploadError::QuotaUsedUp => {
                "Today's YouTube uploads from Clutch are used up. Your short is saved: upload it in YouTube Studio, or try again tomorrow".into()
            }
            UploadError::ChannelLimit => {
                "Your channel has reached YouTube's upload limit for today. Your short is saved: try again tomorrow".into()
            }
            UploadError::Network => {
                "Couldn't reach YouTube. Your short is saved: check the connection and try again"
                    .into()
            }
            UploadError::Cancelled => "Upload cancelled".into(),
            UploadError::Refused(why) => format!("YouTube didn't take the video: {why}"),
            UploadError::File(why) => format!("Couldn't read the short: {why}"),
        }
    }

    /// Whether the YouTube Studio upload page is worth offering.
    pub fn offer_studio(&self) -> bool {
        !matches!(self, UploadError::Cancelled | UploadError::NotConnected)
    }
}

/// The watch link of an uploaded short.
pub fn video_url(id: &str) -> String {
    format!("https://youtube.com/shorts/{id}")
}

/// `text` without the `<` and `>` YouTube refuses, cut to `max` characters.
fn clean(text: &str, max: usize) -> String {
    text.chars()
        .filter(|c| *c != '<' && *c != '>')
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The video resource sent when the upload starts.
pub fn request_body(details: &VideoDetails) -> Value {
    let mut title = clean(&details.title, TITLE_MAX);
    if title.is_empty() {
        title = "Short".into();
    }
    // Tags count with a comma between them, and quotes around ones with spaces.
    let mut tags = Vec::new();
    let mut used = 0;
    for t in &details.tags {
        let t = clean(t, TAGS_MAX);
        let cost = t.chars().count() + if t.contains(' ') { 2 } else { 0 } + 1;
        if t.is_empty() || used + cost > TAGS_MAX {
            continue;
        }
        used += cost;
        tags.push(t);
    }
    json!({
        "snippet": {
            "title": title,
            "description": clean(&details.description, DESCRIPTION_MAX),
            "tags": tags,
            "categoryId": details.category,
        },
        "status": {
            "privacyStatus": details.privacy.api(),
            "selfDeclaredMadeForKids": false,
        },
    })
}

/// What a refused request means.
pub fn error_of(status: u16, body: &Value) -> UploadError {
    let reason = body["error"]["errors"][0]["reason"]
        .as_str()
        .unwrap_or_default();
    match (status, reason) {
        (_, "quotaExceeded") | (_, "dailyLimitExceeded") | (_, "rateLimitExceeded") => {
            UploadError::QuotaUsedUp
        }
        (_, "uploadLimitExceeded") => UploadError::ChannelLimit,
        (401, _) | (_, "authError") => UploadError::SignedOut,
        (403, _)
            if body["error"]["message"]
                .as_str()
                .is_some_and(|m| m.contains("scope")) =>
        {
            UploadError::SignedOut
        }
        _ => match crate::http::error_message(body) {
            m if m.is_empty() => UploadError::Refused(format!("error {status}")),
            m => UploadError::Refused(m),
        },
    }
}

/// The next byte YouTube wants, from a 308's `Range: bytes=0-N` (none yet: 0).
pub fn next_offset(range: Option<&str>) -> u64 {
    range
        .and_then(|r| r.rsplit('-').next())
        .and_then(|n| n.trim().parse::<u64>().ok())
        .map_or(0, |n| n + 1)
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        // YouTube's "308 Resume Incomplete" isn't a redirect.
        .max_redirects(0)
        .timeout_global(Some(timeout))
        .user_agent(concat!("Clutch/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn header(response: &ureq::http::Response<ureq::Body>, name: &str) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

fn json_of(response: &mut ureq::http::Response<ureq::Body>) -> Value {
    response
        .body_mut()
        .read_json::<Value>()
        .unwrap_or(Value::Null)
}

/// Starts an upload session: its URL.
fn start(session: &Session, details: &VideoDetails, total: u64) -> Result<String, UploadError> {
    let url = format!("{UPLOAD}?uploadType=resumable&part=snippet,status");
    let body = request_body(details);
    let send = |token: &str| {
        agent(Duration::from_secs(30))
            .post(&url)
            .header("Authorization", &format!("Bearer {token}"))
            .header("X-Upload-Content-Type", "video/mp4")
            .header("X-Upload-Content-Length", &total.to_string())
            .send_json(&body)
            .map_err(|e| {
                tracing::warn!(error = %e, "YouTube upload start");
                UploadError::Network
            })
    };
    let token = session.token(false).ok_or(UploadError::NotConnected)?;
    let mut response = send(&token)?;
    if response.status().as_u16() == 401 {
        let token = session.token(true).ok_or(UploadError::SignedOut)?;
        response = send(&token)?;
    }
    let status = response.status().as_u16();
    let location = header(&response, "location");
    let reply = json_of(&mut response);
    crate::youtube_quota::record(
        "POST",
        &url,
        status,
        crate::http::is_quota_error(status, &reply),
    );
    match (status, location) {
        (200, Some(location)) => Ok(location),
        _ => Err(error_of(status, &reply)),
    }
}

/// What a chunk (or a status check) got back.
enum Step {
    /// Keep going from this byte.
    Next(u64),
    /// Uploaded: the video's id.
    Done(String),
}

fn step_of(response: &mut ureq::http::Response<ureq::Body>) -> Result<Step, (bool, UploadError)> {
    let status = response.status().as_u16();
    match status {
        200 | 201 => {
            let id = crate::http::text(&json_of(response), "id");
            if id.is_empty() {
                Err((false, UploadError::Refused("no video id came back".into())))
            } else {
                Ok(Step::Done(id))
            }
        }
        308 => Ok(Step::Next(next_offset(
            header(response, "range").as_deref(),
        ))),
        // YouTube's own hiccups: try again.
        500 | 502 | 503 | 504 => Err((true, UploadError::Network)),
        404 | 410 => Err((
            false,
            UploadError::Refused("the upload timed out on YouTube's side; try again".into()),
        )),
        _ => Err((false, error_of(status, &json_of(response)))),
    }
}

/// Uploads the MP4 at `path`. `progress` gets 0..1 after every chunk and returns false to
/// cancel. Returns the video's id.
pub fn upload(
    session: &Session,
    path: &Path,
    details: &VideoDetails,
    progress: &dyn Fn(f32) -> bool,
) -> Result<String, UploadError> {
    let mut file = std::fs::File::open(path).map_err(|e| UploadError::File(e.to_string()))?;
    let total = file
        .metadata()
        .map_err(|e| UploadError::File(e.to_string()))?
        .len();
    if total == 0 {
        return Err(UploadError::File("the file is empty".into()));
    }
    let url = start(session, details, total)?;
    tracing::info!(bytes = total, "YouTube upload started");
    let chunks = agent(Duration::from_secs(300));
    let mut offset = 0u64;
    let mut buf = vec![0u8; CHUNK];
    let mut token = session.token(false).ok_or(UploadError::NotConnected)?;
    loop {
        if !progress(offset as f32 / total as f32) {
            return Err(UploadError::Cancelled);
        }
        let len = (total - offset).min(CHUNK as u64) as usize;
        file.seek(SeekFrom::Start(offset))
            .and_then(|_| file.read_exact(&mut buf[..len]))
            .map_err(|e| UploadError::File(e.to_string()))?;
        let mut tries = 0;
        let step = loop {
            let range = format!("bytes {offset}-{}/{total}", offset + len as u64 - 1);
            let sent = chunks
                .put(&url)
                .header("Authorization", &format!("Bearer {token}"))
                .header("Content-Range", &range)
                .send(&buf[..len]);
            let result = match sent {
                Ok(mut r) if r.status().as_u16() == 401 => {
                    token = session.token(true).ok_or(UploadError::SignedOut)?;
                    let _ = json_of(&mut r);
                    Err((true, UploadError::SignedOut))
                }
                Ok(mut r) => step_of(&mut r),
                Err(e) => {
                    tracing::debug!(error = %e, offset, "YouTube upload chunk");
                    Err((true, UploadError::Network))
                }
            };
            match result {
                Ok(step) => break step,
                Err((true, error)) if tries + 1 < TRIES => {
                    tries += 1;
                    std::thread::sleep(Duration::from_secs(1 << tries));
                    if !progress(offset as f32 / total as f32) {
                        return Err(UploadError::Cancelled);
                    }
                    // Ask YouTube how much it has before sending again.
                    let asked = chunks
                        .put(&url)
                        .header("Authorization", &format!("Bearer {token}"))
                        .header("Content-Range", &format!("bytes */{total}"))
                        .send_empty();
                    if let Ok(mut r) = asked
                        && let Ok(step) = step_of(&mut r)
                    {
                        break step;
                    }
                    tracing::debug!(?error, tries, "YouTube upload retry");
                }
                Err((_, error)) => return Err(error),
            }
        };
        match step {
            Step::Done(id) => {
                progress(1.0);
                tracing::info!(video = %id, "YouTube upload finished");
                return Ok(id);
            }
            Step::Next(next) => offset = next.min(total),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn details() -> VideoDetails {
        VideoDetails {
            title: "Clutch <ace> #shorts".into(),
            description: "Line one\nline <two>".into(),
            tags: vec!["shorts".into(), "".into(), "big play".into()],
            privacy: Privacy::Unlisted,
            category: "20",
        }
    }

    #[test]
    fn the_request_body_carries_the_details() {
        let body = request_body(&details());
        assert_eq!(body["snippet"]["title"], "Clutch ace #shorts");
        assert_eq!(body["snippet"]["description"], "Line one\nline two");
        assert_eq!(body["snippet"]["tags"], json!(["shorts", "big play"]));
        assert_eq!(body["snippet"]["categoryId"], "20");
        assert_eq!(body["status"]["privacyStatus"], "unlisted");
        assert_eq!(body["status"]["selfDeclaredMadeForKids"], false);
    }

    #[test]
    fn long_text_is_cut_to_youtubes_limits() {
        let body = request_body(&VideoDetails {
            title: "x".repeat(150),
            description: String::new(),
            tags: (0..100).map(|i| format!("tag{i:03}")).collect(),
            privacy: Privacy::Public,
            category: "22",
        });
        assert_eq!(body["snippet"]["title"].as_str().unwrap().len(), TITLE_MAX);
        let tags = body["snippet"]["tags"].as_array().unwrap();
        let used: usize = tags.iter().map(|t| t.as_str().unwrap().len() + 1).sum();
        assert!(used <= TAGS_MAX && tags.len() > 50);
        assert_eq!(body["status"]["privacyStatus"], "public");
        // An empty title still uploads.
        let body = request_body(&VideoDetails {
            title: "  ".into(),
            ..details()
        });
        assert_eq!(body["snippet"]["title"], "Short");
    }

    fn refusal(reason: &str, message: &str) -> Value {
        json!({ "error": { "message": message, "errors": [{ "reason": reason }] } })
    }

    #[test]
    fn errors_are_mapped_to_plain_words() {
        assert_eq!(
            error_of(
                403,
                &refusal("quotaExceeded", "The request cannot be completed")
            ),
            UploadError::QuotaUsedUp
        );
        assert_eq!(
            error_of(400, &refusal("uploadLimitExceeded", "")),
            UploadError::ChannelLimit
        );
        assert_eq!(error_of(401, &Value::Null), UploadError::SignedOut);
        assert_eq!(
            error_of(
                403,
                &refusal(
                    "insufficientPermissions",
                    "Request had insufficient authentication scopes."
                )
            ),
            UploadError::SignedOut
        );
        assert_eq!(
            error_of(400, &refusal("invalidTitle", "The title is not valid")),
            UploadError::Refused("The title is not valid".into())
        );
        assert_eq!(
            error_of(418, &Value::Null),
            UploadError::Refused("error 418".into())
        );
        assert!(UploadError::QuotaUsedUp.message().contains("used up"));
        assert!(UploadError::QuotaUsedUp.offer_studio());
        assert!(!UploadError::Cancelled.offer_studio());
    }

    #[test]
    fn the_next_offset_follows_the_range() {
        assert_eq!(next_offset(None), 0);
        assert_eq!(next_offset(Some("bytes=0-8388607")), 8_388_608);
        assert_eq!(next_offset(Some("junk")), 0);
    }

    #[test]
    fn the_link_is_a_shorts_link() {
        assert_eq!(video_url("abc"), "https://youtube.com/shorts/abc");
    }
}
