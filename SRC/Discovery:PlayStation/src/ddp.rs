// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The PlayStation **Device Discovery Protocol** — the wire format, and nothing else.
//!
//! DDP is an HTTP-shaped datagram protocol: a request line, `key:value` headers,
//! a blank line, all over UDP. It is not HTTP — there is no connection, no
//! `Host:`, and the response status line carries a code HTTP never defined.
//!
//! | Request | Port | What it does |
//! |---|---|---|
//! | `SRCH * HTTP/1.1` | 9302 (PS5) / 987 (PS4) | who are you, and are you awake |
//! | `WAKEUP * HTTP/1.1` | same | leave rest mode — **needs a credential** |
//! | `LAUNCH * HTTP/1.1` | same | open the Remote Play session port — **needs a credential** |
//!
//! | Status | Meaning |
//! |---|---|
//! | `200 Ok` | powered on, running the dashboard or a title |
//! | `620 Server Standby` | rest mode: awake enough to answer this, and nothing else |
//!
//! # This module does no I/O
//!
//! Everything here is bytes in, bytes out, so the parser is testable against a
//! real capture without a console on the bench. The socket work is in
//! [`crate::probe`]; the reason to keep them apart is that the parse is the part
//! that has to stay right when nobody has a PS5 plugged in.
//!
//! # `host-id` is the MAC address
//!
//! It is documented nowhere and it is not a coincidence. On this bench the
//! console reported `host-id:B41F4D477C99` and the ARP entry for the address it
//! answered from was `b4:1f:4d:47:7c:99` — the same six bytes. That matters
//! because it is the one identity that survives DHCP, so it is what the device
//! record is keyed on, and it is what [`crate`] hands to the OUI lookup.
//!
//! Stated as measured rather than as a guarantee: it is the MAC of the interface
//! the console answered on, so a console moved from Ethernet to Wi-Fi reports a
//! different one. That is a device changing its identity, and the register is
//! right to treat it as one.

use std::collections::BTreeMap;

/// Which console generation a port and protocol version belong to.
///
/// The version string is not decoration — a PS4 answers `00030010` with silence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Ps5,
    Ps4,
}

impl Family {
    /// Every family this agent probes, in the order it probes them.
    pub const ALL: [Family; 2] = [Family::Ps5, Family::Ps4];

    pub fn port(self) -> u16 {
        match self {
            Family::Ps5 => 9302,
            Family::Ps4 => 987,
        }
    }

    pub fn protocol_version(self) -> &'static str {
        match self {
            Family::Ps5 => "00030010",
            Family::Ps4 => "00020020",
        }
    }
}

/// Build a `SRCH` datagram. Passive: it asks, it changes nothing.
pub fn search_datagram(family: Family) -> Vec<u8> {
    format!(
        "SRCH * HTTP/1.1\ndevice-discovery-protocol-version:{}\n\n",
        family.protocol_version()
    )
    .into_bytes()
}

/// Build a `WAKEUP` datagram.
///
/// `credential` is opaque here on purpose — see [`crate::control`] for where it
/// comes from and why this agent will not invent one.
pub fn wakeup_datagram(family: Family, credential: &str) -> Vec<u8> {
    format!(
        "WAKEUP * HTTP/1.1\nclient-type:vr\nauth-type:R\nmodel:w\napp-type:r\n\
         user-credential:{credential}\ndevice-discovery-protocol-version:{}\n\n",
        family.protocol_version()
    )
    .into_bytes()
}

/// Build a `LAUNCH` datagram — asks a woken console to open its session port.
pub fn launch_datagram(family: Family, credential: &str) -> Vec<u8> {
    format!(
        "LAUNCH * HTTP/1.1\nuser-credential:{credential}\n\
         device-discovery-protocol-version:{}\n\n",
        family.protocol_version()
    )
    .into_bytes()
}

/// What the status line said about the power state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    /// `200` — on.
    Ready,
    /// `620` — rest mode.
    Standby,
    /// A code this protocol has not been seen to use. Carried rather than
    /// collapsed into an error: an unknown state is a fact, and rounding it to
    /// "off" would put a wrong word on somebody's console.
    Unknown(u16),
}

