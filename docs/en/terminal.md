# Terminal controls and configuration

[Overview](../../README.md) · [CLI and protocol trace](trace.md)

Start CueMix 5 and set `MOTU_SERIAL` to your device serial or `MOTU_WS_URL` to the full WebSocket URL. Run `cargo run` for the terminal or `cargo run -- serve` for the local server. Press Space to choose which outputs to display. Volume and mute are available on all eight outputs; mono is limited to MONITORING.

Use ←/→ to cycle through outputs; ↑/↓ adjusts the selected output when its trim is known; HP1 and HP2 use their confirmed trim mappings, `m` toggles mute for the selected output when its state is known, and `o` toggles MONITORING mono/stereo. The UI marks MONO unavailable on both headphone outputs: HP1's lack of mono control is user-confirmed, and no HP2 mono mapping is currently known. Holding ↑/↓ accelerates in 250 ms repeats after the terminal reports key repeat, reaching 2/3/5 dB steps after 1/3/5 seconds; Shift+↑/↓ adjusts by 3 dB. Press `q` or Esc to quit. The app remembers the last selected panel and restores it on the next launch; the first launch defaults to MONITORING. If CueMix has not reported an output's initial state, the panel shows `— dB` or `?`; volume adjustments and mute toggles wait for known state, while explicit `mute`/`unmute` commands remain force commands.

**Stereo meter.** The arc shows the volume setting. On MONITORING and both headphone outputs, the bars estimate the output level from CueMix’s pre-volume signal and the current attenuation. Only PHONES #2 has been calibrated. The scale is linear from −60 dB to a ceiling of 0 dB by default. Press `-` or `+` to adjust the ceiling between −40 and 0 dB without changing the sound. The upper 18 dB are orange, with the top 6 dB in red. The read-only `/ws/meters` stream reports relative activity (0–100), not these dB estimates.

The `dB = -trim` mapping was empirically confirmed by the user for MONITOR on their 828. The user confirmed the HP1 trim IDs `1388000f`/`1388000b` and HP2 IDs `1388000d`/`13880009`, including paired writes. The headphone dB relationship remains provisional. These are observations, not an official MOTU protocol specification.

```sh
mise install
mise run build
mise run app:launch --
mise run app:launch -- interactive
mise run app:launch -- trace
mise run app:launch -- trace --events
```

`mise run release` builds the optimized binary and installs it at `~/.local/bin/remote-828`.

## Language, outputs and themes

The interface and command-line messages support English, French, Spanish, and German (English is the fallback). Language is autodetected using `LC_ALL`, then `LC_MESSAGES`, then `LANG`; locale suffixes such as `fr_CA.UTF-8` are normalized. On first startup, the app creates `~/.config/remote-828.toml` with the language setting commented out, so system autodetection remains active. Existing `remote-28.toml` files are renamed automatically if the new file does not exist. To force a language, uncomment `language = "fr"` or set it to `en`, `es`, or `de`. A missing or unsupported setting leaves autodetection in effect.

Press Space to open the panel picker, then press Space to toggle outputs, Enter to save the selection, and Esc to cancel. The selected outputs are stored in the same config file, and arrow-key navigation cycles only through them. At least one output must remain enabled. The equivalent config setting is `outputs = ["monitors12", "headphones1"]`; valid identifiers are `monitors12`, `headphones1`, `headphones2`, `line12`, `line34`, `line56`, `line78`, and `line910`. Each LINE OUT pair has one volume control. Mute controls are available for all LINE OUT pairs; their observed IDs are `04040000` (1-2), `04040002` (3-4), `04040004` (5-6), `04040006` (7-8), and `04040008` (9-10). Hardware write effects for the newly mapped pairs still need confirmation (see [TODO](../../TODO.md)). If the two channels differ, press `a` on that panel to align both to the quieter level before using the arrow keys.

Press `t` to open the color-theme picker. Use ↑/↓ to preview MOTU Midnight, Dracula, Nord, Gruvbox Dark, and Tokyo Night on the full interface; Enter saves the selection as `theme = "nord"` in `~/.config/remote-828.toml`, while Esc cancels.
