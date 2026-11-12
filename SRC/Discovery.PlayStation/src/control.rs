// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The bridge between a PlayStation console panel and the console.
//!
//! Same shape as the Cast and AirPlay bridges: the panel publishes a value on
//! `.../Device/<host-id>/Control/<Verb>` and knows nothing about DDP, while
//! everything protocol-shaped happens here.
//!
//! # It reports where it stands, because it usually cannot act
//!
//! `WAKEUP` and `LAUNCH` both carry a `user-credential`, and this agent is not
//! in a position to have one. Getting it means registering with the console —
//! Settings ▸ System ▸ Remote Play ▸ Link Device gives an eight-digit PIN which
//! is exchanged once, against a PSN account, for a registration key. That is a
//! credentialed enrolment on somebody's account, not a thing an agent does
//! because it found a console on a network.
//!
//! So the credential is supplied or it is not, and either way the panel is told:
//! a retained `registered` topic per console reads `yes` when a credential is
//! configured for it and `no credential` when it is not. An operator pressing
//! Wake against an unregistered console is told what is missing instead of
//! watching a button do nothing — which is the whole reason this readout exists
//! in the AirPlay bridge too.
//!
//! # Nothing here reports success
//!
//! `WAKEUP` is a datagram. There is no reply, no acknowledgement, and no
//! connection to fail — a console that ignores it and a console that never
//! received it look identical from this side. So a sent wake retains
//! `wake sent`, and the truth about whether it worked arrives ten seconds later
//! from [`crate::run_browse_agent`], which asks the console directly and
//! publishes `power`. Claiming success here would be claiming a datagram left
//! the building, which is not what the operator asked.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};

use crate::ddp::{self, Family};
use crate::probe::Probe;
use crate::{device_prefix, device_root};

/// Every console's subtree: `{device_root}/#`, derived from the contract's
/// root (RP-07) so the filter and the rows cannot drift apart.
fn device_filter() -> String {
    format!("{}/#", device_root())
}

#[derive(Clone, Debug, Default)]
struct Endpoint {
    address: Option<Ipv4Addr>,
    host_type: String,
}

impl Endpoint {
    /// Which port and protocol version this console answers on.
    ///
    /// From the published `host_type`, defaulting to PS5: a console whose type
    /// has not arrived yet is far more likely to be the newer one, and the wrong
    /// guess costs a dropped datagram rather than a wrong action.
    fn family(&self) -> Family {
        if self.host_type.eq_ignore_ascii_case("PS4") {
            Family::Ps4
        } else {
            Family::Ps5
        }
    }
}

