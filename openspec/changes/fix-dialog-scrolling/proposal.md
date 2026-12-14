# Change: Go live keeps its header and buttons on screen, and scrolling never gets stuck

## Why
The Go live window (stream details) has its own scrolling list of platform sections inside a
window that also scrolls when the screen is short. With the pointer over the list, the wheel only
moves the list: at its end it stops, and the Go Live, Save and Cancel buttons (below) and the
details picker (above) stay out of reach until the user moves the pointer off the list to scroll
the window itself. Depending on where the window is scrolled, either the header or the buttons
are off screen.

## What Changes
- **Header and buttons always visible:** in the Go live window, the top part (title, Details
  picker, canvases) and the bottom row (Ask before going live, Cancel, Save, Go Live) stay in
  place, and only the platform sections between them scroll. The list takes whatever height is
  left, so the window itself never scrolls and there is one scroll area.
- **Dialogs in general:** `Modal` gets the same layout as an option (a fixed header and footer
  around one scrolling body) and dialogs with action buttons use it, so buttons are never scrolled
  away.
- **The wheel moves on at the end:** where a scroll area still sits inside another (a long
  description box, lists inside settings), scrolling past the inner area's end scrolls the outer
  one instead of stopping.

## Impact
- Affected specs: studio-ui (dialog scrolling).
- Affected code: `ui/overlays.slint` (`Modal` header/body/footer), `ui/golive.slint`
  (`StreamDetailsDialog`, `GoLiveDialog`, `GoLiveCheckDialog`), `ui/widgets.slint` (`TextArea`
  and list scroll areas: pass the wheel on at the end), other dialogs with action rows.
- Nothing saved changes.
