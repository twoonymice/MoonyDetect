//! Past Opponents & Live Match Telemetry persistence on the SD card (v1.3.0).
//!
//! Files:
//! - sd:/ultimate/moonydetect/past_opponents.json (atomic write via .tmp + rename)
//! - sd:/ultimate/moonydetect/live_state.json     (atomic write, throttled to ~1.5s while in match)
//! - sd:/ultimate/moonydetect/past_opponents.txt  (legacy v1.1/v1.2 text format kept in sync)

use std::fs;
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use moonydetect_core::{
    format_unix_iso8601, parse_past_opponents, parse_past_opponents_json,
    serialize_live_state_json, serialize_past_opponents, serialize_past_opponents_json,
    LiveOpponentJson, LiveStateJson, PastOpponent, PastOpponents, PastOpponentsJsonStore,
};

pub const PAST_OPPONENTS_PATH: &str = "sd:/ultimate/moonydetect/past_opponents.txt";
pub const PAST_OPPONENTS_JSON_PATH: &str = "sd:/ultimate/moonydetect/past_opponents.json";
pub const LIVE_STATE_JSON_PATH: &str = "sd:/ultimate/moonydetect/live_state.json";
const DATA_DIR: &str = "sd:/ultimate/moonydetect";
const MAX_READ_BYTES: u64 = 1024 * 1024;
const LIVE_WRITE_INTERVAL_SECS: f64 = 1.5;

struct Store {
    loaded: bool,
    list: PastOpponents,
    json_store: PastOpponentsJsonStore,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| {
    Mutex::new(Store {
        loaded: false,
        list: PastOpponents::new(),
        json_store: PastOpponentsJsonStore::new(),
    })
});

struct LiveWriterState {
    last_in_match: bool,
    last_write_sec: f64,
    initialized: bool,
}

static LIVE_STATE: LazyLock<Mutex<LiveWriterState>> = LazyLock::new(|| {
    Mutex::new(LiveWriterState {
        last_in_match: false,
        last_write_sec: -100.0,
        initialized: false,
    })
});

fn now_iso8601() -> String {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(dur) if dur.as_secs() > 1_500_000_000 => format_unix_iso8601(dur.as_secs()),
        _ => format!("uptime:{:.0}s", crate::time::now_secs()),
    }
}

/// Atomic write via .tmp + rename (with Horizon OS remove-before-rename retry).
fn atomic_write(path: &str, bytes: &[u8]) -> bool {
    let _ = fs::create_dir_all(DATA_DIR);
    let tmp = format!("{path}.tmp");
    if fs::write(&tmp, bytes).is_err() {
        return fs::write(path, bytes).is_ok();
    }
    if fs::rename(&tmp, path).is_ok() {
        return true;
    }
    let _ = fs::remove_file(path);
    if fs::rename(&tmp, path).is_ok() {
        return true;
    }
    let ok = fs::write(path, bytes).is_ok();
    let _ = fs::remove_file(&tmp);
    ok
}

fn load_from_sd() -> (PastOpponents, PastOpponentsJsonStore) {
    // Prefer past_opponents.json if present and valid.
    let json_len = fs::metadata(PAST_OPPONENTS_JSON_PATH).map(|m| m.len()).unwrap_or(0);
    if json_len > 0 && json_len <= MAX_READ_BYTES {
        if let Ok(bytes) = fs::read(PAST_OPPONENTS_JSON_PATH) {
            let text = String::from_utf8_lossy(&bytes);
            if let Some(json_store) = parse_past_opponents_json(&text) {
                let mut list = PastOpponents::new();
                for entry in json_store.to_hud_entries().into_iter().rev() {
                    list.push_newest(entry);
                }
                println!(
                    "[moonydetect] past opponents loaded from JSON: {}",
                    json_store.opponents.len()
                );
                return (list, json_store);
            }
        }
    }

    // Fallback: migrate from legacy past_opponents.txt if present.
    let meta_len = fs::metadata(PAST_OPPONENTS_PATH).map(|m| m.len()).unwrap_or(0);
    if meta_len == 0 {
        return (PastOpponents::new(), PastOpponentsJsonStore::new());
    }
    let bytes = match fs::read(PAST_OPPONENTS_PATH) {
        Ok(b) => b,
        Err(_) => return (PastOpponents::new(), PastOpponentsJsonStore::new()),
    };
    let cap = (MAX_READ_BYTES as usize).min(bytes.len());
    let text = String::from_utf8_lossy(&bytes[..cap]);
    let (list, skipped) = parse_past_opponents(&text);
    let ts = now_iso8601();
    let mut json_store = PastOpponentsJsonStore::new();
    for entry in list.entries().iter().rev() {
        json_store.record_opponent(entry, &ts);
    }
    println!(
        "[moonydetect] past opponents migrated from txt: {} (skipped {} bad lines)",
        list.len(),
        skipped
    );
    (list, json_store)
}

