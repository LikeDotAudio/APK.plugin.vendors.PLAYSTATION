# 🔍 Architecture audit — PLUGIN.PLAYSTATION (2026-10-30)

Audited against the APK.audio multi-repo architecture standard: coupling, boundaries, duplication, contracts.
← [Audits](INDEX.md) · Improvements: [🛣Roadmap/IMPROVEMENTS.md](../%F0%9F%9B%A3Roadmap/IMPROVEMENTS.md)

## Bounded context
PlayStation (PS5/PS4) discovery, power state and wake over Sony's DDP (UDP 9302/987), plus read-only Remote Play / Spotify Connect status while awake. Rust crate `apkaudio-playstation` (~2.3 k lines across `lib.rs`, `ddp.rs`, `probe.rs`, `control.rs`, `status.rs`, `self_test.rs`, `main.rs`), container `Plugin-PLAYSTATION`, profile `vendors`. Sampled: `Cargo.toml`, `config.ini`, `main.rs`, the MQTT and topic code in `lib.rs`/`control.rs`, test lists, `gui/`, compose, CI.

## Context map
| Talks to | How (topic / endpoint / file / import) | Relationship |
|---|---|---|
| APK.plugin.SDK (`apk-plugin-runner`, `apkaudio-contracts`) | git dep `tag = "sdk-v0.5"`; `serve`, `agent_state`, `broker_auth`, `broker_backoff` | Conformist to a versioned SDK |
| LIB.MAC_LOOKUP (`apkaudio-maclookup`) | git dep pinned `rev = 7ba39dd…`; OUI → vendor | Customer–Supplier, versioned |
| Bus consumers / OS panels | retained tree `APK.audio/System/Protocols/playstation/Device/<host-id>/<field>` (28 `DEVICE_KEYS`); presence `APK.audio/Discovery/playstation/{deviceId}`; `…/playstation/config` | Published Language |
| Bus controllers | subscribes `APK.audio/System/Protocols/playstation/Device/#` for `Control/Wake` (`control.rs:44`) | Published Language (inbound) |
| DISCOVERY.Engine | compose `extends ../../../DISCOVERY.Engine/Docker/plugin-base.yml`; workspace member; shared image | Customer of base service, by relative path |
| Consoles on the LAN | DDP UDP 9302/987; TCP 9295, 41800 | vendor protocol behind `ddp.rs` / `probe.rs` / `status.rs` |

## Scorecard
| Category | Score (0–3) | Finding |
|---|---|---|
| Coupling & Cohesion | 3 | SDK and MAC lookup consumed by tag/rev; compose base and workspace by relative path into DISCOVERY.Engine (recorded house pattern); source folder on the dot convention since 2026-10-30. |
| Boundary Integrity | 3 | Vendor wire format confined to `ddp.rs` (format) / `probe.rs` (sockets) / `status.rs` (HTTP-ish probes) / `control.rs` (bus → wake); the bus sees a flat, named key set (`DEVICE_KEYS`). Identity is host-id = MAC. Credential is env-only, never on argv or the bus (`main.rs` header, `config.ini`). |
| Duplication Control | 3 | Both agents' sessions are the runner's `Session`; no hand-built MQTT block remains. |
| Testing & Contracts | 3 | Unit tests on real bench datagrams (`STANDBY` fixture), the retained attribute set, `a_retained_press_never_wakes_anything`, probe/status parsers, the sweep-scope config, `self_test`; CI via SDK `plugin-ci.yml@sdk-v0.5`. |
| Change management | 3 | SDK and CI by tag; every tunable (incl. the sweep scope) in `config.ini`, published on the bus. |
Score key: 3 meets the standard · 2 minor gaps · 1 significant gaps · 0 absent / violated.

## Findings
1. **Good — clean adapter split.** `Cargo.toml` and module docs separate wire format (`ddp`), socket work (`probe`), awake-only telemetry (`status`) and the bus bridge (`control`) because they fail differently; nothing outside them touches the protocol.
2. **Good — a retained command can never replay.** `is_live_press()` (`control.rs`) refuses retained payloads and `a_retained_press_never_wakes_anything` pins it — a bus-contract test on the inbound side.
3. **Good — honest config.** `SRC/Discovery.PlayStation/config.ini` holds only keys something reads (cadences, sweep scope, presence pair) and explains why the credential is not there.

The other 2026-10-30 findings (sweep scope in an env var, duplicated session setup, sessions per container, CI `@main`) are delivered or recorded as kept by design — see [🌍Publishing/DELIVERY.md](../%F0%9F%8C%8DPublishing/DELIVERY.md).

**Needs owner:** repin `apkaudio-maclookup` from `rev = "7ba39dd…"` to `tag = "maclookup-v0.2.0"` once the owner pushes LIB.MAC_LOOKUP and publishes that tag (W03 handoff). Workspace builds already get the new cache and `Mac` through the engine `[patch]`; only a standalone build waits on the tag.
