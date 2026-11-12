# PLUGIN.PLAYSTATION delivery

← [Publishing](INDEX.md) · [Repo README](../../README.md)

## Built and tested

The crate `apkaudio-playstation` (folder `SRC/Discovery.PlayStation`) is a member of the plugin
workspace `PODS/POD.THICK/DISCOVERY.Engine/SRC`: `cargo test -p apkaudio-playstation` there. The
binary `apkaudio-playstation` is compiled with every other plugin into the shared image
`apk-plugins:local` by [`DISCOVERY.Engine/Docker/Dockerfile`](../../../../DISCOVERY.Engine/Docker/Dockerfile)
(target `plugins`; the build context is the APK.audio repo root). This repo has no Dockerfile.

## Shipped

As the container `Plugin-PLAYSTATION` from [`Docker/docker-compose.yml`](../../Docker/docker-compose.yml):
service `playstation`, profile `vendors`, host network, `extends: plugin-host` in
[`plugin-base.yml`](../../../../DISCOVERY.Engine/Docker/plugin-base.yml) (image, `cap_drop: [ALL]`,
read-only root, broker variables, log and OUI-cache volumes, the runner's healthcheck).
`DISCOVERY.Engine/Docker/docker-compose.yml` `include:`s this file into the compose project
`apk-audio`, so it starts with the other plugins on a node whose role list names `vendors`.

It lands on the node's broker, under `APK.audio/System/Protocols/playstation/…` and
`APK.audio/Discovery/playstation/…`, and in the dashboards as the `playstation` console family.
There is no live URL. The repository
(https://github.com/LikeDotAudio/APK.plugin.vendors.PLAYSTATION.git) is pushed with every other
submodule by `.apk.scripts/deploy_all.py` at the APK.audio root.

## Not automated

* CI: `.github/workflows/ci.yml` calls the SDK's `plugin-ci.yml@sdk-v0.9` (the tag that carries the runner `Session` and `plugin-volumes.yml`); the tests also run by hand in the workspace.
* No release artefact or version: the image is built locally on each node (`up -d --build`).
* The Remote Play credential is provisioned by hand into the node's environment; nothing registers a
  console.
- **Raw USB / LED controls need a DualSense on USB with hidraw access.** On 2026-10-31 the controller was on another machine (owner), and APK-Shop showed no Sony `054c` hidraw node. To prove it, plug a DualSense in by cable on the node running Plugin-PLAYSTATION, check the plugin can open its `/dev/hidrawN`, and drive the light bar. (Was roadmap loose end LOOSE-device-panel-gaps, PlayStation half; the Bluetooth half is in PLUGIN.BLUETOOTH's DELIVERY.)

## Delivered from the 2026-10-30 audit

Part of the shared plugin image (`apk-plugins:local`, container `Plugin-PLAYSTATION`).

- **One session constructor for both agents** — the two hand-built `rumqttc::MqttOptions` blocks (`apkaudio-playstation`, `apkaudio-playstation-control`: fixed ids, own credentials, own backoff) are the runner's `Session::new("playstation", "browse").spawn_drained()` and `Session::new("playstation", "control").connect()` (paced loop kept, refusal via `session::is_refusal`). Standalone build needs the next SDK tag (publishing tags = needs owner).
- **Sweep scope in config.ini** — new `[playstation] hosts =` (empty = this host's /24), read by `Settings::from_ini` and so published on `…/playstation/config`; `--hosts` / `APK_PLAYSTATION_HOSTS` remain a per-node override only when non-empty (`Settings::sweep_spec`, used by the agent and by `--once`). Test `the_sweep_scope_is_config_with_an_override`; a missing `hosts` key is named.
- **Two broker sessions per container** — Kept by design: the control agent must read its own connection; both now share the runner's constructor (PRINCIPLES.md).
- **CI pinned** — `ci.yml` → `plugin-ci.yml@sdk-v0.5`.
- **Compose volumes** — `include: ../../../DISCOVERY.Engine/Docker/plugin-volumes.yml` replaces the copied block (`docker compose config` byte-identical); the relative `extends` is Kept by design (house plugin pattern).

Verified: `cargo test -p apkaudio-playstation` 41 passed (was 37), no warnings.
- **Folder on the dot convention** — `SRC/Discovery:PlayStation` → `SRC/Discovery.PlayStation`, landed in one step with DISCOVERY.Engine's `SRC/members/PLUGIN.PLAYSTATION` link (the plugin image's workspace member); docs and `.gitignore` follow. Verified: engine `cargo test --offline --workspace` and the plugin image build.
- **LIB.MAC_LOOKUP pinned by tag** (owner-authorised tag wave, 2026-10-31) — `apkaudio-maclookup` repinned from `rev = "7ba39dd…"` to `tag = "maclookup-v0.2.0"` (b670f2c), beside the SDK at `sdk-v0.6`; the engine `[patch]`/`members/` design is unchanged. A standalone build now gets the multi-writer cache and `Mac` as well as the runner `Session`/`unkept` this crate adopted: verified by copying the crate alone (no `.cargo` patch, no lock) and running `cargo test` against GitHub — passes, as does the workspace `cargo test -p`.
- **SDK repinned to `sdk-v0.7`** (739fd76) — `SRC/Discovery.PlayStation/Cargo.toml` takes the runner and contracts, and `.github/workflows/ci.yml` calls `plugin-ci.yml`, at the same tag; it ships `docker/plugin-volumes.yml`, so plugin CI's standalone compose check resolves. Verified 2026-10-31: `git archive HEAD` alone, `cargo test` against GitHub — 41 pass; plugin-ci's compose step reproduced (`plugin-base.yml` + `plugin-volumes.yml` from `sdk-v0.7`, `docker compose config -q`) passes.
- **SDK `sdk-v0.9`** (PLAN-3432.01) — `SRC/Discovery.PlayStation/Cargo.toml` takes the SDK at `tag = "sdk-v0.9"`; `.github/workflows/ci.yml` calls `plugin-ci.yml@sdk-v0.9`; LIB.MAC_LOOKUP at `maclookup-v0.3.0` (each released on `sdk-v0.9`). Verified 2026-10-31: the tree alone (`git archive`, no `.cargo` patch) against GitHub, `cargo test --workspace --locked` in `SRC/Discovery.PlayStation` — 41 pass; one `apkaudio-contracts` in the lock.

## Delivered 2026-11-11 – 2026-11-12

From this repository's own commits (the commit message is the record):

- pin sdk-v2.4 and the providers re-released on it (ROAD-3731: contracts 2.4.0 published) (`82c76de`)
- ROAD-3731: error/warn prints go through apk_plugin_runner::elog! (6 lines) so they reach System/Log/<token>/<level> (`c5c9f16`)

## Releases
- **Released `2.0.0`, tag `v2.0.0`** (2026-11-01, ROAD-3452, the owner's V2) — on `sdk-v2.0` (contracts 2.0.0); every manifest says 2.0.0; GitHub release `v2.0.0`.
