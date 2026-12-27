# 828 Remote — MOTU 828 (2024)

**Languages:** English · [Français](docs/fr/README.md) · [Español](docs/es/README.md) · [Deutsch](docs/de/README.md)

828 Remote controls the eight outputs of the MOTU 828 (2024) through CueMix 5. It runs in one of two modes:

- **Client mode** (`cargo run`): a terminal interface that talks to CueMix 5 directly.
- **Server mode** (`cargo run -- serve`): a local REST and WebSocket server that lets other programs, such as the [3D controller](https://github.com/edikabe/motu-828-physical-remote), send commands and receive updates.

[Try the 3D controller in simulation](https://edikabe.github.io/motu-828-physical-remote/) without hardware.

<p align="center">
  <img src="docs/terminal.webp" width="680" alt="828 Remote in the terminal: PHONES #2 at −18 dB, stereo meters active, mute off">
</p>

## Quick start

With Rust installed, open CueMix 5 and run these commands from the repository root. Replace the example serial with your 828’s serial number.

```sh
export MOTU_SERIAL=828E0000XX
cargo run
```

Start at low volume with headphones off. Use **← →** to select an output, **↑ ↓** for volume, **M** for mute and **O** for mono on MONITORING. **− / +** adjust the stereo meter ceiling, not the sound.

## How 828 Remote fits in

```mermaid
flowchart LR
    ui["Local 3D controller"] <--> relay["Node.js relay"]
    relay <-->|WebSocket| api
    clients["Local API clients"] <-->|REST / WebSocket| api
    subgraph remote["828 Remote · Rust"]
        tui["Terminal"]
        api["serve"]
    end
    tui <--> cue["CueMix 5"]
    api <--> cue
    cue <--> motu["MOTU 828"]
```

<a name="serveur-rest-et-websocket-local-optionnel"></a>

## Local REST and WebSocket server

Run `cargo run -- serve` instead of the terminal UI to connect the [local 3D controller](https://github.com/edikabe/motu-828-physical-remote). Keep the unauthenticated server on `127.0.0.1:8280`. [Server guide and API examples](docs/en/server.md). [Start at login with launchd on macOS](docs/en/server.md#launchd).

For a 15-key Stream Deck, install [MOTU 828 Studio](https://github.com/edikabe/motu-828-streamdeck-remote). It connects directly to the local server. [Release notes](CHANGELOG.md).

## What’s left

- Decode stereo meters for MAIN OUT 1–2 and LINE OUT 3–4 through 9–10. Only MONITORING and PHONES #1 and #2 report activity. A missing reading is not silence.
- Calibrate MONITORING and PHONES #1 against the PHONES #2 measurements. Verify mute on pairs 1–2, 5–6, 7–8 and 9–10 on hardware.

## Documentation

- [Controls, stereo meters and preferences](docs/en/terminal.md)
- [CLI examples and protocol trace](docs/en/trace.md) · [Meter diagnostics](docs/en/server.md#meter-diagnostics)
- [Architecture](docs/en/architecture.md) · [CueMix protocol](docs/en/cuemix-protocol.md) · [Network notes](docs/en/network-protocol.md) · [Issues](https://github.com/edikabe/motu-828-remote-app/issues)

Thanks to [CueMix-Bridge](https://github.com/RadekPilich/CueMix-Bridge) for documenting the unofficial CueMix protocol. MOTU does not guarantee its behavior.
