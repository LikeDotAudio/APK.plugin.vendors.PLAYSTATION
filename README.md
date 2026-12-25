# APK:plugin:PLAYSTATION

**Documentation:** [Manual](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/MANUAL.md) · [Contracts](Documentation/%F0%9F%A4%9DStandards%20and%20Protocols/CONTRACTS.md) · [Character](Documentation/%F0%9F%8F%9BPhilosophy/CHARACTER.md) · [Development ideas](Documentation/%F0%9F%92%A1Notes%20and%20Ideas/DEVELOPMENT-IDEAS.md)

PlayStation discovery, power state and wake, one container.

**Wiki:** [Documentation/README.md](Documentation/README.md) — principles, architecture and delivery, each checked against the code.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it runs a binary from the shared plugin image built by `PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile`, extending `plugin-host` in `DISCOVERY.Engine/Docker/plugin-base.yml` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.vendors.PLAYSTATION.git) — crate `SRC/Discovery.PlayStation` (`apkaudio-playstation`, lib `apkaudio_playstation`), a member of the `DISCOVERY.Engine/SRC` workspace; bin `apkaudio-playstation`, its own `main` with clap (audit §10.4 exception) |
| **Container** | `Plugin-PLAYSTATION`, command `apkaudio-playstation` |
| **Profile** | `vendors` |
| **Network** | host |
| **Talks to** | the broker; consoles on UDP 9302 (PS5) / 987 (PS4) — DDP; and, while a console is awake, TCP 9295 (Remote Play) and TCP 41800 (Spotify Connect `getInfo`) |
| **Bus token** | `playstation` |

## What it does

Two agents under `apk_plugin_runner::serve` (`src/main.rs`):

**`run_browse_agent`** (`src/lib.rs`) finds PS5 and PS4 consoles by **unicast**
DDP `SRCH` — a full sweep every 5 min (`sweep_s`) — and asks each known
console directly every 10 s (`poll_s`) to keep its power state current;
three misses (`misses_before_unresponsive`) is unresponsive. All three are
`[playstation]` keys in `config.ini`, read by `Settings::from_ini`, which names
a missing or malformed key; the topic root is `device_root()`, built by
`topics::protocols`. A resting console advertises nothing on mDNS or
SSDP, so polling is the only discovery path. From one datagram it reads name,
model, host-id (which *is* the MAC — the vendor comes from `LIB.MAC_LOOKUP`),
firmware, power (`on` / `rest` / `unreachable`) and the running title. While
awake, `src/status.rs` adds what Remote Play's 403 says (port open, RP version,
reason code) and Spotify Connect's unauthenticated `getInfo` — whether somebody
is signed in, never who.

**`run_control_agent`** (`src/control.rs`) subscribes to the console tree and
acts on `…/Device/<host-id>/Control/<Verb>`:

| Verb | What happens |
|---|---|
| `Wake`, `PowerOn` | `WAKEUP` datagram, if a credential is configured; `last_command = wake sent`. Whether it worked is the next poll's `power` |
| `Launch`, `RemotePlay` | `LAUNCH` datagram, same credential rule |
| `Standby`, `PowerOff`, `Sleep`, `Play`, `Pause`, `Stop`, `Home` | refused: `last_command = needs a Remote Play session` — the session is not implemented |

A retained `registered` readout says `yes` or `no credential` per console. A
retained press is not replayed on reconnect.

## Topics

```
APK.audio/System/Protocols/playstation/Device/<host-id>/<key>   ← retained, QoS 1
  key ∈ DEVICE_KEYS (src/lib.rs, 28 keys: device model host_type host_id mac vendor
        address firmware power running_app … spotify_* request_port protocol_version
        status last_online online_since)
  plus  registered, last_command                                  (control agent)
APK.audio/System/Protocols/playstation/Device/<host-id>/Control/<Verb>   ← the panel writes
```

Presence: `presence_protocols = playstation`, `presence_inactive_after_s = 45`.
The runner publishes the retained config at
`APK.audio/System/Protocols/playstation/config`, the `incoming/*` module topics
and the self test (`src/self_test.rs`). `gui/manifest.json` declares the
`playstation` console family in `7_Device_Consoles` and
`gui/playstation/playstation.json` is its panel.

## Configuration

`SRC/Discovery.PlayStation/config.ini` `[playstation]`: `sweep_s`, `poll_s`,
`misses_before_unresponsive`, and `hosts` — the sweep scope (`44.44.44.157`,
`44.44.44.0/24`, or a comma-separated mix; **empty**, as shipped, is this
host's /24). All are read by `Settings::from_ini` and published by the runner on
`…/playstation/config`.

| Variable | What |
|---|---|
| `APK_PLAYSTATION_HOSTS` (`--hosts`) | per-node override of config.ini's `hosts`, used only when set and non-empty |
| `APK_PLAYSTATION_CREDENTIAL_<HOSTID>`, else `APK_PLAYSTATION_CREDENTIAL` | the Remote Play registration credential for `WAKEUP` / `LAUNCH`. Never argv, never a file in the repo |
| `MQTT_HOST` / `MQTT_PORT` (`--broker`, `--broker-port`) | the broker |

`config.ini` deliberately carries no credential.

## Build, run, test

```sh
# from PODS/POD.THICK/DISCOVERY.Engine/SRC
cargo test -p apkaudio-playstation                       # 41 tests (2026-10-30)
cargo run -p apkaudio-playstation -- --help
cargo run -p apkaudio-playstation -- --once --hosts 44.44.44.0/24   # sweep, print, exit; no broker

COMPOSE_PROFILES=vendors docker compose -f PODS/POD.THICK/PLUGINS/PLUGIN.PLAYSTATION/Docker/docker-compose.yml up -d --build
```

`--once` exits 0 when a console answered, 1 when none did, 2 when it could not
sweep at all.

## Philosophy

- **Poll where others listen, because the device is silent.** Measured: a
  resting console advertises nothing, and awake it advertises only Spotify
  (`src/lib.rs` header, `Cargo.toml` on why there is no mdns-sd).
- **Refusal over fabrication.** Wake is gated on a credential the agent will not
  invent; without one the panel is told `no credential` rather than given a
  button that does nothing (`src/control.rs`).
- **Nothing here reports success it cannot see.** A datagram has no reply, so a
  wake retains `wake sent` and the truth arrives with the next poll
  (`src/control.rs`).
- **A sleeping console is not running a title.** `running_app` is blanked at
  rest, not left stale (`DEVICE_KEYS` in `src/lib.rs`).
- **Read the vendor from IEEE, not from the fact it is a PlayStation**
  (`Cargo.toml`, `ddp::mac_from_host_id`).
- **Secrets stay out of argv and out of files**, because `/proc/<pid>/cmdline`
  is world-readable (`src/main.rs`, `control::credential_for`).
- **One publisher per topic tree** — two copies would publish every retained
  field twice and send two `WAKEUP`s for one press (`src/main.rs`).
- **A retained command must not re-fire** on reconnect (`is_live_press` in
  `src/control.rs`).
- **Stop where the protocol stops being control.** The Remote Play session is a
  media client and is not half-written here (`src/lib.rs`).

Against the doctrine "nothing unverified for 5 min is trusted": the console
leaves are retained; liveness is `power`, re-asked every 10 s, and presence.

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*

<!-- wiki:smoke -->
**Smoke test** — ✅ PASS 2/2 since 2026-10-30 14:44 EDT — [results](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/SMOKE.md)
<!-- /wiki:smoke -->
