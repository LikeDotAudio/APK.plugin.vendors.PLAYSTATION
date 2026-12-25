# PLUGIN.PLAYSTATION operator manual

← [Manual and Artifacts](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

This manual is in ASD-STE100 Simplified Technical English.

## Purpose

This plugin finds PS5 and PS4 consoles and shows their power state. It can also wake a console when you give it a credential.

## Before you start

- The broker must run on the node.
- The console must be on the same network segment as the node, or in the `hosts` list.
- To wake a console, you need its Remote Play registration credential.

CAUTION: Put the credential in the environment only. Do not put it in `config.ini`, in a command line or in the repository.

## Start the plugin

1. Open a terminal in the APK.audio monorepo.
2. To wake consoles, set `APK_PLAYSTATION_CREDENTIAL` in the environment of the container.
3. Start the container:

```sh
COMPOSE_PROFILES=vendors docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.PLAYSTATION/Docker/docker-compose.yml' up -d --build
```

4. Subscribe to `APK.audio/System/Protocols/playstation/Device/#`.

## Screen description

Each console presents its own panel. The panel has pages of fields and the Wake and Launch buttons.

![Shipped PlayStation panel template](../%F0%9F%93%B8Shots/panel.png)

The picture shows the shipped template with no console. The Touch Panel Builder draws it.

## Operate

1. Read `power`: `on`, `rest` or `unreachable`.
2. Read `running_app` to see the title. This field is empty when the console rests.
3. Read `registered`. The value `no credential` means that Wake is not possible.
4. Press **Wake**.
5. Wait for the next poll (10 seconds) and read `power` again.

## Troubleshooting

| Problem | Cause | Action |
|---|---|---|
| No console is found | Broadcast is filtered, or the console is on another subnet | Set `hosts` in `config.ini`, or use `APK_PLAYSTATION_HOSTS` |
| Wake does nothing | No credential, or a wrong credential | Read `registered` and `last_command` |
| `last_command` shows `needs a Remote Play session` | The verb is not part of DDP | Use the console or an official client |
| The console shows `unreachable` | Three polls had no answer | Check power and network |
| `remote_play` shows no port | The console rests, or Remote Play is off | Turn Remote Play on |

## Limits

- The plugin does not open the Remote Play session.
- The plugin cannot put a console in rest mode.
- A wake datagram has no reply. Only the next poll shows the result.

*Part of APK.audio. MIT Licence.*
