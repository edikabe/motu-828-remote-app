# CLI and protocol trace

[Overview](../../README.md) · [Terminal controls](terminal.md)

Run `mise run app:launch -- trace` to connect as a passive WebSocket client. Trace does not write CueMix parameters or sit between CueMix and the service. By default it prints every received binary frame in hexadecimal; `--raw` explicitly selects this view. For a quieter live view, use `mise run app:launch -- trace --events`: it prints five-byte parameter-event candidates (`4-byte ID + 1-byte value`), labels known IDs, and keeps unknown IDs visible. Other frame lengths are hidden in this mode. This is a heuristic for the observed protocol, not an official MOTU specification; use raw mode to inspect everything.

On this 828, clicking the Headphones #1 mute twice produced these five-byte state events:

```text
04 04 00 0a 01
04 04 00 0a 00
```

The user also captured these events while toggling Headphones #2 mute:

```text
04 04 00 0c 01
04 04 00 0c 00
```

This confirms the HP1 mute parameter ID `0404000a` and the observed state values on this device. The app tracks the state and can send writes, though app-side mute effects still need hardware testing. The user also captured HP2 mute events `0404000c` with values `01` then `00`; this matches CueMix-Bridge's `HP2 MUTE` mapping, and the app tracks it. The filtered view now labels it:

```text
RX EVENT PHONES #2 MUTE [0404000c] = 0x01
```

The filtered view also labels `0404000a` as `PHONES #1 MUTE` and preserves unknown five-byte IDs for discovery:

```text
RX EVENT PHONES #1 MUTE [0404000a] = 0x01
```

The user confirmed the Headphones #1 trim IDs `1388000f`/`1388000b` and Headphones #2 trim IDs `1388000d`/`13880009`, including paired writes. The user confirms HP1 has no mono control; no HP2 mono mapping is currently known. HP2 mute writes from the app also still need a hardware test. The user confirmed the MONITOR MONO ID `139a0000`, but its hardware effect/polarity and the MONITOR mute ID `139b0000` remain unverified. One-shot `up`, `down`, `mute`, `unmute` and `toggle-mute` accept `--output` (default `monitors12`); `mono-on`, `mono-off` and `toggle-mono` target MONITOR. `toggle-mute` requires a known mute state, whereas `mono-on` and `mono-off` send explicit values without requiring an initial mono state. Volume supports `monitors12`, `headphones1`, `headphones2`, `line12`, `line34`, `line56`, `line78` and `line910`. LINE OUT volume changes require both channels to be known and equal. After sending a volume change, the CLI exits without waiting for hardware confirmation; a successful send does not confirm the resulting hardware level. Mute is available for `monitors12`, `headphones1`, `headphones2` and all LINE OUT pairs. The observed LINE OUT mute IDs are `04040000` (`line12`), `04040002` (`line34`), `04040004` (`line56`), `04040006` (`line78`) and `04040008` (`line910`). Newly mapped LINE OUT writes still need hardware verification.

The example device serial is the fictional placeholder `828E0000XX`; replace it with your own serial using `--serial` or `MOTU_SERIAL`. The application defaults to `127.0.0.1:1281`:

```sh
mise run app:launch -- --host 192.168.1.20 --port 1281 --serial 828E0000XX interactive
mise run app:launch -- --host 127.0.0.1 --port 1281 --serial 828E0000XX up
mise run app:launch -- up --output headphones1
mise run app:launch -- mute --output line34
mise run app:launch -- unmute
mise run app:launch -- toggle-mute --output headphones1
mise run app:launch -- mono-on
mise run app:launch -- mono-off
mise run app:launch -- toggle-mono
```

Connection settings can be supplied through environment variables:

```sh
export MOTU_HOST=127.0.0.1
export MOTU_PORT=1281
export MOTU_SERIAL=828E0000XX
mise run app:launch -- up
```

Replace the fictional serial with your own. `MOTU_HOST`, `MOTU_PORT`, and `MOTU_SERIAL` are used unless overridden by the corresponding CLI options. Alternatively, `MOTU_WS_URL='ws://127.0.0.1:1281/828E0000XX'` overrides the complete URL (including CLI connection options). For help, run `mise run app:launch -- --help`.

The MONITOR control and the `up`/`down` commands have been confirmed working by the user on their 828. Other CueMix parameters have not yet been validated. See the [CueMix 5 communication protocol](cuemix-protocol.md).
