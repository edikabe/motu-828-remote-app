# Communication Protocol with the CueMix 5 Daemon

## Scope

`828-remote` does not communicate directly with the MOTU 828. It connects to the local WebSocket service (daemon) used by CueMix 5, which relays settings to the interface. The prototype uses an endpoint of the form `ws://127.0.0.1:1281/<serial-number>`; the serial number is a routing parameter, not an authentication secret.

MOTU documents controlling the 828 with CueMix 5 over the local network, but publishes no specification for this local WebSocket or its binary frames. The loopback endpoint does not prove that a remote client can reach the service. The prototype should therefore run on the computer where CueMix 5 is running; using a remote host remains to be verified.

## Observed messages

Observed binary messages use a four-byte parameter ID. A simple write has this form:

```text
[parameter ID (4 bytes)] [00] [payload size (1 byte)] [value]
```

For MONITOR trim, the prototype sends a one-byte value:

```text
13 93 00 00 00 01 <trim>
```

Parameter events recognized by the program are five bytes: the four-byte ID followed by a one-byte value. This format is observed and implemented for the parameters used by the prototype; it is not a general grammar officially published by MOTU.

## Relative output meter frames

Three isolated captures on the user's 828 found 132-byte binary frames beginning `17 70`. With only one output path active at a time, these byte pairs changed with the audio while the other output pairs remained `ff ff`:

| Output | Frame byte offsets (zero-based) |
|---|---|
| MONITOR, left/right | 80–81 |
| Headphones #1, left/right | 90–91 |
| Headphones #2, left/right | 92–93 |

`ff ff` was observed when a pair had no active signal; the app treats it as an empty meter. Bytes 4–5 also changed in each capture but are not assigned to an output. For non-`ff` bytes, smaller raw values produce longer bars. The UI converts the raw byte to a linear relative percentage, then provisionally estimates `dB = percentage − 100`, based on the user's observation that a 75% reading corresponded to CueMix's −25 dB. It places that estimate on a non-linear scale inspired by the screenshot, deliberately giving more vertical space to higher levels: 0% (−∞), 18% (−48 dB), 54% (−24 dB), 78% (−12 dB), and 100% (0 dB). This visual mapping is approximate, not an official MOTU scale. This packet layout is user-observed, not an official MOTU specification.

### Level estimate (calibrated on PHONES #2 only)

The `17 70` meter is taken **before** the output volume: moving PHONES #2 from −48 to −69 dB did not change the bytes. With a steady 1 kHz sine, the raw byte rose by exactly 12 per 6 dB of source level from +6 to −24 dB (35, 47, 59, 71, 83, 95), so one step is 0.5 dB. The TUI therefore draws `min(0, (20 − raw) / 2) − trim` dB on a linear scale from −60 dB to an adjustable ceiling (`-` / `+`, 0 to −40 dB, session only), coloured orange 18 dB and red 6 dB below that ceiling; the absolute anchor (raw 47 ≈ −13.5 dBFS) is approximate (±1 dB) and the same formula is applied to MONITORING and PHONES #1 without verification. The meter stays dark when the volume is unknown. See also `docs/meter-calibration.md` in motu-828-physical-remote.

## Parameters currently used

| Parameter | ID | Encoding / state | Validation |
|---|---|---|---|
| MONITOR trim | `13930000` | One-byte value, bounded to 0–100; lower trim means louder output | Confirmed working by the user on their 828 |
| MONITOR mono/stereo | `139a0000` | Binary value observed in the event; toggling is allowed only when state is known | ID confirmed by the user; polarity and hardware effect still need verification |
| MONITOR mute | `139b0000` | Binary value observed in the event; toggling is allowed only when state is known | ID, polarity, and hardware effect still need verification |
| Headphones #1 trim | `1388000f`, `1388000b` | User-confirmed mapping from CueMix-Bridge's two `PHONES 1` IDs; both IDs are written with the same 0–100 trim | The user confirms both IDs and paired writes work on their 828; the dB relationship remains provisional |
| Headphones #1 mute | `0404000a` | Binary state 0/1; writes this ID plus `00 01` and 0/1 only when state is known; Bridge labels it `HP1 MUTE` (`type: 1`) | User trace captured `01` then `00` during two CueMix toggles; effect of app-side writes remains untested |
| Headphones #2 trim | `1388000d`, `13880009` | User-confirmed mapping from CueMix-Bridge's two `PHONES 2` IDs; both IDs are written with the same 0–100 trim | The user confirms both IDs and paired writes work on their 828; the dB relationship remains provisional |
| Headphones #2 mute | `0404000c` | Binary state 0/1; app writes this ID plus `00 01` and 0/1 only when state is known | User trace captured `01` then `00` while toggling HP2 mute; app-side writes remain untested |
| Headphones #2 mono/stereo | — | No mapping found in the inspected CueMix-Bridge CueMix 5 configuration; UI marks it `N/A` and sends no command | Not confirmed absent on hardware |
| `PHONES MIXES` faders | `03f801cc`, `03f80224` | CueMix-Bridge labels both `16A-IN HEADPHONES`; handled as 8-byte hi-res fader parameters, not mute buttons | No alternate mute ID is identified by these entries |
| Headphones #1 mono/stereo | — | The user confirms this output has no mono control; UI shows `N/A` and sends no command | Confirmed by the user; CueMix-Bridge also has no HP1 mono mapping |

