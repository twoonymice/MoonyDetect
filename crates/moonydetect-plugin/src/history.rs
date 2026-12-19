//! Past Opponents persistence on the SD card (v1.1.0).
//!
//! File: `sd:/ultimate/moonydetect/past_opponents.txt` (newest first, max 25).
//!
//! Safety / SD wear:
//! - Loaded once, lazily, on the first rendered frame. A missing file is normal; a
//!   corrupt file is parsed defensively (bad lines skipped) and never crashes Smash.
//! - Written ONLY when an opponent session finishes (peer left / session ended /
//!   lobby changed / manual reset) and produced at least one record. Never per frame.
//! - Written with one small direct write of the whole list (a few KB at most).

use std::fs;
use std::sync::{LazyLock, Mutex};

use moonydetect_core::{parse_past_opponents, serialize_past_opponents, PastOpponent, PastOpponents};

pub const PAST_OPPONENTS_PATH: &str = "sd:/ultimate/moonydetect/past_opponents.txt";
const DATA_DIR: &str = "sd:/ultimate/moonydetect";
/// Defensive read cap (bytes).
const MAX_READ_BYTES: u64 = 256 * 1024;

struct Store {
    loaded: bool,
    list: PastOpponents,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| {
    Mutex::new(Store {
        loaded: false,
        list: PastOpponents::new(),
    })
});

fn load_from_sd() -> PastOpponents {
    let meta_len = fs::metadata(PAST_OPPONENTS_PATH).map(|m| m.len()).unwrap_or(0);
    if meta_len == 0 {
        return PastOpponents::new();
    }
    let bytes = match fs::read(PAST_OPPONENTS_PATH) {
        Ok(b) => b,
        Err(_) => return PastOpponents::new(),
    };
    let cap = (MAX_READ_BYTES as usize).min(bytes.len());
    let text = String::from_utf8_lossy(&bytes[..cap]);
    let (list, skipped) = parse_past_opponents(&text);
    println!(
        "[moonydetect] past opponents loaded: {} (skipped {} bad lines)",
        list.len(),
        skipped
    );
    list
}

fn save_to_sd(list: &PastOpponents) -> bool {
    let _ = fs::create_dir_all(DATA_DIR);
    let text = serialize_past_opponents(list);
    // Single direct write (<= ~6 KB). Deliberately no temp-file + rename, so the plugin
    // does not need any nn::fs import beyond the ones v1.0.0 already used.
    fs::write(PAST_OPPONENTS_PATH, text.as_bytes()).is_ok()
}

/// Add newly finalized opponents (in the order they finished) and persist once.
pub fn record_finished(finished: Vec<PastOpponent>) {
    if finished.is_empty() {
        return;
    }
    let Ok(mut store) = STORE.lock() else { return };
    if !store.loaded {
        store.list = load_from_sd();
        store.loaded = true;
    }
    for entry in finished {
        println!(
            "[moonydetect] past opponent saved: {} (spikes {}, {})",
            entry.tag, entry.spikes, entry.end_reason
        );
        store.list.push_newest(entry);
    }
    if !save_to_sd(&store.list) {
        println!("[moonydetect] could not write {PAST_OPPONENTS_PATH}");
    }
}

/// Snapshot of the history for rendering (newest first). Loads from SD on first call.
pub fn snapshot() -> Vec<PastOpponent> {
    let Ok(mut store) = STORE.lock() else { return Vec::new() };
    if !store.loaded {
        store.list = load_from_sd();
        store.loaded = true;
    }
    store.list.entries().to_vec()
}
