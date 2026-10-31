// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! What an **awake** console will tell you beyond discovery, and what it refuses.
//!
//! Discovery ([`crate::ddp`]) works in rest mode and answers "is it on". This
//! module answers "and what is it prepared to do", which is only a question
//! worth asking once it is on: in `620 Server Standby` every TCP port on the
//! console is refused, so everything here is skipped and published blank rather
//! than retried into a timeout.
//!
//! # The two surfaces, both measured on the bench
//!
//! **Remote Play, TCP 9295.** Open when the console is awake, refused when it is
//! resting — which by itself is the readiness signal, because a console with
//! Remote Play switched off does not open it either. Asked for anything without
//! a registration it answers, and the answer is useful:
//!
//! ```text
//! HTTP/1.1 403 Forbidden
//! RP-Version: 1.0
//! RP-Application-Reason: 80108bff
//! ```
//!
//! So an unregistered agent still learns the Remote Play protocol version the
//! console speaks and the reason code it refused with. That is the whole of what
//! is reachable without the credential described in [`crate::control`], and it is
//! published as what it is: reachable, versioned, and not registered.
//!
//! **Spotify Connect, TCP 41800.** The console advertises
//! `_spotify-connect._tcp` on mDNS when awake — instance `SpZc-<last 3 MAC
//! bytes>`, host `PS5-477C99.local`, port 41800, TXT `CPath=/spConn` — and
//! `GET /spConn?action=getInfo` returns unauthenticated JSON describing the
//! console:
//!
//! ```json
//! {"deviceType":"GAMECONSOLE","modelDisplayName":"ps5","brandDisplayName":"sony_tv",
//!  "remoteName":"PS5-760","availability":"NOT-INSTALLED","activeUser":"",
//!  "version":"2.7.1","statusString":"OK"}
//! ```
//!
//! **It is read-only, and that was checked rather than assumed.** `getInfo` is
//! the only action this endpoint honours; `addUser`, `resetUsers` and
//! `getStatus` all come back `302 ERROR-INVALID-ACTION`. So there is nothing
//! here an agent could change by accident, which is why this module is allowed
//! to run on a poll without an operator gesture.
//!
//! # The port and the path are constants, and that is a deliberate limit
//!
//! Both come from the console's own mDNS record, read off the bench. They are
//! not re-resolved per poll, because doing so would mean a browse library in a
//! crate that otherwise needs none. If a console ever advertises them
//! differently the probe fails and this reports the API as absent — which is
//! wrong-but-honest, and visible, rather than a silent guess.
//!
//! # `activeUser` is deliberately not published
//!
//! It carries a Spotify account name. Whether somebody is signed in is the fact
//! an operator needs; which person it is, is not this bus's business. So the
//! boolean is published and the name is dropped here, at the point it is read.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

/// Remote Play's HTTP port. Open only while the console is awake.
pub const REMOTE_PLAY_PORT: u16 = 9295;
/// Spotify Connect's port, from the `_spotify-connect._tcp` record.
pub const SPOTIFY_CONNECT_PORT: u16 = 41800;
/// The `CPath` from the same record, plus the only action it honours.
pub const SPOTIFY_CONNECT_QUERY: &str = "/spConn?action=getInfo";

/// A parsed HTTP response. Hand-rolled rather than pulling an HTTP client in:
/// the interesting part of the Remote Play answer is a header on a 403, which is
/// an error to most clients, and one small parser serves both surfaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    /// Lower-cased header names.
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl HttpResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Parse a raw HTTP/1.x response. `None` when it is not one.
pub fn parse_http(raw: &str) -> Option<HttpResponse> {
    let (head, body) = match raw.split_once("\r\n\r\n") {
        Some(pair) => pair,
        // Some answers on these ports use bare LF. Accept both rather than
        // failing on a console that is otherwise talking to us.
        None => raw.split_once("\n\n")?,
    };
    let mut lines = head.lines();
    let status_line = lines.next()?;
    let mut parts = status_line.split_whitespace();
    if !parts.next()?.starts_with("HTTP/") {
        return None;
    }
    let status: u16 = parts.next()?.parse().ok()?;
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    Some(HttpResponse { status, headers, body: body.to_string() })
}

