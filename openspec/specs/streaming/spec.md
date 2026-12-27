# streaming Specification

## Purpose
Sending the program to streaming destinations over RTMP(S), SRT, RIST and WHIP, one or many at once, with reconnects and protected stream keys.

## Requirements

### Requirement: Live Streaming
The system SHALL stream the program canvas to one or more destinations at the same time. Each
destination uses RTMP, RTMPS, SRT, RIST or WHIP (chosen by its URL) and has its own key, codec,
bitrate, audio and reconnect settings.

#### Scenario: RTMP stream
- **WHEN** the user goes live to an RTMP server with a stream key
- **THEN** the server receives H.264 (or HEVC/AV1 via Enhanced RTMP) video and AAC audio at the
  canvas resolution and frame rate

#### Scenario: SRT stream
- **WHEN** the destination URL starts with `srt://`
- **THEN** the stream is sent as MPEG-TS over SRT

#### Scenario: Two platforms at once
- **WHEN** two destinations are enabled and the user goes live
- **THEN** both servers receive the stream

#### Scenario: Shared encoder
- **WHEN** two destinations have identical encoder settings
- **THEN** a single video encoder feeds both

#### Scenario: Incompatible settings
- **WHEN** one destination is invalid (e.g. missing stream key) and another is valid
- **THEN** the valid destination goes live and the invalid one reports what to change

### Requirement: Network Resilience
Streaming SHALL NOT block rendering or encoding. When the network cannot keep up, the system
SHALL drop video from the send queue at keyframe boundaries, keep audio, and count the drops.
A long distance to the server SHALL NOT limit the bitrate the connection can carry. The stream
SHALL tell the server its size, frame rate and colors (BT.709, limited range).

#### Scenario: Server far away
- **WHEN** streaming at 8 Mb/s to an RTMP server with a 230 ms round trip over a connection fast
  enough for it
- **THEN** the whole stream arrives and no frames are dropped

#### Scenario: Congestion
- **WHEN** the queued video exceeds the drop threshold
- **THEN** video packets up to the next keyframe are dropped, audio packets are kept, and the
  network-dropped counter increases

### Requirement: Automatic Reconnect
When a connection that was live fails, the system SHALL reconnect with exponential back-off up
to a configurable number of attempts, starting each new connection with a keyframe. A connection
SHALL count as live after 10 seconds without an error. Before a destination has been live, it
SHALL give up after 3 tries, and at once when the server refuses the stream.

#### Scenario: Server comes back
- **WHEN** a live stream's server becomes unreachable and is reachable again later
- **THEN** the stream shows "Reconnecting", then connects and delivers video starting at a keyframe

#### Scenario: Stop while connecting
- **WHEN** the user stops while a connection attempt is hanging
- **THEN** the stream stops within 2 seconds

#### Scenario: First connection fails
- **WHEN** the user goes live and the server can't be reached
- **THEN** the destination shows "Connecting (try 2 of 3)…", then fails after the third try

#### Scenario: Stream refused
- **WHEN** the user goes live and the server closes the stream after connecting
- **THEN** the destination fails at once without retrying

#### Scenario: Dropped right after connecting
- **WHEN** a live stream reconnects and each new connection drops within 10 seconds
- **THEN** each drop counts as a failed attempt, and the stream gives up after the attempt limit

### Requirement: Stream Key Protection
The stream key SHALL NOT be stored in plain text or written to logs.

#### Scenario: Settings file
- **WHEN** a stream key is saved
- **THEN** the settings file contains only an encrypted form of it, and log lines show the URL
  with the key redacted

### Requirement: Destination Isolation
A destination's network problems, reconnects or failure SHALL NOT interrupt other destinations.
Each destination SHALL be stoppable and startable on its own while live.

#### Scenario: One destination fails
- **WHEN** one destination's server is unreachable
- **THEN** that destination reports an error and the others keep streaming

#### Scenario: Stop one destination
- **WHEN** the user stops one destination while live
- **THEN** its connection ends and the other destinations continue uninterrupted

#### Scenario: Add a destination while live
- **WHEN** the user starts another destination while already live
- **THEN** it connects and starts at a keyframe without restarting the others

### Requirement: Settings Migration
Settings from the single-stream format SHALL be migrated to one destination, keeping its server
and stream key.

#### Scenario: Upgrade
- **WHEN** settings with a single configured stream are loaded
- **THEN** they appear as one enabled destination with the same server and key

### Requirement: Share Links
While streaming, the Live deck and the Live panel SHALL offer a Share window with a watch link for each streamed
destination whose link Clutch can build (Twitch and Kick from the channel name, YouTube from the
broadcast), a message filled from the share template that the user can edit and copy, and buttons
that open a pre-filled post on X, Bluesky, Reddit and WhatsApp in the browser. A destination
without a link SHALL be left out, with where to add it.

