//! MoonyDetect Dear ImGui HUD rendered through `libimgui_smash.nro` (`imgui-api`).
//!
//! Placement: pinned to the UPPER-RIGHT corner (right edge 20 px from the screen edge,
//! 20 px from the top), in both 720p handheld and 1080p docked.
//!
//! Hotkeys (v1.2.2: directional hotkey + single D-Pad focus shared with the Switch Updater HUD):
//! - Own hotkey R + D-Pad RIGHT (ZR + D-Pad Right on GameCube): hidden -> shown + focused;
//!   shown but unfocused -> focused; shown and focused -> hidden.
//! - Peer hotkey R + D-Pad DOWN (Switch Updater HUD): MoonyDetect yields D-Pad focus but
//!   stays visible. R + D-Pad Up (Ultimate Latency) and ZL + ZR + D-Pad Down (Ultrahand)
//!   are not used. Read-only: input is never filtered or consumed.
//! - While visible AND focused, a lone D-Pad press (no other button held) controls the HUD:
//!   - D-Pad UP / D-Pad DOWN : move the settings cursor (snappy, fires on press)
//!   - hold D-Pad RIGHT (~0.6 s) : apply / next / increase the selected setting
//!   - hold D-Pad LEFT  (~0.6 s) : previous / decrease the selected setting
//!   A live hold progress bar is shown while Left/Right is held; releasing early cancels.
//!   A/B/X/Y and the analog sticks are never used.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;

use imgui_api::bindings::*;
use moonydetect_core::focus::FocusState;
use moonydetect_core::DisplayMode;
use ssbu_pia_interface::{NetworkInterfaceType, NetworkStability};

use crate::input::{Dpad, HotkeyPoller};
use crate::net::{self, UiStateSnapshot};

#[link(name = "imgui_smash")]
extern "C" {}

const VIS_UNINIT: u8 = 0;
const VIS_HIDDEN: u8 = 1;
const VIS_SHOWN: u8 = 2;
static VISIBILITY: AtomicU8 = AtomicU8::new(VIS_UNINIT);
/// v1.2.2: D-Pad focus. Always false while hidden; starts false even with start_visible=true.
static FOCUSED: AtomicBool = AtomicBool::new(false);
static POLLER: HotkeyPoller = HotkeyPoller::new();

// MoonyDetect palette: deep navy glass with a moon-silver / cyan accent.
const COL_OK: ImVec4 = ImVec4 { x: 0.55, y: 0.92, z: 0.80, w: 1.0 };
const COL_WARN: ImVec4 = ImVec4 { x: 0.98, y: 0.80, z: 0.36, w: 1.0 };
const COL_BAD: ImVec4 = ImVec4 { x: 0.98, y: 0.42, z: 0.46, w: 1.0 };
const COL_DIM: ImVec4 = ImVec4 { x: 0.66, y: 0.70, z: 0.80, w: 1.0 };
const COL_ACCENT: ImVec4 = ImVec4 { x: 0.62, y: 0.84, z: 1.00, w: 1.0 };
const COL_TEXT: ImVec4 = ImVec4 { x: 0.92, y: 0.94, z: 0.98, w: 1.0 };

const CREDIT: &str = "MoonyDetect by MoonySB (Discord) | Inspired by SableDetect by nerf_0";
const VERSION: &str = "v1.2.3";
/// How many past opponents are listed in the HUD (the full history stays on SD).
const PAST_ROWS_SHOWN: usize = 5;
const PAST_TAG_MAX_CHARS: usize = 14;

unsafe extern "C" fn setup_imgui_context(imgui_ctx: *mut u64) {
    igSetCurrentContext(imgui_ctx as _);
}

fn cstr(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 1);
    out.push_str(s);
    out.push('\0');
    out
}

unsafe fn draw_colored_text(text: &str, color: ImVec4) {
    let z = cstr(text);
    igPushStyleColor_Vec4(ImGuiCol_Text as i32, color);
    igText(z.as_ptr() as _);
    igPopStyleColor(1);
}

