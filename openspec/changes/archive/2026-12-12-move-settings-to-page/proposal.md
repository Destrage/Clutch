# Change: Settings as a page

## Why
Settings opens as a fixed 820 × 600 px card over the studio. On a 1920 × 1080 screen it uses less
than half the window, and every page scrolls inside the small box. Each setting row gives its
label and hint a fixed 170 px column, so a hint such as the YouTube feed note wraps into four or
five lines while the control beside it stays mostly empty. Testers describe it as crammed.

Settings is also the only sidebar section that isn't a page: Clips, Montages, Chat and Automation
replace the studio beside the sidebar, while the sidebar's Settings button opens a popup and is
never shown as the current section.

## What Changes
- **A page, not a popup:** Settings opens beside the sidebar like Clips and Automation, fills
  the window, and the sidebar shows Settings as the current section. The top bar's gear, Ctrl+,
  and every "open Settings at page X" path open the page. Esc, Done or another section leaves it
  and returns to where the user was (the Stage, or the Live deck while live).
- **Rows that breathe:** a setting's label sits on its own line, the control goes under it, and
  the hint goes under the control, all at the content width. On/off settings keep the label and
  switch on one line, with the hint under them. Form content is capped at a readable width so
  fields don't stretch across a wide screen.
- **Two panes on the Stream page:** on wide windows the destinations list sits on the left and the
  selected destination's editor on the right. On narrow windows the list stays above the editor,
  as now.
- **No fixed height:** pages use the window's height and scroll only when their content is taller.
- **Live stays visible:** while streaming or recording, the Settings page shows a slim strip at
  the top with the on-air state and time and a "Back to Live deck" button, because the page
  covers the top bar.
- The page list, keyboard use (Up/Down between pages, Esc to leave) and reopening at the last page
  work as now.

## Impact
- Affected specs: studio-ui.
- Affected code: `apps/estream/ui/overlays.slint` (`SettingsDialog`, `SettingRow`,
  `DestinationEditor`), `apps/estream/ui/app.slint` (page switching, `close-pages`),
  `apps/estream/ui/sidebar.slint` (Settings as current), `apps/estream/src/app.rs` (opening and
  closing Settings).
- No setting moves, changes meaning or is migrated.
- Related pending change: `split-settings-pages` added the page list. This change keeps it.
