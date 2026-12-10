## 1. Selection
- [x] 1.1 `LiveRow` gains `included: bool`; rows fill it from `DestinationConfig::enabled` and
      drop the "not included in Go Live" text
- [x] 1.2 `LivePanel` shows a checkbox per row; a `include(int, bool)` callback reaches a
      `live-include` action that sets `enabled`, saves settings and refreshes the rows and the
      Settings → Stream list

## 2. Starting several
- [x] 2.1 `details_only` becomes `Vec<usize>`; a details window opened for several destinations
      starts each one not skipped when it closes
- [x] 2.2 `start_destinations(&[usize], lines)`: with no stream, one `MultiStream::start` for all;
      while live, `add_destination` / `restart_destination` for each, one toast for all
- [x] 2.3 Footer button: offline "Go live on N" runs Go Live (disabled with "Pick destinations"
      at N = 0); live "Start N selected" for ticked rows that are off, hidden when there are none

## 3. Checks
- [x] 3.1 Unit test: rows report `included`; toggling saves and survives a reload
- [ ] 3.2 Build, then check the panel in the app: tick two of four, Go live on 2 starts those two;
      while live, tick a third and Start 1 selected adds it without restarting the others
- [x] 3.3 `openspec validate add-live-panel-selection --strict`