unsafe fn draw_text(text: &str) {
    draw_colored_text(text, COL_TEXT);
}

fn iface_tag(iface: NetworkInterfaceType) -> &'static str {
    match iface {
        NetworkInterfaceType::Ethernet => "Wired",
        NetworkInterfaceType::Wifi => "WiFi",
        NetworkInterfaceType::Emulated => "Emu",
        NetworkInterfaceType::Invalid => "?",
    }
}

fn stability_color(st: NetworkStability) -> ImVec4 {
    match st {
        NetworkStability::Stable => COL_OK,
        NetworkStability::Inconsistent => COL_WARN,
        NetworkStability::Unstable => COL_BAD,
    }
}

fn is_visible() -> bool {
    VISIBILITY.load(Ordering::SeqCst) == VIS_SHOWN
}

fn is_focused() -> bool {
    is_visible() && FOCUSED.load(Ordering::SeqCst)
}

fn focus_state() -> FocusState {
    FocusState { visible: is_visible(), focused: is_focused() }
}

fn store_focus_state(s: FocusState) {
    let focused = s.visible && s.focused;
    VISIBILITY.store(if s.visible { VIS_SHOWN } else { VIS_HIDDEN }, Ordering::SeqCst);
    FOCUSED.store(focused, Ordering::SeqCst);
    crate::input::sync_focus_owner(focused);
}

unsafe fn draw_hidden_workaround() {
    igPushStyleVar_Float(ImGuiStyleVar_WindowBorderSize as i32, 0.0);
    igPushStyleVar_Vec2(ImGuiStyleVar_WindowPadding as i32, ImVec2 { x: 0.0, y: 0.0 });
    igSetNextWindowPos(ImVec2 { x: 0.0, y: 0.0 }, ImGuiCond_Always as i32, ImVec2 { x: 0.0, y: 0.0 });
    igSetNextWindowSize(ImVec2 { x: 1.0, y: 1.0 }, ImGuiCond_Always as i32);
    igSetNextWindowBgAlpha(0.0);
    let flags = ImGuiWindowFlags_NoTitleBar
        | ImGuiWindowFlags_NoResize
        | ImGuiWindowFlags_NoMove
        | ImGuiWindowFlags_NoScrollbar
        | ImGuiWindowFlags_NoInputs
        | ImGuiWindowFlags_NoSavedSettings;
    if igBegin("##moonydetect_hidden\0".as_ptr() as _, std::ptr::null_mut(), flags as i32) {
        igEnd();
    }
    igPopStyleVar(2);
}

/// Hold duration for D-Pad Left/Right actions (seconds).
const HOLD_SECS: f64 = 0.6;
/// How long the "done" confirmation stays on screen (seconds).
const CONFIRM_SECS: f64 = 1.2;
const ROW_VIEW: usize = 0;
const ROW_SENS: usize = 1;
#[allow(dead_code)]
const ROW_RESET: usize = 2;
const ROW_COUNT: usize = 3;

struct MenuState {
    selected: usize,
    /// Direction currently being held for a hold action (Left or Right).
    hold_dir: Option<Dpad>,
    hold_start: f64,
    /// True once the current hold has fired; cleared when the direction is released.
    hold_fired: bool,
    /// Lone D-Pad direction seen on the previous frame (edge detection for Up/Down).
    prev_dpad: Option<Dpad>,
    progress: f32,
    confirm: String,
    confirm_until: f64,
}

static MENU: Mutex<MenuState> = Mutex::new(MenuState {
    selected: ROW_VIEW,
    hold_dir: None,
    hold_start: 0.0,
    hold_fired: false,
    prev_dpad: None,
    progress: 0.0,
    confirm: String::new(),
    confirm_until: 0.0,
});

