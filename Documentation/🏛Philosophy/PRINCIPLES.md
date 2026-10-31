# Principles PLUGIN.PLAYSTATION keeps

Each rule is pointed at the code that keeps it; where the code bends one, it says so. Ecosystem
rules live in the root: [Refusal over fabrication](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.Refusal%20over%20fabrication.md),
[Doctrine](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.Doctrine.md),
[Dockers](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Dockers/readme.Dockers.md).

← [Philosophy](INDEX.md) · [Repo README](../../README.md)

| Principle | Kept by |
|---|---|
| **Poll where others listen, because the device is silent.** A resting console advertises nothing on mDNS or SSDP, so discovery is unicast DDP `SRCH`: a sweep every 5 min, each known console asked every 10 s. | `sweep_s`, `poll_s` in [`config.ini`](../../SRC/Discovery.PlayStation/config.ini), read by `Settings::from_ini` in [`src/lib.rs`](../../SRC/Discovery.PlayStation/src/lib.rs); no mdns-sd, reasoned in [`Cargo.toml`](../../SRC/Discovery.PlayStation/Cargo.toml). |
| **Refusal over fabrication.** Wake and Launch need a Remote Play credential the agent will not invent; without one the panel reads `no credential`. Verbs that need a Remote Play session are refused by name, not faked. | `registration_state`, `handle_control`, [`src/control.rs:163`](../../SRC/Discovery.PlayStation/src/control.rs). |
| **Report only what it can see.** A datagram has no reply, so a wake retains `wake sent`; whether it worked is the next poll's `power`. | `report`, `src/control.rs:273`. |
| **A retained command must not re-fire.** A retained `Control/<Verb>` is ignored, so an agent restart never wakes a console. | `is_live_press`, `src/control.rs:175`. |
| **A sleeping console is not running a title.** `running_app` / `running_app_id` are blanked unless the console is on. | `attributes`, `src/lib.rs:247`. |
| **Identity is the MAC.** The DDP `host-id` is the console's MAC; it keys the topic and the presence sighting, and the vendor comes from the IEEE register through `LIB.MAC_LOOKUP`. | `ddp::mac_from_host_id`, [`src/ddp.rs:218`](../../SRC/Discovery.PlayStation/src/ddp.rs); `Sighting::new("playstation", &host_id)`, `src/lib.rs:441`. |
| **Secrets stay out of argv and out of files.** The credential is read from the environment only (`/proc/<pid>/cmdline` is world-readable); `config.ini` carries no credential (the sweep scope `hosts` is not a secret and is a config.ini key since 2026-10-30). | `credential_for`, `src/control.rs:73`; header of [`src/main.rs`](../../SRC/Discovery.PlayStation/src/main.rs). |
| **One publisher per topic tree.** The orchestrator's in-process copy was removed when this binary was added; two would publish every field twice and send two `WAKEUP`s. | header of `src/main.rs`. |
| **One process, one restart domain.** Both agents run under `apk_plugin_runner::serve`; either returning ends the process and Docker restarts it. | `main`, `src/main.rs:85`. |

## Where the code bends a rule

* **Nothing unverified for 5 min is trusted.** The console leaves are published retained at QoS 1
  (`src/lib.rs:428`), so a reader that ignores `power` and presence can see a stale console. Liveness
  is `power` (re-asked every 10 s, `unreachable` after three misses) and the runner's presence
  (`presence_inactive_after_s = 45`).
* **Stall watchdog.** `run_browse_agent` calls `apk_plugin_runner::tick()` every turn (every
  `poll_s`, 10 s, plus a sweep's listening), so a wedged browse loop is an exit after
  `APK_PLUGIN_STALL_SECS`. `run_control_agent` does not tick: it waits on the bus for commands,
  and the runner's one tick clock would not tell its silence from a wedge.
* **Compose and build reach into DISCOVERY.Engine by relative path (kept by design).** `extends:
  ../../../DISCOVERY.Engine/Docker/plugin-base.yml`, the `plugin-volumes.yml` include and the
  `members/PLUGIN.PLAYSTATION` symlink are the house plugin pattern (`.apk.scripts/plugin_standalone.py`).
* **Two agent sessions beside the runner's (kept by design).** The browse agent publishes, the control
  agent subscribes and must read its own connection; each is the runner's `Session`, so they share one
  constructor, one credential source and one backoff — the remaining cost is two keep-alives.
