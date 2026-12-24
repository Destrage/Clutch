//! Pages drawn at a given time instead of the wall clock (overlays of shorts), so the preview
//! can seek and an export gets exactly the picture of each frame however long it takes.
//!
//! The page loads inside a frame ([`frame_html`]) with a clock script ahead of its own scripts
//! ([`with_clock`]). [`ClockedPage`] asks for a time; the frame shows it and draws the request's
//! number in a strip under the page, in the same browser frame. A picture is used only when the
//! strip carries the number asked for, and the strip is cut off.

use crate::media::browser::{HelperState, PageConfig, host, new_owner};
use estream_shm::FrameReader;
use std::time::{Duration, Instant};

/// Side of a strip cell in pixels (also the strip's height). 96 of them fit under a page 720
/// wide, the narrowest short.
const CELL: u32 = 7;
/// Three 32-bit words: the request, still-until (ms), and a check.
const CELLS: u32 = 96;
/// The narrowest page the strip fits under.
pub const MIN_WIDTH: u32 = CELL * CELLS;
/// Ask again when a request got no answer for this long (the helper may have restarted).
const ASK_AGAIN: Duration = Duration::from_millis(1000);

const CLOCK_JS: &str = include_str!("page_clock.js");
const FRAME_HTML: &str = include_str!("page_clock.html");

/// `html` with the clock script, then `extra` markup, ahead of every script of its own.
pub fn with_clock(html: &str, extra: &str) -> String {
    let script = format!("<script>{CLOCK_JS}</script>{extra}");
    // After the doctype: a script before it would put the page in quirks mode.
    let start = html.len()
        - html
            .trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n'])
            .len();
    let rest = &html[start..];
    let at = if rest
        .get(..9)
        .is_some_and(|d| d.eq_ignore_ascii_case("<!doctype"))
    {
        rest.find('>').map_or(start, |i| start + i + 1)
    } else {
        start
    };
    format!("{}{script}{}", &html[..at], &html[at..])
}

/// The document that holds `page` (an address on the same server) at `width`x`height`.
pub fn frame_html(page: &str, width: u32, height: u32) -> String {
    let config = serde_json::json!({
        "page": page, "width": width, "height": height, "cell": CELL,
    });
    // `<` can't close the script early.
    let config = config.to_string().replace('<', "\\u003c");
    FRAME_HTML.replace("/*CONFIG*/null", &config)
}

/// What the strip under a picture says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    request: u32,
    /// Milliseconds; `u32::MAX` means the picture never changes again.
    still_until: u32,
}

/// Reads the strip in the last rows of a `width`-wide RGBA picture whose page is `height` high.
fn read_stamp(rgba: &[u8], width: u32, height: u32) -> Option<Stamp> {
    let row = (height + CELL / 2) as usize * width as usize * 4;
    let mut words = [0u32; 3];
    for i in 0..CELLS as usize {
        let x = i * CELL as usize + CELL as usize / 2;
        let px = rgba.get(row + x * 4..row + x * 4 + 4)?;
        if px[3] != 255 {
            return None;
        }
        words[i / 32] |= u32::from(px[1] > 127) << (i % 32);
    }
    let [request, still_until, check] = words;
    (check == request ^ still_until ^ 0x5a5a_5a5a).then_some(Stamp {
        request,
        still_until,
    })
}

/// Why a page couldn't be drawn.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ClockError {
    #[error("{0}")]
    Page(String),
    #[error("the page didn't answer in time")]
    Timeout,
}

/// What [`ClockedPage::newest`] has so far.
pub struct Newest<'a> {
    /// Straight-alpha RGBA.
    pub rgba: &'a [u8],
    /// Differs from the picture returned before.
    pub new: bool,
    /// Is the picture of the time asked for.
    pub current: bool,
}

/// A page that shows the times it's asked for.
pub struct ClockedPage {
    id: String,
    owner: u64,
    width: u32,
    height: u32,
    reader: Option<(String, FrameReader)>,
    generation: u64,
    buffer: Vec<u8>,
    /// Frames are read here first, so `buffer` stays a whole answered picture.
    spare: Vec<u8>,
    request: u32,
    /// The time asked for by `request` (ms), while it has no answer.
    waiting: Option<f64>,
    asked: Option<Instant>,
    /// When the request `newest` waits for was made.
    since: Instant,
    /// The time range (ms) `buffer` holds the picture of, once it has one.
    shown: Option<(f64, f64)>,
}

