# MoonyDetect

**MoonyDetect by MoonySB (Discord) | Inspired by SableDetect by nerf_0**

MoonyDetect is a **100% standalone, on-console** Nintendo Switch Skyline/Ozone plugin for **Super Smash Bros. Ultimate** (`01006A800016E000`). It shows a live packet-health / lag diagnostics HUD during online play, running entirely on the console — **zero laptop, PC, or hotspot routing required**.

- Renders in the **upper-right corner**, so it does not conflict with the Ultimate Latency overlay.
- Toggle it on and off with **`R + D-Pad Up`** — works on GameCube, Pro Controller, Joy-Con, and Handheld.
  Also accepts `ZR + D-Pad Up` (the GameCube controller's physical R trigger reports as `ZR`), `R + ZR + D-Pad Up`, and `ZL + ZR + D-Pad Down`.
- Compatible with both **PIA Manager API v2 and v3** (`libssbu_pia_manager.nro`).
- Read-only: it passively observes incoming packets and never alters, drops, or injects traffic, and it only reads controller input, so other plugins still see every press.
- Hidden by default at boot.

## Requirements

- A modded Nintendo Switch running **Atmosphère**
- **Ozone / Skyline** plugin loader for Smash Ultimate
- **`libssbu_pia_manager.nro`** (PIA Manager)
- **`libimgui_smash.nro`** (Dear ImGui runtime for Smash)

## Installation (plug and play)

1. Download `libmoonydetect.nro` from the [latest release](https://github.com/twoonymice/MoonyDetect/releases/latest).
2. Copy it to your SD card at:
   ```
   sd:/atmosphere/contents/01006A800016E000/romfs/skyline/plugins/libmoonydetect.nro
   ```
3. Boot into Atmosphère, launch Super Smash Bros. Ultimate, and start an online match.
4. Press **`R + D-Pad Up`** to show or hide the HUD.

### Optional: automatic updates

Track MoonyDetect updates automatically with **[Switch Mods Auto-Updater](https://github.com/twoonymice/SwitchModsAutoUpdater)**.

## In-game controls

| Combo | Action |
|---|---|
| `R + D-Pad Up` / `ZR + D-Pad Up` / `R + ZR + D-Pad Up` / `ZL + ZR + D-Pad Down` | Show / Hide HUD |
| `L + R + D-Pad Down` | Switch Normal / Tournament view (while visible) |
| `L + R + Plus` | Sensitivity +5 ms (while visible) |
| `L + R + Minus` | Sensitivity −5 ms (while visible) |
| `ZL + ZR + Minus` | Manual session reset (while visible) |

## HUD

- Columns: `Player`, `Net`, `Spikes`, `Late`, `OOO`, `Ping`, `Size`, `Avg5`, `Avg`, `60s`.
- Footer credit: `MoonyDetect by MoonySB (Discord) | Inspired by SableDetect by nerf_0`.
- Optional config: `sd:/ultimate/moonydetect/config.txt` (e.g. `start_visible=false`).
- Flag log: `sd:/ultimate/moonydetect/logs/flaglog.csv`.

## Building from source

Requires the [Skyline Rust toolchain](https://github.com/ultimate-research/cargo-skyline) (`cargo-skyline`).

```bash
cargo test                                   # test the core engine on your PC
cd crates/moonydetect-plugin
cargo skyline build --release
```

Output: `crates/moonydetect-plugin/target/aarch64-skyline-switch/release/libmoonydetect.nro`

- `crates/moonydetect-core` — host-testable PIA packet tracking and lag-detection engine.
- `crates/moonydetect-plugin` — the Skyline/Ozone plugin (`libmoonydetect.nro`).

## Credits

**MoonyDetect by MoonySB (Discord) | Inspired by SableDetect by nerf_0**
