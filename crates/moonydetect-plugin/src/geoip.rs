//! Offline GeoIP database loader (v1.2.0).
//!
//! Loads `sd:/ultimate/moonydetect/geoip.bin` once, lazily, on the first rendered frame.
//! Zero network calls. A missing file, a file over 16 MB, or a truncated/corrupt file
//! simply disables lookups (HUD shows `--`) and never crashes Smash.

use std::sync::{LazyLock, Mutex};

use moonydetect_core::{GeoIpDb, MAX_GEOIP_BYTES};

pub const GEOIP_PATH: &str = "sd:/ultimate/moonydetect/geoip.bin";
const CONFIG_INI_PATH: &str = "sd:/ultimate/moonydetect/config.ini";

static DB: LazyLock<Mutex<Option<Option<GeoIpDb>>>> = LazyLock::new(|| Mutex::new(None));

fn load() -> Option<GeoIpDb> {
    let len = std::fs::metadata(GEOIP_PATH).map(|m| m.len()).unwrap_or(0);
    if len == 0 {
        println!("[moonydetect] geoip.bin not found; region column shows --");
        return None;
    }
    if len > MAX_GEOIP_BYTES as u64 {
        println!("[moonydetect] geoip.bin too large ({len} bytes); ignoring");
        return None;
    }
    let bytes = std::fs::read(GEOIP_PATH).ok()?;
    match GeoIpDb::parse(&bytes) {
        Some(db) => {
            println!(
                "[moonydetect] geoip.bin loaded: {} ranges, {} regions",
                db.range_count(),
                db.region_count()
            );
            Some(db)
        }
        None => {
            println!("[moonydetect] geoip.bin invalid or corrupt; region column shows --");
            None
        }
    }
}

/// Run `f` with the loaded database (loading it on first use).
pub fn with_db<R>(f: impl FnOnce(Option<&GeoIpDb>) -> R) -> R {
    let Ok(mut guard) = DB.lock() else { return f(None) };
    if guard.is_none() {
        *guard = Some(load());
    }
    f(guard.as_ref().and_then(|o| o.as_ref()))
}

/// Optional `config.ini` (same key=value syntax as config.txt) for home location.
/// Returns (home_region, home_lat, home_lon) if the file exists.
pub fn read_config_ini_home() -> Option<(String, Option<f64>, Option<f64>)> {
    let text = std::fs::read_to_string(CONFIG_INI_PATH).ok()?;
    let cfg = moonydetect_core::Config::parse_kv(&text);
    Some((cfg.home_region, cfg.home_lat, cfg.home_lon))
}
