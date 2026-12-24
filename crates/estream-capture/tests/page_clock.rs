//! Pages drawn at given times, with the real browser helper (`cargo build -p estream-browser`
//! first). `measure` prints what a moving overlay costs an export; run it in release.
#![cfg(any(windows, target_os = "linux"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use estream_capture::media::browser::{PageConfig, host, new_owner};
use estream_capture::media::page_clock::{ClockedPage, frame_html, with_clock};
use estream_shm::FrameReader;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);

/// Serves `page` with the clock at `/page`, its frame at `/`, and `live` at `/live`.
fn serve(page: &str, live: &str, w: u32, h: u32) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let (page, live, frame) = (
        with_clock(page, ""),
        live.to_owned(),
        frame_html("/page", w, h),
    );
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            // Chromium opens spare connections that never send anything.
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let mut line = String::new();
            let mut reader = BufReader::new(&stream);
            let _ = reader.read_line(&mut line);
            let mut header = String::new();
            while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
                header.clear();
            }
            let body = match line.split(' ').nth(1) {
                Some("/page") => &page,
                Some("/live") => &live,
                _ => &frame,
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    base
}

/// The left edge of the box (the first opaque pixel) in row `y`.
fn edge(px: &[u8], w: u32, y: u32) -> Option<u32> {
    (0..w).find(|x| px[((y * w + x) * 4 + 3) as usize] > 200)
}

/// Three boxes that should each be at x = 100 px per second: moved by a CSS animation, by
/// `requestAnimationFrame`, and by a 10 ms timer.
const MOVING: &str = "<!doctype html><style>
html, body { margin: 0; background: transparent; }
div { position: absolute; left: 0; width: 40px; height: 40px; background: red; }
#css { top: 0; animation: go 6s linear forwards; }
#raf { top: 60px; } #timer { top: 120px; }
@keyframes go { to { transform: translateX(600px); } }
</style><div id=css></div>SCRIPTED";
const SCRIPTED: &str = "<div id=raf></div><div id=timer></div><script>
const raf = document.getElementById('raf'), timer = document.getElementById('timer');
(function f() { raf.style.left = performance.now() / 10 + 'px'; requestAnimationFrame(f); })();
const start = Date.now();
setInterval(() => { timer.style.left = (Date.now() - start) / 10 + 'px'; }, 10);
</script>";

#[test]
fn pages_show_the_time_asked_for_in_any_order() {
    let (w, h) = (800, 200);
    let times = [0.0, 0.5, 0.51, 3.0, 1.0, 5.5, 0.1, 9.0, 2.0];
    for scripted in [false, true] {
        let html = MOVING.replace("SCRIPTED", if scripted { SCRIPTED } else { "" });
        let url = serve(&html, "", w, h);
        let mut page = ClockedPage::new(format!("clock-{scripted}"), &url, w, h);
        for t in times {
            let (px, _) = page.frame_at(t, WAIT).unwrap();
            let want = (t.min(6.0) * 100.0) as i32;
            let got = edge(px, w, 20).unwrap() as i32;
            assert!((got - want).abs() <= 1, "css at {t} s: {got}, not {want}");
            if scripted && t < 6.0 {
                for (name, y) in [("raf", 80), ("timer", 140)] {
                    let got = edge(px, w, y).unwrap() as i32;
                    assert!(
                        (got - want).abs() <= 1,
                        "{name} at {t} s: {got}, not {want}"
                    );
                }
            }
        }
    }
}

#[test]
fn still_pages_are_drawn_once() {
    let (w, h) = (800, 200);
    let html = "<!doctype html><style>body { margin: 0 } div { width: 40px; height: 40px;
        background: red; animation: go 1s linear 2s both; }
        @keyframes go { to { transform: translateX(100px); } }</style><div></div>";
    let url = serve(html, "", w, h);
    let mut page = ClockedPage::new("clock-still", &url, w, h);
    let mut new_at = |t: f64| page.frame_at(t, WAIT).unwrap().1;
    assert!(new_at(0.0));
    assert!(!new_at(1.0) && !new_at(1.9), "waiting for its delay");
    assert!(new_at(2.5) && new_at(2.6), "moving");
    assert!(new_at(3.5));
    assert!(!new_at(4.0) && !new_at(60.0), "done");
}

/// A GIF of three solid frames, 200 ms each: red, green, blue.
fn gif() -> String {
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame, Rgba, RgbaImage};
    let mut bytes = Vec::new();
    {
        let mut gif = GifEncoder::new(&mut bytes);
        gif.set_repeat(Repeat::Infinite).unwrap();
        for color in [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]] {
            let picture = RgbaImage::from_pixel(40, 40, Rgba(color));
            let delay = Delay::from_numer_denom_ms(200, 1);
            gif.encode_frame(Frame::from_parts(picture, 0, 0, delay))
                .unwrap();
        }
    }
    let data: String = bytes.iter().map(|b| format!("%{b:02X}")).collect();
    format!("data:image/gif,{data}")
}

