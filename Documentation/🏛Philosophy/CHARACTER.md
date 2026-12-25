# The character of PLUGIN.PLAYSTATION

← [Philosophy](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

## What it cares about

It cares about honesty. A button that does nothing is worse than a button that says why.

## Its voice

The crate documents measurements from the bench, and it states what it refused to build. "Wake: implemented, and gated on a credential this agent will not invent" (`SRC/Discovery.PlayStation/src/lib.rs:38`). The control module says "Nothing here reports success" (`SRC/Discovery.PlayStation/src/control.rs:25`).

A log line names the next proof: "the next poll reports whether it took" (`SRC/Discovery.PlayStation/src/control.rs:271`).

## Odd choices, and the scars behind them

- **Unicast, not broadcast.** Every description of DDP says broadcast. On this network broadcast got no answer while the console sat in rest mode (`src/probe.rs`).
- **A poll shorter than 150 ms finds nothing.** The console answers on a 100 ms timer, measured six times in a row (`src/probe.rs`).
- **Polling where others listen.** A resting console advertises nothing on mDNS or SSDP (`SRC/Discovery.PlayStation/src/lib.rs:11`).
- **The host-id is the MAC.** It is documented nowhere; the bench ARP table showed the same six bytes (`SRC/Discovery.PlayStation/src/ddp.rs:29`).
- **Who is signed in is never published.** Only whether somebody is signed in (`SRC/Discovery.PlayStation/src/lib.rs:240`).

*Part of APK.audio. MIT Licence.*
