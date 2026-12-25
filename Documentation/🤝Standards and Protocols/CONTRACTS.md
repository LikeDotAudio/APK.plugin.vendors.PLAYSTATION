# PLUGIN.PLAYSTATION contracts

← [Standards and Protocols](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

Every contract that this code keeps. The paths are under `SRC/Discovery.PlayStation/`.

## MQTT topics

| Topic | Direction | Retained | Payload | Kept by |
|---|---|---|---|---|
| `APK.audio/System/Protocols/playstation/Device/<host-id>/<key>` | publish | yes (QoS 1) | one text value | `SRC/Discovery.PlayStation/src/lib.rs:208` |
| `…/Device/<host-id>/registered`, `/last_command` | publish | yes | `yes` or `no credential`; last result | `SRC/Discovery.PlayStation/src/control.rs:161` |
| `…/Device/#` | subscribe | | address, host type and control presses | `SRC/Discovery.PlayStation/src/control.rs:45` |
| `…/Device/<host-id>/Control/<Verb>` | subscribe | a retained press is ignored | `1`, `true`, `on`, or `{"value": …}` | `SRC/Discovery.PlayStation/src/control.rs:188` |

`DEVICE_KEYS` has 28 names, from `device` to `online_since`. Change only values that change.

## Control verbs

| Verb | Result | Kept by |
|---|---|---|
| `Wake`, `PowerOn` | DDP `WAKEUP`, needs a credential | `SRC/Discovery.PlayStation/src/control.rs:238` |
| `Launch`, `RemotePlay` | DDP `LAUNCH`, needs a credential | `SRC/Discovery.PlayStation/src/control.rs:246` |
| `Standby`, `PowerOff`, `Sleep`, `Play`, `Pause`, `Stop`, `Home` | refused | `SRC/Discovery.PlayStation/src/control.rs:258` |

## Command line, environment and config

| Name | Meaning | Kept by |
|---|---|---|
| `--broker`, `--broker-port` | broker, else `MQTT_HOST` and `MQTT_PORT` | `SRC/Discovery.PlayStation/src/main.rs:59` |
| `--hosts`, `APK_PLAYSTATION_HOSTS` | sweep scope override | `SRC/Discovery.PlayStation/src/main.rs:69` |
| `--once` | one sweep, print, exit; no broker | `SRC/Discovery.PlayStation/src/main.rs:74` |
| `APK_PLAYSTATION_CREDENTIAL_<HOSTID>`, `APK_PLAYSTATION_CREDENTIAL` | Remote Play credential | `SRC/Discovery.PlayStation/src/control.rs:76` |
| `sweep_s` 300, `poll_s` 10, `misses_before_unresponsive` 3, `hosts` | `config.ini` `[playstation]` | `SRC/Discovery.PlayStation/src/lib.rs:131` |

## Wire protocols

- DDP: `SRCH`, `WAKEUP`, `LAUNCH` over UDP 9302 (PS5) and 987 (PS4). Protocol versions `00030010` and `00020020` (`SRC/Discovery.PlayStation/src/ddp.rs:64`). `200 Ok` is on; `620 Server Standby` is rest.
- Remote Play, TCP 9295: the `403` reply gives `RP-Version` and a reason code (`src/status.rs`).
- Spotify Connect, TCP 41800: `GET /spConn?action=getInfo`, read only (`src/status.rs`).

## Panel

`gui/manifest.json` and `gui/playstation/playstation.json`: one console panel for each host (`panel!("playstation")`).

## Shared runner contracts

The binary is built on `apk-plugin-runner` (the `APK.plugin.SDK` repository). The runner keeps these contracts for this module. The file paths are those of the monorepo engine tree.

| Contract | Value | Kept by |
|---|---|---|
| Broker | `MQTT_HOST`, `MQTT_PORT`, `APK_MQTT_USERNAME`, `APK_MQTT_PASSWORD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:338`, `DISCOVERY.Engine/SRC/RUNNER/src/session.rs:27` |
| Config, retained | `APK.audio/System/Protocols/playstation/config` (`config.ini` as JSON), `/status` = `online`, `/host` on a broker that the bench owns | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:181` |
| Last will, retained | `APK.audio/System/Protocols/playstation/incoming/state` = `unavailable` | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:36` |
| Tick | `APK.audio/System/Protocols/playstation/incoming/telemetry` with `uptime_s`, `pid`, `last_tick_age_s` | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:68` |
| API description, retained | `APK.audio/System/Protocols/playstation/incoming/api`; `APK.audio/System/Protocols/playstation/outgoing/api_get` asks for it again | `DISCOVERY.Engine/SRC/RUNNER/src/api.rs:5` |
| Self test | `APK.audio/System/Protocols/playstation/outgoing/selftest` and `/outgoing/selftest_run`; the result comes back in `incoming/` | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:337` |
| Config override | `APK_PLUGIN_CONFIG` = a `config.ini` file that replaces the compiled-in one | `DISCOVERY.Engine/SRC/RUNNER/src/group.rs:34` |
| Watchdog and stop | `APK_PLUGIN_STALL_SECS` (default 120), `APK_PLUGIN_DRAIN_SECS` (default 8), `APK_POD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:370` |
| Command line | no argument runs the agent; `--help` and `--version` print and exit | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:365` |
| Disable | `enabled = false`: the process idles and reports "disabled in config" | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:434` |
| Loopback telemetry | `GET /status` and `GET /telemetry` on `127.0.0.1:8210`; `APK_TELEMETRY_PORT` moves it, `0` turns it off | `agent.toml` `[telemetry]`, `DISCOVERY.Engine/SRC/RUNNER/src/loopback.rs:53` |
| Presence, retained | `APK.audio/Discovery/…/{deviceId}`: the status of each device | `DISCOVERY.Engine/SRC/RUNNER/src/presence/mod.rs:3` |
| Device panels, retained | `APK.audio/System/Gui/Panels/<key>`, built from `gui/manifest.json` and its template | `DISCOVERY.Engine/SRC/RUNNER/src/panels.rs:92` |

*Part of APK.audio. MIT Licence.*
