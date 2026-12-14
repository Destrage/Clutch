## ADDED Requirements

### Requirement: No YouTube Polling Off Air
Clutch SHALL NOT call the YouTube Data API for chat, viewer counts or channel numbers while it
isn't streaming to a YouTube destination. Calls the user starts (sign-in, Stream details, Go live)
SHALL still be made.

#### Scenario: Clutch open all day
- **WHEN** YouTube is connected and Clutch is open but not streaming to YouTube
- **THEN** Clutch makes no YouTube chat, viewer or channel calls

### Requirement: YouTube Chat Only When Used
While live on YouTube, Clutch SHALL read YouTube chat only while the chat panel is open, a chat or
alert overlay is in a scene, or a macro has a Stream event trigger, and otherwise SHALL show that
chat is paused with a way to start it. After a chat call that brought messages, the next SHALL
start after about 2 s; after one that brought none, after about 30 s.

#### Scenario: Nothing uses chat
- **WHEN** Clutch is live on YouTube with the chat panel closed, no chat overlay and no Stream
  event trigger
- **THEN** Clutch makes no chat calls, and the chat panel offers Read chat

#### Scenario: Quiet chat
- **WHEN** chat is being read and a call brings no messages
- **THEN** the next call starts about 30 s later

### Requirement: Fewer Calls for YouTube Numbers
Viewer counts SHALL reuse the live video found last time, one call per check, while that video is
live. Likes and subscriber counts SHALL be fetched at most every 5 minutes.

#### Scenario: Viewer count during a stream
- **WHEN** Clutch has found the live video and checks viewers again
- **THEN** it makes one call, not a broadcast lookup and a video lookup

### Requirement: Plain Words When the YouTube Quota Is Used Up
When YouTube answers that the daily quota is exceeded, Clutch SHALL say in plain words that
YouTube's daily limit for Clutch is used up and the local time it starts again (midnight Pacific
time), without HTML from the reply, and SHALL pause its own YouTube polling until then.

#### Scenario: Quota used up during sign-in
- **WHEN** the user connects YouTube after the quota ran out
- **THEN** the message names the local time the limit starts again and has no link markup

### Requirement: YouTube Usage Counter
Clutch SHALL count the units of its YouTube calls per Pacific day, using each call's published
cost, and show the count in Settings → Stream for YouTube and in the log.

#### Scenario: After a stream
- **WHEN** the user opens Settings → Stream after a stream with chat
- **THEN** the YouTube section shows the units Clutch used today

### Requirement: Own Google Project for YouTube
Settings SHALL offer an advanced option to use the user's own Google OAuth client (ID and secret)
for YouTube. With it set, sign-in and every YouTube call SHALL use that client, the secret SHALL be
stored encrypted, and turning it off SHALL return to Clutch's own client after signing in again.

#### Scenario: Using an own project
- **WHEN** the user enters their own client ID and secret and connects YouTube
- **THEN** the sign-in and later YouTube calls use that client