impl Power {
    /// The word published to the retained `power` topic.
    pub fn label(self) -> String {
        match self {
            Power::Ready => "on".to_string(),
            Power::Standby => "rest".to_string(),
            Power::Unknown(code) => format!("unknown ({code})"),
        }
    }
}

/// A parsed `SRCH` reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub code: u16,
    pub power: Power,
    /// Headers, lower-cased keys. `BTreeMap` so the debug output is stable.
    pub headers: BTreeMap<String, String>,
}

impl Response {
    pub fn header(&self, key: &str) -> Option<&str> {
        self.headers.get(key).map(String::as_str)
    }

    /// The MAC, and the identity everything downstream is keyed on.
    pub fn host_id(&self) -> Option<&str> {
        self.header("host-id")
    }

    /// `PS5` or `PS4` as the console itself spells it.
    pub fn host_type(&self) -> Option<&str> {
        self.header("host-type")
    }

    pub fn host_name(&self) -> Option<&str> {
        self.header("host-name")
    }

    /// The title on screen, present only when [`Power::Ready`].
    pub fn running_app(&self) -> Option<&str> {
        self.header("running-app-name")
    }

    pub fn running_app_id(&self) -> Option<&str> {
        self.header("running-app-titleid")
    }
}

/// Parse a datagram. `None` when it is not a DDP reply at all.
///
/// Tolerant of `\r\n` because the request this answers uses bare `\n` and there
/// is no reason to assume the reply matches.
pub fn parse(bytes: &[u8]) -> Option<Response> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.lines();
    let status = lines.next()?.trim();
    let mut fields = status.split_whitespace();
    let version = fields.next()?;
    if !version.starts_with("HTTP/") {
        return None;
    }
    let code: u16 = fields.next()?.parse().ok()?;

    let mut headers = BTreeMap::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
    }

    let power = match code {
        200 => Power::Ready,
        620 => Power::Standby,
        other => Power::Unknown(other),
    };
    Some(Response { code, power, headers })
}

/// Render `system-version` as the number the console shows in Settings.
///
/// Eight digits, the first four of which are the version: `13600007` is 13.60.
/// Anything that is not eight digits is returned verbatim — an unrecognised
/// encoding said back exactly is useful, and a wrong version number is not.
pub fn decode_system_version(raw: &str) -> String {
    let raw = raw.trim();
    if raw.len() != 8 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return raw.to_string();
    }
    let major = raw[0..2].trim_start_matches('0');
    let major = if major.is_empty() { "0" } else { major };
    format!("{major}.{}", &raw[2..4])
}

