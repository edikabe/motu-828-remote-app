# Local REST and WebSocket server

Open CueMix 5 and set `MOTU_SERIAL` to your device serial as in the [quick start](../../README.md#quick-start). Run `cargo run -- serve` from the repository root. Stop with Ctrl+C.

The server listens on `127.0.0.1:8280` without authentication. Keep it on a trusted computer and do not expose it to the network. Requests with an `Origin` header are rejected. The [local 3D controller](https://github.com/edikabe/motu-828-physical-remote) uses a relay rather than connecting directly from the browser.

<a id="launchd"></a>

## Start at login with launchd (macOS)

The per-user LaunchAgent `com.remote-828.server` runs `~/.local/bin/remote-828 serve` at graphical login, not before sign-in. It needs no terminal or `sudo` and does not open the CueMix 5 app. If the CueMix service is unavailable or disconnects, the server exits with an error. `launchd` retries, spacing launches at least 30 seconds apart.

From the repository root, with Mise, Rust and Python 3.9+ installed, set `MOTU_SERIAL` in the `[env]` section of the Git-ignored `mise.local.toml`. Stop any manually started server with Ctrl+C to free port 8280. Then run:

```sh
mise run server:install
mise run server:status
lsof -nP -iTCP:8280 -sTCP:LISTEN
```

Installation builds the optimized binary and starts it immediately. Check that the PID matches the listener on `127.0.0.1:8280`. A loaded job with no PID may be waiting to retry. Check CueMix, the device serial and port availability, then inspect `server.log` and `server.err.log` under `~/Library/Logs/remote-828/`.

Rerun `server:install` after code or configuration changes. The private file `~/Library/LaunchAgents/com.remote-828.server.plist` (mode `0600`) stores `MOTU_SERIAL`, `MOTU_HOST`, `MOTU_PORT` and `MOTU_WS_URL` when set, in plain text. Do not share it. The URL overrides the other connection settings. The port variable targets CueMix, not the local API.

- `mise run server:stop` stops the job and disables it across logins. Use `mise run server:start` to enable it again.
- `mise run server:restart` reloads the installed job without rebuilding or reading new settings from Mise.
- `mise run server:uninstall` stops the job and deletes the plist, keeping the binary, logs and local configuration.

## Adjust the volume

Start at low volume with headphones off. To lower MONITORING by 1 dB:

```sh
curl -X POST http://127.0.0.1:8280/volume/monitors12 \
  -H 'Content-Type: application/json' -d '{"db":-1}'
```

`POST` applies a nonzero integer change in dB. `PUT` sets an absolute level from −100 to 0 dB. A relative change requires a known, consistent level on both channels. A `sent` response is not hardware confirmation. Check the level in CueMix before raising it or unmuting.

Output IDs: `monitors12`, `headphones1`, `headphones2`, `line12`, `line34`, `line56`, `line78`, `line910`.

## WebSocket streams

Use a native WebSocket client with the base URL `ws://127.0.0.1:8280`. Only `/ws` accepts commands.

| Path | Purpose |
| --- | --- |
| `/ws` | Send `adjust`, `set`, `setMute` or `setMono` (MONITORING only for mono). |
| `/ws/watch` | Receive initial volumes in dB and subsequent changes. |
| `/ws/modes` | Receive mute and mono states. `null` means unknown or unavailable. |
| `/ws/meters` | Receive fresh stereo activity as `[left, right]` on a relative 0–100 scale, not dB. |

For example, the WebSocket equivalent of the REST request above is:

```json
{"id":1,"action":"adjust","output":"monitors12","db":-1}
```

## Meter diagnostics

Only MONITORING and the two headphone outputs have decoded meters. The five line pairs return `null`, not a silent stereo pair. The [terminal](terminal.md) estimates the output level by applying the volume setting; the server reports activity before that adjustment.

With Python 3 installed, run `mise run debug:meters` to compare two passive captures. Press Enter for each capture and change only one signal between them. To compare saved `trace --raw` logs instead:

```sh
mise run debug:meters -- analysis/trace-sans-son.txt analysis/trace-phones2.txt
```

The comparison reports raw byte values, not dB. Keep speakers muted when investigating unmapped line outputs.