fn apply_hold_action(selected: usize, dir: Dpad) -> String {
    let right = dir == Dpad::Right;
    match selected {
        ROW_VIEW => {
            net::toggle_mode();
            "View switched".to_string()
        }
        ROW_SENS => {
            net::change_adjust(if right { 1 } else { -1 });
            if right { "Sensitivity +".to_string() } else { "Sensitivity -".to_string() }
        }
        _ => {
            if right {
                net::manual_reset();
                "Session reset".to_string()
            } else {
                String::new()
            }
        }
    }
}

fn handle_hotkeys() {
    POLLER.poll();
    let now = crate::time::now_secs();

    // v1.2.2 single-focus state machine (see moonydetect_core::focus).
    let own = POLLER.own_hotkey_just_pressed(0);
    let peer = POLLER.peer_hotkey_just_pressed(1);
    let latency = POLLER.latency_hotkey_just_pressed(2);
    let mut st = focus_state();
    let ev = st.apply_with_latency(own, peer, latency);
    store_focus_state(st);
    let active = st.accepts_dpad();

    let Ok(mut m) = MENU.lock() else { return };
    let dpad = POLLER.lone_dpad();

    if !active || ev.changed {
        // Hidden or unfocused (or visibility/focus just changed): no in-HUD controls;
        // forget any hold in progress.
        m.hold_dir = None;
        m.hold_fired = false;
        m.progress = 0.0;
        m.prev_dpad = dpad;
        return;
    }

    // Up/Down: snappy selection, fires once on press.
    if dpad != m.prev_dpad {
        match dpad {
            Some(Dpad::Up) => m.selected = (m.selected + ROW_COUNT - 1) % ROW_COUNT,
            Some(Dpad::Down) => m.selected = (m.selected + 1) % ROW_COUNT,
            _ => {}
        }
    }
    m.prev_dpad = dpad;

    // Left/Right: hold ~0.6 s to apply.
    let hold = match dpad {
        Some(Dpad::Left) | Some(Dpad::Right) => dpad,
        _ => None,
    };
    match hold {
        None => {
            m.hold_dir = None;
            m.hold_fired = false;
            m.progress = 0.0;
        }
        Some(dir) => {
            if m.hold_dir != Some(dir) {
                m.hold_dir = Some(dir);
                m.hold_start = now;
                m.hold_fired = false;
                m.progress = 0.0;
            }
            if !m.hold_fired {
                let elapsed = (now - m.hold_start).max(0.0);
                m.progress = (elapsed / HOLD_SECS).min(1.0) as f32;
                if elapsed >= HOLD_SECS {
                    m.hold_fired = true; // require release before it can fire again
                    let msg = apply_hold_action(m.selected, dir);
                    if !msg.is_empty() {
                        m.confirm = msg;
                        m.confirm_until = now + CONFIRM_SECS;
                    }
                    m.progress = 1.0;
                }
            }
        }
    }
}

fn hold_bar(progress: f32) -> String {
    const N: usize = 10;
    let filled = ((progress.clamp(0.0, 1.0) * N as f32).round() as usize).min(N);
    format!("[{}{}]", "#".repeat(filled), "-".repeat(N - filled))
}

