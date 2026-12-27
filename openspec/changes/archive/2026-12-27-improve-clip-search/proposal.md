# Change: Better clip search, and sorting

## Why
Search in the Clips view only looks at titles, and the order is always newest first, so an older clip
is hard to find once there are many. When nothing matches, the page says "No clips yet", as if the
library were empty. The filters also have faults:
- Game and tag filters are kept by list position, so a new game or tag can switch the filter to a
  different one.
- A selected clip that the search hides loses its details pane but can keep playing.

## What Changes
- **Search more than titles.** Search also looks at the game, tags and events in a clip ("double
  kill"). With several words, all of them must match, in any order.
- **Sort.** A Sort choice: Newest, Oldest, Longest, Shortest, Largest, Title A–Z. It is remembered,
  separately for Clips and Recordings. Shift+click ranges follow the order shown.
- **Result line.** While a search or filter is on, a line shows "12 of 84 clips" with a
  "Clear filters" button.
- **Honest empty state.** When clips exist but none match, the page says so and offers
  "Clear filters".
- **Ctrl+F** moves the keyboard to the search field.
- **Filters stay put.** Game and tag filters are kept by name. If the last clip with that game or
  tag goes away, the filter goes back to all.
- **Hidden selection closes.** When the search or a filter hides the selected clip, its player stops
  and its details close. A title being typed is saved first.

Search text and filters still start empty each time Clutch opens. The montage clip picker is not
part of this change.

## Impact
- Affected specs: `clips`
- Affected code: `apps/estream/src/app.rs`, `src/clips.rs`, `src/settings.rs`, `ui/clips.slint`,
  `ui/types.slint`
