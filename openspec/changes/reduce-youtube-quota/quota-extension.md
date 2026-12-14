# YouTube API quota extension: answers for the form

Form: "YouTube API Services - Audit and Quota Extension Form" (linked from the quota page of the
YouTube Data API in Google Cloud console, project **Destrosphere Clutch Studio**, signed in as the
project owner). Copy each answer into the matching field. Fill in the bracketed parts.

---

## About the developer

- **Organization / developer:** Destrosphere (an individual developer; open-source project, not a
  company).
- **Contact email:** [the project owner's email]
- **Website:** https://clutch.destrosphere.com
- **Google Cloud project number:** [from Cloud console → Dashboard → Project info]

## About the API client

- **Name:** Clutch
- **Type:** desktop application for Windows and Linux (native, open source:
  https://github.com/Destrage/Clutch)
- **What it does:** Clutch is a live streaming, recording and clipping studio. Creators use it to
  compose scenes and stream them to YouTube, Twitch and Kick at the same time.
- **Who uses it:** individual streamers, on their own computers, with their own YouTube channel.
  Each user signs in with Google OAuth (installed-app flow) and Clutch acts only on that user's
  own channel.

## How Clutch uses the YouTube API

Clutch only calls the API for the signed-in user's own channel and live streams:

| Feature | Calls | When |
| --- | --- | --- |
| Sign in: show the connected channel | `channels.list` (mine) | once at sign-in |
| Go live: create or pick the broadcast, set title, description, privacy, category, latency, made-for-kids, thumbnail | `liveBroadcasts.list/insert/update/bind/transition/delete`, `liveStreams.list`, `videoCategories.list`, `videos.update`, `thumbnails.set` | when the user goes live or edits stream details |
| Is the stream live, and on which broadcast | `liveBroadcasts.list`, `liveStreams.list` | every 2 minutes while streaming to YouTube |
| Viewer count on the streamer's dashboard | `videos.list` (liveStreamingDetails) | every 30 s while streaming to YouTube |
| Live chat in the streamer's chat panel and on-stream chat and alert overlays; replies typed by the streamer | `liveChatMessages.streamList` (or `list`), `liveChatMessages.insert` | only while streaming to YouTube |
| Subscriber and like counts shown on stream | `channels.list`, `videos.list` (statistics) | every 5 minutes while live |

Clutch makes no YouTube calls while the user isn't streaming to YouTube, except the ones the user
starts (signing in, editing stream details, going live).

Clutch does not upload videos, use `search.list`, read other channels' data, or access data of
anyone other than the signed-in user.

## Data handling

- **Storage:** OAuth tokens are stored only on the user's computer, encrypted with the operating
  system's user-level protection (Windows DPAPI; the system keyring on Linux). Clutch has no
  server that stores YouTube data.
- **Chat messages** are kept in memory for the current session (the last 300 lines) to show in
  the chat panel and overlays; they are not saved to disk or sent anywhere else.
- **Numbers** (viewer, like and subscriber counts) are shown live and not stored beyond the
  session.
- **Revoking access:** users can disconnect in Settings → Stream, which deletes the stored tokens,
  and can revoke access at https://myaccount.google.com/permissions.
- **Privacy policy:** https://clutch.destrosphere.com/privacy/
- **Terms of use:** https://clutch.destrosphere.com/terms/ (it says that connecting YouTube means
  agreeing to the YouTube Terms of Service)
- Next to **Connect YouTube** (Settings → Stream) and **Sign in with YouTube** (the Go Live box),
  Clutch says it uses the YouTube API Services and that connecting means agreeing to the YouTube
  Terms of Service, with links to them, the Google Privacy Policy and Clutch's privacy policy.
  The privacy policy and the terms page say the same.

## Quota requested

- **Requested:** 500,000 units per day.
- **Current:** 10,000 units per day (the default). It was used up on 2026-12-13 with only a few
  streamers, because every installed copy of Clutch shares the project's quota.

**Calculation, per stream** (costs from the published quota table: chat reads 5 units, chat
messages sent 20, `videos.update` and `thumbnails.set` 50, all other calls used 1):

| Part | Units |
| --- | --- |
| Going live (broadcast and stream lookups, insert, bind, update, categories, one `videos.update`, one thumbnail) | about 120 |
| Live status, every 2 minutes (about 2 calls), for a 3-hour stream | about 180 |
| Viewer count, every 30 s, for 3 hours | about 360 |
| Subscriber and like counts, every 5 minutes, for 3 hours | about 72 |
| Chat for 3 hours: one 5-unit read every 12 s in a busy chat, every 40 s in a quiet one; about 1,000 units an hour on average | about 3,000 |
| Replies from the streamer (10 × 20) | about 200 |
| **Total for a 3-hour stream with chat** | **about 3,900** |

**Who uses it now, and why we ask for more:** today a handful of streamers we know of stream to
YouTube with Clutch. Clutch is a free, public, open-source download, so we can't see how many
others use it, and it can grow quickly once people find it. We size the request for about 100
streamers a day: 100 × 3,900 is about 390,000 units, and the rest is room for longer streams and
busy chats, so we ask for 500,000. We will report real usage from Clutch's own usage counter and
the Cloud console, and ask again only if usage grows past that.

**What we already do to keep usage low:** no YouTube calls off air (only ones the user starts);
chat read only while live; a longer gap after a quiet chat read (30 s instead of 2 s); viewer
counts reuse the known live video; likes and subscribers every 5 minutes.

**Coming next:** a per-day usage counter in Clutch, and an advanced option for heavy users to use
their own Google Cloud project instead of Clutch's.

## Screencast

Record 2 to 3 minutes showing: connecting YouTube in Settings → Stream (the consent screen and
scopes), the Go live window with the YouTube section (title, privacy, thumbnail), going live, the
viewer count and chat panel, and disconnecting YouTube. Upload it unlisted and paste the link.
