//! Persistent JSON logging for MoonyDetect v1.3.0:
//! - sd:/ultimate/moonydetect/past_opponents.json (schema_version: 1)
//! - sd:/ultimate/moonydetect/live_state.json (schema_version: 1)
//!
//! Pure Rust with zero external dependencies so both Switch (aarch64-skyline-switch)
//! and host unit tests compile cleanly and fast.

use crate::history::PastOpponent;

pub const SCHEMA_VERSION: u32 = 1;
pub const PLUGIN_VERSION: &str = "1.3.0";
pub const MAX_JSON_OPPONENTS: usize = 200;
pub const MAX_ENCOUNTERS_PER_OPPONENT: usize = 10;
pub const MAX_JSON_BYTES: usize = 1024 * 1024;

/// Format Unix epoch seconds as YYYY-MM-DDTHH:MM:SSZ (pure Rust, Howard Hinnant civil-from-days).
pub fn format_unix_iso8601(epoch_secs: u64) -> String {
    let days = (epoch_secs / 86400) as i64;
    let rem = epoch_secs % 86400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;

    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// Split an offline GeoIP region label (e.g. "NJ, US", "ON, CA", "DE", "LAN", "--")
/// into (region, country_code).
pub fn split_region_country(label: &str) -> (String, String) {
    let trimmed = label.trim();
    if trimmed.is_empty() || trimmed == "--" || trimmed == "LAN" {
        return (trimmed.to_string(), String::new());
    }
    let base = match trimmed.find(" (~") {
        Some(idx) => trimmed[..idx].trim(),
        None => trimmed,
    };
    if let Some((reg, cc)) = base.rsplit_once(',') {
        let cc = cc.trim();
        if cc.len() == 2 && cc.chars().all(|c| c.is_ascii_alphabetic()) {
            return (reg.trim().to_string(), cc.to_ascii_uppercase());
        }
    }
    if base.len() == 2 && base.chars().all(|c| c.is_ascii_alphabetic()) {
        return (base.to_ascii_uppercase(), base.to_ascii_uppercase());
    }
    (base.to_string(), String::new())
}

/// Compute packet loss percentage from received packets and lost sequence gaps.
pub fn compute_packet_loss_pct(packets: u64, lost: u64) -> f64 {
    let total = packets.saturating_add(lost);
    if total == 0 {
        0.0
    } else {
        ((lost as f64) * 100.0 / (total as f64)).clamp(0.0, 100.0)
    }
}

/// Compute a clean connection quality label from network telemetry.
pub fn compute_connection_quality(
    stability: &str,
    high_dq: bool,
    loss_pct: f64,
    ping_avg: Option<f64>,
    jitter_ms: Option<f64>,
    spikes: u32,
) -> String {
    if high_dq || stability.eq_ignore_ascii_case("Unstable") || loss_pct >= 5.0 || spikes >= 10 {
        return "Unstable".to_string();
    }
    let ping = ping_avg.unwrap_or(0.0);
    let jitter = jitter_ms.unwrap_or(0.0);
    if stability.eq_ignore_ascii_case("Inconsistent")
        || loss_pct >= 2.0
        || ping >= 120.0
        || jitter >= 25.0
        || spikes >= 5
    {
        return "Poor".to_string();
    }
    if loss_pct >= 0.5 || ping >= 80.0 || jitter >= 12.0 || spikes >= 2 {
        return "Fair".to_string();
    }
    if ping > 0.0 && ping <= 45.0 && jitter <= 5.0 && loss_pct < 0.1 && spikes == 0 {
        return "Excellent".to_string();
    }
    "Good".to_string()
}

/// Stable unique key for grouping repeat encounters with the same opponent.
pub fn opponent_id(tag: &str, peer: &str) -> String {
    let t = tag.trim().to_ascii_lowercase();
    let p = peer.trim().to_ascii_lowercase();
    if t.is_empty()
        || t.starts_with("p1 ")
        || t.starts_with("p2 ")
        || t.starts_with("p3 ")
        || t.starts_with("p4 ")
    {
        format!("peer:{p}")
    } else {
        format!("tag:{t}|{p}")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EncounterEntry {
    pub timestamp: String,
    pub session: u32,
    pub duration_s: f64,
    pub net: String,
    pub stability: String,
    pub connection_quality: String,
    pub last_ping_ms: Option<u64>,
    pub avg_ping_ms: Option<f64>,
    pub min_ping_ms: Option<u64>,
    pub max_ping_ms: Option<u64>,
    pub jitter_ms: Option<f64>,
    pub packet_loss_pct: f64,
    pub lost_packets: u64,
    pub dup_packets: u64,
    pub packets: u64,
    pub spikes: u32,
    pub late: u32,
    pub ooo: u32,
    pub high_dq: bool,
    pub region: String,
    pub match_mode: String,
    pub end_reason: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JsonOpponentRecord {
    pub id: String,
    pub tag: String,
    pub peer: String,
    pub ip: String,
    pub region: String,
    pub city: String,
    pub country: String,
    pub country_code: String,
    pub isp: String,
    pub net: String,
    pub stability: String,
    pub connection_quality: String,
    pub last_ping_ms: Option<u64>,
    pub avg_ping_ms: Option<f64>,
    pub min_ping_ms: Option<u64>,
    pub max_ping_ms: Option<u64>,
    pub jitter_ms: Option<f64>,
    pub packet_loss_pct: f64,
    pub lost_packets: u64,
    pub dup_packets: u64,
    pub packets: u64,
    pub spikes: u32,
    pub late: u32,
    pub ooo: u32,
    pub win_spikes: u32,
    pub win_late: u32,
    pub win_ooo: u32,
    pub high_dq: bool,
    pub avg5_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    pub last_size: usize,
    pub duration_s: f64,
    pub match_mode: String,
    pub end_reason: String,
    pub source: String,
    pub encounter_count: u32,
    pub first_seen: String,
    pub last_seen: String,
    pub encounters: Vec<EncounterEntry>,
}

#[derive(Debug, Clone, Default)]
pub struct PastOpponentsJsonStore {
    pub updated_at: String,
    pub opponents: Vec<JsonOpponentRecord>,
}

impl PastOpponentsJsonStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_opponent(&mut self, opp: &PastOpponent, timestamp_iso: &str) {
        self.updated_at = timestamp_iso.to_string();
        let id = opponent_id(&opp.tag, &opp.peer);
        let (_, cc) = split_region_country(&opp.region);
        let enc = EncounterEntry {
            timestamp: timestamp_iso.to_string(),
            session: opp.session,
            duration_s: opp.duration_s,
            net: opp.net.clone(),
            stability: opp.stability.clone(),
            connection_quality: opp.connection_quality.clone(),
            last_ping_ms: opp.ping_ms,
            avg_ping_ms: opp.ping_avg_ms,
            min_ping_ms: opp.ping_min_ms,
            max_ping_ms: opp.ping_max_ms,
            jitter_ms: opp.jitter_ms,
            packet_loss_pct: opp.packet_loss_pct,
            lost_packets: opp.lost_packets,
            dup_packets: opp.dup_packets,
            packets: opp.packets,
            spikes: opp.spikes,
            late: opp.late,
            ooo: opp.ooo,
            high_dq: opp.high,
            region: opp.region.clone(),
            match_mode: opp.match_mode.clone(),
            end_reason: opp.end_reason.clone(),
        };

        if let Some(pos) = self.opponents.iter().position(|r| r.id == id) {
            let mut rec = self.opponents.remove(pos);
            let prev_n = rec.encounter_count.max(1) as f64;
            rec.encounter_count = rec.encounter_count.saturating_add(1);
            rec.tag = opp.tag.clone();
            rec.peer = opp.peer.clone();
            rec.ip = opp.peer.clone();
            if !opp.region.is_empty() && opp.region != "--" {
                rec.region = opp.region.clone();
                if !cc.is_empty() {
                    rec.country_code = cc;
                }
            }
            rec.net = opp.net.clone();
            rec.stability = opp.stability.clone();
            rec.connection_quality = opp.connection_quality.clone();
            rec.last_ping_ms = opp.ping_ms.or(rec.last_ping_ms);
            rec.min_ping_ms = match (rec.min_ping_ms, opp.ping_min_ms) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            rec.max_ping_ms = match (rec.max_ping_ms, opp.ping_max_ms) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            };
            rec.avg_ping_ms = match (rec.avg_ping_ms, opp.ping_avg_ms) {
                (Some(a), Some(b)) => Some((a * prev_n + b) / (prev_n + 1.0)),
                (a, b) => b.or(a),
            };
            rec.jitter_ms = match (rec.jitter_ms, opp.jitter_ms) {
                (Some(a), Some(b)) => Some((a * prev_n + b) / (prev_n + 1.0)),
                (a, b) => b.or(a),
            };
            rec.packets = rec.packets.saturating_add(opp.packets);
            rec.lost_packets = rec.lost_packets.saturating_add(opp.lost_packets);
            rec.dup_packets = rec.dup_packets.saturating_add(opp.dup_packets);
            rec.packet_loss_pct = compute_packet_loss_pct(rec.packets, rec.lost_packets);
            rec.spikes = rec.spikes.saturating_add(opp.spikes);
            rec.late = rec.late.saturating_add(opp.late);
            rec.ooo = rec.ooo.saturating_add(opp.ooo);
            rec.win_spikes = opp.win_spikes;
            rec.win_late = opp.win_late;
            rec.win_ooo = opp.win_ooo;
            rec.high_dq = rec.high_dq || opp.high;
            rec.avg5_ms = opp.avg5_ms.or(rec.avg5_ms);
            rec.avg_ms = opp.avg_ms.or(rec.avg_ms);
            rec.last_size = opp.size;
            rec.duration_s += opp.duration_s;
            rec.match_mode = opp.match_mode.clone();
            rec.end_reason = opp.end_reason.clone();
            rec.last_seen = timestamp_iso.to_string();
            rec.encounters.insert(0, enc);
            rec.encounters.truncate(MAX_ENCOUNTERS_PER_OPPONENT);
            self.opponents.insert(0, rec);
        } else {
            let rec = JsonOpponentRecord {
                id,
                tag: opp.tag.clone(),
                peer: opp.peer.clone(),
                ip: opp.peer.clone(),
                region: opp.region.clone(),
                city: String::new(),
                country: String::new(),
                country_code: cc,
                isp: String::new(),
                net: opp.net.clone(),
                stability: opp.stability.clone(),
                connection_quality: opp.connection_quality.clone(),
                last_ping_ms: opp.ping_ms,
                avg_ping_ms: opp.ping_avg_ms,
                min_ping_ms: opp.ping_min_ms,
                max_ping_ms: opp.ping_max_ms,
                jitter_ms: opp.jitter_ms,
                packet_loss_pct: opp.packet_loss_pct,
                lost_packets: opp.lost_packets,
                dup_packets: opp.dup_packets,
                packets: opp.packets,
                spikes: opp.spikes,
                late: opp.late,
                ooo: opp.ooo,
                win_spikes: opp.win_spikes,
                win_late: opp.win_late,
                win_ooo: opp.win_ooo,
                high_dq: opp.high,
                avg5_ms: opp.avg5_ms,
                avg_ms: opp.avg_ms,
                last_size: opp.size,
                duration_s: opp.duration_s,
                match_mode: opp.match_mode.clone(),
                end_reason: opp.end_reason.clone(),
                source: "Modded".to_string(),
                encounter_count: 1,
                first_seen: timestamp_iso.to_string(),
                last_seen: timestamp_iso.to_string(),
                encounters: vec![enc],
            };
            self.opponents.insert(0, rec);
        }
        self.opponents.truncate(MAX_JSON_OPPONENTS);
    }

    pub fn to_hud_entries(&self) -> Vec<PastOpponent> {
        self.opponents
            .iter()
            .map(|r| {
                let latest = r.encounters.first();
                PastOpponent {
                    tag: r.tag.clone(),
                    session: latest.map(|e| e.session).unwrap_or(0),
                    net: r.net.clone(),
                    stability: r.stability.clone(),
                    spikes: latest.map(|e| e.spikes).unwrap_or(r.spikes),
                    late: latest.map(|e| e.late).unwrap_or(r.late),
                    ooo: latest.map(|e| e.ooo).unwrap_or(r.ooo),
                    packets: latest.map(|e| e.packets).unwrap_or(r.packets),
                    ping_ms: r.last_ping_ms,
                    ping_min_ms: latest.and_then(|e| e.min_ping_ms).or(r.min_ping_ms),
                    ping_max_ms: latest.and_then(|e| e.max_ping_ms).or(r.max_ping_ms),
                    ping_avg_ms: latest.and_then(|e| e.avg_ping_ms).or(r.avg_ping_ms),
                    size: r.last_size,
                    avg5_ms: r.avg5_ms,
                    avg_ms: r.avg_ms,
                    win_spikes: r.win_spikes,
                    win_late: r.win_late,
                    win_ooo: r.win_ooo,
                    high: latest.map(|e| e.high_dq).unwrap_or(r.high_dq),
                    duration_s: latest.map(|e| e.duration_s).unwrap_or(r.duration_s),
                    peer: r.peer.clone(),
                    end_reason: r.end_reason.clone(),
                    region: r.region.clone(),
                    lost_packets: latest.map(|e| e.lost_packets).unwrap_or(r.lost_packets),
                    dup_packets: latest.map(|e| e.dup_packets).unwrap_or(r.dup_packets),
                    packet_loss_pct: latest.map(|e| e.packet_loss_pct).unwrap_or(r.packet_loss_pct),
                    jitter_ms: latest.and_then(|e| e.jitter_ms).or(r.jitter_ms),
                    connection_quality: r.connection_quality.clone(),
                    match_mode: r.match_mode.clone(),
                }
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveOpponentJson {
    pub tag: String,
    pub peer: String,
    pub ip: String,
    pub region: String,
    pub city: String,
    pub country: String,
    pub country_code: String,
    pub isp: String,
    pub net: String,
    pub stability: String,
    pub connection_quality: String,
    pub ping_ms: Option<u64>,
    pub avg_ping_ms: Option<f64>,
    pub min_ping_ms: Option<u64>,
    pub max_ping_ms: Option<u64>,
    pub jitter_ms: Option<f64>,
    pub packet_loss_pct: f64,
    pub lost_packets: u64,
    pub dup_packets: u64,
    pub packets: u64,
    pub spikes: u32,
    pub late: u32,
    pub ooo: u32,
    pub win_spikes: u32,
    pub win_late: u32,
    pub win_ooo: u32,
    pub high_dq: bool,
    pub avg5_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    pub duration_s: f64,
    pub quiet_sec: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveStateJson {
    pub updated_at: String,
    pub uptime_sec: f64,
    pub in_match: bool,
    pub session_id: u32,
    pub match_mode: String,
    pub pia_connected: bool,
    pub overall_rtt_ms: Option<u64>,
    pub overall_stability: String,
    pub current_opponent: Option<LiveOpponentJson>,
    pub opponents: Vec<LiveOpponentJson>,
}

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn push_opt_u64(out: &mut String, v: Option<u64>) {
    match v {
        Some(n) => out.push_str(&n.to_string()),
        None => out.push_str("null"),
    }
}

fn push_opt_f64(out: &mut String, v: Option<f64>) {
    match v {
        Some(n) if n.is_finite() => out.push_str(&format!("{n:.2}")),
        _ => out.push_str("null"),
    }
}

fn push_f64(out: &mut String, v: f64) {
    if v.is_finite() {
        out.push_str(&format!("{v:.2}"));
    } else {
        out.push_str("0.00");
    }
}

fn push_encounter_json(out: &mut String, e: &EncounterEntry) {
    out.push_str("        {\"timestamp\":");
    push_json_str(out, &e.timestamp);
    out.push_str(&format!(",\"session\":{},\"duration_s\":", e.session));
    push_f64(out, e.duration_s);
    out.push_str(",\"net\":");
    push_json_str(out, &e.net);
    out.push_str(",\"stability\":");
    push_json_str(out, &e.stability);
    out.push_str(",\"connection_quality\":");
    push_json_str(out, &e.connection_quality);
    out.push_str(",\"last_ping_ms\":");
    push_opt_u64(out, e.last_ping_ms);
    out.push_str(",\"avg_ping_ms\":");
    push_opt_f64(out, e.avg_ping_ms);
    out.push_str(",\"min_ping_ms\":");
    push_opt_u64(out, e.min_ping_ms);
    out.push_str(",\"max_ping_ms\":");
    push_opt_u64(out, e.max_ping_ms);
    out.push_str(",\"jitter_ms\":");
    push_opt_f64(out, e.jitter_ms);
    out.push_str(",\"packet_loss_pct\":");
    push_f64(out, e.packet_loss_pct);
    out.push_str(&format!(
        ",\"lost_packets\":{},\"dup_packets\":{},\"packets\":{},\"spikes\":{},\"late\":{},\"ooo\":{},\"high_dq\":{}",
        e.lost_packets, e.dup_packets, e.packets, e.spikes, e.late, e.ooo, e.high_dq
    ));
    out.push_str(",\"region\":");
    push_json_str(out, &e.region);
    out.push_str(",\"match_mode\":");
    push_json_str(out, &e.match_mode);
    out.push_str(",\"end_reason\":");
    push_json_str(out, &e.end_reason);
    out.push('}');
}

pub fn serialize_past_opponents_json(store: &PastOpponentsJsonStore) -> String {
    let mut out = String::with_capacity(512 + store.opponents.len() * 512);
    out.push_str("{\n");
    out.push_str(&format!("  \"schema_version\": {SCHEMA_VERSION},\n"));
    out.push_str("  \"plugin_version\": ");
    push_json_str(&mut out, PLUGIN_VERSION);
    out.push_str(",\n  \"updated_at\": ");
    push_json_str(&mut out, &store.updated_at);
    out.push_str(",\n  \"opponents\": [\n");
    for (i, r) in store.opponents.iter().enumerate() {
        out.push_str("    {\n      \"id\": ");
        push_json_str(&mut out, &r.id);
        out.push_str(",\n      \"tag\": ");
        push_json_str(&mut out, &r.tag);
        out.push_str(",\n      \"peer\": ");
        push_json_str(&mut out, &r.peer);
        out.push_str(",\n      \"ip\": ");
        push_json_str(&mut out, &r.ip);
        out.push_str(",\n      \"region\": ");
        push_json_str(&mut out, &r.region);
        out.push_str(",\n      \"city\": ");
        push_json_str(&mut out, &r.city);
        out.push_str(",\n      \"country\": ");
        push_json_str(&mut out, &r.country);
        out.push_str(",\n      \"country_code\": ");
        push_json_str(&mut out, &r.country_code);
        out.push_str(",\n      \"isp\": ");
        push_json_str(&mut out, &r.isp);
        out.push_str(",\n      \"net\": ");
        push_json_str(&mut out, &r.net);
        out.push_str(",\n      \"stability\": ");
        push_json_str(&mut out, &r.stability);
        out.push_str(",\n      \"connection_quality\": ");
        push_json_str(&mut out, &r.connection_quality);
        out.push_str(",\n      \"last_ping_ms\": ");
        push_opt_u64(&mut out, r.last_ping_ms);
        out.push_str(",\n      \"avg_ping_ms\": ");
        push_opt_f64(&mut out, r.avg_ping_ms);
        out.push_str(",\n      \"min_ping_ms\": ");
        push_opt_u64(&mut out, r.min_ping_ms);
        out.push_str(",\n      \"max_ping_ms\": ");
        push_opt_u64(&mut out, r.max_ping_ms);
        out.push_str(",\n      \"jitter_ms\": ");
        push_opt_f64(&mut out, r.jitter_ms);
        out.push_str(",\n      \"packet_loss_pct\": ");
        push_f64(&mut out, r.packet_loss_pct);
        out.push_str(&format!(
            ",\n      \"lost_packets\": {},\n      \"dup_packets\": {},\n      \"packets\": {},\n      \"spikes\": {},\n      \"late\": {},\n      \"ooo\": {},\n      \"win_spikes\": {},\n      \"win_late\": {},\n      \"win_ooo\": {},\n      \"high_dq\": {}",
            r.lost_packets, r.dup_packets, r.packets, r.spikes, r.late, r.ooo, r.win_spikes, r.win_late, r.win_ooo, r.high_dq
        ));
        out.push_str(",\n      \"avg5_ms\": ");
        push_opt_f64(&mut out, r.avg5_ms);
        out.push_str(",\n      \"avg_ms\": ");
        push_opt_f64(&mut out, r.avg_ms);
        out.push_str(&format!(",\n      \"last_size\": {},\n      \"duration_s\": ", r.last_size));
        push_f64(&mut out, r.duration_s);
        out.push_str(",\n      \"match_mode\": ");
        push_json_str(&mut out, &r.match_mode);
        out.push_str(",\n      \"end_reason\": ");
        push_json_str(&mut out, &r.end_reason);
        out.push_str(",\n      \"source\": ");
        push_json_str(&mut out, &r.source);
        out.push_str(&format!(",\n      \"encounter_count\": {},\n      \"first_seen\": ", r.encounter_count));
        push_json_str(&mut out, &r.first_seen);
        out.push_str(",\n      \"last_seen\": ");
        push_json_str(&mut out, &r.last_seen);
        out.push_str(",\n      \"encounters\": [\n");
        for (j, enc) in r.encounters.iter().enumerate() {
            push_encounter_json(&mut out, enc);
            if j + 1 < r.encounters.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("      ]\n    }");
        if i + 1 < store.opponents.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ]\n}\n");
    out
}

fn push_live_opponent_json(out: &mut String, o: &LiveOpponentJson) {
    out.push_str("{\"tag\":");
    push_json_str(out, &o.tag);
    out.push_str(",\"peer\":");
    push_json_str(out, &o.peer);
    out.push_str(",\"ip\":");
    push_json_str(out, &o.ip);
    out.push_str(",\"region\":");
    push_json_str(out, &o.region);
    out.push_str(",\"city\":");
    push_json_str(out, &o.city);
    out.push_str(",\"country\":");
    push_json_str(out, &o.country);
    out.push_str(",\"country_code\":");
    push_json_str(out, &o.country_code);
    out.push_str(",\"isp\":");
    push_json_str(out, &o.isp);
    out.push_str(",\"net\":");
    push_json_str(out, &o.net);
    out.push_str(",\"stability\":");
    push_json_str(out, &o.stability);
    out.push_str(",\"connection_quality\":");
    push_json_str(out, &o.connection_quality);
    out.push_str(",\"ping_ms\":");
    push_opt_u64(out, o.ping_ms);
    out.push_str(",\"avg_ping_ms\":");
    push_opt_f64(out, o.avg_ping_ms);
    out.push_str(",\"min_ping_ms\":");
    push_opt_u64(out, o.min_ping_ms);
    out.push_str(",\"max_ping_ms\":");
    push_opt_u64(out, o.max_ping_ms);
    out.push_str(",\"jitter_ms\":");
    push_opt_f64(out, o.jitter_ms);
    out.push_str(",\"packet_loss_pct\":");
    push_f64(out, o.packet_loss_pct);
    out.push_str(&format!(
        ",\"lost_packets\":{},\"dup_packets\":{},\"packets\":{},\"spikes\":{},\"late\":{},\"ooo\":{},\"win_spikes\":{},\"win_late\":{},\"win_ooo\":{},\"high_dq\":{}",
        o.lost_packets, o.dup_packets, o.packets, o.spikes, o.late, o.ooo, o.win_spikes, o.win_late, o.win_ooo, o.high_dq
    ));
    out.push_str(",\"avg5_ms\":");
    push_opt_f64(out, o.avg5_ms);
    out.push_str(",\"avg_ms\":");
    push_opt_f64(out, o.avg_ms);
    out.push_str(",\"duration_s\":");
    push_f64(out, o.duration_s);
    out.push_str(",\"quiet_sec\":");
    push_f64(out, o.quiet_sec);
    out.push('}');
}

pub fn serialize_live_state_json(state: &LiveStateJson) -> String {
    let mut out = String::with_capacity(512);
    out.push_str("{\n");
    out.push_str(&format!("  \"schema_version\": {SCHEMA_VERSION},\n"));
    out.push_str("  \"plugin_version\": ");
    push_json_str(&mut out, PLUGIN_VERSION);
    out.push_str(",\n  \"updated_at\": ");
    push_json_str(&mut out, &state.updated_at);
    out.push_str(",\n  \"uptime_sec\": ");
    push_f64(&mut out, state.uptime_sec);
    out.push_str(&format!(
        ",\n  \"in_match\": {},\n  \"session_id\": {},\n  \"match_mode\": ",
        state.in_match, state.session_id
    ));
    push_json_str(&mut out, &state.match_mode);
    out.push_str(&format!(",\n  \"pia_connected\": {},\n  \"overall_rtt_ms\": ", state.pia_connected));
    push_opt_u64(&mut out, state.overall_rtt_ms);
    out.push_str(",\n  \"overall_stability\": ");
    push_json_str(&mut out, &state.overall_stability);
    out.push_str(",\n  \"current_opponent\": ");
    match &state.current_opponent {
        Some(opp) => push_live_opponent_json(&mut out, opp),
        None => out.push_str("null"),
    }
    out.push_str(",\n  \"opponents\": [\n");
    for (i, opp) in state.opponents.iter().enumerate() {
        out.push_str("    ");
        push_live_opponent_json(&mut out, opp);
        if i + 1 < state.opponents.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ]\n}\n");
    out
}

#[derive(Debug, Clone)]
enum JVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JVal>),
    Obj(Vec<(String, JVal)>),
}

impl JVal {
    fn as_obj(&self) -> Option<&[(String, JVal)]> {
        match self {
            JVal::Obj(v) => Some(v),
            _ => None,
        }
    }
    fn get(&self, key: &str) -> Option<&JVal> {
        self.as_obj()?.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            JVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    fn as_f64(&self) -> Option<f64> {
        match self {
            JVal::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }
    fn as_u64(&self) -> Option<u64> {
        let n = self.as_f64()?;
        if n >= 0.0 {
            Some(n.round() as u64)
        } else {
            None
        }
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            JVal::Bool(b) => Some(*b),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&[JVal]> {
        match self {
            JVal::Arr(v) => Some(v),
            _ => None,
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self { bytes: s.as_bytes(), pos: 0, depth: 0 }
    }
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\n' | b'\r' | b'\t') {
            self.pos += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }
    fn parse_val(&mut self) -> Option<JVal> {
        if self.depth > 32 {
            return None;
        }
        self.depth += 1;
        let res = match self.peek()? {
            b'{' => self.parse_obj(),
            b'[' => self.parse_arr(),
            b'"' => self.parse_str().map(JVal::Str),
            b't' => self.expect(b"true").map(|_| JVal::Bool(true)),
            b'f' => self.expect(b"false").map(|_| JVal::Bool(false)),
            b'n' => self.expect(b"null").map(|_| JVal::Null),
            b'-' | b'0'..=b'9' => self.parse_num().map(JVal::Num),
            _ => None,
        };
        self.depth -= 1;
        res
    }
    fn expect(&mut self, lit: &[u8]) -> Option<()> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Some(())
        } else {
            None
        }
    }
    fn parse_str(&mut self) -> Option<String> {
        if *self.bytes.get(self.pos)? != b'"' {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Some(out);
            }
            if b == b'\\' {
                let esc = *self.bytes.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000c}'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.bytes.get(self.pos..self.pos + 4)?).ok()?;
                        self.pos += 4;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        if let Some(c) = char::from_u32(code) {
                            out.push(c);
                        }
                    }
                    _ => return None,
                }
            } else if b < 0x80 {
                out.push(b as char);
            } else {
                let start = self.pos - 1;
                let rest = std::str::from_utf8(&self.bytes[start..]).ok()?;
                let ch = rest.chars().next()?;
                out.push(ch);
                self.pos = start + ch.len_utf8();
            }
        }
        None
    }
    fn parse_num(&mut self) -> Option<f64> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
        {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        s.parse::<f64>().ok()
    }
    fn parse_arr(&mut self) -> Option<JVal> {
        self.pos += 1;
        let mut out = Vec::new();
        if self.peek()? == b']' {
            self.pos += 1;
            return Some(JVal::Arr(out));
        }
        loop {
            out.push(self.parse_val()?);
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(JVal::Arr(out));
                }
                _ => return None,
            }
        }
    }
    fn parse_obj(&mut self) -> Option<JVal> {
        self.pos += 1;
        let mut out = Vec::new();
        if self.peek()? == b'}' {
            self.pos += 1;
            return Some(JVal::Obj(out));
        }
        loop {
            if self.peek()? != b'"' {
                return None;
            }
            let k = self.parse_str()?;
            if self.peek()? != b':' {
                return None;
            }
            self.pos += 1;
            let v = self.parse_val()?;
            out.push((k, v));
            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Some(JVal::Obj(out));
                }
                _ => return None,
            }
        }
    }
}

