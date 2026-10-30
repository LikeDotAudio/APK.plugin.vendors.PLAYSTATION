# PLUGIN.PLAYSTATION delivery

← [Publishing](INDEX.md) · [Repo README](../../README.md)

## Built and tested

The crate `apkaudio-playstation` (folder `SRC/Discovery:PlayStation`) is a member of the plugin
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

* No CI builds or tests it; the tests run by hand in the workspace.
* No release artefact or version: the image is built locally on each node (`up -d --build`).
* The Remote Play credential is provisioned by hand into the node's environment; nothing registers a
  console.