/// One HTTP/1.0 GET, no redirects, no keep-alive.
fn http_get(addr: Ipv4Addr, port: u16, path: &str, timeout: Duration) -> Option<HttpResponse> {
    let target = SocketAddr::from((addr, port));
    let mut stream = TcpStream::connect_timeout(&target, timeout).ok()?;
    stream.set_read_timeout(Some(timeout)).ok()?;
    stream.set_write_timeout(Some(timeout)).ok()?;
    // HTTP/1.0 so the console closes the socket itself and the read below ends
    // without needing to understand Content-Length or chunked encoding.
    let request = format!("GET {path} HTTP/1.0\r\nHost: {addr}\r\nAccept: */*\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut raw = Vec::new();
    // Bounded: this is somebody's games console, not a file server. 64 KiB is
    // far more than either endpoint has ever returned and stops a misbehaving
    // one from growing this agent's memory.
    let mut limited = stream.take(64 * 1024);
    limited.read_to_end(&mut raw).ok()?;
    parse_http(&String::from_utf8_lossy(&raw))
}

/// Whether the console will hold a Remote Play session, and on what version.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemotePlay {
    /// The port answered at all.
    pub reachable: bool,
    /// `RP-Version` — the protocol version the console speaks.
    pub version: Option<String>,
    /// `RP-Application-Reason` — why it refused, when it refused.
    pub reason: Option<String>,
}

impl RemotePlay {
    /// The word published to the panel.
    pub fn label(&self) -> String {
        if !self.reachable {
            return "closed".to_string();
        }
        match &self.version {
            Some(v) => format!("ready (RP {v})"),
            None => "ready".to_string(),
        }
    }
}

/// Read the Remote Play port's answer. Any path does: unregistered, every one
/// of them is refused identically, and the refusal is the information.
pub fn remote_play(addr: Ipv4Addr, timeout: Duration) -> RemotePlay {
    match http_get(addr, REMOTE_PLAY_PORT, "/", timeout) {
        Some(response) => RemotePlay {
            reachable: true,
            version: response.header("rp-version").map(str::to_string),
            reason: response.header("rp-application-reason").map(str::to_string),
        },
        None => RemotePlay::default(),
    }
}

/// What Spotify Connect says about the console.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spotify {
    pub reachable: bool,
    /// `NOT-INSTALLED`, and whatever else a console with the app installed says.
    pub availability: Option<String>,
    /// Whether `activeUser` was non-empty. Never who — see the module docs.
    pub signed_in: bool,
    pub device_id: Option<String>,
    pub device_type: Option<String>,
    pub brand: Option<String>,
    pub model: Option<String>,
    pub version: Option<String>,
}

/// Pull the fields worth publishing out of a `getInfo` body.
///
/// Split from the socket call so it can be tested against the console's real
/// response without the console.
pub fn parse_spotify(body: &str) -> Option<Spotify> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let text = |key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    Some(Spotify {
        reachable: true,
        availability: text("availability"),
        // Read here and reduced to a boolean here, so the account name never
        // reaches a struct that something else might publish.
        signed_in: text("activeUser").is_some(),
        device_id: text("deviceID"),
        device_type: text("deviceType"),
        brand: text("brandDisplayName"),
        model: text("modelDisplayName"),
        version: text("version"),
    })
}

