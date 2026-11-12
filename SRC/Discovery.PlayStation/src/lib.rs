// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `apkaudio-playstation` — PlayStation console discovery over the Device
//! Discovery Protocol.
//!
//! Finds PS5 and PS4 consoles by unicast UDP, publishes one retained topic tree
//! per console, and keeps a live power state on it. [`ddp`] is the wire format,
//! [`probe`] is the socket work, [`control`] is the bridge from a console's
//! panel back to the hardware.
//!
//! # Why this is not the DNS-SD agent's job
//!
//! A **resting** console advertises nothing at all: `apkaudio-dnssd` browses
//! every service type on this network and a PS5 in `620 Server Standby` appears
//! in none of them, and it answers no SSDP either. Everything it will say about
//! itself in that state, it says when asked directly on UDP 9302.
//!
//! **Awake, it advertises exactly one service**, and it is not a console
//! service: `_spotify-connect._tcp`, instance `SpZc-477C99`, host
//! `PS5-477C99.local`, port 41800. Nothing in the type, the instance or the TXT
//! record says PlayStation — the name is Spotify's, keyed on three bytes of the
//! MAC — and the whole record disappears the moment the console goes back to
//! rest. A browse would therefore find this console only while somebody happens
//! to have it switched on, and could not tell you what it had found.
//!
//! So the browse is not the discovery path, and this agent polls where the
//! others listen. What that record is genuinely good for is the API it points
//! at, which [`status`] reads *after* discovery has identified the console.
//!
//! # What this reaches, stated plainly
//!
//! **Discovery and state: complete, and verified against hardware.** Which
//! consoles are on the network, what each one is called, its firmware, its MAC
//! and who made it, whether it is on or resting, and — when it is on — the title
//! it is running. All of it comes out of one `SRCH` datagram, needs no account,
//! no pairing and no credential, and disturbs nothing.
//!
//! **Wake: implemented, and gated on a credential this agent will not invent.**
//! `WAKEUP` carries a `user-credential` derived from registering with the
//! console — Settings ▸ System ▸ Remote Play ▸ Link Device, which yields an
//! eight-digit PIN that is exchanged, once, for a registration key. That
//! exchange is a credentialed enrolment against a specific PSN account, not
//! something an agent performs on a network it merely found a console on. So
//! [`control`] sends `WAKEUP` when it has been given a credential and retains a
//! `registered` readout saying so when it has not — the same honesty
//! `apkaudio-appletv` applies to HomeKit pairing, for the same reason: a Wake
//! button that silently does nothing is worse than one that says why.
//!
//! **The Remote Play session: not implemented, and not half-written here.**
//! Past `LAUNCH` the protocol becomes an ECDH handshake keying an AES-CBC
//! control channel carrying its own congestion control, and a video path that is
//! only useful with a decoder attached. It is a media client, not a control
//! surface, and this ecosystem's interest in a console is telemetry and power —
//! what it is doing and whether it is awake — which the paragraphs above deliver
//! in full.
//!
//! # Two cadences
//!
//! Sweeping 253 addresses to re-read one console's power state would be silly,
//! and reading it once at startup would make the state a lie within a minute.
//! So [`run_browse_agent`] does both: a full unicast sweep every
//! [`Settings::sweep_every`] (`sweep_s`) to find consoles that appeared, and a
//! direct question to each console already known every [`Settings::poll_every`]
//! (`poll_s`) to keep its state current. Both are `[playstation]` keys in
//! config.ini, read by [`Settings::from_ini`]. See [`probe`] for why the
//! sweep is unicast rather than the broadcast every description of DDP calls for.

pub mod control;
pub mod ddp;
pub mod probe;
pub mod status;

pub use control::run_control_agent;

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use apkaudio_contracts::device_publish::Sighting;
use apkaudio_contracts::device_record::DeviceRecordStatus;
use apkaudio_contracts::presence;
use apkaudio_contracts::topics::{self, sanitize_segment};

use crate::ddp::{Family, Power, Response};
use crate::probe::{Found, Probe};

/// The bus token: the `[section]` in config.ini and the protocol in every topic.
pub const PROTO: &str = "playstation";

/// Where every retained topic this agent writes begins:
/// `APK.audio/System/Protocols/playstation/Device`, built by the contract
/// (RP-07) rather than typed. No trailing slash.
pub fn device_root() -> String {
    topics::protocols(PROTO, &["Device"]).expect("`playstation` and `Device` are legal topic segments")
}

