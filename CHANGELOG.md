# 828 Remote release notes

## [0.1.0](https://github.com/edikabe/motu-828-remote-app/releases/tag/v0.1.0) — 2026-12-27

First public release for the MOTU 828 (2024). Both modes require the local CueMix 5 service.

- Use the [terminal interface](docs/en/terminal.md) to select one of eight outputs, adjust the volume, mute an output or switch MONITORING to mono.
- Run `remote-828 serve` for local REST and WebSocket clients, including [MOTU 828 Studio for Stream Deck](https://github.com/edikabe/motu-828-streamdeck-remote). The unauthenticated API binds to `127.0.0.1:8280` only. Do not expose it to the network.
- On macOS, [install the per-user LaunchAgent](docs/en/server.md#launchd) to start the server at login and retry failed launches or lost CueMix connections. Automatic starts are throttled to at most one every 30 seconds. `mise run server:status` reports the job state without printing its environment.

Stereo activity is available for MONITORING and both headphone outputs only. The meters are estimates, not calibrated dBFS readings. Start at low volume with headphones off.
