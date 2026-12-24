# Design: overlays for shorts

## Context
- `Renderer` (estream-montage) draws any timeline time `t`; preview and export share it.
  Preview seeks freely, and export runs as fast as the machine allows, not in real time.
- Browser pages run in the CEF helper on the wall clock. The newest frame arrives through shared
  memory with nothing that says which moment it shows. Copying that into an export would give
  stuttering or wrongly timed animation.

## Decisions

### The page follows the short's clock
Overlay pages are served with a clock script ahead of their own scripts. It replaces
`performance.now`, `Date`, `requestAnimationFrame` and timers with a clock Clutch sets, and
pauses CSS and Web Animations and sets their `currentTime`. Clutch sends "show time `t`".
- Going back in time works directly for CSS and Web Animations. A page that uses timers or
  `requestAnimationFrame` is reloaded and run forward to `t`.
- Shipped overlays use CSS animations only.

### Each frame says which time it shows
The page is made a few pixels taller than the short. The clock script draws the request's number
there as black and white cells. The renderer reads the number, crops the strip off, and in an
export waits until the number is the one it asked for. The preview doesn't wait: it draws the
newest frame.
- Alternative: CEF's external begin frames. They control when a frame is made but not what time
  the page thinks it is, so the clock script would still be needed. Kept as an addition if task 1
  shows waiting is too slow.
- Alternative: record the overlay to a file first. A 35 s 1080x1920 layer at 60 fps is about
  17 GB uncompressed, and every changed setting would need a new recording.

### Still parts are free
After each step the page reports how long nothing will change (no running animations, timers or
frame callbacks). The renderer keeps the uploaded texture for that time without asking again.
Corner logo with no animation costs one page frame per export.

### Layering
`estream-montage` doesn't know about pages. `Renderer` takes a layer source (a trait: the picture
for time `t`, waiting or not), which the app implements with the browser host and overlay server.
Order is video, overlay, titles, then the end fade over all of them. The overlay's time starts at
0 where it first shows. Over the clip only, it covers the content segment and fades with the
transitions into and out of it.

### What is stored
`overlay: Option<Overlay { page, values, span }>` in `ShortTemplate`, copied into the `Montage`.
`page` is `template:shorts/<name>/index.html` or a file path, as for stream template pages.
`values` are copies, with `{title}`, `{game}` and `{date}` filled in when the short is made. A
later change to a stream variable doesn't alter saved shorts.

### Failures
A page that is missing, fails to load, or doesn't answer within 5 seconds (20 for the first
picture, which includes starting the browser) stops the export with the reason and an "Export
without overlay" button. In the montage editor, removing the overlay does the same. Clutch never leaves the logo out silently.

## Risks
- **Export time.** The helper paints at most 60 times a second, so a constantly moving overlay
  limits export to about real time or slower. Target: a 35 s 1080x1920 short whose overlay moves
  throughout adds no more than 70 s. If task 1 misses it, try external begin frames before going on.
- **Streaming at the same time.** Overlay pages share the helper with browser sources on air.
  Task 1 also checks that live pages keep their frame rate during an export.

## Measured (task 1, 2026-12-25)
Release build, 1080x1920 at 60 fps, 600 frames (10 s of a short), one run on the maintainer's PC
with the installed Clutch and its replay buffer running. This is the wait for the page alone, not
a whole export. "Live page" is a second 1920x1080 page animating at 60 fps in the same helper;
alone it ran at 58.0 fps.

| Overlay | Page frames drawn | Wait for 10 s | For a 35 s short | Live page |
|---|---|---|---|---|
| Still | 1 (before the timed part) | 0 s | about 0 s | too short to measure |
| Moves for the first 2 s | 121 | 3.5 s | 3.5 s | 53.9 fps |
| Always moving | 600 | 16.1 s | about 56 s | 55.7 fps |
| Always moving, full-size layer | 600 | 17.9 s | about 63 s | 51.7 fps |

- The 70 s target is met, narrowly for the last case. The 35 s figures are scaled up, not timed.
- Live pages lose 2 to 6 fps while a moving overlay is exported. Decided: every export (montages
  too) slows down while streaming or recording, to at most 20 frames a second and resting at least
  half the time (`export_pace.rs`).
- The clock was right to within a pixel at every time asked for, forward and back, for CSS
  animations, `requestAnimationFrame` and timers.
- Animated image files (GIF, APNG, animated WebP) ran on the wall clock. The page clock now decodes
  them up front and draws the frame for the page's time, up to 600 frames per file.