/// One console's retained subtree, `{device_root}/{key}`, or `None` for a key
/// the contract refuses (which `sanitize_segment` should never produce).
pub fn device_prefix(key: &str) -> Option<String> {
    topics::protocols(PROTO, &["Device", key]).ok()
}

/// The compiled-in config.ini — what the runner publishes and the default here.
pub const CONFIG_INI: &str = include_str!("../config.ini");

/// The browse loop's tunables, every one a key under `[playstation]` in
/// config.ini (RP-14). A missing or malformed key is named, not guessed.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// `sweep_s`: how often the whole subnet is asked. Consoles do not move
    /// often, and a sweep is 506 datagrams.
    pub sweep_every: Duration,
    /// `poll_s`: how often a console already known is asked. This is what
    /// makes the `power` readout worth looking at.
    pub poll_every: Duration,
    /// `misses_before_unresponsive`: missed polls before a console is called
    /// unresponsive rather than resting. Three and not one: a dropped datagram
    /// is normal on UDP, and calling a console gone because one reply went
    /// missing would flicker the panel.
    pub misses_before_unresponsive: u32,
    /// `hosts`: the addresses to sweep (`a.b.c.d`, `a.b.c.0/24`, comma
    /// separated), `None` when the key is empty — this host's /24. In
    /// config.ini so the runner publishes it on `…/playstation/config` like
    /// every other tunable (audit 2026-10-30); `--hosts` /
    /// `APK_PLAYSTATION_HOSTS` still override it for one node.
    pub hosts: Option<String>,
}

impl Settings {
    /// Parse `[playstation]` out of an ini text.
    pub fn from_ini(text: &str) -> Result<Settings, String> {
        let sweep_s = positive(text, "sweep_s")?;
        let poll_s = positive(text, "poll_s")?;
        let misses = positive(text, "misses_before_unresponsive")?;
        let misses = u32::try_from(misses).map_err(|_| format!("misses_before_unresponsive = {misses} is too large"))?;
        let hosts = value_of(text, "hosts").ok_or_else(|| format!("config.ini [{PROTO}] declares no hosts (empty = this host's /24)"))?;
        Ok(Settings {
            sweep_every: Duration::from_secs(sweep_s),
            poll_every: Duration::from_secs(poll_s),
            misses_before_unresponsive: misses,
            hosts: Some(hosts).filter(|h| !h.is_empty()),
        })
    }

    /// What to sweep: a non-empty override (`--hosts` / `APK_PLAYSTATION_HOSTS`)
    /// wins, else config.ini's `hosts`, else `None` (this host's /24).
    pub fn sweep_spec(&self, overridden: Option<&str>) -> Option<String> {
        overridden.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).or_else(|| self.hosts.clone())
    }

    /// `APK_PLUGIN_CONFIG` when it names a file whose keys parse (the runner's
    /// own override, so both read one file), else the compiled-in file — which
    /// a test holds to parse. An override that does not parse is said once.
    pub fn load() -> Settings {
        if let Some(text) = std::env::var("APK_PLUGIN_CONFIG").ok().and_then(|p| std::fs::read_to_string(p).ok()) {
            match Settings::from_ini(&text) {
                Ok(s) => return s,
                Err(why) => apk_plugin_runner::elog!(warn, "⚠️  [PLAYSTATION] APK_PLUGIN_CONFIG: {why} — using the compiled-in config.ini"),
            }
        }
        Settings::from_ini(CONFIG_INI).expect("the compiled-in config.ini declares every [playstation] key")
    }
}

/// A positive whole number under `key` in `[playstation]`, or an error naming it.
fn positive(text: &str, key: &str) -> Result<u64, String> {
    let value = value_of(text, key).ok_or_else(|| format!("config.ini [{PROTO}] declares no {key}"))?;
    match value.parse::<u64>() {
        Ok(0) => Err(format!("{key} = 0 is not allowed")),
        Ok(n) => Ok(n),
        Err(_) => Err(format!("{key} = {value} is not a whole number")),
    }
}

/// The raw text under `key` in `[playstation]` (last one wins), or `None`.
fn value_of(text: &str, key: &str) -> Option<String> {
    let mut in_section = false;
    let mut found = None;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_section = line == format!("[{PROTO}]");
            continue;
        }
        if !in_section || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            found = Some(v.trim().to_string());
        }
    }
    found
}

