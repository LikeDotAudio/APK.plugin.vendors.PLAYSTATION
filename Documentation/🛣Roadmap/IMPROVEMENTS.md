# 🛣 Improvements — PLUGIN.PLAYSTATION (from the 2026-10-30 architecture audit)

What this repo should change to meet the standard, most valuable first. Source: [🔍Audits/ARCHITECTURE-AUDIT.md](../%F0%9F%94%8DAudits/ARCHITECTURE-AUDIT.md).
← [Roadmap](INDEX.md)

| # | Improvement | Category | Effort (S/M/L) | Evidence |
|---|---|---|---|---|
| 1 | Rename `SRC/Discovery:PlayStation` to the dot convention (`SRC/Discovery.PlayStation`) in the same change as DISCOVERY.Engine's `SRC/members/PLUGIN.PLAYSTATION` link — the rename alone would drop the crate out of the engine workspace and image. **Waiting on DISCOVERY.Engine (handoff filed)**. | Coupling & Cohesion | S | `SRC/Discovery:PlayStation/`; `DISCOVERY.Engine/SRC/members/PLUGIN.PLAYSTATION` |

Everything else is delivered — see [🌍Publishing/DELIVERY.md](../%F0%9F%8C%8DPublishing/DELIVERY.md).
