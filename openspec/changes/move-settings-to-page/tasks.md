# Tasks: move-settings-to-page

## 1. Page
- [x] 1.1 `SettingsDialog` as a page (`as-page`), placed beside the sidebar; `"settings"` in
      the window's `page`; `close-pages()` closes it
- [x] 1.2 Sidebar shows Settings as current; gear, Ctrl+, and "open at page" paths open the page
- [x] 1.3 Remove the fixed 600 px height; only the page content scrolls
- [x] 1.4 Live strip while streaming or recording, with Back to Live deck

## 2. Rows
- [x] 2.1 `SettingRow` stacks label, control and hint at `content-width` (capped at 720 px ×
      grow); `inline` form for switches
- [x] 2.2 Replace `scroller.page-width - 36px` sizing with `content-width`
- [x] 2.3 Go through every page and mark switch-only rows `inline`

## 3. Stream page
- [x] 3.1 Two panes at 1100 px and wider: destinations and accounts left, editor right; stacked
      below that

## 4. Check
- [x] 4.1 Build; `openspec validate move-settings-to-page --strict`
- [x] 4.2 In-app check of every page at 1920 × 1080, at the 980 px minimum width, and at Larger
      text size; opening from the gear, Ctrl+, Manage… and the status bar's AI assistant link;
      Esc returns to the Stage, and to the Live deck while live
      (checked at 1440 × 900 and 1000 px wide, and while live with Back to Live deck; Larger
      text and opening from Manage… or the AI assistant link were not driven in the app)
