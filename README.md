# MoonyDetect

**MoonyDetect by MoonySB (Discord) | Inspired by SableDetect by nerf_0**

**Current release: v1.2.2** — own directional hotkey **`R + D-Pad Right`** and single D-Pad focus shared with the Switch Updater in-game HUD (keeps the v1.2.1 D-Pad-only controls with a hold progress bar and the v1.2.0 offline **GeoIP region (Loc)** lookup).

MoonyDetect is a **100% standalone, on-console** Nintendo Switch Skyline/Ozone plugin for **Super Smash Bros. Ultimate** (`01006A800016E000`). It shows a live packet-health / lag diagnostics HUD during online play, running entirely on the console — **zero laptop, PC, or hotspot routing required**.

- Renders in the **upper-right corner**, so it does not conflict with the Ultimate Latency overlay.
- Open, focus, and hide it with **`R + D-Pad Right`** — works on GameCube, Pro Controller, Joy-Con, and Handheld.
  Also accepts `ZR + D-Pad Right` (the GameCube controller's physical R trigger reports as `ZR`) and `R + ZR + D-Pad Right`.
  `R + D-Pad Up` is no longer used by MoonyDetect (it stays free for Ultimate Latency), and `ZL + ZR + D-Pad Down` is no longer used (it is Ultrahand's default combo).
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
4. Press **`R + D-Pad Right`** to open the HUD (it opens with D-Pad focus). Press it again while focused to hide it.

### Optional: automatic updates

Track MoonyDetect updates automatically with **[Switch Mods Auto-Updater](https://github.com/twoonymice/SwitchModsAutoUpdater)**.

## In-game controls

| Combo | Action |
|---|---|
| `R + D-Pad Right` / `ZR + D-Pad Right` / `R + ZR + D-Pad Right` | Hidden → show + focus; visible but unfocused → take focus; visible and focused → hide (v1.2.2) |
| `R + D-Pad Down` (the Switch Updater HUD's hotkey) | MoonyDetect gives up D-Pad focus but stays visible (v1.2.2) |
| `D-Pad Up` / `D-Pad Down` (alone, while visible and focused) | Move the settings cursor: View / Sensitivity / Session reset (v1.2.1) |
| hold `D-Pad Right` ~0.6 s (while visible and focused) | Apply the selected setting: switch View, Sensitivity +5 ms, or reset the session (v1.2.1) |
| hold `D-Pad Left` ~0.6 s (while visible and focused) | Apply the opposite: switch View, or Sensitivity −5 ms (v1.2.1) |

### Sharing the D-Pad with the Switch Updater HUD (v1.2.2)

MoonyDetect (top-right) and the Switch Updater in-game HUD (bottom-left) can both be on screen at the same time, but only one of them ever has D-Pad focus:

- **MoonyDetect:** `R + D-Pad Right`. **Switch Updater HUD:** `R + D-Pad Down`.
- Pressing the other HUD's hotkey makes this HUD give up focus (and cancels any hold in progress) without hiding it.
- Lone D-Pad presses only control the HUD that is visible **and** focused. A HUD that is visible but unfocused ignores the D-Pad completely.
- **Focus cue:** the focused HUD has a bright cyan border and an `[ACTIVE]` tag in its title, and shows the full D-Pad footer. An unfocused HUD has a muted border and shows `Unfocused - press R+Right to control`.
- If `start_visible=true` is set, MoonyDetect starts visible but **unfocused**, so it never takes the D-Pad until you press `R + D-Pad Right`.
- Both plugins only read controller input and apply the same rules to the same button presses, so they agree without sharing memory or files.

Since v1.2.1 the HUD is controlled with the D-Pad only; A/B/X/Y, the shoulders and the analog sticks are not used inside the HUD. A live hold progress bar (`Hold Right [####------] 40% 0.4s left`) appears as soon as Left/Right is held; releasing early cancels, and the direction must be released before it can fire again. The old `L + R` / `ZL + ZR + Minus` setting combos were removed.

## HUD

- Columns: `Player`, `Net`, `Spikes`, `Late`, `OOO`, `Ping`, `Size`, `Avg5`, `Avg`, `60s`.
- Footer credit: `MoonyDetect by MoonySB (Discord) | Inspired by SableDetect by nerf_0`.
- Optional config: `sd:/ultimate/moonydetect/config.txt` (e.g. `start_visible=false`).
- Flag log: `sd:/ultimate/moonydetect/logs/flaglog.csv`.
- Title bar shows the plugin version (`MoonyDetect v1.1.0 [...]`).

## Past Opponents (v1.1.0)

Below the live player table, the HUD shows a compact **Past Opponents (N)** section listing the
**5 most recent** opponents, newest first. The history keeps up to **25** opponents.

Each row records the opponent exactly as the live table showed them when they left:

| Column | Meaning |
|---|---|
| `Name Tag` | The name shown in the live `Player` column: the opponent's Nintendo account name from PIA Manager, or the same fallback label the live table uses (`P1 a.b.x.x`) when no name is available. |
| `Loc` | Approximate offline GeoIP region, e.g. `NJ, US` (v1.2.0). |
| `Net` | `Wired`, `WiFi`, `Emu`, or `?` (live `Net` column). |
| `Spikes` | Network-interruption flags (live `Spikes` column). |
| `Late` / `OOO` | Late and out-of-order packets. |
| `Ping` | Last ping in ms, plus `(min-max)` over the session, colored by connection stability (Stable / Inconsistent / Unstable). |
| `Avg` | Average time between packets (live `Avg` column). |
| `60s` | Spikes / late / out-of-order in the last 60 s, with `HIGH` if it reached DQ level. |
| `Session` | Session number and how long the opponent was tracked. |

The saved file also keeps packet count, last packet size, `Avg5`, average ping, the masked peer
address (`a.b.x.x`, never the full IP), and why the record ended.

- An opponent is saved when they leave (silent for the peer timeout), when the match/session ends,
  when the lobby changes, or on a manual reset (select **Session reset** and hold `D-Pad Right`). Opponents that sent fewer than
  30 packets are ignored.
- History file: `sd:/ultimate/moonydetect/past_opponents.txt` (plain text, TAB-separated, newest first).
  It survives game restarts and reboots.
- SD writes are rare: the file is written once when an opponent finishes, never every frame. It is
  loaded once at startup, and a missing or damaged file is handled safely (bad lines are skipped).
- Note: MoonyDetect does not read the in-game Smash name tag; the name it has is the Nintendo account
  name reported by PIA Manager. Approximate region is shown in the `Loc` column (see below).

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

## Offline GeoIP region (v1.2.0)

MoonyDetect can show an approximate **Loc** column (State/Region + Country, e.g. `NJ, US`, `ON, CA`,
`Tokyo, JP`, `England, GB`) in both the live opponent table and the Past Opponents table.

- Put `geoip.bin` (attached to the GitHub release) on the SD card at
  `sd:/ultimate/moonydetect/geoip.bin`. Switch Mods Auto-Updater can keep it fresh.
- 100% offline: the file is loaded once at startup and looked up in memory. MoonyDetect makes no
  network calls. A missing, truncated, or corrupt `geoip.bin` is ignored safely and `Loc` shows `--`.
- Local addresses show `LAN`. Only the masked address (`a.b.x.x`) and the region label are saved to
  `past_opponents.txt` (new 21st column; v1.1.0 history files still load).
- **Rough distance (optional):** add your home location to `sd:/ultimate/moonydetect/config.txt`
  (or `config.ini`, same `key=value` format):
  ```
  home_region=NJ, US
  ```
  or `home_lat=40.7` and `home_lon=-74.0`. `Loc` then adds a rough estimate such as
  `CA, US ~2450 mi`, based on region centroids. Without a home location only the region is shown.
- Database: 7,564,290 bytes, 2,090,319 ranges, 3,710 regions, block-indexed compact format `MDGP` v2.
  Rebuild it with `python3 scripts/build_geoip.py` (downloads the current DB-IP City Lite CSV).

### Attribution

IP Geolocation by [DB-IP](https://db-ip.com). The `geoip.bin` database is derived from the
DB-IP IP to City Lite dataset, licensed under
[Creative Commons Attribution 4.0 International (CC BY 4.0)](https://creativecommons.org/licenses/by/4.0/).


## What's New in v1.3.0

- **Atomic SD Card JSON Logging (`libmoonydetect.nro`):**
  - Persists full opponent telemetry to `sd:/ultimate/moonydetect/past_opponents.json` (schema v1, atomic `.tmp` + rename writes) — works 100% standalone even when the Switch is never connected to a PC.
  - Logs ping (last/avg/min/max), jitter, **packet loss %** (lost & duplicate packet counts), spikes/late/OOO, 60s DQ window, connection quality grade, GeoIP region/country, match mode, encounter counts, and per-encounter timeline.
  - Loads existing `past_opponents.json` on startup (auto-migrating legacy `past_opponents.txt` if present).
- **Live Match Telemetry (`live_state.json`):**
  - Atomically writes `sd:/ultimate/moonydetect/live_state.json` (throttled to ~1.5s while in a match, immediately updated to `in_match: false` on returning to menus).
- **MoonyDetect Desktop (`MoonyDetectDesktop.exe`):**
  - Dark-glass Windows WPF companion app (1366px laptop-friendly) with **Modded Switch Mode** (read-only Wi-Fi FTP sync + 2s Live Monitor, SD card auto-detect, drag-and-drop JSON) and **Modless Mode** (clean-room PC packet capture via Npcap + Ethernet ICS / Windows Mobile Hotspot, with bundled offline `geoip.bin` and built-in Setup Guide).
  - Persistent local archive (`local_past_opponents.json`) with live search, filters, sortable `Loss %` / `Jitter` / `Ping` / `Spikes` columns, Opponent Detail Panel with Encounter Timeline, Quick Tags, local Notes, and CSV/JSON export.