impl ClockedPage {
    /// Opens `url`, which must serve [`frame_html`] for this size. `id` must not clash with
    /// source ids.
    pub fn new(id: impl Into<String>, url: &str, width: u32, height: u32) -> Self {
        let id = id.into();
        let width = width.max(MIN_WIDTH);
        let owner = new_owner();
        host().set_page(
            &id,
            owner,
            PageConfig {
                url: url.to_owned(),
                width,
                height: height + CELL,
                fps: 60,
                css: String::new(),
            },
        );
        Self {
            id,
            owner,
            width,
            height,
            reader: None,
            generation: 0,
            buffer: Vec::new(),
            spare: Vec::new(),
            request: 0,
            waiting: None,
            asked: None,
            since: Instant::now(),
            shown: None,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn holds(&self, t: f64) -> bool {
        self.shown
            .is_some_and(|(from, to)| t == from || (t >= from && t < to))
    }

    /// Asks for `t` (ms) as a new request.
    fn ask(&mut self, t: f64) {
        self.request = self.request.wrapping_add(1);
        self.waiting = Some(t);
        self.asked = None;
    }

    /// Sends the waiting request when it's due and reads its answer. Whether a new picture is
    /// in `buffer`.
    fn pump(&mut self) -> Result<bool, ClockError> {
        let Some(t) = self.waiting else {
            return Ok(false);
        };
        if let Some((page, helper, generation)) = host().page(&self.id) {
            if let Some(e) = page.error {
                return Err(ClockError::Page(e));
            }
            if let HelperState::Missing(e) = helper {
                return Err(ClockError::Page(e));
            }
            if generation != self.generation {
                self.generation = generation;
                self.reader = None;
                self.asked = None;
            }
            if page.loaded && self.asked.is_none_or(|a| a.elapsed() > ASK_AGAIN) {
                host().show(&self.id, self.request, t);
                self.asked = Some(Instant::now());
            }
            if let Some((name, w, h)) = page.video
                && (w, h) == (self.width, self.height + CELL)
                && self.reader.as_ref().is_none_or(|(n, _)| *n != name)
            {
                self.reader = FrameReader::open(&name, w, h).ok().map(|r| (name, r));
            }
        }
        let Some((_, reader)) = &mut self.reader else {
            return Ok(false);
        };
        if !reader.read(&mut self.spare) {
            return Ok(false);
        }
        let Some(stamp) =
            read_stamp(&self.spare, self.width, self.height).filter(|s| s.request == self.request)
        else {
            return Ok(false);
        };
        let until = match stamp.still_until {
            u32::MAX => f64::INFINITY,
            ms => f64::from(ms),
        };
        std::mem::swap(&mut self.buffer, &mut self.spare);
        self.shown = Some((t, until));
        self.waiting = None;
        Ok(true)
    }

    /// The straight-alpha RGBA picture at `seconds`, waiting for the page to draw it, and
    /// whether it differs from the one returned before.
    pub fn frame_at(
        &mut self,
        seconds: f64,
        timeout: Duration,
    ) -> Result<(&[u8], bool), ClockError> {
        let t = seconds.max(0.0) * 1000.0;
        if self.holds(t) {
            return Ok((self.pixels(), false));
        }
        self.ask(t);
        let started = Instant::now();
        while !self.pump()? {
            if started.elapsed() > timeout {
                return Err(ClockError::Timeout);
            }
            std::thread::sleep(Duration::from_micros(500));
        }
        Ok((self.pixels(), true))
    }

    /// The newest picture there is, asking for the one at `seconds` without waiting. `None`
    /// before the first; an error when a request gets no answer within `timeout`.
    pub fn newest(
        &mut self,
        seconds: f64,
        timeout: Duration,
    ) -> Result<Option<Newest<'_>>, ClockError> {
        let t = seconds.max(0.0) * 1000.0;
        let mut new = self.pump()?;
        if self.waiting.is_none() && !self.holds(t) {
            // One request at a time, so a slow page isn't flooded.
            self.ask(t);
            self.since = Instant::now();
            new |= self.pump()?;
        }
        if self.waiting.is_some() && self.since.elapsed() > timeout {
            return Err(ClockError::Timeout);
        }
        let current = self.holds(t);
        Ok(self.shown.is_some().then(|| Newest {
            rgba: self.pixels(),
            new,
            current,
        }))
    }

    fn pixels(&self) -> &[u8] {
        &self.buffer[..self.width as usize * self.height as usize * 4]
    }
}

impl Drop for ClockedPage {
    fn drop(&mut self) {
        host().remove_page(&self.id, self.owner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_goes_after_the_doctype_and_before_everything_else() {
        let out = with_clock("\n<!DOCTYPE html>\n<script>mine()</script>", "");
        assert!(out.starts_with("\n<!DOCTYPE html><script>"));
        assert!(out.find("__clutchClock") < out.find("mine()"));
        assert!(with_clock("<p>é</p>", "").starts_with("<script>"));
        assert!(with_clock("", "").starts_with("<script>"));
    }

    #[test]
    fn a_page_address_cant_close_the_script() {
        let out = frame_html("/x</script><b>", 1080, 1920);
        assert!(!out.contains("/x</script>"));
        assert!(!out.contains("/*CONFIG*/"));
    }

    #[test]
    fn stamps_are_read_and_checked() {
        let (w, h) = (MIN_WIDTH, 4);
        let (request, still_until) = (0x8000_0007u32, u32::MAX);
        let words = [request, still_until, request ^ still_until ^ 0x5a5a_5a5a];
        let mut px = vec![0u8; (w * (h + CELL) * 4) as usize];
        assert_eq!(read_stamp(&px, w, h), None, "nothing drawn yet");
        for y in h..h + CELL {
            for x in 0..w {
                let i = (x / CELL) as usize;
                let on = (words[i / 32] >> (i % 32)) & 1 == 1;
                let at = ((y * w + x) * 4) as usize;
                px[at..at + 4].copy_from_slice(&if on { [255; 4] } else { [0, 0, 0, 255] });
            }
        }
        assert_eq!(
            read_stamp(&px, w, h),
            Some(Stamp {
                request,
                still_until
            })
        );
        // One wrong cell: the check no longer fits.
        let at = ((h + CELL / 2) * w * 4) as usize + (CELL / 2) as usize * 4;
        px[at..at + 3].fill(0);
        assert_eq!(read_stamp(&px, w, h), None);
    }
}
