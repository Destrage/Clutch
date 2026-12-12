# Tasks: explain-stream-failures

## 1. Classifying failures
- [ ] 1.1 `failure.rs`: `Failure` (NotFound, NoAnswer, Refused, ClosedEarly) and its messages
- [ ] 1.2 `classify(url, protocol)`: name lookup, then a 3 s TCP probe for RTMP, RTMPS and WHIP;
      UDP protocols stop after the lookup

## 2. Retry policy
- [ ] 2.1 `send_loop`: `was_live` after 10 s without an error; attempt count resets only then
- [ ] 2.2 Before `was_live`: state stays Connecting; Refused fails at once; other failures stop
      after 3 tries
- [ ] 2.3 After `was_live`: back-off up to `max_retries` as today
- [ ] 2.4 Failure text: the plain message; the raw error only in the log

## 3. App
- [ ] 3.1 Destination row while connecting: "Connecting (try N of 3)…" from the second try

## 4. Check
- [ ] 4.1 Tests: message per failure; classification of an unresolvable name and a closed local
      port; retry policy (first-connect limit, Refused stops at once, early drop counts as a try,
      stable connection resets the count)
- [ ] 4.2 `cargo test`, `cargo clippy`, scoped `cargo fmt -p`; clean build output
- [ ] 4.3 In-app check: a made-up Twitch key fails within a few seconds with the key message; a
      wrong server name fails with the server message