/// `B41F4D477C99` as `b4:1f:4d:47:7c:99`.
///
/// The colon-separated form is what `apkaudio-maclookup` parses and what every
/// other agent publishes, so the translation happens once, here.
pub fn mac_from_host_id(host_id: &str) -> Option<String> {
    let hex: String = host_id.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 12 {
        return None;
    }
    let lower = hex.to_ascii_lowercase();
    let pairs: Vec<String> = (0..6).map(|i| lower[i * 2..i * 2 + 2].to_string()).collect();
    Some(pairs.join(":"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The exact bytes the console on this bench sent back, kept verbatim.
    /// Every field the agent publishes is read out of this one capture, so if
    /// the parse drifts, this is the test that says so.
    const BENCH_STANDBY: &[u8] = b"HTTP/1.1 620 Server Standby\n\
host-id:B41F4D477C99\n\
host-type:PS5\n\
host-name:PS5-760\n\
host-request-port:997\n\
device-discovery-protocol-version:00030010\n\
system-version:13600007\n\n";

    #[test]
    fn parses_the_reply_this_bench_actually_sent() {
        let r = parse(BENCH_STANDBY).expect("the bench capture must parse");
        assert_eq!(r.code, 620);
        assert_eq!(r.power, Power::Standby);
        assert_eq!(r.power.label(), "rest");
        assert_eq!(r.host_id(), Some("B41F4D477C99"));
        assert_eq!(r.host_type(), Some("PS5"));
        assert_eq!(r.host_name(), Some("PS5-760"));
        assert_eq!(r.header("host-request-port"), Some("997"));
        assert_eq!(r.header("system-version"), Some("13600007"));
        // Rest mode runs nothing, and must not claim to.
        assert_eq!(r.running_app(), None);
    }

    #[test]
    fn a_powered_console_reports_ready_and_its_title() {
        let awake = b"HTTP/1.1 200 Ok\nhost-id:B41F4D477C99\nhost-type:PS5\n\
running-app-name:Gran Turismo 7\nrunning-app-titleid:PPSA01316\n\n";
        let r = parse(awake).unwrap();
        assert_eq!(r.power, Power::Ready);
        assert_eq!(r.power.label(), "on");
        assert_eq!(r.running_app(), Some("Gran Turismo 7"));
        assert_eq!(r.running_app_id(), Some("PPSA01316"));
    }

    /// CRLF must not smuggle a `\r` into a published value.
    #[test]
    fn crlf_replies_parse_without_trailing_carriage_returns() {
        let r = parse(b"HTTP/1.1 200 Ok\r\nhost-name:PS5-760\r\n\r\n").unwrap();
        assert_eq!(r.host_name(), Some("PS5-760"));
    }

    #[test]
    fn an_unknown_status_is_carried_not_rounded_to_off() {
        let r = parse(b"HTTP/1.1 999 Whatever\n\n").unwrap();
        assert_eq!(r.power, Power::Unknown(999));
        assert_eq!(r.power.label(), "unknown (999)");
    }

    #[test]
    fn non_ddp_datagrams_are_rejected() {
        assert!(parse(b"").is_none());
        assert!(parse(b"nonsense").is_none());
        assert!(parse(&[0xff, 0xfe, 0x00]).is_none());
    }

    #[test]
    fn the_search_datagram_carries_the_version_its_port_expects() {
        let ps5 = String::from_utf8(search_datagram(Family::Ps5)).unwrap();
        assert!(ps5.starts_with("SRCH * HTTP/1.1\n"));
        assert!(ps5.contains("device-discovery-protocol-version:00030010"));
        assert!(ps5.ends_with("\n\n"));
        assert_eq!(Family::Ps5.port(), 9302);

        let ps4 = String::from_utf8(search_datagram(Family::Ps4)).unwrap();
        assert!(ps4.contains("device-discovery-protocol-version:00020020"));
        assert_eq!(Family::Ps4.port(), 987);
    }

    #[test]
    fn wakeup_and_launch_carry_the_credential() {
        let w = String::from_utf8(wakeup_datagram(Family::Ps5, "12345678901234567890")).unwrap();
        assert!(w.starts_with("WAKEUP * HTTP/1.1\n"));
        assert!(w.contains("user-credential:12345678901234567890\n"));
        assert!(w.contains("client-type:vr\n"));
        assert!(w.ends_with("\n\n"));

        let launched = String::from_utf8(launch_datagram(Family::Ps5, "abc")).unwrap();
        assert!(launched.starts_with("LAUNCH * HTTP/1.1\n"));
        assert!(launched.contains("user-credential:abc\n"));
    }

    #[test]
    fn decodes_the_firmware_this_bench_reported() {
        assert_eq!(decode_system_version("13600007"), "13.60");
        assert_eq!(decode_system_version("08520001"), "8.52");
        assert_eq!(decode_system_version("09030000"), "9.03");
    }

    /// An encoding this does not recognise survives verbatim rather than
    /// becoming a wrong version number.
    #[test]
    fn unrecognised_system_versions_pass_through() {
        assert_eq!(decode_system_version("13.60"), "13.60");
        assert_eq!(decode_system_version(""), "");
        assert_eq!(decode_system_version("1234567"), "1234567");
    }

    /// The measured equality this agent's identity rests on.
    #[test]
    fn host_id_becomes_the_mac_arp_reported() {
        assert_eq!(
            mac_from_host_id("B41F4D477C99").as_deref(),
            Some("b4:1f:4d:47:7c:99")
        );
        assert_eq!(mac_from_host_id("short"), None);
        assert_eq!(mac_from_host_id(""), None);
    }
}