unsafe fn draw_dpad_menu(snap: &UiStateSnapshot) {
    let now = crate::time::now_secs();
    let focused = is_focused();
    let (selected, hold_dir, progress, fired, confirm) = match MENU.lock() {
        Ok(m) => (
            m.selected,
            m.hold_dir,
            m.progress,
            m.hold_fired,
            if now < m.confirm_until { m.confirm.clone() } else { String::new() },
        ),
        Err(_) => return,
    };
    igSeparator();
    if focused {
        draw_colored_text("Settings (D-Pad only)", COL_ACCENT);
    } else {
        draw_colored_text("Settings (D-Pad only, needs focus)", COL_DIM);
    }
    let view = if snap.mode == DisplayMode::Tournament { "Tournament" } else { "Normal" };
    let rows = [
        format!("View: {view}        (hold Left/Right: switch)"),
        format!("Sensitivity: {:+} ms   (hold Left: - / hold Right: +)", snap.adjust),
        "Session reset        (hold Right: reset)".to_string(),
    ];
    for (i, row) in rows.iter().enumerate() {
        if i == selected && focused {
            draw_colored_text(&format!("> {row}"), COL_ACCENT);
        } else {
            draw_colored_text(&format!("  {row}"), COL_TEXT);
        }
    }
    if let Some(dir) = hold_dir.filter(|_| focused) {
        let arrow = if dir == Dpad::Right { "Hold Right" } else { "Hold Left " };
        if fired {
            if confirm.is_empty() {
                draw_colored_text(&format!("{arrow} {}  release to use again", hold_bar(1.0)), COL_DIM);
            } else {
                draw_colored_text(&format!("{arrow} {}  Done: {confirm}!", hold_bar(1.0)), COL_OK);
            }
        } else {
            let remaining = (HOLD_SECS * (1.0 - progress as f64)).max(0.0);
            draw_colored_text(
                &format!("{arrow} {}  {:3.0}%  {:.1}s left", hold_bar(progress), progress * 100.0, remaining),
                COL_WARN,
            );
        }
    } else if !confirm.is_empty() {
        draw_colored_text(&format!("Done: {confirm}!"), COL_OK);
    }
}

unsafe fn push_moony_style(focused: bool) -> i32 {
    let mut n = 0;
    let mut col = |idx: ImGuiCol_, c: ImVec4| {
        igPushStyleColor_Vec4(idx as i32, c);
        n += 1;
    };
    col(ImGuiCol_WindowBg, ImVec4 { x: 0.05, y: 0.07, z: 0.13, w: 0.86 });
    col(ImGuiCol_TitleBg, ImVec4 { x: 0.08, y: 0.12, z: 0.22, w: 0.95 });
    col(ImGuiCol_TitleBgActive, ImVec4 { x: 0.10, y: 0.16, z: 0.30, w: 0.95 });
    if focused {
        // Translucent bright cyan highlight border while this HUD has D-Pad focus.
        col(ImGuiCol_Border, ImVec4 { x: 0.30, y: 0.95, z: 1.00, w: 0.60 });
    } else {
        // Subtle translucent border while visible but unfocused.
        col(ImGuiCol_Border, ImVec4 { x: 0.40, y: 0.45, z: 0.55, w: 0.30 });
    }
    col(ImGuiCol_TableHeaderBg, ImVec4 { x: 0.12, y: 0.18, z: 0.32, w: 0.95 });
    col(ImGuiCol_TableRowBg, ImVec4 { x: 0.07, y: 0.09, z: 0.16, w: 0.60 });
    col(ImGuiCol_TableRowBgAlt, ImVec4 { x: 0.10, y: 0.13, z: 0.22, w: 0.60 });
    col(ImGuiCol_TableBorderStrong, ImVec4 { x: 0.35, y: 0.50, z: 0.75, w: 0.45 });
    col(ImGuiCol_TableBorderLight, ImVec4 { x: 0.25, y: 0.35, z: 0.55, w: 0.30 });
    n
}

fn clip_tag(tag: &str) -> String {
    let count = tag.chars().count();
    if count <= PAST_TAG_MAX_CHARS {
        tag.to_string()
    } else {
        let mut t: String = tag.chars().take(PAST_TAG_MAX_CHARS - 1).collect();
        t.push('~');
        t
    }
}

fn fmt_secs(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 60 {
        format!("{}m{:02}s", s / 60, s % 60)
    } else {
        format!("{}s", s)
    }
}

fn stability_text_color(st: &str) -> ImVec4 {
    match st {
        "Stable" => COL_OK,
        "Inconsistent" => COL_WARN,
        "Unstable" => COL_BAD,
        _ => COL_DIM,
    }
}

