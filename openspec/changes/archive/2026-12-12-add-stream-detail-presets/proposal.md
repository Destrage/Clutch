# Change: Named stream details within a setup

## Why
Each setup keeps one set of go-live details per destination (title, description, category, tags,
privacy, latency). A streamer who plays one game in several ways, such as Apex ranked, Apex
Wildcard, or Apex with friends, has to retype those details every time they switch, because the
setup only remembers the last set. They want to save a set under a name and pick it again later.

## What Changes
- **Named details in a setup.** A setup holds one or more named sets of stream details, for
  example "Wildcard" and "Ranked". A set holds the details for every destination with a connected
  account (YouTube broadcast details, Twitch and Kick channel details), like the setup's details
  do today.
- **Picker in the Go live window.** A **Details** dropdown at the top of the Go live window (also
  shown for Stream details and for Edit details while live) lists the open setup's sets. Choosing
  one fills every section from it. Next to it:
  - **Save** writes the window's details to the chosen set (as Save does today).
  - **Save as new…** asks for a name and saves the window's details as a new set, which becomes
    the chosen one.
  - **Rename…** and **Delete** act on the chosen set. A setup always keeps at least one set, so
    the last one can't be deleted.
- **The setup remembers its choice.** Going live or saving makes that set the setup's chosen one.
  The next Go live window, and hotkey, macro and remote starts, use it.
- **While live.** Choosing a set in Edit details and clicking Save applies it to the live stream
  without reconnecting, on what each platform allows to change while live: title, description,
  category and privacy on YouTube; title, category, tags and language on Twitch; title and
  category on Kick. YouTube latency stays as the stream started (as today).
- **Carried over.** A setup's existing details become its first set, named "Default". Renaming or
  deleting a setup renames or deletes its sets, as today.

## Out of scope
- Per-setup stream encoder settings (bitrate, encoder, canvas). Those stay on the destination.
- A macro action or remote-control request that switches the chosen set. Can follow later.
- Sharing sets between setups. A set belongs to one setup.

## Impact
- Affected specs: streaming (MODIFIED "Stream details per setup", "Saving stream details"; ADDED
  "Named stream details").
- Affected code: `apps/estream` (`settings.rs` storage and migration, `golive.rs` filling and
  saving, `app.rs` handlers and setup rename/delete, `ui/golive.slint` picker and name dialog).
