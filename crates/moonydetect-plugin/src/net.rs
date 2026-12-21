//! Read-only PIA UDP packet tap (`nn::socket::RecvFrom`) and `ssbu-pia-interface`
//! station metadata bridge.
//!
//! This module NEVER modifies, drops, delays, or injects any network packet.
//! It inspects received UDP payloads after `original!(...)` returns and feeds
//! PIA datagrams (`32 AB 98 64`) into `moonydetect_core::Monitor`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use moonydetect_core::{
    Config, DisplayMode, FlagLogEntry, Monitor, PastOpponent, PastOpponentsTracker, PeerKey,
    PeerSnapshot, StationInfo,
};

use crate::geoip;
use crate::history;
use ssbu_pia_interface::{NetworkInterfaceType, NetworkStability, StationConnectionManager};

use crate::time::now_secs;

pub const CONFIG_PATH: &str = "sd:/ultimate/moonydetect/config.txt";
pub const FLAGLOG_PATH: &str = "sd:/ultimate/moonydetect/logs/flaglog.csv";

const AF_INET: u8 = 2;

extern "C" {
    fn ssbu_pia_manager_api_version() -> u32;
    fn ssbu_pia_manager_install();

    #[link_name = "\u{1}_ZN2nn6socket8RecvFromEiPvmiP8sockaddrPj"]
    fn nn_socket_recvfrom(
        socket: i32,
        out_buffer: *mut u8,
        out_buffer_len: usize,
        flags: i32,
        out_addr: *mut skyline::nn::socket::SockAddrIn,
        out_addr_len: *mut u32,
    ) -> i32;
}

/// True when the installed `libssbu_pia_manager.nro` speaks an API we can read.
/// Some installed managers report API 2; the `ssbu-pia-interface` crate we use is API 3
/// and its `install()` asserts equality, which aborted the game at boot.
static PIA_METADATA_OK: AtomicBool = AtomicBool::new(false);

pub static MONITOR: LazyLock<Mutex<Monitor>> = LazyLock::new(|| {
    let cfg = load_config();
    Mutex::new(Monitor::new(cfg))
});

static TRACKER: LazyLock<Mutex<PastOpponentsTracker>> =
    LazyLock::new(|| Mutex::new(PastOpponentsTracker::new()));

fn iface_label(iface: ssbu_pia_interface::NetworkInterfaceType) -> &'static str {
    use ssbu_pia_interface::NetworkInterfaceType as T;
    match iface {
        T::Ethernet => "Wired",
        T::Wifi => "WiFi",
        T::Emulated => "Emu",
        T::Invalid => "?",
    }
}

fn stability_label(st: ssbu_pia_interface::NetworkStability) -> &'static str {
    use ssbu_pia_interface::NetworkStability as S;
    match st {
        S::Stable => "Stable",
        S::Inconsistent => "Inconsistent",
        S::Unstable => "Unstable",
    }
}

static LAST_LOGGED_COUNT: LazyLock<Mutex<usize>> = LazyLock::new(|| Mutex::new(0));

fn load_config() -> Config {
    match fs::read_to_string(CONFIG_PATH) {
        Ok(text) => Config::parse_kv(&text),
        Err(_) => {
            let cfg = Config::default();
            let _ = save_config(&cfg);
            cfg
        }
    }
}

pub fn save_config(cfg: &Config) -> std::io::Result<()> {
    let _ = fs::create_dir_all("sd:/ultimate/moonydetect/logs");
    fs::write(CONFIG_PATH, cfg.to_kv())
}

fn append_flag_log_csv(entry: &FlagLogEntry) {
    let _ = fs::create_dir_all("sd:/ultimate/moonydetect/logs");
    let exists = std::path::Path::new(FLAGLOG_PATH).exists();
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(FLAGLOG_PATH)
    {
        if !exists {
            let _ = writeln!(
                file,
                "session,time_sec,peer,flags,late,ooo,tick_ms,adjust,detail"
            );
        }
        let _ = writeln!(
            file,
            "{},{:.2},{},{},{},{},{:.2},{},{}",
            entry.session,
            entry.time_sec,
            entry.peer,
            entry.flags,
            entry.late,
            entry.ooo,
            entry.tick_ms,
            entry.adjust,
            entry.detail
        );
    }
}