#[test]
fn animated_images_follow_the_time_asked_for() {
    let (w, h) = (800, 200);
    let html = format!(
        "<!doctype html><style>body {{ margin: 0 }} .a {{ display: block; width: 100px }}</style>
        <img class=a src=\"{}\">",
        gif()
    );
    let url = serve(&html, "", w, h);
    let mut page = ClockedPage::new("clock-gif", &url, w, h);
    // Which of red, green and blue is the strong one in the middle of the image.
    for (t, want) in [
        (0.0, 0),
        (0.25, 1),
        (0.45, 2),
        (0.65, 0),
        (0.1, 0),
        (60.5, 2),
    ] {
        let (px, _) = page.frame_at(t, WAIT).unwrap();
        let at = ((50 * w + 50) * 4) as usize;
        let strong: Vec<usize> = (0..3).filter(|c| px[at + c] > 200).collect();
        assert_eq!(strong, [want], "at {t} s: {:?}", &px[at..at + 4]);
    }
    // Between two frames of the GIF nothing is drawn again.
    page.frame_at(1.21, WAIT).unwrap();
    assert!(!page.frame_at(1.35, WAIT).unwrap().1);
}

/// Counts the frames of an ordinary page running on the wall clock.
struct Live {
    frames: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    owner: u64,
}

impl Live {
    fn start(url: String) -> Self {
        let (frames, stop) = (
            Arc::new(AtomicU32::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        let owner = new_owner();
        let css = String::new();
        host().set_page(
            "live",
            owner,
            PageConfig {
                url,
                width: 1920,
                height: 1080,
                fps: 60,
                css,
            },
        );
        let (f, s) = (frames.clone(), stop.clone());
        std::thread::spawn(move || {
            let mut reader = None;
            let mut buf = Vec::new();
            while !s.load(Ordering::Relaxed) {
                if reader.is_none()
                    && let Some((p, ..)) = host().page("live")
                    && let Some((name, w, h)) = p.video
                {
                    reader = FrameReader::open(&name, w, h).ok();
                }
                if reader.as_mut().is_some_and(|r| r.read(&mut buf)) {
                    f.fetch_add(1, Ordering::Relaxed);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        Self {
            frames,
            stop,
            owner,
        }
    }

    fn rate(&self, during: impl FnOnce()) -> f64 {
        let (from, start) = (self.frames.load(Ordering::Relaxed), Instant::now());
        during();
        f64::from(self.frames.load(Ordering::Relaxed) - from) / start.elapsed().as_secs_f64()
    }
}

#[test]
#[ignore = "a measurement: cargo test --release --test page_clock measure -- --ignored --nocapture"]
fn measure() {
    let (w, h) = (1080, 1920);
    // A logo-like card with a shadow and a gradient; the last case also moves a full-size layer.
    let card = "<!doctype html><style>html, body { margin: 0; background: transparent; }
        .c { position: absolute; left: 60px; top: 60px; width: 300px; height: 300px;
        border-radius: 60px; background: linear-gradient(45deg, #f3a, #40f);
        box-shadow: 0 0 60px #f3a; ANIM }
        .f { position: absolute; inset: 0; border: 30px solid #f3a; box-sizing: border-box; FULL }
        @keyframes go { 50% { transform: translate(400px, 900px) rotate(180deg) scale(1.6); } }
        @keyframes glow { 50% { opacity: 0.3; } }
        </style><div class=c></div>";
    let moving = card.replace("ANIM", "animation: go 2s ease-in-out infinite;");
    let cases = [
        ("still", card.replace("ANIM", "")),
        (
            "first 2 s",
            card.replace("ANIM", "animation: go 2s ease-in-out;"),
        ),
        ("always moving", moving.clone()),
        (
            "always moving, full size",
            format!("{moving}<div class=f></div>")
                .replace("FULL", "animation: glow 1s linear infinite;"),
        ),
    ];
    let live_html = "<!doctype html><style>body { margin: 0 } div { width: 400px; height: 400px;
        background: #0cf; animation: go 2s linear infinite; }
        @keyframes go { 50% { transform: translateX(1200px); } }</style><div></div>";
    let live = Live::start(serve("", live_html, w, h) + "live");
    std::thread::sleep(Duration::from_secs(4));
    println!(
        "live page alone: {:.1} fps",
        live.rate(|| std::thread::sleep(Duration::from_secs(4)))
    );
    // Ten seconds of a 60 fps short per case.
    const FRAMES: u32 = 600;
    for (i, (name, html)) in cases.iter().enumerate() {
        let url = serve(&html.replace("FULL", ""), "", w, h);
        let mut page = ClockedPage::new(format!("measure-{i}"), &url, w, h);
        page.frame_at(0.0, WAIT).unwrap();
        let mut waits: Vec<f64> = Vec::new();
        let mut drawn = 0;
        let rate = live.rate(|| {
            for n in 0..FRAMES {
                let start = Instant::now();
                let (_, new) = page.frame_at(f64::from(n) / 60.0, WAIT).unwrap();
                drawn += u32::from(new);
                waits.push(start.elapsed().as_secs_f64() * 1000.0);
            }
        });
        let total: f64 = waits.iter().sum::<f64>() / 1000.0;
        waits.sort_by(f64::total_cmp);
        println!(
            "{name}: {total:.2} s for 10 s ({drawn} drawn), median {:.1} ms, p99 {:.1} ms; live page {rate:.1} fps",
            waits[300], waits[594]
        );
    }
    live.stop.store(true, Ordering::Relaxed);
    host().remove_page("live", live.owner);
}
