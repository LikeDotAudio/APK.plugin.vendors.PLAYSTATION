// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `apkaudio-playstation` — the bare-metal agent, as its own process.
//!
//! # Its own container, not a thread inside the orchestrator
//!
//! It began as two `std::thread::spawn` calls in
//! `orchestrator/src/workers/discovery.rs`, beside Cast and AirPlay, and it is
//! not one any more. Those two spawns were removed in the same change that
//! added this file, and that is deliberate rather than tidying: **both cannot
//! run**. The browse loop writes retained topics keyed on the console's host-id
//! and the control bridge acts on `Control/Wake`, so a second copy would publish
//! every retained field twice and send a second `WAKEUP` for one press of one
//! button. One publisher per topic tree is the rule that makes a retained value
//! mean anything.
//!
//! It runs under `apk_plugin_runner::serve` in the container `Plugin-PLAYSTATION`
//! (`Docker/docker-compose.yml`, compose profile `vendors`). Being its own
//! process buys this: a node that does not declare the `vendors` role simply
//! never starts it, the container's restart policy puts it back when it dies,
//! and it cannot take the orchestrator down with it. A games console is exactly
//! the kind of device that is unplugged, moved to Wi-Fi, or replaced.
//!
//! # The broker, and the one thing that does not arrive on argv
//!
//! `--broker` / `--broker-port` read `MQTT_HOST` / `MQTT_PORT` through clap's
//! `env =`; the compose base service (`plugin-base.yml`) sets both, and the
//! runner resolves the same two variables for its own session.
//!
//! The wake credential is **not** a flag and must never become one. It is read
//! from the environment inside [`apkaudio_playstation::control::credential_for`]
//! because argv is world-readable out of `/proc` on this machine: a credential
//! passed as `--credential` is visible to every process on the box for as long
//! as this one runs. `--hosts` is on argv precisely because it is not a secret.
//!
//! # `--once`
//!
//! One sweep, printed, exit — no broker, no publish, nothing retained. It is the
//! diagnostic to reach for when the question is "can this machine see the
//! console at all", and it answers it without needing a bus to be up.

use std::time::Duration;

use apkaudio_contracts::agent_state::{agent_topic, AGENT_LEAF_STATE};
use apkaudio_playstation::{
    attributes, configured_targets, control, ddp::Power, probe::Probe, run_browse_agent,
    status, Telemetry, DEVICE_KEYS,
};
use clap::Parser;

/// The protocol name this agent files itself under, on every topic it owns.
const PROTO: &str = "playstation";

#[derive(Parser)]
#[command(name = "apkaudio-playstation")]
#[command(about = "PlayStation (PS5/PS4) discovery, state and power over the Device Discovery Protocol")]
struct Cli {
    /// MQTT broker host.
    #[arg(long, env = "MQTT_HOST", default_value = "127.0.0.1")]
    broker: String,

    /// MQTT broker port.
    #[arg(long, env = "MQTT_PORT", default_value_t = 1883)]
    broker_port: u16,

    /// Addresses to sweep: `44.44.44.157`, `44.44.44.0/24`, or a comma
    /// separated mix — overriding config.ini's `hosts` for this node. Unset
    /// (and config.ini's `hosts` empty), the /24 this host is on.
    #[arg(long, env = "APK_PLAYSTATION_HOSTS")]
    hosts: Option<String>,

    /// Sweep once, print what answered, and exit. Touches no broker.
    #[arg(long)]
    once: bool,
}

