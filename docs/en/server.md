# Local REST and WebSocket server

Open CueMix 5 and set `MOTU_SERIAL` to your device serial as in the [quick start](../../README.md#quick-start). Run `cargo run -- serve` from the repository root. Stop with Ctrl+C.

The server listens on `127.0.0.1:8280` without authentication. Keep it on a trusted computer and do not expose it to the network. Requests with an `Origin` header are rejected. The [local 3D controller](https://github.com/edikabe/motu-828-physical-remote) uses a relay rather than connecting directly from the browser.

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
