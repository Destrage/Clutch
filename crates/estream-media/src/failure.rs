//! Why a stream connection failed, in words a streamer can act on.
//!
//! FFmpeg reports a server name that doesn't resolve and a server that closes the stream after
//! the publish command (what Twitch, YouTube and Kick do with a wrong key) with the same
//! "I/O error". So after a failed connect, the sender looks up the name and tries to reach the
//! server itself to tell them apart.

use crate::settings::Protocol;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::time::Duration;

/// How long the reachability check waits for the server.
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

/// A connection failure the streamer can do something about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The server name doesn't resolve.
    NotFound,
    /// The name resolves, but nothing answers.
    NoAnswer,
    /// The server answers but closed the stream while connecting: in practice, the key.
    Refused,
    /// Connected, then closed before the stream had run 10 s.
    ClosedEarly,
}

impl Failure {
    pub fn message(self) -> &'static str {
        match self {
            Failure::NotFound => {
                "Couldn't find the server. Check your internet connection or the server address."
            }
            Failure::NoAnswer => {
                "The server didn't answer. Check your internet connection, or a firewall or VPN \
                 blocking it."
            }
            Failure::Refused => {
                "The server refused the stream. The stream key is probably wrong or expired: \
                 paste it again, or use Get stream key in Settings → Stream."
            }
            Failure::ClosedEarly => {
                "The connection closed right after it started. Check the stream key and your \
                 connection."
            }
        }
    }
}

/// `(host, port)` of a stream URL, with the scheme's default port.
fn host_port(url: &str) -> Option<(String, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit_once('@').map_or(authority, |(_, a)| a);
    let default = match scheme.to_ascii_lowercase().as_str() {
        "rtmp" => 1935,
        "rtmps" | "https" => 443,
        "http" => 80,
        _ => 0,
    };
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let (host, after) = v6.split_once(']')?;
        (host, after.strip_prefix(':'))
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        }
    };
    let port = match port {
        Some(p) => p.parse().ok()?,
        None if default != 0 => default,
        None => return None,
    };
    (!host.is_empty()).then(|| (host.to_owned(), port))
}

/// Why connecting to `url` failed, when that can be told: blocks on a name lookup and, for TCP
/// protocols, a connection attempt. `None` when the cause isn't one of these (or for UDP
/// protocols whose name resolves, where reachability can't be checked).
pub fn classify(url: &str, protocol: Protocol) -> Option<Failure> {
    let (host, port) = host_port(url)?;
    let addrs: Vec<_> = match (host.as_str(), port).to_socket_addrs() {
        Ok(a) => a.collect(),
        Err(_) => return Some(Failure::NotFound),
    };
    if addrs.is_empty() {
        return Some(Failure::NotFound);
    }
    if matches!(protocol, Protocol::Srt | Protocol::Rist) {
        return None;
    }
    let reached = addrs
        .iter()
        .take(2)
        .any(|a| TcpStream::connect_timeout(a, PROBE_TIMEOUT).is_ok());
    Some(if reached {
        Failure::Refused
    } else {
        Failure::NoAnswer
    })
}

/// [`classify`] on a helper thread, so a slow lookup can't hold up Stop: `None` as soon as
/// `stopped` says so (the helper finishes on its own).
pub fn classify_unless(
    url: &str,
    protocol: Protocol,
    stopped: impl Fn() -> bool,
) -> Option<Failure> {
    let (tx, rx) = mpsc::channel();
    let url = url.to_owned();
    std::thread::Builder::new()
        .name("estream-stream-probe".into())
        .spawn(move || {
            let _ = tx.send(classify(&url, protocol));
        })
        .ok()?;
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(f) => return f,
            Err(mpsc::RecvTimeoutError::Timeout) if !stopped() => {}
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn host_and_port_from_stream_urls() {
        let hp = host_port;
        assert_eq!(
            hp("rtmp://live.twitch.tv/app/key"),
            Some(("live.twitch.tv".into(), 1935))
        );
        assert_eq!(
            hp("rtmps://a.rtmps.youtube.com/live2/k"),
            Some(("a.rtmps.youtube.com".into(), 443))
        );
        assert_eq!(
            hp("rtmps://live-api-s.facebook.com:443/rtmp/k"),
            Some(("live-api-s.facebook.com".into(), 443))
        );
        assert_eq!(
            hp("srt://ingest.example:9000?streamid=x"),
            Some(("ingest.example".into(), 9000))
        );
        assert_eq!(hp("rtmp://[::1]:1936/app"), Some(("::1".into(), 1936)));
        assert_eq!(hp("rtmp://user:pw@host/app"), Some(("host".into(), 1935)));
        assert_eq!(hp("srt://no-port"), None);
        assert_eq!(hp("not a url"), None);
    }

    #[test]
    fn unknown_name_is_not_found() {
        // `.invalid` never resolves (RFC 2606).
        assert_eq!(
            classify("rtmp://clutch-test.invalid/app/key", Protocol::Rtmp),
            Some(Failure::NotFound)
        );
        assert_eq!(
            classify("srt://clutch-test.invalid:9000", Protocol::Srt),
            Some(Failure::NotFound)
        );
    }

    #[test]
    fn reachable_server_refused_closed_port_no_answer() {
        let open = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = open.local_addr().unwrap().port();
        assert_eq!(
            classify(&format!("rtmp://127.0.0.1:{port}/app/key"), Protocol::Rtmp),
            Some(Failure::Refused)
        );
        drop(open);
        assert_eq!(
            classify(&format!("rtmp://127.0.0.1:{port}/app/key"), Protocol::Rtmp),
            Some(Failure::NoAnswer)
        );
        // UDP: a name that resolves says nothing about the server.
        assert_eq!(classify("srt://127.0.0.1:9000", Protocol::Srt), None);
    }

    #[test]
    fn every_failure_says_what_to_check() {
        for f in [
            Failure::NotFound,
            Failure::NoAnswer,
            Failure::Refused,
            Failure::ClosedEarly,
        ] {
            assert!(
                f.message().contains("Check") || f.message().contains("paste"),
                "{f:?}"
            );
        }
    }
}