## Capturing unknown parameter events

Run `mise run app:launch -- trace` with CueMix 5 open to passively print every received binary frame as hexadecimal; it sends no CueMix parameter writes. For a filtered view, use `mise run app:launch -- trace --events`: it prints every five-byte frame as a parameter-event candidate (`4-byte ID + 1-byte value`), labels known IDs, and leaves unknown IDs visible. Frames of other lengths are hidden; this is a heuristic based on observed traffic, not an official MOTU specification. Use `trace --raw` (or plain `trace`) to inspect all frames. For example, clicking the Headphones #1 mute emitted `04 04 00 0a 01` and `04 04 00 0a 00` on the user's 828. Trace is not a transparent proxy and cannot see traffic CueMix does not broadcast to connected clients; if a desired event is absent, a proxy or packet capture in the actual CueMix-to-service path may be needed.

The program displays `dB = -trim`. The user empirically verified this relationship for MONITOR in CueMix 5; it is not an official conversion published by MOTU. CueMix-Bridge labels two trim IDs each as `PHONES 1` and `PHONES 2`, but does not document the relationship between the paired IDs or confirm that the MONITOR dB mapping applies to either headphone output; both headphone readouts are provisional.

IDs, encoders, and decoders are centralized in `src/protocol.rs`. Control intents are defined separately in `src/command.rs`, without CueMix IDs or bytes.

## Limitations and precautions

- The WebSocket and binary format are not officially documented, may change, and are not guaranteed to be compatible across CueMix 5 versions or MOTU models.
- A local service does not imply network accessibility. Do not expose this WebSocket directly to the internet or an untrusted network.
- Discovery, authentication, permissions, version negotiation, and a general initial-state query are not specified here.
- Mute and MONO toggles require a known state; the program refuses to guess. HP1 mute ID `0404000a` and HP2 mute ID `0404000c` were captured in the user's trace; the app tracks both, but app-side mute writes have not yet been tested on the 828.
- CueMix-Bridge's `PHONES MIXES` section lists `03f801cc` and `03f80224` as 16A-IN HEADPHONES faders, not mute controls. No alternative HP1 mute ID was found in the inspected CueMix 5 mapping.
- The user confirms Headphones #1 has no mono control; the program marks it unavailable instead of reusing the MONITOR mono ID. No HP2 mono mapping was found in the inspected CueMix-Bridge configuration; this is not proof that no such control exists on the device.
- The user confirmed the HP1 trim IDs `1388000f`/`1388000b` and HP2 IDs `1388000d`/`13880009`, including paired writes. These are not an official MOTU API; the headphone dB mapping remains provisional.
- Official support for network control through CueMix 5 does not guarantee support for the local WebSocket API used by this prototype.

## Community reference

- [CueMix-Bridge CueMix 5 mapping](https://github.com/RadekPilich/CueMix-Bridge/blob/a8cfa1ae8bac13f0043e082a4f0f04c53dc1df3e/config/config-cuemix5.js)

## Official references

- [MOTU 828 product page](https://motu.com/en-us/products/828/)
- [MOTU 828 specifications](https://motu.com/en-us/products/828/specs/)
- [MOTU 828 getting started and downloads](https://motu.com/en-us/products/828/getting-started/)