#[skyline::hook(replace = nn_socket_recvfrom)]
unsafe fn recvfrom_hook(
    socket: i32,
    out_buffer: *mut u8,
    out_buffer_len: usize,
    flags: i32,
    out_addr: *mut skyline::nn::socket::SockAddrIn,
    out_addr_len: *mut u32,
) -> i32 {
    let ret = original!()(socket, out_buffer, out_buffer_len, flags, out_addr, out_addr_len);

    if ret >= 4 && !out_buffer.is_null() && !out_addr.is_null() {
        let addr = &*out_addr;
        if addr.sin_family == AF_INET {
            let payload = core::slice::from_raw_parts(out_buffer, ret as usize);
            // Fast-path magic check before taking the mutex so non-PIA sockets have zero contention.
            if payload[..4] == moonydetect_core::PIA_MAGIC {
                let key = PeerKey::new(addr.sin_addr, u16::from_be(addr.sin_port));
                let now = now_secs();
                if let Ok(mut mon) = MONITOR.try_lock() {
                    mon.on_packet(now, key, payload);
                }
            }
        }
    }

    ret
}

#[derive(Debug, Clone)]
pub struct StationMeta {
    pub name: String,
    pub interface: NetworkInterfaceType,
    pub rtt_ms: Option<u64>,
    pub stability: NetworkStability,
}

#[derive(Debug, Clone)]
pub struct UiStateSnapshot {
    pub mode: DisplayMode,
    pub adjust: i32,
    pub tick_ms: f64,
    pub flag_gap_ms: f64,
    pub session_id: u32,
    pub pia_connected: bool,
    pub overall_rtt_ms: Option<u64>,
    pub overall_stability: NetworkStability,
    pub peers: Vec<PeerSnapshot>,
    pub stations: Vec<StationMeta>,
    pub recent_flags: Vec<FlagLogEntry>,
    /// Past opponents, newest first (loaded from sd:/ultimate/moonydetect/past_opponents.txt).
    pub past_opponents: Vec<PastOpponent>,
    /// v1.2.0: offline GeoIP label per live peer (`regions[i]` belongs to `peers[i]`), e.g. `NJ, US ~120 mi`.
    pub regions: Vec<String>,
    pub show_ip: bool,
    pub start_visible: bool,
}