#### Scenario: Links for the streamed platforms
- **WHEN** the user streams to Twitch (channel `someone`) and to a YouTube broadcast, and opens Share
- **THEN** the Share window shows `https://www.twitch.tv/someone` and the broadcast's watch link, each
  with Copy

#### Scenario: Copy the message
- **WHEN** the user clicks Copy under the message
- **THEN** the clipboard holds the template filled with the stream's title and links, including
  any edits the user made in the Share window

#### Scenario: Missing title
- **WHEN** the stream has no title and the template is `Live now: {title}\n{links}`
- **THEN** the message holds only the links

#### Scenario: Share page
- **WHEN** the user clicks the X button
- **THEN** the browser opens X's post page with the message filled in

### Requirement: Discord Announcements
Clutch SHALL post the share message to each Discord webhook that has "Post when I go live" on,
once per stream session, after the first destination is live. It SHALL NOT post again for
reconnects, or for a new session within 10 minutes of its last announcement to that webhook.
Posts SHALL NOT mention anyone unless the webhook's "Mention @everyone" is on. A failed post
SHALL show a message naming the webhook and SHALL NOT affect the stream.

#### Scenario: Go live
- **WHEN** the user goes live with a webhook set to post on go-live
- **THEN** one message with the stream's links arrives in that Discord channel

#### Scenario: Reconnect
- **WHEN** a destination reconnects during the stream
- **THEN** nothing more is posted

#### Scenario: Quick restart
- **WHEN** the user stops and goes live again 3 minutes later
- **THEN** nothing is posted automatically, and Post to Discord in Share still posts on request

#### Scenario: Mentions in the title
- **WHEN** the title contains `@everyone` and Mention @everyone is off
- **THEN** the post pings no one

#### Scenario: Deleted webhook
- **WHEN** Discord answers that the webhook no longer exists
- **THEN** Clutch shows that the webhook was deleted and asks for a new URL, and keeps streaming

### Requirement: Webhook Protection
Discord webhook URLs SHALL be saved encrypted like stream keys and SHALL NOT appear in logs.
Clutch SHALL only accept Discord webhook URLs as webhooks.

#### Scenario: Saved settings
- **WHEN** the user adds a webhook and Clutch saves its settings
- **THEN** the settings file holds the URL encrypted, and log lines name the webhook by its label

#### Scenario: Wrong URL
- **WHEN** the user pastes a link that is not a Discord webhook URL
- **THEN** Clutch refuses it and says where to find the webhook URL in Discord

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

### Requirement: YouTube feed choice
A YouTube destination SHALL have a Feed: Horizontal (the default) or Vertical. A Horizontal feed
SHALL behave as a YouTube destination always has. Settings → Stream SHALL offer Add vertical feed
on a Horizontal YouTube destination, which adds a Vertical feed with the same settings on the
first canvas taller than it is wide.

#### Scenario: Adding the vertical feed
- **WHEN** the user clicks Add vertical feed on the YouTube destination with YouTube connected and
  a 9:16 canvas
- **THEN** a destination "YouTube Vertical" is added with Feed Vertical on the 9:16 canvas and the
  same encoder settings, and its stream key is filled from the account

#### Scenario: Existing settings
- **WHEN** a user with a YouTube destination starts this version for the first time
- **THEN** the destination's Feed is Horizontal and streaming to YouTube works as before

### Requirement: Vertical feed sends only video
A Vertical feed SHALL only send video to its stream key. It SHALL NOT have a Go live section,
create, update, bind or delete a broadcast, or have its key switched to a broadcast's stream, and
it SHALL NOT add a chat, viewer count, share link or YouTube status check.

#### Scenario: Dual-format stream
- **WHEN** the user has a YouTube destination on the 16:9 canvas and a vertical feed on the 9:16
  canvas, YouTube Studio's Stream page uses Encoder for the vertical canvas, and the user clicks
  Go Live
- **THEN** the Go live window shows one YouTube section, both feeds connect, YouTube shows one
  broadcast with both formats, and the chat tab shows the YouTube chat once

### Requirement: Vertical stream key from the account
Get stream key on a Vertical feed SHALL fill the key of the channel's stream whose title contains
"vertical", preferring one no broadcast is bound to. When the channel has none, it SHALL leave the
key as it is and say to choose Vertical canvas → Encoder in YouTube Studio first.

#### Scenario: Vertical stream key found
- **WHEN** the user clicks Get stream key on a vertical feed and the channel has a stream titled
  "Vertical stream key"
- **THEN** the feed's server and key are filled from that stream

#### Scenario: No vertical stream key yet
- **WHEN** the user clicks Get stream key on a vertical feed and the channel has no stream whose
  title contains "vertical"
