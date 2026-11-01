// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The socket half of discovery: who to ask, and how to ask them.
//!
//! # Broadcast does not find a PlayStation on this network. Unicast does.
//!
//! Every published description of DDP says to broadcast `SRCH` to port 9302 and
//! listen. That was tried first here, to `44.44.255.255` and to
//! `255.255.255.255`, twice each, and **nothing answered** — while the console
//! was sitting at `44.44.44.157` in rest mode the whole time. The same datagram
//! sent to that address as unicast came back in one round trip.
//!
//! So the sweep is unicast, one datagram per host, and that is not a workaround
//! to be tidied away later: broadcast is filtered on plenty of managed switches
//! and every access point with client isolation, which is exactly the equipment
//! this ecosystem is deployed behind. An agent that only broadcasts reports "no
//! console found" on a network that has one, which is the worst answer a
//! discovery agent can give.
//!
//! The cost is 254 datagrams per family per sweep. They are 58 bytes each and
//! the sweep runs on a slow timer — see [`crate::run_browse_agent`] for the two
//! cadences and why there are two.
//!
//! # The console answers on a 100 ms cadence, not immediately
//!
//! Measured six times in a row on the bench: 100.4, 100.4, 100.6, 100.4, 100.4,
//! 100.4 ms. That is not the network — it is two hops on one switch — it is the
//! console's discovery responder running on a timer. **So a wait shorter than
//! about 150 ms finds nothing at all**, however healthy the console is, and
//! anyone tightening [`Probe::interrogate`]'s window to make the poll snappier
//! will silently turn a live console into an unresponsive one.
//!
//! It is also why `rtt_ms` is worth publishing at all: a figure that sits at
//! 100 ms is the console behaving normally, and a figure that climbs away from
//! it is the network between here and there, which is the fault an operator
//! would otherwise have to go looking for.
//!
//! # In rest mode this UDP port is the only thing open
//!
//! Measured on the same console: with the console in `620 Server Standby`, TCP
//! 80, 443, 987, 997, 8080, 9295, 9296 and 9302 were **all refused**. There is
//! no HTTP surface to fall back on and no port to knock. UDP 9302 is the entire
//! contact surface until something wakes it, which is why this module is the
//! whole of the agent's reach and why [`crate::control`] cannot be built on a
//! socket connect.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use crate::ddp::{self, Family, Response};

/// A console that answered, and where it answered from.
#[derive(Clone, Debug)]
pub struct Found {
    pub address: Ipv4Addr,
    pub family: Family,
    pub response: Response,
    /// Round-trip time of the datagram that produced this, in milliseconds.
    ///
    /// `None` after a sweep, and that is not an oversight: [`Probe::sweep`]
    /// sends to every address before it listens to any of them, so the elapsed
    /// time for the twentieth reply includes the nineteen sends in front of it.
    /// That number would be a measurement of this agent, not of the console.
    /// [`Probe::interrogate`] sends one datagram and times that one, so the
    /// fast poll fills this in a beat later with a figure that means something.
    pub rtt_ms: Option<u64>,
}

/// This host's primary IPv4 address.
///
/// `connect` on a UDP socket sends no packet — it only asks the kernel to pick a
/// route and bind a source address, which is the address we want. The target is
/// TEST-NET-1 (RFC 5737): it is reserved for documentation, so it is guaranteed
/// never to be a real host, and naming a live third-party address here just to
/// read our own would be rude and would break behind an egress filter.
pub fn local_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(v4) if !v4.ip().is_loopback() => Some(*v4.ip()),
        _ => None,
    }
}

/// The /24 around an address: `.1` through `.254`, minus ourselves.
///
/// A /24 and not the interface's real prefix. The bench sits on a /16, and
/// sweeping 65,534 hosts to find a games console is not discovery, it is a port
/// scan of somebody's building. The /24 is where a console handed an address by
/// the same DHCP server as this host will be; anything else is named explicitly
/// in `config.ini`, which is a decision an operator gets to make on purpose.
pub fn subnet_hosts(me: Ipv4Addr) -> Vec<Ipv4Addr> {
    let [a, b, c, _] = me.octets();
    (1u8..=254)
        .map(|d| Ipv4Addr::new(a, b, c, d))
        .filter(|ip| *ip != me)
        .collect()
}

/// Parse the `hosts` / `scan` config value: addresses and `a.b.c.0/24` blocks,
/// comma separated. Unparseable entries are skipped rather than guessed at.
pub fn parse_targets(spec: &str) -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    for token in spec.split(',') {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        match token.split_once('/') {
            None => {
                if let Ok(ip) = token.parse::<Ipv4Addr>() {
                    out.push(ip);
                }
            }
            // Only /24 is honoured, for the reason in `subnet_hosts`. A wider
            // prefix is refused rather than quietly narrowed, so nobody reads
            // `/16` in a config file and believes it was swept.
            Some((base, "24")) => {
                if let Ok(ip) = base.parse::<Ipv4Addr>() {
                    let [a, b, c, _] = ip.octets();
                    out.extend((1u8..=254).map(|d| Ipv4Addr::new(a, b, c, d)));
                }
            }
            Some(_) => {}
        }
    }
    out
}

/// One bound socket, reused for every sweep.
pub struct Probe {
    socket: UdpSocket,
}

impl Probe {
    pub fn bind() -> std::io::Result<Self> {
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.set_read_timeout(Some(Duration::from_millis(250)))?;
        Ok(Self { socket })
    }