/// Compact "Past Opponents" section under the live table: newest first, up to
/// `PAST_ROWS_SHOWN` rows, each showing the opponent's name tag prominently plus the
/// same stats the live table showed for them.
unsafe fn draw_past_opponents(snap: &UiStateSnapshot) {
    igSeparator();
    let past = &snap.past_opponents;
    draw_colored_text(
        &format!(
            "Past Opponents ({})   saved to sd:/ultimate/moonydetect/past_opponents.txt",
            past.len()
        ),
        COL_ACCENT,
    );
    if past.is_empty() {
        draw_colored_text("No past opponents yet. Each opponent is saved when they leave or the match ends.", COL_DIM);
        return;
    }
    if igBeginTable(
        "moonydetect_past\0".as_ptr() as _,
        10,
        (ImGuiTableFlags_Borders | ImGuiTableFlags_RowBg | ImGuiTableFlags_SizingStretchProp) as i32,
        ImVec2 { x: 0.0, y: 0.0 },
        0.0,
    ) {
        for col in [
            "Name Tag\0",
            "Loc\0",
            "Net\0",
            "Spikes\0",
            "Late\0",
            "OOO\0",
            "Ping\0",
            "Avg\0",
            "60s\0",
            "Session\0",
        ] {
            igTableSetupColumn(col.as_ptr() as _, 0, 0.0, 0);
        }
        igTableHeadersRow();

        for e in past.iter().take(PAST_ROWS_SHOWN) {
            let row_color = if e.high {
                COL_BAD
            } else if e.spikes > 0 {
                COL_WARN
            } else {
                COL_OK
            };
            igTableNextRow(0, 0.0);

            igTableNextColumn();
            draw_colored_text(&clip_tag(&e.tag), row_color);

            igTableNextColumn();
            let loc = if e.region.is_empty() { "--" } else { e.region.as_str() };
            draw_colored_text(loc, if loc == "--" { COL_DIM } else { COL_ACCENT });

            igTableNextColumn();
            draw_text(&e.net);

            igTableNextColumn();
            draw_colored_text(&e.spikes.to_string(), row_color);

            igTableNextColumn();
            draw_text(&e.late.to_string());

            igTableNextColumn();
            draw_text(&e.ooo.to_string());

            igTableNextColumn();
            let ping = match (e.ping_ms, e.ping_min_ms, e.ping_max_ms) {
                (Some(p), Some(lo), Some(hi)) if lo != hi => format!("{p} ({lo}-{hi})"),
                (Some(p), _, _) => format!("{p}"),
                _ => "---".to_string(),
            };
            draw_colored_text(&ping, stability_text_color(&e.stability));

            igTableNextColumn();
            draw_text(
                &e.avg_ms
                    .map(|v| format!("{v:.1}"))
                    .unwrap_or_else(|| "---".to_string()),
            );

            igTableNextColumn();
            let window = format!("{} / {} / {}", e.win_spikes, e.win_late, e.win_ooo);
            if e.high {
                draw_colored_text(&format!("HIGH {window}"), COL_BAD);
            } else {
                draw_colored_text(&window, COL_DIM);
            }

            igTableNextColumn();
            draw_colored_text(
                &format!("#{}  {}", e.session, fmt_secs(e.duration_s)),
                COL_DIM,
            );
        }
        igEndTable();
    }
    if past.len() > PAST_ROWS_SHOWN {
        draw_colored_text(
            &format!(
                "Showing the {} most recent of {}. Ping = last (min-max) ms.",
                PAST_ROWS_SHOWN,
                past.len()
            ),
            COL_DIM,
        );
    } else {
        draw_colored_text("Ping = last (min-max) ms, colored by connection stability.", COL_DIM);
    }
}

