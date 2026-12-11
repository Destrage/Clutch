## ADDED Requirements

### Requirement: Named stream details
A setup SHALL hold one or more named sets of stream details, each with the details for every
destination with a connected account, and one chosen set. The Go live window, Stream details and
Edit details SHALL show a Details dropdown with the open setup's sets, and choosing a set SHALL
fill every section from it.

#### Scenario: Switching sets
- **WHEN** the user opens the Go live window in the Apex setup and chooses "Default" in Details
- **THEN** every section is filled with the "Default" details, on YouTube, Twitch and Kick

### Requirement: Managing named stream details
The Details dropdown SHALL offer Save as new, which saves the window's details under a new name
and chooses that set, and Rename and Delete for the chosen set. A setup SHALL always keep at least
one set. Set names SHALL be unique within a setup, ignoring case.

#### Scenario: Saving a second set
- **WHEN** the user in the Apex setup, with its set "Default" titled "Apex ranked", changes the
  title to "Apex Wildcard, just for fun", clicks Save as new and names it "Wildcard"
- **THEN** the setup has the sets "Default" and "Wildcard", "Wildcard" is chosen, and "Default"
  still holds "Apex ranked"

#### Scenario: Renaming a set
- **WHEN** the user renames "Wildcard" to "Wildcard nights"
- **THEN** the dropdown shows "Wildcard nights" with the same details, still chosen

#### Scenario: Name already used
- **WHEN** the user saves a new set or renames one to "default" in a setup that has "Default"
- **THEN** Clutch says the name is already used and changes nothing

#### Scenario: Deleting a set
- **WHEN** the user deletes the chosen set "Wildcard nights"
- **THEN** it is removed and the first remaining set is chosen and filled in

#### Scenario: Last set
- **WHEN** the setup has only one set
- **THEN** Delete is unavailable

#### Scenario: Applying a set while live
- **WHEN** the user is live in the Apex setup, opens Edit details, chooses "Default" and clicks Save
- **THEN** Clutch applies its title, description, category and privacy on YouTube, and its
  details on Twitch and Kick, without reconnecting, keeps YouTube's latency, and "Default" becomes
  the chosen set

#### Scenario: Setup details become the first set
- **WHEN** a user whose setups have saved details starts this version for the first time
- **THEN** each such setup has one set named "Default" holding those details, chosen

## MODIFIED Requirements

### Requirement: Stream details per setup
Each setup SHALL keep its own go-live details for each destination, in its named sets. Going live
and Save SHALL store the details in the open setup's chosen set. The Go live window SHALL pre-fill
each section from the open setup's chosen set, and only without it from the channel's current
details or the destination's last details. Hotkey, macro and remote starts SHALL use the open
setup's chosen set.

#### Scenario: Switching games
- **WHEN** the user went live with the Apex setup titled "Apex with friends" in category Apex
  Legends, switches to the PUBG setup that was saved with "PUBG squads" in category PUBG, and
  clicks Go Live
- **THEN** the window shows "PUBG squads" and PUBG on Twitch and Kick, and PUBG's YouTube title and
  description

#### Scenario: Switching back
- **WHEN** the user then switches back to the Apex setup and clicks Go Live
- **THEN** the window shows "Apex with friends" and Apex Legends again, although the channels still
  show PUBG

#### Scenario: Setup without details
- **WHEN** the user opens a new setup that has never been saved or streamed with
- **THEN** the window pre-fills from the channel's current details, else the destination's last
  details, as before, with Normal latency, and Details shows one set named "Default"

#### Scenario: Hotkey start
- **WHEN** the user starts the stream with a hotkey in the PUBG setup, whose chosen set is
  "Squads"
- **THEN** Clutch applies the "Squads" details on every connected platform before the video starts

#### Scenario: Existing details carried over
- **WHEN** a user with remembered details starts this version for the first time
- **THEN** the Go live window fills in as before, and going live keeps the details in the open
  setup's chosen set

#### Scenario: Broadcast waiting on YouTube
- **WHEN** the PUBG setup's chosen set has YouTube details with Normal latency and YouTube Studio
  has a broadcast waiting on the key, copied from the last Apex stream with Ultra-low latency
- **THEN** the window chooses that broadcast with the set's title, description, privacy,
  category and Normal latency, and keeps the broadcast's auto-start

### Requirement: Saving stream details
The Go live window SHALL offer Save, which stores the details in the open setup's chosen set and
closes without changing anything on the platforms or starting the stream. While offline, Stream
details SHALL open the same window with Save only.

#### Scenario: Preparing a setup ahead of time
- **WHEN** the user opens Stream details in the PUBG setup while offline, enters a title and
  category, and clicks Save
- **THEN** the window closes, nothing changes on Twitch, Kick or YouTube, and the next Go live in
  that setup is filled with them

#### Scenario: Setup renamed
- **WHEN** the user renames the PUBG setup to "PUBG squads"
- **THEN** its sets and its chosen set move with it

#### Scenario: Setup deleted
- **WHEN** the user deletes a setup
- **THEN** its sets are removed, and the other setups' sets are unchanged