/// Ask Spotify Connect for `getInfo`.
pub fn spotify(addr: Ipv4Addr, timeout: Duration) -> Spotify {
    let Some(response) = http_get(addr, SPOTIFY_CONNECT_PORT, SPOTIFY_CONNECT_QUERY, timeout)
    else {
        return Spotify::default();
    };
    if response.status != 200 {
        // It answered, but not with an info document. Reachable is still true —
        // something is listening — and the fields stay empty rather than
        // inventing a shape out of an error body.
        return Spotify { reachable: true, ..Spotify::default() };
    }
    parse_spotify(&response.body).unwrap_or(Spotify { reachable: true, ..Spotify::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes the Remote Play port actually returned on this bench.
    const RP_403: &str = "HTTP/1.1 403 Forbidden\r\nConnection: close\r\nPragma: no-cache\r\n\
Content-Length: 0\r\nRP-Version: 1.0\r\nRP-Application-Reason: 80108bff\r\n\r\n";

    /// The body Spotify Connect actually returned on this bench.
    const SPOTIFY_GETINFO: &str = r#"{"accountReq":"FREE","activeUser":"","availability":"NOT-INSTALLED","brandDisplayName":"sony_tv","clientID":"9b18101888dd42948afd0b8792122bec","deviceID":"e3dafda526b306c19b576e0cbcb6d81c4077c143","deviceType":"GAMECONSOLE","groupStatus":"NONE","modelDisplayName":"ps5","productID":0,"publicKey":"","remoteName":"PS5-760","resolverVersion":"1","scope":"umbrella-tv","spotifyError":0,"status":101,"statusString":"OK","tokenType":"default","version":"2.7.1","voiceSupport":"NO"}"#;

    #[test]
    fn the_remote_play_refusal_still_carries_its_version() {
        let r = parse_http(RP_403).expect("the bench capture must parse");
        assert_eq!(r.status, 403);
        assert_eq!(r.header("rp-version"), Some("1.0"));
        assert_eq!(r.header("rp-application-reason"), Some("80108bff"));
        // Header lookup is case-insensitive on the wire name.
        assert_eq!(r.header("connection"), Some("close"));
    }

    #[test]
    fn a_reachable_remote_play_port_reads_as_ready_with_its_version() {
        let parsed = parse_http(RP_403).unwrap();
        let rp = RemotePlay {
            reachable: true,
            version: parsed.header("rp-version").map(str::to_string),
            reason: parsed.header("rp-application-reason").map(str::to_string),
        };
        assert_eq!(rp.label(), "ready (RP 1.0)");
        assert_eq!(rp.reason.as_deref(), Some("80108bff"));
    }

    /// A resting console refuses the port, and that is "closed" — not an error
    /// and not a blank.
    #[test]
    fn an_unreachable_remote_play_port_reads_as_closed() {
        assert_eq!(RemotePlay::default().label(), "closed");
    }

    #[test]
    fn spotify_getinfo_maps_onto_the_fields_worth_publishing() {
        let s = parse_spotify(SPOTIFY_GETINFO).expect("the bench body must parse");
        assert!(s.reachable);
        assert_eq!(s.availability.as_deref(), Some("NOT-INSTALLED"));
        assert_eq!(s.device_type.as_deref(), Some("GAMECONSOLE"));
        assert_eq!(s.brand.as_deref(), Some("sony_tv"));
        assert_eq!(s.model.as_deref(), Some("ps5"));
        assert_eq!(s.version.as_deref(), Some("2.7.1"));
        assert_eq!(
            s.device_id.as_deref(),
            Some("e3dafda526b306c19b576e0cbcb6d81c4077c143")
        );
    }

    /// Nobody signed in on this bench, and an empty `activeUser` must read as
    /// "no" rather than as a signed-in user with a blank name.
    #[test]
    fn an_empty_active_user_is_not_signed_in() {
        let s = parse_spotify(SPOTIFY_GETINFO).unwrap();
        assert!(!s.signed_in);
    }

    /// THE PRIVACY RULE, held by a test: the account name must not survive the
    /// parse in any field.
    #[test]
    fn the_account_name_never_leaves_the_parser() {
        let body = SPOTIFY_GETINFO.replace(r#""activeUser":"""#, r#""activeUser":"a.person@example.com""#);
        let s = parse_spotify(&body).unwrap();
        assert!(s.signed_in, "the boolean must still be true");
        let rendered = format!("{s:?}");
        assert!(
            !rendered.contains("a.person"),
            "the account name reached a published field: {rendered}"
        );
    }

    #[test]
    fn junk_is_not_mistaken_for_a_response() {
        assert!(parse_http("").is_none());
        assert!(parse_http("nonsense\r\n\r\n").is_none());
        assert!(parse_spotify("not json").is_none());
    }

    /// Bare-LF responses parse too — see the note in `parse_http`.
    #[test]
    fn bare_lf_responses_parse() {
        let r = parse_http("HTTP/1.1 200 Ok\nRP-Version: 1.0\n\nbody").unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.header("rp-version"), Some("1.0"));
        assert_eq!(r.body, "body");
    }
}