unsafe fn render_hud(snap: &UiStateSnapshot) {
    let is_tournament = snap.mode == DisplayMode::Tournament;

    // Pin to the upper-right corner using the live display size (works at 720p and 1080p).
    let io = igGetIO();
    let display_w = if io.is_null() { 1280.0 } else { (*io).DisplaySize.x };
    let scale = if io.is_null() || (*io).DisplaySize.y <= 0.0 {
        1.0
    } else {
        ((*io).DisplaySize.y / 720.0).max(1.0)
    };
    igSetNextWindowPos(
        ImVec2 { x: display_w - 20.0, y: 20.0 },
        ImGuiCond_Always as i32,
        ImVec2 { x: 1.0, y: 0.0 },
    );
    let base_w = if is_tournament { 760.0 } else { 680.0 };
    igSetNextWindowSize(ImVec2 { x: base_w * scale, y: 0.0 }, ImGuiCond_Always as i32);

    let flags = ImGuiWindowFlags_NoMove
        | ImGuiWindowFlags_NoResize
        | ImGuiWindowFlags_NoCollapse
        | ImGuiWindowFlags_NoMouseInputs
        | ImGuiWindowFlags_NoNavInputs
        | ImGuiWindowFlags_NoNavFocus
        | ImGuiWindowFlags_NoSavedSettings
        | ImGuiWindowFlags_AlwaysAutoResize;

    let focused = is_focused();
    let pushed = push_moony_style(focused);
    igPushStyleVar_Float(ImGuiStyleVar_WindowRounding as i32, 8.0);
    igPushStyleVar_Float(ImGuiStyleVar_WindowBorderSize as i32, if focused { 3.0 } else { 1.0 });

    let view = if is_tournament { "Tournament" } else { "Normal" };
    let active_tag = if focused { "[ACTIVE]  " } else { "" };
    let title = format!(
        "{}MoonyDetect {} [{}]  Sensitivity:{:+} ms  Rate:{:.0} Hz  Spike gap:{:.0} ms###moonydetect_hud\0",
        active_tag,
        VERSION,
        view,
        snap.adjust,
        1000.0 / snap.tick_ms.max(1.0),
        snap.flag_gap_ms,
    );

    if !igBegin(title.as_ptr() as _, std::ptr::null_mut(), flags as i32) {
        igEnd();
        igPopStyleVar(2);
        igPopStyleColor(pushed);
        return;
    }

    let rtt_str = snap
        .overall_rtt_ms
        .map(|ms| format!("{ms} ms"))
        .unwrap_or_else(|| "---".to_string());
    let header = format!(
        "Session #{}   |   {}   |   Ping {}   |   Players {}",
        snap.session_id,
        if snap.pia_connected { "Online" } else { "Waiting for match" },
        rtt_str,
        snap.peers.len()
    );
    draw_colored_text(&header, stability_color(snap.overall_stability));
    igSeparator();

    if snap.peers.is_empty() {
        draw_colored_text("Waiting for online match traffic...", COL_DIM);
    } else if igBeginTable(
        "moonydetect_players\0".as_ptr() as _,
        11,
        (ImGuiTableFlags_Borders | ImGuiTableFlags_RowBg | ImGuiTableFlags_SizingStretchProp) as i32,
        ImVec2 { x: 0.0, y: 0.0 },
        0.0,
    ) {
        for col in [
            "Player\0", "Loc\0", "Net\0", "Spikes\0", "Late\0", "OOO\0", "Ping\0", "Size\0", "Avg5\0", "Avg\0",
            "60s\0",
        ] {
            igTableSetupColumn(col.as_ptr() as _, 0, 0.0, 0);
        }
        igTableHeadersRow();

        for (idx, p) in snap.peers.iter().enumerate() {
            let station = snap.stations.get(idx);
            let row_color = if p.dq.is_dq_level() {
                COL_BAD
            } else if p.flags > 0 {
                COL_WARN
            } else {
                COL_OK
            };

            igTableNextRow(0, 0.0);

            igTableNextColumn();
            let base_label = if let Some(st) = station {
                if is_tournament && snap.show_ip {
                    format!("{} ({})", st.name, p.key.ip_string())
                } else {
                    st.name.clone()
                }
            } else if snap.show_ip {
                p.key.ip_string()
            } else {
                format!("P{} {}", idx + 1, p.key.masked_ip())
            };
            let label = if p.quiet_sec > 1.0 {
                format!("{base_label} ({:.0}s)", p.quiet_sec)
            } else {
                base_label
            };
            draw_colored_text(&label, row_color);

            igTableNextColumn();
            let loc = snap.regions.get(idx).map(|s| s.as_str()).unwrap_or("--");
            draw_colored_text(loc, if loc == "--" { COL_DIM } else { COL_ACCENT });

            igTableNextColumn();
            draw_text(station.map(|s| iface_tag(s.interface)).unwrap_or("---"));

            igTableNextColumn();
            draw_colored_text(&p.flags.to_string(), row_color);

            igTableNextColumn();
            draw_text(&p.late.to_string());

            igTableNextColumn();
            draw_text(&p.ooo.to_string());

            igTableNextColumn();
            let ping = station
                .and_then(|s| s.rtt_ms)
                .map(|ms| format!("{ms}"))
                .unwrap_or_else(|| "---".to_string());
            if let Some(st) = station {
                draw_colored_text(&ping, stability_color(st.stability));
            } else {
                draw_text(&ping);
            }

            igTableNextColumn();
            draw_text(&p.last_size.to_string());

            igTableNextColumn();
            let t5 = p
                .avg_last5_ms
                .map(|v| format!("{v:.1}"))
                .unwrap_or_else(|| "---".to_string());
            draw_text(&t5);

            igTableNextColumn();
            let tall = p
                .avg_all_ms
                .map(|v| format!("{v:.1}"))
                .unwrap_or_else(|| "---".to_string());
            draw_text(&tall);

            // Rolling 60 s window: spikes / late / out-of-order
            igTableNextColumn();
            let window = format!(
                "{} / {} / {}",
                p.dq.flags_in_window, p.dq.late_in_window, p.dq.ooo_in_window
            );
            if p.dq.is_dq_level() {
                draw_colored_text(&format!("HIGH {window}"), COL_BAD);
            } else {
                draw_colored_text(&window, COL_DIM);
            }
        }

        igEndTable();
    }
    draw_colored_text("60s = spikes / late / out-of-order in the last 60 seconds", COL_DIM);

    draw_past_opponents(snap);

    if is_tournament && !snap.recent_flags.is_empty() {
        igSeparator();
        draw_colored_text("Recent spikes (saved to sd:/ultimate/moonydetect/logs/flaglog.csv)", COL_ACCENT);
        for entry in &snap.recent_flags {
            let line = format!(
                "Session {}  {}  |  spikes {}  late {}  ooo {}  ({})",
                entry.session,
                entry.peer.masked_ip(),
                entry.flags,
                entry.late,
                entry.ooo,
                entry.detail
            );
            draw_colored_text(&line, COL_WARN);
        }
    }

    draw_dpad_menu(snap);

    igSeparator();
    if is_focused() {
        draw_colored_text(
            "D-Pad: Up/Down select  |  hold Left/Right 0.6s change  |  R+Right hide",
            COL_DIM,
        );
    } else {
        draw_colored_text("Unfocused - press R+Right to control", COL_WARN);
    }
    draw_colored_text(CREDIT, COL_ACCENT);

    igEnd();
    igPopStyleVar(2);
    igPopStyleColor(pushed);
}

unsafe extern "C" fn on_draw_frame() {
    let snap = net::tick_and_snapshot();
    if VISIBILITY.load(Ordering::SeqCst) == VIS_UNINIT {
        // Hidden by default unless start_visible=true. Either way it starts UNFOCUSED,
        // so it never takes the D-Pad until R + D-Pad Right is pressed.
        store_focus_state(FocusState::boot(snap.start_visible));
    }
    handle_hotkeys();
    if !is_visible() {
        draw_hidden_workaround();
        return;
    }
    render_hud(&snap);
}

pub fn install() {
    imgui_api::imgui_setup_context(setup_imgui_context);
    imgui_api::imgui_smash_add_on_draw_frame(on_draw_frame as _);
}