fn save_to_sd(list: &PastOpponents, json_store: &PastOpponentsJsonStore) {
    let json_text = serialize_past_opponents_json(json_store);
    if !atomic_write(PAST_OPPONENTS_JSON_PATH, json_text.as_bytes()) {
        println!("[moonydetect] could not write {PAST_OPPONENTS_JSON_PATH}");
    }
    let txt = serialize_past_opponents(list);
    let _ = fs::write(PAST_OPPONENTS_PATH, txt.as_bytes());
}

/// Add newly finalized opponents (in the order they finished) and persist once atomically.
pub fn record_finished(finished: Vec<PastOpponent>) {
    if finished.is_empty() {
        return;
    }
    let Ok(mut store) = STORE.lock() else { return };
    if !store.loaded {
        let (list, json_store) = load_from_sd();
        store.list = list;
        store.json_store = json_store;
        store.loaded = true;
    }
    let ts = now_iso8601();
    for entry in finished {
        println!(
            "[moonydetect] past opponent saved: {} (spikes {}, loss {:.1}%, {})",
            entry.tag, entry.spikes, entry.packet_loss_pct, entry.end_reason
        );
        store.json_store.record_opponent(&entry, &ts);
        store.list.push_newest(entry);
    }
    save_to_sd(&store.list, &store.json_store);
}

/// Snapshot of the history for rendering (newest first). Loads from SD on first call.
pub fn snapshot() -> Vec<PastOpponent> {
    let Ok(mut store) = STORE.lock() else { return Vec::new() };
    if !store.loaded {
        let (list, json_store) = load_from_sd();
        store.list = list;
        store.json_store = json_store;
        store.loaded = true;
    }
    store.list.entries().to_vec()
}

/// Throttled atomic writer for sd:/ultimate/moonydetect/live_state.json.
/// Writes immediately on match start/end transitions and at most every ~1.5s while in a match.
pub fn update_live_state(
    now: f64,
    session_id: u32,
    match_mode: &str,
    pia_connected: bool,
    overall_rtt_ms: Option<u64>,
    overall_stability: &str,
    opponents: Vec<LiveOpponentJson>,
) {
    let in_match = !opponents.is_empty();
    let should_write = {
        let Ok(mut st) = LIVE_STATE.lock() else { return };
        let transitioned = !st.initialized || st.last_in_match != in_match;
        let periodic = in_match && (now - st.last_write_sec) >= LIVE_WRITE_INTERVAL_SECS;
        if transitioned || periodic {
            st.initialized = true;
            st.last_in_match = in_match;
            st.last_write_sec = now;
            true
        } else {
            false
        }
    };
    if !should_write {
        return;
    }
    let current_opponent = opponents.first().cloned();
    let payload = LiveStateJson {
        updated_at: now_iso8601(),
        uptime_sec: now,
        in_match,
        session_id,
        match_mode: match_mode.to_string(),
        pia_connected,
        overall_rtt_ms,
        overall_stability: overall_stability.to_string(),
        current_opponent,
        opponents,
    };
    let json = serialize_live_state_json(&payload);
    let _ = atomic_write(LIVE_STATE_JSON_PATH, json.as_bytes());
}
