# APK:plugin:PLAYSTATION

PlayStation discovery, power state and wake, one container.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it runs a binary from the shared plugin image built by `APK:plugins:Build` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.vendors.PLAYSTATION.git) — crate `SRC/Discovery:PlayStation`, bin `apkaudio-playstation`, its own `main` — audit §10.4 exception; built by the shared plugin image |
| **Profile** | `vendors` |
| **Talks to** | the broker only |

Was already its own process, as a roster entry in `APK:BareMetal/SRC/agents.json`; this is the first move of audit §10.6. It reads `MQTT_HOST`/`MQTT_PORT` through clap `env =`. Moved into its own container by PLAN-3316.01.

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*