/// ON THE PLUGIN RUNNER since PLAN-3316.01 step 7. The runner owns what every
/// plugin has — the retained `config`, the `incoming/state` will, the
/// `incoming/api` self-description, the self test (`apkaudio_playstation::
/// self_test`, which is what let the orchestrator's `REGISTRY` drop
/// `playstation`) and the presence tracker, which it starts from this crate's
/// `config.ini` exactly as this function used to by hand. The browse loop and
/// the control bridge are its two agents; either returning ends the process and
/// the container's restart policy puts it back, as before. The broker is the
/// runner's `MQTT_HOST`/`MQTT_PORT` — the same variables `--broker` read.
fn main() {
    // This crate's own name and version into `incoming/api` (PLAN-3407.01).
    apk_plugin_runner::stamp!();
    let cli = Cli::parse();

    if cli.once {
        std::process::exit(sweep_once(cli.hosts.as_deref()));
    }

    let hosts = cli.hosts.clone();
    // Every console presents its own panel, retained at
    // `APK.audio/System/Gui/Panels/playstation-<host-id>` (`device_depth: 1`).
    apk_plugin_runner::panel!("playstation");
    // The compiled-in manifest (ROAD-3478): the runner serves `GET /status` /
    // `GET /telemetry` on 127.0.0.1:8210 — `running` until a console answers a
    // DDP search, `serving` after.
    apk_plugin_runner::__declare_manifest!("agent.toml");
    apk_plugin_runner::serve(
        apk_plugin_runner::Plugin {
            token: PROTO,
            config_ini: include_str!("../config.ini"),
            self_test: apkaudio_playstation::self_test::self_test_json,
        },
        vec![
            (
                "run_browse_agent",
                Box::new(move |host: String, port: u16| run_browse_agent(&host, port, hosts.as_deref())),
            ),
            (
                "run_control_agent",
                Box::new(|host: String, port: u16| control::run_control_agent(&host, port)),
            ),
        ],
    )
}

/// The `--once` diagnostic: sweep, print every field, exit.
///
/// Returns the process exit code — non-zero when nothing answered, so a shell
/// or a health check can act on it without parsing the text.
fn sweep_once(hosts: Option<&str>) -> i32 {
    let spec = apkaudio_playstation::Settings::load().sweep_spec(hosts);
    let targets = configured_targets(spec.as_deref());
    if targets.is_empty() {
        eprintln!("no address to sweep — is there an IPv4 route on this host?");
        return 2;
    }
    let probe = match Probe::bind() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("could not bind a UDP socket: {e}");
            return 2;
        }
    };

    println!("sweeping {} address(es) …", targets.len());
    let found = probe.sweep(&targets, Duration::from_secs(3));
    if found.is_empty() {
        println!("no console answered");
        return 1;
    }

    let vendors = apkaudio_maclookup::MacVendors::start();
    for console in &found {
        // A swept reply carries no round-trip time, on purpose — see
        // `probe::Found::rtt_ms`. So ask this one console once more, alone, and
        // the diagnostic prints the same complete row the poll loop publishes
        // instead of a dash the reader has to know how to interpret.
        let mut console = console.clone();
        if let Some((_, rtt_ms)) =
            probe.interrogate(console.address, console.family, Duration::from_millis(600))
        {
            console.rtt_ms = Some(rtt_ms);
        }
        let console = &console;
        // Awake consoles get the same two probes the poll loop uses, so `--once`
        // shows exactly what would be published rather than a reduced view.
        let telemetry = if console.response.power == Power::Ready {
            Telemetry {
                remote_play: status::remote_play(console.address, Duration::from_secs(2)),
                spotify: status::spotify(console.address, Duration::from_secs(2)),
            }
        } else {
            Telemetry::default()
        };
        let mac = console
            .response
            .host_id()
            .and_then(apkaudio_playstation::ddp::mac_from_host_id);
        let vendor = mac.as_deref().and_then(|m| vendors.blocking_vendor(m));

        println!("\n{}", console.address);
        let values = attributes(console, vendor.as_deref(), 0, true, &telemetry);
        for (field, value) in DEVICE_KEYS.iter().zip(values) {
            println!("  {field:<22} {value}");
        }
    }
    0
}

/// The topic this agent's own liveness is published on.
///
/// Exposed as a function rather than inlined so the name is stated once and the
/// `LastWill` in the browse loop and any future reader agree on it.
pub fn state_topic() -> Option<String> {
    agent_topic(PROTO, AGENT_LEAF_STATE).ok()
}
