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

## Device keys and values

`DEVICE_KEYS` in order (`SRC/Discovery.PlayStation/src/lib.rs:208`): `device`, `model`, `host_type`, `host_id`, `mac`, `vendor`, `address`, `firmware`, `power`, `running_app`, `running_app_id`, `rtt_ms`, `remote_play`, `rp_version`, `rp_reason`, `spotify_api`, `spotify_availability`, `spotify_signed_in`, `spotify_device_type`, `spotify_brand`, `spotify_model`, `spotify_version`, `spotify_device_id`, `request_port`, `protocol_version`, `status`, `last_online`, `online_since`. A missing value is `-`.

| Key | Values | Kept by |
|---|---|---|
| `power` | `on`, `rest`, `unknown (<code>)`, `unreachable` | `SRC/Discovery.PlayStation/src/ddp.rs:117`, `src/lib.rs:340` |
| `remote_play` | `closed`, `ready`, `ready (RP <version>)` | `SRC/Discovery.PlayStation/src/status.rs:146` |
| `spotify_api`, `spotify_signed_in` | `yes`, `no`, `-` | `SRC/Discovery.PlayStation/src/lib.rs:351` |
| `status` | `identified`, `unresponsive` | `SRC/Discovery.PlayStation/src/lib.rs:363` |
| `last_command` | `wake sent`, `unreachable`, `needs a Remote Play session` | `SRC/Discovery.PlayStation/src/control.rs:260`, `:272`, `:276` |

The control agent learns `address` and `host_type` from its own retained topics. A verb for a host with no address is dropped (`SRC/Discovery.PlayStation/src/control.rs:231`). The `<HOSTID>` part of the credential variable is upper case with `-` and `:` removed (`control.rs:77`).

## DDP and HTTP details

| Item | Contract | Kept by |
|---|---|---|
| `SRCH`, `WAKEUP`, `LAUNCH` headers | `device-discovery-protocol-version`; `WAKEUP` adds `client-type:vr`, `auth-type:R`, `model:w`, `app-type:r`, `user-credential` | `SRC/Discovery.PlayStation/src/ddp.rs:71`, `:83`, `:93` |
| Reply headers read | `host-id`, `host-type`, `host-name`, `running-app-name`, `running-app-titleid`, `system-version`, `host-request-port`, `device-discovery-protocol-version` | `SRC/Discovery.PlayStation/src/ddp.rs:141` |
| Spotify reply fields | `availability`, `activeUser`, `deviceID`, `deviceType`, `brandDisplayName`, `modelDisplayName`, `version` | `SRC/Discovery.PlayStation/src/status.rs:198` |
| Remote Play headers | `rp-version`, `rp-application-reason` | `SRC/Discovery.PlayStation/src/status.rs:163` |
| `hosts` grammar | comma list of IPv4 addresses or `a.b.c.0/24`; other prefix lengths are ignored; empty = this host's `/24` | `SRC/Discovery.PlayStation/src/probe.rs:103` |

## Sighting

Source `playstation`, key the host id, class `Games Console`, serial = MAC, `raw_idn` = host type, firmware, status `Identified` or `Unresponsive` (`SRC/Discovery.PlayStation/src/lib.rs:539`).

## Exported API

Crate `apkaudio_playstation`: modules `control`, `ddp`, `probe`, `status`, `self_test`; `run_browse_agent`, `run_control_agent`, `Settings`, `DEVICE_KEYS`, `attributes`, `configured_targets`, `decode_model`, `PROTO`, `CONFIG_INI`.

## Exit codes of `--once`

0 a console answered, 1 none answered, 2 no address or no socket (`SRC/Discovery.PlayStation/src/main.rs:126`).

## Container and build

| Item | Contract | Kept by |
|---|---|---|
| Compose | project `apk-audio`, service `playstation`, container `Plugin-PLAYSTATION`, profile `vendors`, extends `plugin-host` | `Docker/docker-compose.yml` |
| Labels | `audio.apk.raise`, `audio.apk.serves`, `audio.apk.purpose` (with `.what`, `.why`) | `Docker/docker-compose.yml` |
| From `plugin-host` | host network, all capabilities dropped, read-only root, `/tmp` tmpfs, volumes `apk-audio-logs` on `/logs` and `apk-audio-mac-lookup-cache` on `/var/lib/apkaudio/mac`, healthcheck `apk-plugin-health` | `DISCOVERY.Engine/Docker/plugin-base.yml` |
| Environment from `plugin-host` | `MQTT_HOST` (from `APK_BAREMETAL_MQTT_HOST`, default `127.0.0.1`), `MQTT_PORT` (from `APK_BAREMETAL_MQTT_PORT`, default `1883`), `APK_MQTT_USERNAME`, `APK_MQTT_PASSWORD`, `APK_NODE`, `APK_IMAGE_REV` | `DISCOVERY.Engine/Docker/plugin-base.yml` |
| CI | reusable workflow `APK.plugin.SDK/.github/workflows/plugin-ci.yml@sdk-v2.5` | `.github/workflows/ci.yml` |

The compose file passes `APK_PLAYSTATION_HOSTS` and `APK_PLAYSTATION_CREDENTIAL` (`Docker/docker-compose.yml:43`).

## Self-test checks

`landing_spots_build`, `settings_parse`, `config_section_still_names_this_module`, `the_wake_datagram_carries_its_credential`, `an_http_reply_is_read`, `the_sweep_has_somewhere_to_look` (`SRC/Discovery.PlayStation/src/self_test.rs:44`).

## Log lines and problem records (shared runner)

| Topic | Retained | Content | Kept by (engine tree) |
|---|---|---|---|
| `APK.audio/System/Log/playstation/{level}` | no | contract `LogLine` | `DISCOVERY.Engine/SRC/RUNNER/src/report.rs:5`, `:273` |
| `APK.audio/System/Problems/playstation/{key}` | yes, cleared when the fault ends | contract `ProblemRecord` | `DISCOVERY.Engine/SRC/RUNNER/src/report.rs:177`, `:185` |

## Audit coverage

Line-by-line contract audit. Blank lines, punctuation-only lines, comment lines, Rust `use` lines and `#[cfg(test)]` modules were filtered out before reading; their contents are not audited.

Read: `Docker/docker-compose.yml`, `.github/workflows/ci.yml`, in `SRC/Discovery.PlayStation/`: `Cargo.toml`, `agent.toml`, `config.ini`, `gui/manifest.json`, `src/control.rs`, `ddp.rs`, `lib.rs`, `main.rs`, `probe.rs`, `self_test.rs`, `status.rs`.

Not read: the panel template `gui/playstation/playstation.json`, `README.md` and other `Documentation/` pages, lock files, pictures, `.gitignore`.

The runner line references under `DISCOVERY.Engine/SRC/RUNNER/` belong to another repository. Only those lines and their neighbours were checked, not that whole source.

*Part of APK.audio. MIT Licence.*
