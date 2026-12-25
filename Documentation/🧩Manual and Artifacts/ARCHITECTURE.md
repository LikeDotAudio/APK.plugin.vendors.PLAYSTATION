# PLUGIN.PLAYSTATION architecture

How to use it, and how it works inside. The operator's reference (every topic key, every
variable) is the [repo README](../../README.md).

← [Manual and Artifacts](INDEX.md)

## Use

```sh
# from PODS/POD.THICK/DISCOVERY.Engine/SRC (the cargo workspace)
cargo test -p apkaudio-playstation
cargo run -p apkaudio-playstation -- --once --hosts 44.44.44.0/24   # sweep, print, exit; no broker
COMPOSE_PROFILES=vendors docker compose -f PODS/POD.THICK/PLUGINS/PLUGIN.PLAYSTATION/Docker/docker-compose.yml up -d --build
```

`--once` exits 0 when a console answered, 1 when none did, 2 when it could not sweep. To wake a
console, set `APK_PLAYSTATION_CREDENTIAL_<HOSTID>` (or `APK_PLAYSTATION_CREDENTIAL`) in the
container's environment and write a live `1` to `…/Device/<host-id>/Control/Wake`.

## Entry points

| File | What |
|---|---|
| [`src/main.rs`](../../SRC/Discovery.PlayStation/src/main.rs) | `main`: clap args (`--broker`, `--hosts`, `--once`), then `apk_plugin_runner::serve` with two agents; `sweep_once` for `--once` |
| [`src/lib.rs`](../../SRC/Discovery.PlayStation/src/lib.rs) | `run_browse_agent`: sweep + poll loop, `attributes` → the 28 `DEVICE_KEYS`, presence sightings |
| [`src/control.rs`](../../SRC/Discovery.PlayStation/src/control.rs) | `run_control_agent`: subscribes `…/playstation/Device/#`, acts on `Control/<Verb>` |
| [`src/ddp.rs`](../../SRC/Discovery.PlayStation/src/ddp.rs) | the Device Discovery Protocol wire format: `SRCH`, `WAKEUP`, `LAUNCH` datagrams and response parsing |
| [`src/probe.rs`](../../SRC/Discovery.PlayStation/src/probe.rs) | the UDP socket work: `sweep`, `interrogate`, target parsing (`parse_targets`, `subnet_hosts`) |
| [`src/status.rs`](../../SRC/Discovery.PlayStation/src/status.rs) | while awake: Remote Play's 403 on TCP 9295 and Spotify Connect `getInfo` on TCP 41800 |
| [`src/self_test.rs`](../../SRC/Discovery.PlayStation/src/self_test.rs) | the self test the runner serves on `outgoing/selftest_run` |
| [`config.ini`](../../SRC/Discovery.PlayStation/config.ini) | `[playstation]`: `enabled`, `sweep_s`, `poll_s`, `misses_before_unresponsive`, `hosts` and the presence pair; published retained by the runner |
| [`gui/`](../../SRC/Discovery.PlayStation/gui/manifest.json) | the `playstation` console family and its panel, which the runner binds per console and retains at `APK.audio/System/Gui/Panels/playstation-<host-id>` (`panel!("playstation")`, `device_depth: 1`) |

## Data flow

1. **Find.** `configured_targets` turns `Settings::sweep_spec` — `--hosts` / `APK_PLAYSTATION_HOSTS` when non-empty, else config.ini `hosts`, else this host's /24 —
   into addresses; `Probe::sweep` sends DDP `SRCH` to UDP 9302 (PS5) and 987 (PS4) every 5 min.
2. **Watch.** Every 10 s each known console is interrogated alone. The reply gives name, model,
   host-id (= MAC), firmware, power and running title; three misses is `unreachable`. While the
   console is on, `status::remote_play` and `status::spotify` add their fields.
3. **Say.** `attributes` builds the row; each key is published retained at
   `APK.audio/System/Protocols/playstation/Device/<host-id>/<key>`, and
   `apk_plugin_runner::presence::seen` keeps `APK.audio/Discovery/playstation/<id>`.
4. **Act.** The control agent maps a live (non-retained, truthy) `Control/<Verb>` to a `WAKEUP` or
   `LAUNCH` datagram signed with the credential, and retains `last_command` and `registered`.

The runner owns the retained `config`, the `incoming/state` will, `incoming/api`, the self test
and the presence tracker.

Both agents open their broker session through the runner's `Session` (`apk_plugin_runner::session`):
`Session::new("playstation", "browse").spawn_drained()` and `Session::new("playstation", "control").connect()`
(client ids unique per node and process; the control loop keeps its own paced `broker_backoff::step`).