fn j_str(v: &JVal, key: &str, def: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or(def).to_string()
}

pub fn parse_past_opponents_json(text: &str) -> Option<PastOpponentsJsonStore> {
    if text.is_empty() || text.len() > MAX_JSON_BYTES {
        return None;
    }
    let root = Parser::new(text).parse_val()?;
    let updated_at = j_str(&root, "updated_at", "");
    let arr = root.get("opponents")?.as_arr()?;
    let mut opponents = Vec::new();
    for item in arr.iter().take(MAX_JSON_OPPONENTS) {
        let tag = j_str(item, "tag", "");
        let peer = j_str(item, "peer", "");
        if tag.is_empty() && peer.is_empty() {
            continue;
        }
        let id = {
            let raw = j_str(item, "id", "");
            if raw.is_empty() { opponent_id(&tag, &peer) } else { raw }
        };
        let mut encounters = Vec::new();
        if let Some(earr) = item.get("encounters").and_then(|x| x.as_arr()) {
            for e in earr.iter().take(MAX_ENCOUNTERS_PER_OPPONENT) {
                encounters.push(EncounterEntry {
                    timestamp: j_str(e, "timestamp", ""),
                    session: e.get("session").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                    duration_s: e.get("duration_s").and_then(|x| x.as_f64()).unwrap_or(0.0).max(0.0),
                    net: j_str(e, "net", "---"),
                    stability: j_str(e, "stability", "---"),
                    connection_quality: j_str(e, "connection_quality", "Good"),
                    last_ping_ms: e.get("last_ping_ms").and_then(|x| x.as_u64()),
                    avg_ping_ms: e.get("avg_ping_ms").and_then(|x| x.as_f64()),
                    min_ping_ms: e.get("min_ping_ms").and_then(|x| x.as_u64()),
                    max_ping_ms: e.get("max_ping_ms").and_then(|x| x.as_u64()),
                    jitter_ms: e.get("jitter_ms").and_then(|x| x.as_f64()),
                    packet_loss_pct: e.get("packet_loss_pct").and_then(|x| x.as_f64()).unwrap_or(0.0),
                    lost_packets: e.get("lost_packets").and_then(|x| x.as_u64()).unwrap_or(0),
                    dup_packets: e.get("dup_packets").and_then(|x| x.as_u64()).unwrap_or(0),
                    packets: e.get("packets").and_then(|x| x.as_u64()).unwrap_or(0),
                    spikes: e.get("spikes").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                    late: e.get("late").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                    ooo: e.get("ooo").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                    high_dq: e.get("high_dq").and_then(|x| x.as_bool()).unwrap_or(false),
                    region: j_str(e, "region", "--"),
                    match_mode: j_str(e, "match_mode", "Casual"),
                    end_reason: j_str(e, "end_reason", "peer left"),
                });
            }
        }
        let packets = item.get("packets").and_then(|x| x.as_u64()).unwrap_or(0);
        let lost_packets = item.get("lost_packets").and_then(|x| x.as_u64()).unwrap_or(0);
        let packet_loss_pct = item
            .get("packet_loss_pct")
            .and_then(|x| x.as_f64())
            .unwrap_or_else(|| compute_packet_loss_pct(packets, lost_packets));
        opponents.push(JsonOpponentRecord {
            id,
            tag,
            peer: peer.clone(),
            ip: j_str(item, "ip", &peer),
            region: j_str(item, "region", "--"),
            city: j_str(item, "city", ""),
            country: j_str(item, "country", ""),
            country_code: j_str(item, "country_code", ""),
            isp: j_str(item, "isp", ""),
            net: j_str(item, "net", "---"),
            stability: j_str(item, "stability", "---"),
            connection_quality: j_str(item, "connection_quality", "Good"),
            last_ping_ms: item.get("last_ping_ms").and_then(|x| x.as_u64()),
            avg_ping_ms: item.get("avg_ping_ms").and_then(|x| x.as_f64()),
            min_ping_ms: item.get("min_ping_ms").and_then(|x| x.as_u64()),
            max_ping_ms: item.get("max_ping_ms").and_then(|x| x.as_u64()),
            jitter_ms: item.get("jitter_ms").and_then(|x| x.as_f64()),
            packet_loss_pct,
            lost_packets,
            dup_packets: item.get("dup_packets").and_then(|x| x.as_u64()).unwrap_or(0),
            packets,
            spikes: item.get("spikes").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            late: item.get("late").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            ooo: item.get("ooo").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            win_spikes: item.get("win_spikes").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            win_late: item.get("win_late").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            win_ooo: item.get("win_ooo").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            high_dq: item.get("high_dq").and_then(|x| x.as_bool()).unwrap_or(false),
            avg5_ms: item.get("avg5_ms").and_then(|x| x.as_f64()),
            avg_ms: item.get("avg_ms").and_then(|x| x.as_f64()),
            last_size: item.get("last_size").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
            duration_s: item.get("duration_s").and_then(|x| x.as_f64()).unwrap_or(0.0).max(0.0),
            match_mode: j_str(item, "match_mode", "Casual"),
            end_reason: j_str(item, "end_reason", "peer left"),
            source: j_str(item, "source", "Modded"),
            encounter_count: item.get("encounter_count").and_then(|x| x.as_u64()).unwrap_or(1).max(1) as u32,
            first_seen: j_str(item, "first_seen", &updated_at),
            last_seen: j_str(item, "last_seen", &updated_at),
            encounters,
        });
    }
    Some(PastOpponentsJsonStore { updated_at, opponents })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_opp(tag: &str, ping: u64, lost: u64, packets: u64, jitter: f64) -> PastOpponent {
        PastOpponent {
            tag: tag.into(),
            session: 4,
            net: "Wired".into(),
            stability: "Stable".into(),
            spikes: 1,
            late: 2,
            ooo: 1,
            packets,
            ping_ms: Some(ping),
            ping_min_ms: Some(ping.saturating_sub(4)),
            ping_max_ms: Some(ping + 12),
            ping_avg_ms: Some(ping as f64 + 1.5),
            size: 120,
            avg5_ms: Some(16.7),
            avg_ms: Some(16.6),
            win_spikes: 1,
            win_late: 0,
            win_ooo: 0,
            high: false,
            duration_s: 120.0,
            peer: "203.0.x.x".into(),
            end_reason: "peer left".into(),
            region: "NJ, US".into(),
            lost_packets: lost,
            dup_packets: 2,
            packet_loss_pct: compute_packet_loss_pct(packets, lost),
            jitter_ms: Some(jitter),
            connection_quality: compute_connection_quality(
                "Stable",
                false,
                compute_packet_loss_pct(packets, lost),
                Some(ping as f64),
                Some(jitter),
                1,
            ),
            match_mode: "Tournament".into(),
        }
    }

    #[test]
    fn iso8601_formats_known_dates() {
        assert_eq!(format_unix_iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_iso8601(1797825600), "2026-12-21T04:00:00Z");
    }

    #[test]
    fn json_roundtrip_and_repeat_opponent_merge() {
        let mut store = PastOpponentsJsonStore::new();
        store.record_opponent(&sample_opp("Moony \"Test\" Fan", 32, 5, 995, 2.5), "2026-12-21T04:00:00Z");
        store.record_opponent(&sample_opp("Moony \"Test\" Fan", 48, 15, 985, 6.5), "2026-12-21T04:10:00Z");
        assert_eq!(store.opponents.len(), 1);
        let r = &store.opponents[0];
        assert_eq!(r.encounter_count, 2);
        assert_eq!(r.encounters.len(), 2);
        assert_eq!(r.first_seen, "2026-12-21T04:00:00Z");
        assert_eq!(r.last_seen, "2026-12-21T04:10:00Z");
        assert_eq!(r.lost_packets, 20);
        assert_eq!(r.packets, 1980);
        assert!((r.packet_loss_pct - 1.0).abs() < 0.01);
        assert_eq!(r.country_code, "US");

        let json = serialize_past_opponents_json(&store);
        assert!(json.contains("\"schema_version\": 1"));
        assert!(json.contains("\"plugin_version\": \"1.3.0\""));
        assert!(json.contains("\"packet_loss_pct\": 1.00"));

        let back = parse_past_opponents_json(&json).expect("valid json");
        assert_eq!(back.opponents.len(), 1);
        assert_eq!(back.opponents[0].tag, "Moony \"Test\" Fan");
        assert_eq!(back.opponents[0].encounter_count, 2);
        assert_eq!(back.opponents[0].encounters.len(), 2);
        assert_eq!(back.opponents[0].lost_packets, 20);
    }

    #[test]
    fn corrupt_json_returns_none_without_panic() {
        for bad in ["", "{", "{\"opponents\":", "[]", "null", "{\"opponents\": [{\"tag\": \"x\""] {
            assert!(parse_past_opponents_json(bad).is_none());
        }
    }

    #[test]
    fn live_state_serializes_active_and_idle() {
        let idle = LiveStateJson {
            updated_at: "2026-12-21T04:15:00Z".into(),
            uptime_sec: 42.5,
            in_match: false,
            session_id: 2,
            match_mode: "Casual".into(),
            pia_connected: false,
            overall_rtt_ms: None,
            overall_stability: "Stable".into(),
            current_opponent: None,
            opponents: vec![],
        };
        let s = serialize_live_state_json(&idle);
        assert!(s.contains("\"in_match\": false"));
        assert!(s.contains("\"current_opponent\": null"));
    }
}