/// How long either HTTP probe in [`status`] may take.
///
/// Short on purpose: both endpoints are on the same LAN segment and answered in
/// single-digit milliseconds on the bench, so a second is already generous, and
/// two of these sit inside a ten-second poll.
const TELEMETRY_TIMEOUT: Duration = Duration::from_secs(1);


/// Retained attribute keys, in the order the Discovered tab renders them.
/// Public because `main.rs`'s `--once` prints the same field list the browse
/// loop publishes — one order, one place, so the diagnostic cannot drift from
/// what the panel actually reads.
pub const DEVICE_KEYS: [&str; 28] = [
    "device",
    "model",
    "host_type",
    // The console's own identity, and the MAC it is the same six bytes as —
    // see `ddp::mac_from_host_id` for the measurement behind that claim.
    "host_id",
    "mac",
    "vendor",
    "address",
    "firmware",
    // "on" / "rest" / "unreachable". The one field worth polling for.
    "power",
    // Present only while the console is on. Blanked, not left stale, when it
    // goes back to rest — a title name still on screen for a sleeping console
    // is a false statement, and this agent has the fact needed to avoid it.
    "running_app",
    "running_app_id",
    // Round-trip time of one DDP datagram, in milliseconds. `-` after a sweep
    // and a number a beat later — see `probe::Found::rtt_ms` for why a swept
    // reply is not timed.
    "rtt_ms",
    // The Remote Play port answers even to an agent it will not register, and
    // what it says is worth publishing: whether the port is open at all, the
    // protocol version, and the code it refused with. See `status`.
    "remote_play",
    "rp_version",
    "rp_reason",
    // Spotify Connect — an unauthenticated, read-only `getInfo` on TCP 41800,
    // which the console advertises on mDNS while it is awake.
    "spotify_api",
    "spotify_availability",
    // Whether somebody is signed in. NEVER who: see `status`.
    "spotify_signed_in",
    "spotify_device_type",
    "spotify_brand",
    "spotify_model",
    "spotify_version",
    "spotify_device_id",
    "request_port",
    "protocol_version",
    "status",
    // `-1` while the console is answering — see `apkaudio_contracts::presence`.
    "last_online",
    "online_since",
];