- **THEN** the key is left as it is and Clutch says to choose Vertical canvas → Encoder on YouTube
  Studio's Stream page first

### Requirement: Quiet announcements for hidden YouTube streams
When "Skip unlisted and private YouTube" is on (the default), the go-live
announcement SHALL leave out YouTube broadcasts set to Unlisted or Private, and SHALL post
nothing when every streamed destination is such a broadcast or its vertical feed. Posting from
Share on request SHALL keep every link.

#### Scenario: Unlisted test stream
- **WHEN** the user goes live only to YouTube with the broadcast Unlisted
- **THEN** no webhook posts automatically

#### Scenario: Unlisted YouTube with Twitch
- **WHEN** the user goes live to Twitch and to a Private YouTube broadcast
- **THEN** the announcement has the Twitch link and no YouTube link

#### Scenario: Setting off
- **WHEN** the setting is off and the YouTube broadcast is Unlisted
- **THEN** the announcement goes out as before, with the YouTube link

#### Scenario: Post on request
- **WHEN** the user presses Post to Discord in Share during an Unlisted stream
- **THEN** the post includes the YouTube link

### Requirement: Following the live YouTube broadcast
When YouTube goes live on a broadcast other than the one Clutch created for the stream, Clutch
SHALL delete its own broadcast if YouTube says it never went live, and SHALL use the live
broadcast's watch link for Share and the go-live announcement.

#### Scenario: YouTube Studio's broadcast wins
- **WHEN** the Go live window created a broadcast and YouTube starts YouTube Studio's own broadcast
  on the same stream key instead
- **THEN** Clutch deletes the broadcast it created, the share link and the Discord announcement
  point at the live broadcast, and one message says so

#### Scenario: Clutch's broadcast goes live
- **WHEN** the broadcast Clutch created goes live
- **THEN** it is kept, and the share link points at it

### Requirement: Vertical canvas reminder
When the stream includes a YouTube vertical feed, the Go live window's YouTube section SHALL show
one short line saying to set Vertical canvas to Encoder in YouTube Studio, with a button that
opens the chosen broadcast in YouTube Studio (or the Stream page for a new broadcast), and for a
new broadcast a Refresh button that loads the broadcasts again.

#### Scenario: New broadcast with a vertical feed
- **WHEN** the user opens Go live with a vertical feed and no broadcast waits on the key
- **THEN** the YouTube section says to set Vertical canvas to Encoder on YouTube Studio's Stream
  page and click Refresh, and Refresh chooses the broadcast Studio made on the key

#### Scenario: No vertical feed
- **WHEN** the user goes live without a vertical feed
- **THEN** the YouTube section shows no vertical canvas line

### Requirement: YouTube latency is Clutch's setting
The YouTube latency in the Go live window SHALL be the setup's, else the last one used, else Normal.
It SHALL NOT be copied from a broadcast waiting on the key or from the channel's last broadcast.

#### Scenario: Studio set Ultra-low
- **WHEN** YouTube Studio made a broadcast on the key with Ultra-low latency and the setup uses
  Normal
- **THEN** the window chooses that broadcast with Normal latency, and Clutch applies Normal to it

### Requirement: Choosing destinations in the Live panel
The Live panel SHALL show, for each destination, a checkbox for whether Go Live includes it,
bound to the same setting as the switch in Settings → Stream and saved when changed. The panel
SHALL offer one button that starts all ticked destinations together: offline it SHALL do what Go
Live does for them, and while live it SHALL add the ticked destinations that are off to the
running stream through one Go live window, without restarting the destinations already live.

#### Scenario: Go live on a chosen set
- **WHEN** four destinations exist, the user ticks two of them in the Live panel and clicks
  "Go live on 2"
- **THEN** one Go live window covers those two platforms, and closing it starts both in one stream
  while the other two stay off

#### Scenario: The choice is the Go Live setting
- **WHEN** the user unticks a destination in the Live panel and later clicks Go Live
- **THEN** that destination is not started, and Settings → Stream shows it as not included

#### Scenario: Nothing ticked
- **WHEN** no destination is ticked and the user is offline
- **THEN** the panel's start button is disabled and reads "Pick destinations"

#### Scenario: Add several while live
- **WHEN** one destination is live and the user ticks two that are off and clicks
  "Start 2 selected"
- **THEN** both connect after one Go live window, and the destination already live is not
  interrupted

#### Scenario: Single destination still works
- **WHEN** the user clicks Start on one row
- **THEN** only that destination starts, whether or not it is ticked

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

### Requirement: Confirming the end of a stream
Ending a stream from inside the app SHALL take two steps on every path: the Live deck, the top bar,
stopping the last running destination, a hotkey and the command palette. A button SHALL end the
stream on a second click 400 ms to 4 s after the first. A hotkey or the palette SHALL end it on a
second press within 3 s, with a message saying to press again. The remote API, macros and the MCP
server SHALL end the stream at once.

