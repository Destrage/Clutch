## 1. Fewer calls (0.17.1)
- [x] 1.1 Chat reader asks nothing until Clutch streams to YouTube (on-air flag)
- [x] 1.2 Chat gaps: 2 s after messages, 30 s after none
- [x] 1.3 Viewer counts reuse the known live video
- [x] 1.4 Plain quota message with the local reset time; no HTML in Google errors
- [x] 1.5 Likes and subscribers every 5 minutes
- [x] 1.6 Pause YouTube polling until the reset after a quota error

## 2. Chat only when used
Dropped: chat runs only while live (1.1), and the 0.18 change remove-chat-page shows it only on
the Live deck, so there is no closed panel to pause for.

## 3. Usage counter
- [x] 3.1 Count units per Pacific day from each call's cost; log it; Settings → Stream line

## 4. Own Google project
- [x] 4.1 Settings: client ID and secret (encrypted), sign-in and calls use it
- [x] 4.2 Docs: how to make a Google Cloud project and client for YouTube

## 4b. Policy
- [x] 4.3 Next to Connect YouTube: "Clutch uses the YouTube API Services", with links to the
  YouTube Terms of Service and the Google Privacy Policy (YouTube API policy III.A)
- [x] 4.4 A terms of use page on the website (the audit form asks for one)

## 5. Checks
- [x] 5.1 Tests: quota costs, Pacific day, pause until the reset, quota message, own client
- [ ] 5.2 Real stream: units per hour from the counter and the console
- [ ] 5.3 Docs and TESTING.md