/// Marketing name for what `host-type` says.
///
/// Only the two values this protocol is known to use are mapped; anything else
/// is returned verbatim rather than guessed at.
pub fn decode_model(host_type: &str) -> String {
    match host_type.trim().to_ascii_uppercase().as_str() {
        "PS5" => "PlayStation 5".to_string(),
        "PS4" => "PlayStation 4".to_string(),
        "" => "PlayStation".to_string(),
        other => other.to_string(),
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Addresses to sweep.
///
/// `spec` takes addresses and `a.b.c.0/24` blocks, comma separated. `None` — the
/// normal case — sweeps the /24 this host is on, which is where a console served
/// by the same DHCP server will be.
///
/// The value arrives as an argument rather than being read from the environment
/// here, because the Rust binaries read the environment through clap `env =`.
/// One reader, in `main.rs`, named on the flag that carries it — so `--hosts` on
/// the command line and `APK_PLAYSTATION_HOSTS` in `Docker/docker-compose.yml`
/// are the same knob rather than two that can disagree.
pub fn configured_targets(spec: Option<&str>) -> Vec<Ipv4Addr> {
    if let Some(spec) = spec.map(str::trim).filter(|s| !s.is_empty()) {
        let explicit = probe::parse_targets(spec);
        if !explicit.is_empty() {
            return explicit;
        }
        apk_plugin_runner::elog!(warn, "   ⚠️  [PLAYSTATION] hosts={spec:?} named no usable address — falling back to this host's /24");
    }
    match probe::local_ipv4() {
        Some(me) => probe::subnet_hosts(me),
        None => Vec::new(),
    }
}

/// Everything an awake console will tell you, gathered in one place.
///
/// Empty for a console that is resting or gone: in `620 Server Standby` every
/// TCP port on the console is refused, so there is nothing here to read and
/// nothing published claims otherwise.
#[derive(Clone, Debug, Default)]
pub struct Telemetry {
    pub remote_play: status::RemotePlay,
    pub spotify: status::Spotify,
}

/// The retained values for one console, in `DEVICE_KEYS` order.
///
/// Split out from the publish loop so the field mapping can be tested against a
/// real capture without a broker — the loop below is I/O, this is the contract.
pub fn attributes(
    found: &Found,
    vendor: Option<&str>,
    online_since: u64,
    reachable: bool,
    telemetry: &Telemetry,
) -> Vec<String> {
    let r: &Response = &found.response;
    let host_id = r.host_id().unwrap_or_default();
    let mac = ddp::mac_from_host_id(host_id).unwrap_or_else(|| "-".to_string());
    let dash = |s: Option<&str>| match s {
        Some(v) if !v.is_empty() => v.to_string(),
        _ => "-".to_string(),
    };
    let on = reachable && r.power == Power::Ready;

    vec![
        dash(r.host_name()),
        decode_model(r.host_type().unwrap_or_default()),
        dash(r.host_type()),
        if host_id.is_empty() { "-".into() } else { host_id.to_string() },
        mac,
        dash(vendor),
        found.address.to_string(),
        ddp::decode_system_version(r.header("system-version").unwrap_or_default()),
        if reachable { r.power.label() } else { "unreachable".to_string() },
        // Blank the title the moment the console is not running one.
        if on { dash(r.running_app()) } else { "-".to_string() },
        if on { dash(r.running_app_id()) } else { "-".to_string() },
        match found.rtt_ms {
            Some(ms) if reachable => ms.to_string(),
            _ => "-".to_string(),
        },
        if on { telemetry.remote_play.label() } else { "-".to_string() },
        if on { dash(telemetry.remote_play.version.as_deref()) } else { "-".to_string() },
        if on { dash(telemetry.remote_play.reason.as_deref()) } else { "-".to_string() },
        if on && telemetry.spotify.reachable { "yes".to_string() } else if on { "no".to_string() } else { "-".to_string() },
        if on { dash(telemetry.spotify.availability.as_deref()) } else { "-".to_string() },
        if on && telemetry.spotify.reachable {
            if telemetry.spotify.signed_in { "yes".to_string() } else { "no".to_string() }
        } else { "-".to_string() },
        if on { dash(telemetry.spotify.device_type.as_deref()) } else { "-".to_string() },
        if on { dash(telemetry.spotify.brand.as_deref()) } else { "-".to_string() },
        if on { dash(telemetry.spotify.model.as_deref()) } else { "-".to_string() },
        if on { dash(telemetry.spotify.version.as_deref()) } else { "-".to_string() },
        if on { dash(telemetry.spotify.device_id.as_deref()) } else { "-".to_string() },
        dash(r.header("host-request-port")),
        dash(r.header("device-discovery-protocol-version")),
        if reachable { "identified".to_string() } else { "unresponsive".to_string() },
        if reachable { presence::ONLINE_NOW.to_string() } else { now_secs().to_string() },
        online_since.to_string(),
    ]
}

/// One console this agent has seen, and what it last knew about it.
struct Known {
    family: Family,
    key: String,
    misses: u32,
    last: Found,
    /// Refreshed only while the console is awake — see [`Telemetry`].
    telemetry: Telemetry,
}

/// Blocking discovery loop — run this on a dedicated thread.
///
/// `hosts` is the per-node override (`--hosts` / `APK_PLAYSTATION_HOSTS`);
/// unset or empty, config.ini's `hosts` is swept ([`Settings::sweep_spec`]).
pub fn run_browse_agent(mqtt_host: &str, mqtt_port: u16, hosts: Option<&str>) {
    let settings = Settings::load();
    let spec = settings.sweep_spec(hosts);
    // The runner's session: client id unique per node and process (the fixed
    // `apkaudio-playstation` had two nodes on one broker evicting each other),
    // credentials, keep-alive, backoff-paced drain.
    let mqtt_client = apk_plugin_runner::session::Session::new(PROTO, "browse")
        .to(mqtt_host, mqtt_port)
        .capacity(32)
        .spawn_drained();
    let vendors = apkaudio_maclookup::MacVendors::start();

    let probe = match Probe::bind() {
        Ok(p) => p,
        Err(e) => {
            apk_plugin_runner::elog!(error, "❌ [PLAYSTATION] could not bind a UDP socket: {e}");
            apk_plugin_runner::loopback::fatal(format!("could not bind a UDP socket: {e}"));
            return;
        }
    };

    println!("🚀 [PLAYSTATION] sweeping for PS5/PS4 consoles (unicast — broadcast is filtered on this class of network)");

    let mut known: HashMap<Ipv4Addr, Known> = HashMap::new();
    let mut published: HashMap<String, String> = HashMap::new();
    let mut arrived = presence::Presence::new();
    // The consoles as presence (PLAN-3318.01), through
    // `apk_plugin_runner::presence`: sighted on every poll that reaches them.
    let mut last_sweep: Option<Instant> = None;

    loop {
        // THE STALL WATCHDOG (LOOSE-plugins-playstation-printers-ptp). The loop
        // turns every poll_s (a sweep adds a few seconds of listening), so
        // a loop that wedges without returning is an exit the container
        // restarts (APK_PLUGIN_STALL_SECS).
        apk_plugin_runner::tick();
        let due_for_sweep = last_sweep.is_none_or(|t| t.elapsed() >= settings.sweep_every);

        if due_for_sweep {
            last_sweep = Some(Instant::now());
            let targets = configured_targets(spec.as_deref());
            if targets.is_empty() {
                apk_plugin_runner::elog!(warn, "   ⚠️  [PLAYSTATION] no address to sweep — is there an IPv4 route?");
            }
            for found in probe.sweep(&targets, Duration::from_secs(2)) {
                let Some(host_id) = found.response.host_id().map(str::to_string) else {
                    // No identity, no row. Something answered on the port and
                    // did not say what it was, and inventing a key for it would
                    // put an anonymous console on the table.
                    continue;
                };
                let key = sanitize_segment(&host_id);

                // Finish the row before publishing any of it. A swept reply has
                // no round-trip time and no telemetry, and a default `Telemetry`
                // on an AWAKE console does not read as "not asked yet" — it
                // reads as `remote_play: closed`, which is a false statement
                // about an open port. So ask this console the two questions the
                // poll would ask, now, and publish one complete row instead of a
                // wrong one followed ten seconds later by a right one.
                let mut found = found;
                if let Some((_, rtt_ms)) =
                    probe.interrogate(found.address, found.family, Duration::from_millis(600))
                {
                    found.rtt_ms = Some(rtt_ms);
                }
                let telemetry = if found.response.power == Power::Ready {
                    Telemetry {
                        remote_play: status::remote_play(found.address, TELEMETRY_TIMEOUT),
                        spotify: status::spotify(found.address, TELEMETRY_TIMEOUT),
                    }
                } else {
                    Telemetry::default()
                };

                let entry = known.entry(found.address).or_insert(Known {
                    family: found.family,
                    key: key.clone(),
                    misses: 0,
                    last: found.clone(),
                    telemetry: Telemetry::default(),
                });
                entry.family = found.family;
                entry.key = key;
                entry.misses = 0;
                entry.last = found;
                entry.telemetry = telemetry;
            }
        } else {
            // The fast half: ask only the consoles already found.
            let addresses: Vec<(Ipv4Addr, Family)> =
                known.values().map(|k| (k.last.address, k.family)).collect();
            for (address, family) in addresses {
                match probe.interrogate(address, family, Duration::from_millis(600)) {
                    Some((response, rtt_ms)) => {
                        // Only an awake console has anything to ask. Resting, it
                        // refuses every TCP port, so probing would buy two
                        // timeouts per poll and publish the same blanks.
                        let telemetry = if response.power == Power::Ready {
                            Telemetry {
                                remote_play: status::remote_play(address, TELEMETRY_TIMEOUT),
                                spotify: status::spotify(address, TELEMETRY_TIMEOUT),
                            }
                        } else {
                            Telemetry::default()
                        };
                        if let Some(entry) = known.get_mut(&address) {
                            entry.misses = 0;
                            entry.last = Found { address, family, response, rtt_ms: Some(rtt_ms) };
                            entry.telemetry = telemetry;
                        }
                    }
                    None => {
                        if let Some(entry) = known.get_mut(&address) {
                            entry.misses = entry.misses.saturating_add(1);
                        }
                    }
                }
            }
        }

        for entry in known.values() {
            let reachable = entry.misses < settings.misses_before_unresponsive;
            let host_id = entry.last.response.host_id().unwrap_or_default().to_string();
            let mac = ddp::mac_from_host_id(&host_id);
            // `vendor` resolves out of a cache that fills in the background, so
            // the first pass may have no answer and a later one will. The
            // published-diff below is what turns that into one extra publish
            // rather than a wrong value nailed down forever.
            let vendor = mac.as_deref().and_then(|m| vendors.vendor(m));
            let online_since = arrived.since(&entry.key, now_secs());
            let values = attributes(&entry.last, vendor.as_deref(), online_since, reachable, &entry.telemetry);
            let Some(prefix) = device_prefix(&entry.key) else {
                continue;
            };

            let mut wrote = 0usize;
            for (field, value) in DEVICE_KEYS.iter().zip(values) {
                let topic = format!("{prefix}/{field}");
                if published.get(&topic).is_some_and(|prev| *prev == value) {
                    continue;
                }
                published.insert(topic.clone(), value.clone());
                wrote += 1;
                apk_plugin_runner::loopback::published(
                    mqtt_client.publish(topic, rumqttc::QoS::AtLeastOnce, true, value.into_bytes()).is_ok(),
                );
            }

            // The same console as presence, for the registry side.
            //
            // Identity is `host-id` — the MAC — and never the address or the
            // name. DHCP owns the address and an operator owns the name; the
            // console owns only this, so it is the one thing that moves when the
            // hardware does.
            let response = &entry.last.response;
            let mut sighting = Sighting::new("playstation", &host_id)
                .class("Games Console")
                .made_by(
                    vendor.as_deref().unwrap_or("Sony Interactive Entertainment"),
                    &decode_model(response.host_type().unwrap_or_default()),
                )
                .status(if reachable {
                    DeviceRecordStatus::Identified
                } else {
                    DeviceRecordStatus::Unresponsive
                });
            if let Some(mac) = mac.as_deref() {
                sighting = sighting.serial(mac);
            }
            if let Some(host_type) = response.host_type() {
                sighting = sighting.raw_idn(host_type);
            }
            if let Some(version) = response.header("system-version") {
                sighting = sighting.firmware(&ddp::decode_system_version(version));
            }
            sighting = sighting.notes(&format!(
                "{} at {}, {}",
                response.host_name().unwrap_or("unnamed"),
                entry.last.address,
                if reachable { response.power.label() } else { "unreachable".to_string() }
            ));
            // A console that stopped answering is not a sighting — three misses
            // is `unresponsive` above, and the tracker's clock (`config.ini`)
            // says it offline from the last poll that reached it.
            if reachable {
                apk_plugin_runner::presence::seen(&sighting, Some(&prefix));
            }

            // Only when it is news. A console sitting in rest mode says the same
            // thing every ten seconds for a week.
            if wrote > 0 {
                println!(
                    "   ✅ [PLAYSTATION] {} — {} at {} — {}",
                    response.host_name().unwrap_or("unnamed"),
                    decode_model(response.host_type().unwrap_or_default()),
                    entry.last.address,
                    if reachable { response.power.label() } else { "unreachable".to_string() },
                );
            }
        }

        std::thread::sleep(settings.poll_every);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The manifest the binary compiles in parses, declares the loopback port
    /// and lists the keys of config.ini's [playstation] it reads (ROAD-3478).
    /// None is unread: `enabled` is read by apk-plugin-runner (module_enabled).
    #[test]
    fn the_compiled_in_manifest_parses_and_reads_every_config_key() {
        let manifest = apkaudio_contracts::embedded_manifest!().expect("agent.toml parses");
        assert_eq!(manifest.name, "playstation");
        assert_eq!(manifest.telemetry_port, 8210);
        let config = apk_plugin_runner::ini_to_json(include_str!("../config.ini"));
        let keys: Vec<&str> = config["playstation"].as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(manifest.unread_config_keys(keys), Some(0), "every [playstation] key is read — `enabled` by the runner (module_enabled)");
    }

    /// RP-14: the cadences are config.ini keys, and the shipped values are the
    /// ones the wiki states.
    #[test]
    fn the_shipped_config_names_every_cadence() {
        let s = Settings::from_ini(CONFIG_INI).unwrap();
        assert_eq!(s.sweep_every, Duration::from_secs(300));
        assert_eq!(s.poll_every, Duration::from_secs(10));
        assert_eq!(s.misses_before_unresponsive, 3);
    }

    #[test]
    fn a_missing_or_bad_key_is_named() {
        let ok = "[playstation]\nsweep_s = 300\npoll_s = 10\nmisses_before_unresponsive = 3\nhosts =\n";
        assert!(Settings::from_ini(ok).is_ok());
        for key in ["sweep_s", "poll_s", "misses_before_unresponsive"] {
            let without: String = ok.lines().filter(|l| !l.starts_with(key)).map(|l| format!("{l}\n")).collect();
            assert!(Settings::from_ini(&without).unwrap_err().contains(key), "{key}");
        }
        assert!(Settings::from_ini(&ok.replace("poll_s = 10", "poll_s = soon")).unwrap_err().contains("poll_s"));
        assert!(Settings::from_ini(&ok.replace("poll_s = 10", "poll_s = 0")).is_err());
        assert!(Settings::from_ini(&ok.replace("[playstation]", "[other]")).is_err());
    }

    /// The sweep scope is a config.ini key (audit 2026-10-30): the shipped
    /// file names it (empty = this host's /24), a missing key is named, and a
    /// non-empty override wins over it.
    #[test]
    fn the_sweep_scope_is_config_with_an_override() {
        assert_eq!(Settings::from_ini(CONFIG_INI).unwrap().hosts, None, "shipped: this host's /24");
        let ok = "[playstation]\nsweep_s = 300\npoll_s = 10\nmisses_before_unresponsive = 3\nhosts = 10.0.0.0/24\n";
        let s = Settings::from_ini(ok).unwrap();
        assert_eq!(s.hosts.as_deref(), Some("10.0.0.0/24"));
        assert_eq!(s.sweep_spec(None).as_deref(), Some("10.0.0.0/24"));
        assert_eq!(s.sweep_spec(Some("  ")).as_deref(), Some("10.0.0.0/24"), "an empty override is no override");
        assert_eq!(s.sweep_spec(Some("10.0.0.7")).as_deref(), Some("10.0.0.7"));
        let without = ok.replace("hosts = 10.0.0.0/24\n", "");
        assert!(Settings::from_ini(&without).unwrap_err().contains("hosts"));
    }

    /// RP-07: the root and every prefix come from the contract.
    #[test]
    fn the_device_root_is_the_contracts() {
        assert_eq!(device_root(), topics::protocols("playstation", &["Device"]).unwrap());
        assert_eq!(device_prefix("abc123").unwrap(), format!("{}/abc123", device_root()));
        assert!(device_prefix("a/b").is_none());
    }

    fn bench_console(status: &[u8]) -> Found {
        Found {
            address: Ipv4Addr::new(44, 44, 44, 157),
            family: Family::Ps5,
            response: ddp::parse(status).expect("capture must parse"),
            rtt_ms: Some(3),
        }
    }

    /// Exactly what the console returned on the two endpoints while awake.
    fn bench_telemetry() -> Telemetry {
        Telemetry {
            remote_play: status::RemotePlay {
                reachable: true,
                version: Some("1.0".into()),
                reason: Some("80108bff".into()),
            },
            spotify: status::parse_spotify(
                r#"{"activeUser":"","availability":"NOT-INSTALLED","brandDisplayName":"sony_tv",
"deviceID":"e3dafda526b306c19b576e0cbcb6d81c4077c143","deviceType":"GAMECONSOLE",
"modelDisplayName":"ps5","remoteName":"PS5-760","version":"2.7.1"}"#,
            )
            .expect("the bench body must parse"),
        }
    }

    const STANDBY: &[u8] = b"HTTP/1.1 620 Server Standby\nhost-id:B41F4D477C99\nhost-type:PS5\n\
host-name:PS5-760\nhost-request-port:997\ndevice-discovery-protocol-version:00030010\n\
system-version:13600007\n\n";

    /// Every value the Discovered tab shows for the console on this bench.
    #[test]
    fn the_bench_console_maps_onto_every_declared_field() {
        let values = attributes(&bench_console(STANDBY), Some("Sony Interactive Entertainment"), 1_700_000_000, true, &Telemetry::default());
        assert_eq!(values.len(), DEVICE_KEYS.len());
        let by_key: HashMap<&str, String> =
            DEVICE_KEYS.iter().copied().zip(values).collect();

        assert_eq!(by_key["device"], "PS5-760");
        assert_eq!(by_key["model"], "PlayStation 5");
        assert_eq!(by_key["host_type"], "PS5");
        assert_eq!(by_key["host_id"], "B41F4D477C99");
        assert_eq!(by_key["mac"], "b4:1f:4d:47:7c:99");
        assert_eq!(by_key["vendor"], "Sony Interactive Entertainment");
        assert_eq!(by_key["address"], "44.44.44.157");
        assert_eq!(by_key["firmware"], "13.60");
        assert_eq!(by_key["power"], "rest");
        assert_eq!(by_key["request_port"], "997");
        assert_eq!(by_key["status"], "identified");
        assert_eq!(by_key["last_online"], presence::ONLINE_NOW);
        assert_eq!(by_key["online_since"], "1700000000");
    }

    /// A resting console is running nothing, and must not still be showing the
    /// last title it ran.
    #[test]
    fn a_resting_console_reports_no_title() {
        let values = attributes(&bench_console(STANDBY), None, 0, true, &Telemetry::default());
        let by_key: HashMap<&str, String> = DEVICE_KEYS.iter().copied().zip(values).collect();
        assert_eq!(by_key["running_app"], "-");
        assert_eq!(by_key["running_app_id"], "-");
        // And an unresolved vendor is a dash, not a guess.
        assert_eq!(by_key["vendor"], "-");
    }

    #[test]
    fn a_powered_console_reports_the_title_on_screen() {
        let awake = b"HTTP/1.1 200 Ok\nhost-id:B41F4D477C99\nhost-type:PS5\nhost-name:PS5-760\n\
running-app-name:Astro's Playroom\nrunning-app-titleid:PPSA01325\nsystem-version:13600007\n\n";
        let values = attributes(&bench_console(awake), None, 0, true, &bench_telemetry());
        let by_key: HashMap<&str, String> = DEVICE_KEYS.iter().copied().zip(values).collect();
        assert_eq!(by_key["power"], "on");
        assert_eq!(by_key["running_app"], "Astro's Playroom");
        assert_eq!(by_key["running_app_id"], "PPSA01325");

        // And the two surfaces only an awake console exposes.
        assert_eq!(by_key["rtt_ms"], "3");
        assert_eq!(by_key["remote_play"], "ready (RP 1.0)");
        assert_eq!(by_key["rp_version"], "1.0");
        assert_eq!(by_key["rp_reason"], "80108bff");
        assert_eq!(by_key["spotify_api"], "yes");
        assert_eq!(by_key["spotify_availability"], "NOT-INSTALLED");
        assert_eq!(by_key["spotify_signed_in"], "no");
        assert_eq!(by_key["spotify_device_type"], "GAMECONSOLE");
        assert_eq!(by_key["spotify_brand"], "sony_tv");
        assert_eq!(by_key["spotify_model"], "ps5");
        assert_eq!(by_key["spotify_version"], "2.7.1");
    }

    /// A resting console refuses every TCP port, so every telemetry column is a
    /// dash — never the value from the last time it was awake.
    #[test]
    fn a_resting_console_publishes_no_stale_telemetry() {
        let values = attributes(&bench_console(STANDBY), None, 0, true, &bench_telemetry());
        let by_key: HashMap<&str, String> = DEVICE_KEYS.iter().copied().zip(values).collect();
        for key in [
            "remote_play", "rp_version", "rp_reason", "spotify_api",
            "spotify_availability", "spotify_signed_in", "spotify_device_type",
            "spotify_brand", "spotify_model", "spotify_version", "spotify_device_id",
        ] {
            assert_eq!(by_key[key], "-", "{key} survived the console going to sleep");
        }
    }

    /// A console that stopped answering is unreachable — which is NOT "off" and
    /// NOT "rest". The agent cannot see the difference and does not claim to.
    #[test]
    fn an_unreachable_console_says_so_rather_than_guessing_at_rest() {
        let values = attributes(&bench_console(STANDBY), None, 42, false, &Telemetry::default());
        let by_key: HashMap<&str, String> = DEVICE_KEYS.iter().copied().zip(values).collect();
        assert_eq!(by_key["power"], "unreachable");
        assert_eq!(by_key["status"], "unresponsive");
        assert_ne!(by_key["last_online"], presence::ONLINE_NOW);
    }

    #[test]
    fn model_names_are_mapped_and_unknowns_survive() {
        assert_eq!(decode_model("PS5"), "PlayStation 5");
        assert_eq!(decode_model("ps4"), "PlayStation 4");
        assert_eq!(decode_model("PS6"), "PS6");
        assert_eq!(decode_model(""), "PlayStation");
    }

    #[test]
    fn the_topic_key_is_the_host_id_and_survives_sanitising() {
        assert_eq!(sanitize_segment("B41F4D477C99"), "B41F4D477C99");
    }
}

/// This crate's own self test — what it can prove about itself with nothing
/// plugged in. Reached from the bus through `outgoing/selftest_run`; see
/// `apkaudio_contracts::self_test` for the two inputs and the withdrawal the
/// first of them performs. PLAN-459.01.
pub mod self_test;
