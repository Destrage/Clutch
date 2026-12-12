# Design: move-settings-to-page

## Page mechanics
`Modal` already supports `as-page: true` (full size, no scrim, no card), which Clips, Montages
and Automation use. `SettingsDialog` switches to it:

- `app.slint` positions it like the other pages (`x: sidebar-width`, `width: root.width -
  sidebar-width`) and adds `settings-open` to the `page` property (`"settings"`), so the sidebar
  highlights Settings and `close-pages()` closes it.
- The sidebar's Settings `NavItem` gets `current: root.page == "settings"`.
- The fixed `height: 600px` on the page row goes. The row fills the height under the page header,
  and only the right side scrolls.
- Esc and Done call `dismiss`, which returns to the Studio section. While live that's the Live
  deck, because `deck-visible` is unchanged.

## Live strip
Pages are drawn above the Live deck and cover the top bar. When `stream-state != 0` or
`recording`, the Settings page shows a 36 px strip above its header:
`[● LIVE 1:02:33] [● REC 0:45:10] ... [Back to Live deck]`. It reuses the on-air badge from
`improve-live-guardrails` if that lands first. Otherwise it shows the stream time with the live
colour. The strip only shows state and has no End stream button, so ending stays on the deck.

## Row layout
`SettingRow` (used about 70 times) changes once and every page follows:

```
Label                                   (font-m, text)
[ control ............................ ]  (up to the content width)
Hint text runs here at the content width  (font-xs, text-faint)
```

- Content width: `min(page-width - 2 × padding, 720px × Theme.grow)`. Left-aligned next to the
  page list, so the eye doesn't travel across a 1700 px window.
- Rows with only a switch (`SettingRow` holding a `Toggle`) get `inline: true`: label left,
  switch right, hint below.
- The about 28 places that size text with `scroller.page-width - 36px` switch to the new
  `content-width`.

## Stream page in two panes
When the page is at least 1100 px wide (times `Theme.grow`):
- left 300 px: the destination rows (switch, name, protocol badge, state mark), Add destination,
  and the connected accounts;
- right: `DestinationEditor` for the selected destination, at the content width.

Below that width the current stacked layout stays. The selected destination is the existing
`form` index, so no new state is needed.

## Performance page
The profile cards already pick one row or two from `page-width`. With the wider page they show in
one row at common sizes. No change is needed beyond the content width.

## Accessibility
The page keeps `accessible-role: tab-list` on the page list, and focus moves to the list when the
page opens. The live strip's button is a normal `Button` with a label.