/// The credential for one console, or nothing.
///
/// Per-console first — `APK_PLAYSTATION_CREDENTIAL_B41F4D477C99`, the host-id
/// upper-cased — then `APK_PLAYSTATION_CREDENTIAL` as the single-console case.
/// Read from the environment and never from a file in this repository: it is a
/// credential, and the one place it must not end up is version control.
pub fn credential_for(host_id: &str) -> Option<String> {
    let specific = format!(
        "APK_PLAYSTATION_CREDENTIAL_{}",
        host_id.to_ascii_uppercase().replace(['-', ':'], "")
    );
    for name in [specific.as_str(), "APK_PLAYSTATION_CREDENTIAL"] {
        if let Ok(value) = std::env::var(name) {
            let value = value.trim().to_string();
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    None
}

/// Blocking control loop — run this on a dedicated thread.
pub fn run_control_agent(mqtt_host: &str, mqtt_port: u16) {
    // The runner's session: client id unique per node and process,
    // credentials, keep-alive. Read here rather than drained, because this
    // agent acts on what arrives.
    let (client, mut connection) = apk_plugin_runner::session::Session::new(crate::PROTO, "control")
        .to(mqtt_host, mqtt_port)
        .capacity(64)
        .connect();

    let filter = device_filter();
    let root = format!("{}/", device_root());
    if let Err(e) = client.subscribe(filter.as_str(), rumqttc::QoS::AtLeastOnce) {
        apk_plugin_runner::elog!(error, "❌ [PS-CTL] could not subscribe: {e}");
        apk_plugin_runner::loopback::fatal(format!("control agent could not subscribe: {e}"));
        return;
    }

    let probe = match Probe::bind() {
        Ok(p) => p,
        Err(e) => {
            apk_plugin_runner::elog!(error, "❌ [PS-CTL] could not bind a UDP socket: {e}");
            apk_plugin_runner::loopback::fatal(format!("control agent could not bind a UDP socket: {e}"));
            return;
        }
    };

    let book: Arc<Mutex<HashMap<String, Endpoint>>> = Arc::new(Mutex::new(HashMap::new()));

    println!("🚀 [PS-CTL] listening for console commands on {filter}");

    // Paced: an unpaced refusal here reconnects inside the same millisecond.
    // See apkaudio_contracts::broker_backoff.
    let mut backoff = apkaudio_contracts::broker_backoff::Backoff::new();
    for event in connection.iter() {
        // Every turn of the receive loop, an error included (the backoff paces
        // those to <= 60 s): the keep-alive's PingResp alone turns it every 30 s,
        // so a quiet console book still ticks and only a WEDGED loop goes silent
        // (PLAN-3428.01, RP-09 — this agent never ticked, so a hang was invisible).
        apk_plugin_runner::tick();
        let Some(event) = apkaudio_contracts::broker_backoff::step(
            "playstation:control",
            &mut backoff,
            event,
            apk_plugin_runner::session::is_refusal,
        ) else {
            continue;
        };
        let rumqttc::Event::Incoming(rumqttc::Packet::Publish(publish)) = event else {
            continue;
        };
        let Some(rest) = publish.topic.strip_prefix(root.as_str()) else {
            continue;
        };
        let payload = String::from_utf8_lossy(&publish.payload).to_string();
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() < 2 {
            continue;
        }
        let device = parts[0].to_string();

        match &parts[1..] {
            ["address"] => {
                if let Ok(ip) = payload.trim().parse::<Ipv4Addr>() {
                    let mut b = book.lock().unwrap_or_else(|e| e.into_inner());
                    b.entry(device.clone()).or_default().address = Some(ip);
                }
                // The console is on the table, so say where this agent stands
                // with it before anybody presses anything.
                report(&client, &device, "registered", registration_state(&device));
            }
            ["host_type"] => {
                let mut b = book.lock().unwrap_or_else(|e| e.into_inner());
                b.entry(device).or_default().host_type = payload.trim().to_string();
            }
            ["Control", verb] => {
                handle_control(&client, &probe, &device, verb, &payload, publish.retain, &book);
            }
            _ => {}
        }
    }
}

/// The word the panel's readout shows.
fn registration_state(device: &str) -> &'static str {
    match credential_for(device) {
        Some(_) => "yes",
        None => "no credential",
    }
}

/// `true` when the payload is a live, truthy press.
///
/// Same rule as the Cast and AirPlay bridges: every verb here is momentary, so a
/// retained payload must not replay a wake at every reconnect. Waking somebody's
/// console because an agent restarted is precisely the failure this guards.
fn is_live_press(payload: &str, retained: bool) -> bool {
    if retained {
        return false;
    }
    let raw = extract_value(payload).unwrap_or_else(|| payload.trim().to_string());
    let raw = raw.trim().trim_matches('"');
    if let Ok(number) = raw.parse::<f64>() {
        return number != 0.0;
    }
    raw.eq_ignore_ascii_case("true") || raw.eq_ignore_ascii_case("on")
}

/// Pull `"value": …` out of the browser's envelope — see the Cast bridge for why
/// this is scanned rather than deserialized.
fn extract_value(payload: &str) -> Option<String> {
    let key = "\"value\"";
    let at = payload.find(key)? + key.len();
    let rest = payload[at..].trim_start().strip_prefix(':')?.trim_start();
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        return Some(quoted[..end].to_string());
    }
    let end = rest.find(|c: char| c == ',' || c == '}').unwrap_or(rest.len());
    Some(rest[..end].trim().to_string())
}