#### Scenario: One click in the top bar
- **WHEN** the user, live and editing the layout, clicks End stream in the top bar once
- **THEN** the stream continues and the button reads "Click again to end"

#### Scenario: Double-click by reflex
- **WHEN** the user clicks End stream twice within 400 ms
- **THEN** the stream continues

#### Scenario: Hotkey pressed by mistake
- **WHEN** the user presses the hotkey bound to stream.toggle once while live
- **THEN** the stream continues and a message says to press again to end it

#### Scenario: Remote control
- **WHEN** an obs-websocket client sends StopStream
- **THEN** the stream ends at once

### Requirement: Stream button names its action
While a stream exists, the top-bar stream button SHALL read "End stream" in every state
(connecting, live, reconnecting), and the stream's state SHALL be shown elsewhere.

#### Scenario: Reconnecting
- **WHEN** the stream is reconnecting
- **THEN** the top-bar button reads "End stream", not "Reconnecting…"

### Requirement: Plain connection failure messages
When a destination fails, the system SHALL say why in plain words, telling apart a server name
that doesn't resolve, a server that doesn't answer, a server that refuses the stream, and a
connection that closed right after it started. Each message SHALL say what to check. The raw
error SHALL go to the log only.

#### Scenario: Wrong stream key
- **WHEN** the server accepts the connection and then closes it before the stream starts
- **THEN** the message says the server refused the stream, the key is probably wrong or expired,
  and to paste it again or use Get stream key

#### Scenario: Unknown server
- **WHEN** the server address doesn't resolve
- **THEN** the message says the server couldn't be found and to check the connection or address

#### Scenario: No answer
- **WHEN** the server name resolves but nothing answers
- **THEN** the message says the server didn't answer and to check the connection, a firewall or
  a VPN

### Requirement: YouTube thumbnail
The Go live window and offline Stream details SHALL let the user choose a thumbnail for the YouTube
broadcast, from an image file or from a snapshot of the canvas the YouTube destination streams. The
thumbnail SHALL be saved with the setup's named stream details, in Clutch's own copy of the image.

#### Scenario: Image chosen for a setup
- **WHEN** the user picks an image on the YouTube card in the Apex setup and goes live
- **THEN** the next Go live in the Apex setup starts with the same image

#### Scenario: Snapshot of the canvas
- **WHEN** the user clicks Use the canvas now on a YouTube card whose destination streams a 9:16 canvas
- **THEN** a 720×1280 JPEG of the canvas's current picture becomes the thumbnail

### Requirement: Sending the YouTube thumbnail
The system SHALL upload the chosen thumbnail to the broadcast after it is created or updated, and
again when the details are saved while live. A refused thumbnail SHALL NOT stop the stream from
going live; the result SHALL say why it was refused and how to fix it.

#### Scenario: Thumbnail on the broadcast
- **WHEN** the user goes live with a thumbnail chosen
- **THEN** the YouTube broadcast shows that image as its thumbnail

#### Scenario: Channel can't use custom thumbnails
- **WHEN** YouTube refuses the thumbnail because the channel isn't verified
- **THEN** the stream still goes live and the message says to turn on intermediate features in YouTube Studio

#### Scenario: Large image
- **WHEN** the chosen image is over 2 MB or isn't JPEG or PNG
- **THEN** Clutch saves a JPEG copy under 2 MB and uses that

### Requirement: Live Alert Sounds
While live, the system SHALL play a sound on the monitoring device when a destination that was live
loses its connection, when it is live again, and when it stops because of an error. Each SHALL have
a switch, on by default. The sounds SHALL NOT be added to the stream or recordings, and the settings
SHALL say so when a Desktop Audio source captures the monitoring device and would pick them up.

#### Scenario: Connection lost and back
- **WHEN** a live destination loses its connection and reconnects
- **THEN** the "lost" sound plays once, then the "back" sound

#### Scenario: Several destinations drop together
- **WHEN** three destinations lose their connection at the same moment
- **THEN** one "lost" sound plays

#### Scenario: Ending the stream
- **WHEN** the user ends the stream
- **THEN** no alert sound plays

### Requirement: Muted Microphone Sound
The system SHALL offer a sound, off by default, that plays once when every microphone has been muted
for 30 seconds while live. Unmuting SHALL reset it, and push to talk SHALL NOT count as muted.

#### Scenario: Forgotten mute
- **WHEN** the sound is on and the only microphone stays muted for 30 seconds while live
- **THEN** the sound plays once and not again until the microphone was unmuted

#### Scenario: Short mute
- **WHEN** the user mutes for 10 seconds
- **THEN** no sound plays
