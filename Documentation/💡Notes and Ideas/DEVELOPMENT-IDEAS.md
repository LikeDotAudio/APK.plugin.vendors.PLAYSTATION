# Development ideas in PLUGIN.PLAYSTATION

← [Notes and Ideas](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

These are directions that the code and its history show. This page holds no to-do list. Roadmap items live only in the monorepo `roadmap.htm`.

## Stop where control stops

The crate draws the line at `LAUNCH`. The Remote Play session is a media client with its own encryption and video path. The plugin wants telemetry and power, so it does not write half a client.

## One refusal for every bridge

The control bridge has the same shape as the Cast and AirPlay bridges: a retained press is never replayed, and a missing credential is a readout.

## Panels from the BIM part

The manifest `bim` key names the protocol part and the model parts (ROAD-3565). ROAD-3545 made Wake and Launch momentary presses, not latching switches.

*Part of APK.audio. MIT Licence.*