    /// Ask every target, on every family, then listen until the replies stop.
    ///
    /// Send-all-then-listen rather than ask-and-wait per host: a console replies
    /// in about a millisecond and a dead address never replies at all, so
    /// waiting for each in turn would spend 254 timeouts to learn nothing. One
    /// console keyed by address — a PS5 answers on 9302 and stays silent on 987,
    /// so a second reply from the same address would be a genuine surprise and
    /// the first one wins.
    pub fn sweep(&self, targets: &[Ipv4Addr], listen_for: Duration) -> Vec<Found> {
        for target in targets {
            for family in Family::ALL {
                let datagram = ddp::search_datagram(family);
                let _ = self.socket.send_to(&datagram, (*target, family.port()));
            }
        }
        self.collect(listen_for)
    }

    /// Ask one console, and time it. Used on the fast timer, once discovery
    /// knows where it is.
    ///
    /// This does NOT go through [`Probe::collect`], and the difference is the
    /// whole point of the timing. `collect` listens until its deadline because
    /// a sweep wants every reply; if this used it, the elapsed time would be
    /// the deadline every single time — a `rtt_ms` field that published this
    /// agent's own timeout as though it were a measurement of the console.
    /// So this returns the instant the console answers.
    pub fn interrogate(
        &self,
        target: Ipv4Addr,
        family: Family,
        wait: Duration,
    ) -> Option<(Response, u64)> {
        let datagram = ddp::search_datagram(family);
        let sent_at = Instant::now();
        self.socket.send_to(&datagram, (target, family.port())).ok()?;

        let deadline = sent_at + wait;
        let mut received = [0u8; 2048];
        while Instant::now() < deadline {
            let Ok((len, from)) = self.socket.recv_from(&mut received) else {
                continue;
            };
            let SocketAddr::V4(from) = from else { continue };
            // Another console's reply can land on this socket mid-poll. Ignore
            // it rather than timing it against the wrong send.
            if *from.ip() != target {
                continue;
            }
            let Some(response) = ddp::parse(&received[..len]) else {
                continue;
            };
            // TRAFFIC, counted for the loopback telemetry (ROAD-3478): the
            // console answered this poll with a DDP reply.
            apk_plugin_runner::loopback::packet_received();
            return Some((response, sent_at.elapsed().as_millis() as u64));
        }
        None
    }

    /// Send a datagram this module does not interpret — the control verbs.
    ///
    /// There is no reply to wait for: `WAKEUP` is answered by the console
    /// changing state, which the next `SRCH` observes. Reporting success here
    /// would be reporting that a datagram left the building.
    pub fn send(&self, target: Ipv4Addr, family: Family, datagram: &[u8]) -> std::io::Result<()> {
        self.socket.send_to(datagram, (target, family.port())).map(|_| ())
    }

    fn collect(&self, listen_for: Duration) -> Vec<Found> {
        let mut found: HashMap<Ipv4Addr, Found> = HashMap::new();
        let deadline = Instant::now() + listen_for;
        let mut buffer = [0u8; 2048];
        while Instant::now() < deadline {
            let Ok((len, from)) = self.socket.recv_from(&mut buffer) else {
                continue;
            };
            let SocketAddr::V4(from) = from else { continue };
            let Some(response) = ddp::parse(&buffer[..len]) else {
                continue;
            };
            // TRAFFIC (ROAD-3478): a DDP reply to the sweep's SRCH.
            apk_plugin_runner::loopback::packet_received();
            // Which family answered is read from the port it came back on, not
            // from `host-type` — the header is what the console calls itself and
            // the port is what the next datagram has to be aimed at.
            let family = match from.port() {
                987 => Family::Ps4,
                _ => Family::Ps5,
            };
            found.entry(*from.ip()).or_insert(Found {
                address: *from.ip(),
                family,
                response,
                rtt_ms: None,
            });
        }
        found.into_values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subnet_is_the_24_around_us_and_excludes_us() {
        let hosts = subnet_hosts(Ipv4Addr::new(44, 44, 44, 156));
        assert_eq!(hosts.len(), 253);
        assert!(hosts.contains(&Ipv4Addr::new(44, 44, 44, 157)));
        assert!(hosts.contains(&Ipv4Addr::new(44, 44, 44, 1)));
        assert!(!hosts.contains(&Ipv4Addr::new(44, 44, 44, 156)));
        // Never the network or the broadcast address.
        assert!(!hosts.contains(&Ipv4Addr::new(44, 44, 44, 0)));
        assert!(!hosts.contains(&Ipv4Addr::new(44, 44, 44, 255)));
    }

    #[test]
    fn explicit_hosts_and_24_blocks_both_parse() {
        let one = parse_targets("44.44.44.157");
        assert_eq!(one, vec![Ipv4Addr::new(44, 44, 44, 157)]);

        let block = parse_targets("44.44.44.0/24");
        assert_eq!(block.len(), 254);
        assert!(block.contains(&Ipv4Addr::new(44, 44, 44, 157)));

        let both = parse_targets("44.44.44.157, 10.0.0.5");
        assert_eq!(both.len(), 2);
    }

    /// A prefix wider than /24 must produce nothing, so the config cannot claim
    /// a sweep that never happens.
    #[test]
    fn a_prefix_wider_than_24_is_refused_rather_than_narrowed() {
        assert!(parse_targets("44.44.0.0/16").is_empty());
        assert!(parse_targets("10.0.0.0/8").is_empty());
    }

    #[test]
    fn junk_in_the_config_is_skipped_not_guessed_at() {
        assert!(parse_targets("").is_empty());
        assert!(parse_targets("not-an-address, , 999.1.1.1").is_empty());
        assert_eq!(parse_targets("junk, 44.44.44.157").len(), 1);
    }
}
