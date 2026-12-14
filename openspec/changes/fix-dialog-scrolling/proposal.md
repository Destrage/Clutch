# Change: Go live keeps its header and buttons on screen, and scrolling never gets stuck

## Why
The Go live window (stream details) has its own scrolling list of platform sections inside a
window that also scrolls when the screen is short. With the pointer over the list, the wheel only
moves the list: at its end it stops, and the Go Live, Save and Cancel buttons (below) and the
details picker (above) stay out of reach until the user moves the pointer off the list to scroll
the window itself. Depending on where the window is scrolled, either the header or the buttons
are off screen.

A check of the other dialogs found the same pattern elsewhere:
- **Stats** has its own list (up to 660 px) inside the window, so on a window shorter than about
  760 px both scroll, and the Done button scrolls away with the header.
- **Add a source** sizes its list from a guessed header height (window less 140 px), like Go live
  (window less 330 px, which doesn't count the canvas row each platform adds). With larger text
  the guess is too small and the window starts scrolling around the list.
- **Shader** code sits in a box fixed at 300 px that neither grows nor scrolls: long code runs
  past the box and can't be reached.
- Every other dialog with buttons at the bottom (first-run setup, OBS import, Share, canvas
  settings, templates, the go-live checks, sign-in, setups, recovery, game audio) scrolls as a
  whole when the window is short or the text large, and its buttons scroll away.

The pages (Settings, Clips, Automation, Montages), the inspector, the Live deck, the chat panel,
the Variables and Reactions panels and the scene, source and mixer panels have one scroll area
each, or several side by side, and are fine.

## What Changes
- **Header and buttons always visible:** in the Go live window, the top part (title, Details
  picker, canvases) and the bottom row (Ask before going live, Cancel, Save, Go Live) stay in
  place, and only the platform sections between them scroll. The list takes whatever height is
  left, so the window itself never scrolls and there is one scroll area.
- **Dialogs in general:** `Modal` gets the same layout as an option (a fixed header and footer
  around one scrolling body), and every dialog with buttons uses it, so buttons are never
  scrolled away. Stats and Add a source make their list the body instead of a second scroll
  area. A scrolling body takes the height that is really left instead of a guessed one, so
  larger text and extra rows don't break it.
- **Shader code box:** it scrolls inside its own height (or grows with the code), so all the code
  can be reached.
- **The wheel moves on at the end (safety net):** after the changes above no dialog has a scroll
  area inside another, but if one is added later, scrolling past the inner area's end scrolls the
  outer one instead of stopping. Dropdown lists keep the wheel, as they do now.

## Impact
- Affected specs: studio-ui (dialog scrolling).
- Affected code: `ui/overlays.slint` (`Modal` header/body/footer), `ui/golive.slint`
  (`StreamDetailsDialog`, `GoLiveDialog`, `GoLiveCheckDialog`), `ui/stats.slint`,
  `AddSourceDialog`, `ShaderDialog` and the other dialogs in `ui/overlays.slint`, `SignInDialog`, `ui/widgets.slint` (scroll
  hand-off for nested lists), other dialogs with action rows.
- Nothing saved changes.