/// Called once per rendered frame from the ImGui thread: advances peer expiry timers,
/// flushes any new flag-log entries to SD, and collects a snapshot for rendering.
pub fn tick_and_snapshot() -> UiStateSnapshot {
    let now = now_secs();

    let (mode, adjust, tick_ms, flag_gap_ms, session_id, peers, recent_flags, show_ip, start_visible, home_cfg) = {
        let mut mon = MONITOR.lock().unwrap();
        mon.tick(now);

        // Flush any new flag log entries to sd:/ultimate/moonydetect/logs/flaglog.csv
        if let Ok(mut last_count) = LAST_LOGGED_COUNT.try_lock() {
            let total = mon.flag_log.len();
            if total > *last_count {
                for entry in mon.flag_log.iter().skip(*last_count) {
                    append_flag_log_csv(entry);
                }
                *last_count = total;
            }
        }

        let recent: Vec<FlagLogEntry> = mon.flag_log.iter().rev().take(6).cloned().collect();
        (
            mon.mode,
            mon.adjust,
            mon.tick_ms(),
            mon.flag_gap_ms(),
            mon.session_id,
            mon.snapshots(now),
            recent,
            mon.cfg.show_ip,
            mon.cfg.start_visible,
            (mon.cfg.home_region.clone(), mon.cfg.home_lat, mon.cfg.home_lon),
        )
    };

    // Read native station metadata from libssbu_pia_manager.nro (names, WiFi/Wired, RTT, stability).
    // Skipped entirely when the installed manager API is not one we support, so a mismatch
    // cannot panic the game.
    let (pia_connected, overall_rtt_ms, overall_stability, stations) =
        if PIA_METADATA_OK.load(Ordering::Relaxed) {
            let stations: Vec<StationMeta> = StationConnectionManager::get_connected_stations()
                .into_iter()
                .map(|s| StationMeta {
                    name: s
                        .get_main_account_name()
                        .unwrap_or("Player")
                        .to_string(),
                    interface: s.get_network_interface_type(),
                    rtt_ms: s.get_rtt(),
                    stability: s.get_network_stability(),
                })
                .collect();
            (
                StationConnectionManager::is_connected(),
                StationConnectionManager::get_rtt(),
                StationConnectionManager::get_network_stability(),
                stations,
            )
        } else {
            (false, None, NetworkStability::Stable, Vec::new())
        };

    // Past Opponents: watch the live table; finalize + persist only when an opponent ends.
    let station_infos: Vec<Option<StationInfo>> = stations
        .iter()
        .map(|s| {
            Some(StationInfo {
                name: s.name.clone(),
                net: iface_label(s.interface).to_string(),
                stability: stability_label(s.stability).to_string(),
                rtt_ms: s.rtt_ms,
            })
        })
        .collect();
    let regions_plain: Vec<String> = geoip::with_db(|db| {
            peers
                .iter()
                .map(|p| match db {
                    Some(db) => db.label_for(p.key.ip),
                    None => {
                        if moonydetect_core::geoip::is_local_or_reserved(p.key.ip) {
                            "LAN".to_string()
                        } else {
                            "--".to_string()
                        }
                    }
                })
                .collect()
        });
    let mode_label = match mode {
        DisplayMode::Tournament => "Tournament",
        _ => "Normal",
    };
    let live_opponents = if let Ok(mut tracker) = TRACKER.try_lock() {
        let show_ip_now = show_ip;
        let finished = tracker.observe_with_regions(now, session_id, &peers, &station_infos, &regions_plain, |idx, p| {
            if show_ip_now {
                p.key.ip_string()
            } else {
                format!("P{} {}", idx + 1, p.key.masked_ip())
            }
        });
        tracker.set_match_mode(mode_label);
        if !finished.is_empty() {
            history::record_finished(finished);
        }
        tracker.live_snapshots(now)
    } else {
        Vec::new()
    };
    history::update_live_state(
        now,
        session_id,
        mode_label,
        pia_connected,
        overall_rtt_ms,
        stability_label(overall_stability),
        live_opponents,
    );
    let past_opponents = history::snapshot();

    // Display strings: region plus rough distance when a home location is configured.
    let mut home = home_cfg;
    if home.0.trim().is_empty() && (home.1.is_none() || home.2.is_none()) {
        if let Some(ini) = geoip::read_config_ini_home() {
            home = ini;
        }
    }
    let regions: Vec<String> = geoip::with_db(|db| {
        let home_ll = match (home.1, home.2) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => db.and_then(|db| {
                if home.0.trim().is_empty() {
                    None
                } else {
                    db.centroid_of_label(&home.0)
                }
            }),
        };
        let decorate = |label: &str| -> String {
            if let (Some(db), Some(h)) = (db, home_ll) {
                if let Some(c) = db.centroid_for_label_or_none(label) {
                    let d = moonydetect_core::distance_label(moonydetect_core::distance_miles(h, c));
                    if !d.is_empty() {
                        return format!("{label} {d}");
                    }
                }
            }
            label.to_string()
        };
        regions_plain.iter().map(|r| decorate(r)).collect()
    });
    let past_opponents: Vec<PastOpponent> = geoip::with_db(|db| {
        let home_ll = match (home.1, home.2) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => db.and_then(|db| {
                if home.0.trim().is_empty() {
                    None
                } else {
                    db.centroid_of_label(&home.0)
                }
            }),
        };
        past_opponents
            .into_iter()
            .map(|mut e| {
                if let (Some(db), Some(h)) = (db, home_ll) {
                    if let Some(c) = db.centroid_for_label_or_none(&e.region) {
                        let d = moonydetect_core::distance_label(moonydetect_core::distance_miles(h, c));
                        if !d.is_empty() {
                            e.region = format!("{} {}", e.region, d);
                        }
                    }
                }
                e
            })
            .collect()
    });

    UiStateSnapshot {
        mode,
        adjust,
        tick_ms,
        flag_gap_ms,
        session_id,
        pia_connected,
        overall_rtt_ms,
        overall_stability,
        peers,
        stations,
        recent_flags,
        past_opponents,
        regions,
        show_ip,
        start_visible,
    }
}

pub fn change_adjust(dir: i32) {
    if let Ok(mut mon) = MONITOR.lock() {
        mon.change_adjust(dir);
        mon.cfg.adjust = mon.adjust;
        let _ = save_config(&mon.cfg);
    }
}

pub fn toggle_mode() {
    if let Ok(mut mon) = MONITOR.lock() {
        let new_mode = mon.toggle_mode();
        mon.cfg.mode = new_mode;
        let _ = save_config(&mon.cfg);
    }
}

pub fn manual_reset() {
    let now = now_secs();
    if let Ok(mut mon) = MONITOR.lock() {
        mon.reset(now);
    }
}

pub fn install() {
    // Do NOT call ssbu_pia_interface::install(): it assert_eq!s the manager API against 3
    // and panics (brk) when the installed libssbu_pia_manager.nro reports API 2.
    // API 2 and API 3 both export the station getters used below (names, interface, RTT, stability).
    let api = unsafe { ssbu_pia_manager_api_version() };
    if api == 2 || api == 3 {
        unsafe { ssbu_pia_manager_install() };
        PIA_METADATA_OK.store(true, Ordering::Relaxed);
        println!("[moonydetect] ssbu_pia_manager API {} accepted", api);
    } else {
        println!(
            "[moonydetect] ssbu_pia_manager API {} not supported; continuing without station names/ping",
            api
        );
    }
    skyline::install_hook!(recvfrom_hook);
}
