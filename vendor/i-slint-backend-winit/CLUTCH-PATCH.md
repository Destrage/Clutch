# i-slint-backend-winit 1.18.1, patched for Clutch

Unmodified i-slint-backend-winit 1.18.1 from crates.io (used under the Slint Royalty-free
license, see `LICENSES/`), except for one change in `frame_throttle.rs`:

- The timer-based frame throttle (used everywhere except Wayland and Apple platforms) asked
  winit for a redraw and then checked whether a redraw was still pending. winit delivers
  `RedrawRequested` later, so it always was: the timer ran one more tick and asked winit
  again, and since `RedrawRequested` always draws, every requested frame was drawn twice.
  The timer now checks before asking and stops once the frame has been drawn.

Measured in Clutch (a preview picture 5 times a second): 9.7 redraws a second before, 2 per
picture.

Remove this patch (the `[patch.crates-io]` entry in the workspace `Cargo.toml` and this
folder) once Slint ships a winit backend that draws each requested frame once.