fn handle_control(
    client: &rumqttc::Client,
    probe: &Probe,
    device: &str,
    verb: &str,
    payload: &str,
    retained: bool,
    book: &Arc<Mutex<HashMap<String, Endpoint>>>,
) {
    if !is_live_press(payload, retained) {
        return;
    }

    let endpoint = {
        let b = book.lock().unwrap_or_else(|e| e.into_inner());
        b.get(device).cloned().unwrap_or_default()
    };
    let Some(address) = endpoint.address else {
        println!("⚠️  [PS-CTL] {device} has no address yet — {verb} dropped");
        return;
    };
    let family = endpoint.family();

    let datagram = match verb {
        "Wake" | "PowerOn" => {
            let Some(credential) = credential_for(device) else {
                println!("⚠️  [PS-CTL] {device} has no registration credential — {verb} refused");
                report(client, device, "registered", "no credential");
                return;
            };
            ddp::wakeup_datagram(family, &credential)
        }
        "Launch" | "RemotePlay" => {
            let Some(credential) = credential_for(device) else {
                println!("⚠️  [PS-CTL] {device} has no registration credential — {verb} refused");
                report(client, device, "registered", "no credential");
                return;
            };
            ddp::launch_datagram(family, &credential)
        }
        // Deliberately not mapped. DDP has no standby, no power-off and no
        // transport: everything past `LAUNCH` is inside the Remote Play session,
        // which this agent does not open — see the crate docs. Naming them beats
        // sending a datagram the console has no verb for.
        "Standby" | "PowerOff" | "Sleep" | "Play" | "Pause" | "Stop" | "Home" => {
            println!("⚠️  [PS-CTL] {device}: '{verb}' is inside the Remote Play session, which this agent does not open");
            report(client, device, "last_command", "needs a Remote Play session");
            return;
        }
        other => {
            println!("⚠️  [PS-CTL] {device}: no DDP command for '{other}'");
            return;
        }
    };

    match probe.send(address, family, &datagram) {
        Ok(()) => {
            println!("   📨 [PS-CTL] {verb} sent to {device} at {address} — the next poll reports whether it took");
            report(client, device, "last_command", "wake sent");
        }
        Err(e) => {
            println!("⚠️  [PS-CTL] {device} {verb} could not be sent: {e}");
            report(client, device, "last_command", "unreachable");
        }
    }
}

/// Retain what this agent knows about its standing with a console.
///
/// Retained because it is state, not an event: a panel opened an hour from now
/// must be told the console has no credential without pressing a button to find
/// out.
fn report(client: &rumqttc::Client, device: &str, field: &str, state: &str) {
    let Some(topic) = device_prefix(device).map(|prefix| format!("{prefix}/{field}")) else {
        return;
    };
    apk_plugin_runner::loopback::published(
        client.publish(topic, rumqttc::QoS::AtLeastOnce, true, state.as_bytes()).is_ok(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browsers_envelope_is_unwrapped_to_its_value() {
        assert!(is_live_press(r#"{"servername":"APK-Shop","value":1}"#, false));
        assert!(!is_live_press(r#"{"value":0}"#, false));
        assert!(is_live_press("true", false));
        assert!(is_live_press("1", false));
        assert!(!is_live_press("false", false));
    }

    /// The guard that stops an agent restart from waking somebody's console.
    #[test]
    fn a_retained_press_never_wakes_anything() {
        assert!(!is_live_press(r#"{"value":1}"#, true));
        assert!(!is_live_press("true", true));
    }

    #[test]
    fn the_port_follows_the_published_host_type() {
        let ps4 = Endpoint { address: None, host_type: "PS4".into() };
        assert_eq!(ps4.family(), Family::Ps4);
        assert_eq!(ps4.family().port(), 987);

        let ps5 = Endpoint { address: None, host_type: "PS5".into() };
        assert_eq!(ps5.family(), Family::Ps5);

        // Unknown or not yet published: PS5, because the cost of being wrong is
        // one dropped datagram.
        let unknown = Endpoint::default();
        assert_eq!(unknown.family(), Family::Ps5);
    }

    /// No credential in the environment means no credential — never a blank one
    /// sent as if it were real.
    #[test]
    fn an_absent_credential_is_none_not_empty() {
        // SAFETY: single-threaded test process, and the value is removed again.
        unsafe {
            std::env::remove_var("APK_PLAYSTATION_CREDENTIAL");
            std::env::set_var("APK_PLAYSTATION_CREDENTIAL_AABBCCDDEEFF", "   ");
        }
        assert_eq!(credential_for("AABBCCDDEEFF"), None);
        unsafe {
            std::env::set_var("APK_PLAYSTATION_CREDENTIAL_AABBCCDDEEFF", "9876543210");
        }
        assert_eq!(credential_for("aabbccddeeff").as_deref(), Some("9876543210"));
        unsafe {
            std::env::remove_var("APK_PLAYSTATION_CREDENTIAL_AABBCCDDEEFF");
        }
    }
}
