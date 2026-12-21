//! Past Opponents history for MoonyDetect (v1.1.0).
//!
//! Pure Rust, host-testable logic:
//! - [`PastOpponentsTracker`] watches the live per-peer table each rendered frame and
//!   finalizes a [`PastOpponent`] snapshot whenever a peer leaves (peer timeout),
//!   the session ends (all peers quiet, lobby change, manual reset), so the record
//!   keeps the LAST values MoonyDetect showed for that opponent.
//! - [`PastOpponents`] is a newest-first ring list capped at [`MAX_PAST_OPPONENTS`].
//! - [`serialize`] / [`parse`] implement the plain-text
//!   `sd:/ultimate/moonydetect/past_opponents.txt` format. Parsing is fully defensive:
//!   a missing, truncated, or corrupt file never panics; bad lines are skipped.

use std::collections::HashMap;

use crate::monitor::{PeerKey, PeerSnapshot};

/// Maximum number of past opponents kept (newest first).
pub const MAX_PAST_OPPONENTS: usize = 25;
/// Ignore opponents that sent fewer packets than this (stray / handshake noise).
pub const MIN_PACKETS_TO_RECORD: u64 = 30;
/// Hard cap on bytes read from the history file (defensive).
pub const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_TAG_CHARS: usize = 32;

const HEADER: &str = "# MoonyDetect past opponents v1 (newest first). Fields are TAB-separated.";
const COLUMNS: &str = "# tag\tsession\tnet\tstability\tspikes\tlate\tooo\tpkts\tping_ms\tping_min_ms\tping_max_ms\tping_avg_ms\tsize\tavg5_ms\tavg_ms\twin60\thigh\tdur_s\tpeer\tend";

/// Station metadata as shown in the live table (from `libssbu_pia_manager.nro`).
#[derive(Debug, Clone, PartialEq)]
pub struct StationInfo {
    /// Nintendo account name shown in the live `Player` column ("" if unavailable).
    pub name: String,
    /// `Wired`, `WiFi`, `Emu`, `?` (live `Net` column).
    pub net: String,
    /// `Stable`, `Inconsistent`, `Unstable`.
    pub stability: String,
    /// Live `Ping` column for this station (ms).
    pub rtt_ms: Option<u64>,
}

/// One finalized opponent record.
#[derive(Debug, Clone, PartialEq)]
pub struct PastOpponent {
    /// Name tag exactly as the live `Player` column showed it.
    pub tag: String,
    pub session: u32,
    pub net: String,
    pub stability: String,
    /// Live `Spikes` column (network interruption flags).
    pub spikes: u32,
    pub late: u32,
    pub ooo: u32,
    pub packets: u64,
    /// Last ping shown (ms).
    pub ping_ms: Option<u64>,
    pub ping_min_ms: Option<u64>,
    pub ping_max_ms: Option<u64>,
    /// Average of the ping samples collected while this opponent was shown.
    pub ping_avg_ms: Option<f64>,
    pub size: usize,
    pub avg5_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    /// Live `60s` column at the end: (spikes, late, ooo) in the last 60 s.
    pub win_spikes: u32,
    pub win_late: u32,
    pub win_ooo: u32,
    /// True if the 60 s window was at DQ level (live table shows `HIGH`).
    pub high: bool,
    /// Seconds this opponent was tracked.
    pub duration_s: f64,
    /// Masked peer address (`a.b.x.x`), never the full IP.
    pub peer: String,
    /// Why the record was finalized: `peer left`, `session end`, `lobby changed`, `manual reset`.
    pub end_reason: String,
    /// v1.2.0: offline GeoIP region label (e.g. `NJ, US`, `LAN`, `--`). Never a raw IP.
    pub region: String,
    /// v1.3.0: forward sequence gaps (packets never observed).
    pub lost_packets: u64,
    /// v1.3.0: exact duplicate packets ignored.
    pub dup_packets: u64,
    /// v1.3.0: packet loss percentage (0.0..=100.0).
    pub packet_loss_pct: f64,
    /// v1.3.0: average RTT / arrival jitter in ms.
    pub jitter_ms: Option<f64>,
    /// v1.3.0: derived connection quality grade (Excellent/Good/Fair/Poor/Unstable).
    pub connection_quality: String,
    /// v1.3.0: match/display mode context (Casual/Tournament).
    pub match_mode: String,
}

/// Newest-first capped list.
#[derive(Debug, Clone, Default)]
pub struct PastOpponents {
    entries: Vec<PastOpponent>,
}

impl PastOpponents {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entries(&self) -> &[PastOpponent] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Insert at the front (newest first) and drop the oldest beyond the cap.
    pub fn push_newest(&mut self, entry: PastOpponent) {
        self.entries.insert(0, entry);
        self.entries.truncate(MAX_PAST_OPPONENTS);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

fn clean_field(s: &str, max_chars: usize) -> String {
    let cleaned: String = s
        .chars()
        .filter(|c| !c.is_control())
        .take(max_chars)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "-".to_string()
    } else {
        trimmed.to_string()
    }
}

fn opt_u64(v: Option<u64>) -> String {
    v.map(|x| x.to_string()).unwrap_or_else(|| "-".to_string())
}

fn opt_f64(v: Option<f64>) -> String {
    match v {
        Some(x) if x.is_finite() => format!("{x:.1}"),
        _ => "-".to_string(),
    }
}

fn parse_opt_u64(s: &str) -> Option<u64> {
    s.trim().parse::<u64>().ok()
}

fn parse_opt_f64(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)
}

/// Serialize newest first, one opponent per line.
pub fn serialize(list: &PastOpponents) -> String {
    let mut out = String::new();
    out.push_str(HEADER);
    out.push('\n');
    out.push_str(COLUMNS);
    out.push('\n');
    for e in list.entries().iter().take(MAX_PAST_OPPONENTS) {
        let fields = [
            clean_field(&e.tag, MAX_TAG_CHARS),
            e.session.to_string(),
            clean_field(&e.net, 12),
            clean_field(&e.stability, 16),
            e.spikes.to_string(),
            e.late.to_string(),
            e.ooo.to_string(),
            e.packets.to_string(),
            opt_u64(e.ping_ms),
            opt_u64(e.ping_min_ms),
            opt_u64(e.ping_max_ms),
            opt_f64(e.ping_avg_ms),
            e.size.to_string(),
            opt_f64(e.avg5_ms),
            opt_f64(e.avg_ms),
            format!("{}/{}/{}", e.win_spikes, e.win_late, e.win_ooo),
            if e.high { "1" } else { "0" }.to_string(),
            format!("{:.0}", e.duration_s.max(0.0)),
            clean_field(&e.peer, 24),
            clean_field(&e.end_reason, 16),
            // v1.2.0 column 21; v1.1.0 readers ignore trailing columns.
            clean_field(if e.region.is_empty() { "--" } else { &e.region }, 40),
        ];
        out.push_str(&fields.join("\t"));
        out.push('\n');
    }
    out
}

/// Parse the history file. Never panics; unreadable lines are skipped.
/// Returns `(list, skipped_lines)`.
pub fn parse(text: &str) -> (PastOpponents, usize) {
    let mut list = PastOpponents::new();
    let mut skipped = 0usize;
    let text = if text.len() > MAX_FILE_BYTES {
        // Cut at a char boundary.
        let mut end = MAX_FILE_BYTES;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        &text[..end]
    } else {
        text
    };
    let text = text.trim_start_matches('\u{feff}');
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if list.len() >= MAX_PAST_OPPONENTS {
            break;
        }
        match parse_line(line) {
            Some(e) => list.entries.push(e),
            None => skipped += 1,
        }
    }
    (list, skipped)
}

fn parse_line(line: &str) -> Option<PastOpponent> {
    let f: Vec<&str> = line.split('\t').collect();
    if f.len() < 20 {
        return None;
    }
    let win: Vec<&str> = f[15].split('/').collect();
    if win.len() != 3 {
        return None;
    }
    let duration_s = f[17].trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.0);
    Some(PastOpponent {
        tag: clean_field(f[0], MAX_TAG_CHARS),
        session: f[1].trim().parse().ok()?,
        net: clean_field(f[2], 12),
        stability: clean_field(f[3], 16),
        spikes: f[4].trim().parse().ok()?,
        late: f[5].trim().parse().ok()?,
        ooo: f[6].trim().parse().ok()?,
        packets: f[7].trim().parse().ok()?,
        ping_ms: parse_opt_u64(f[8]),
        ping_min_ms: parse_opt_u64(f[9]),
        ping_max_ms: parse_opt_u64(f[10]),
        ping_avg_ms: parse_opt_f64(f[11]),
        size: f[12].trim().parse().ok()?,
        avg5_ms: parse_opt_f64(f[13]),
        avg_ms: parse_opt_f64(f[14]),
        win_spikes: win[0].trim().parse().ok()?,
        win_late: win[1].trim().parse().ok()?,
        win_ooo: win[2].trim().parse().ok()?,
        high: f[16].trim() == "1",
        duration_s: duration_s.max(0.0),
        peer: clean_field(f[18], 24),
        end_reason: clean_field(f[19], 16),
        // v1.1.0 lines have only 20 columns: region unknown.
        region: if f.len() >= 21 {
            clean_field(f[20], 40)
        } else {
            "--".to_string()
        },
        lost_packets: 0,
        dup_packets: 0,
        packet_loss_pct: 0.0,
        jitter_ms: None,
        connection_quality: crate::json_log::compute_connection_quality(
            &clean_field(f[3], 16),
            f[16].trim() == "1",
            0.0,
            parse_opt_f64(f[11]),
            None,
            f[4].trim().parse().unwrap_or(0),
        ),
        match_mode: "Casual".to_string(),
    })
}

// ------------------------------------------------------------------ tracker

#[derive(Debug, Clone)]
struct LiveRecord {
    tag: String,
    net: String,
    stability: String,
    last: PeerSnapshot,
    session: u32,
    first_seen: f64,
    last_seen: f64,
    ping_min: Option<u64>,
    ping_max: Option<u64>,
    ping_sum: u64,
    ping_n: u64,
    last_ping: Option<u64>,
    prev_ping: Option<u64>,
    jitter_sum: f64,
    jitter_n: u64,
    region: String,
    match_mode: String,
}

/// Watches the live table and emits finalized opponents.
#[derive(Debug, Default)]
pub struct PastOpponentsTracker {
    live: HashMap<PeerKey, LiveRecord>,
    last_session: Option<u32>,
}

impl PastOpponentsTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    /// Call once per rendered frame (HUD visible or not) with the same peer list and
    /// station list the live table uses. `stations[i]` belongs to `peers[i]`, exactly as
    /// the live table pairs them. `fallback_label(i, peer)` must return the label the
    /// live table shows when no station name is available.
    ///
    /// Returns the opponents finalized since the previous call (usually empty).
    pub fn observe(
        &mut self,
        now: f64,
        session: u32,
        peers: &[PeerSnapshot],
        stations: &[Option<StationInfo>],
        fallback_label: impl Fn(usize, &PeerSnapshot) -> String,
    ) -> Vec<PastOpponent> {
        self.observe_with_regions(now, session, peers, stations, &[], fallback_label)
    }

    /// Same as [`Self::observe`], plus `regions[i]` = offline GeoIP label for `peers[i]`.
    pub fn observe_with_regions(
        &mut self,
        now: f64,
        session: u32,
        peers: &[PeerSnapshot],
        stations: &[Option<StationInfo>],
        regions: &[String],
        fallback_label: impl Fn(usize, &PeerSnapshot) -> String,
    ) -> Vec<PastOpponent> {
        let mut finished = Vec::new();

        // Session changed: everything tracked in the old session is over.
        if let Some(prev) = self.last_session {
            if prev != session {
                // Finalize only opponents that are gone; peers carried over into the new
                // session (lobby change keeps fresh peers) keep accumulating.
                let gone: Vec<PeerKey> = self
                    .live
                    .keys()
                    .filter(|k| !peers.iter().any(|p| p.key == **k))
                    .copied()
                    .collect();
                for k in gone {
                    if let Some(rec) = self.live.remove(&k) {
                        if let Some(e) = finalize(rec, "session end") {
                            finished.push(e);
                        }
                    }
                }
            }
        }
        self.last_session = Some(session);

        // Update / add live records.
        for (idx, p) in peers.iter().enumerate() {
            let station = stations.get(idx).and_then(|s| s.as_ref());
            let shown_tag = match station {
                Some(s) if !s.name.trim().is_empty() => s.name.clone(),
                _ => fallback_label(idx, p),
            };
            let rec = self.live.entry(p.key).or_insert_with(|| LiveRecord {
                tag: shown_tag.clone(),
                net: "---".to_string(),
                stability: "---".to_string(),
                last: p.clone(),
                session,
                first_seen: now,
                last_seen: now,
                ping_min: None,
                ping_max: None,
                ping_sum: 0,
                ping_n: 0,
                last_ping: None,
                prev_ping: None,
                jitter_sum: 0.0,
                jitter_n: 0,
                region: String::new(),
                match_mode: "Casual".to_string(),
            });
            // Keep the most recent real name; never replace a real name with a fallback.
            let is_fallback = station.map(|s| s.name.trim().is_empty()).unwrap_or(true);
            if !is_fallback || rec.tag.is_empty() {
                rec.tag = shown_tag;
            }
            if let Some(s) = station {
                rec.net = s.net.clone();
                rec.stability = s.stability.clone();
                if let Some(r) = s.rtt_ms {
                    rec.ping_min = Some(rec.ping_min.map_or(r, |m| m.min(r)));
                    rec.ping_max = Some(rec.ping_max.map_or(r, |m| m.max(r)));
                    rec.ping_sum = rec.ping_sum.saturating_add(r);
                    if let Some(prev) = rec.prev_ping {
                        let diff = (r as f64 - prev as f64).abs();
                        rec.jitter_sum += diff;
                        rec.jitter_n += 1;
                    }
                    rec.prev_ping = Some(r);
                    rec.ping_n += 1;
                    rec.last_ping = Some(r);
                }
            }
            if let Some(r) = regions.get(idx) {
                if !r.is_empty() && r != "--" || rec.region.is_empty() {
                    rec.region = r.clone();
                }
            }
            rec.last = p.clone();
            rec.last_seen = now;
            rec.session = session;
        }

        // Peers no longer in the live table have left.
        let gone: Vec<PeerKey> = self
            .live
            .keys()
            .filter(|k| !peers.iter().any(|p| p.key == **k))
            .copied()
            .collect();
        for k in gone {
            if let Some(rec) = self.live.remove(&k) {
                if let Some(e) = finalize(rec, "peer left") {
                    finished.push(e);
                }
            }
        }
        finished
    }

    /// Finalize everything still live (e.g. manual reset observed by the caller is
    /// handled through the session change; this is for explicit use/tests).
    /// Update match mode label ("Casual" / "Tournament") on all active live records.
    pub fn set_match_mode(&mut self, mode: &str) {
        for rec in self.live.values_mut() {
            rec.match_mode = mode.to_string();
        }
    }

    /// Build live opponent telemetry snapshots for `live_state.json` (ordered by peer order).
    pub fn live_snapshots(&self, now: f64) -> Vec<crate::json_log::LiveOpponentJson> {
        let mut recs: Vec<&LiveRecord> = self.live.values().collect();
        recs.sort_by_key(|r| r.last.order);
        recs.into_iter()
            .map(|rec| {
                let ping_avg = if rec.ping_n > 0 {
                    Some(rec.ping_sum as f64 / rec.ping_n as f64)
                } else {
                    None
                };
                let jitter_ms = compute_record_jitter(rec);
                let loss_pct = crate::json_log::compute_packet_loss_pct(rec.last.packets, rec.last.lost);
                let quality = crate::json_log::compute_connection_quality(
                    &rec.stability,
                    rec.last.dq.is_dq_level(),
                    loss_pct,
                    ping_avg,
                    jitter_ms,
                    rec.last.flags,
                );
                let region = if rec.region.is_empty() { "--".to_string() } else { rec.region.clone() };
                let (_, cc) = crate::json_log::split_region_country(&region);
                let masked = rec.last.key.masked_ip();
                crate::json_log::LiveOpponentJson {
                    tag: clean_field(&rec.tag, MAX_TAG_CHARS),
                    peer: masked.clone(),
                    ip: masked,
                    region,
                    city: String::new(),
                    country: String::new(),
                    country_code: cc,
                    isp: String::new(),
                    net: rec.net.clone(),
                    stability: rec.stability.clone(),
                    connection_quality: quality,
                    ping_ms: rec.last_ping,
                    avg_ping_ms: ping_avg,
                    min_ping_ms: rec.ping_min,
                    max_ping_ms: rec.ping_max,
                    jitter_ms,
                    packet_loss_pct: loss_pct,
                    lost_packets: rec.last.lost,
                    dup_packets: rec.last.dups,
                    packets: rec.last.packets,
                    spikes: rec.last.flags,
                    late: rec.last.late,
                    ooo: rec.last.ooo,
                    win_spikes: rec.last.dq.flags_in_window,
                    win_late: rec.last.dq.late_in_window,
                    win_ooo: rec.last.dq.ooo_in_window,
                    high_dq: rec.last.dq.is_dq_level(),
                    avg5_ms: rec.last.avg_last5_ms,
                    avg_ms: rec.last.avg_all_ms,
                    duration_s: (now - rec.first_seen).max(0.0),
                    quiet_sec: rec.last.quiet_sec.max(0.0),
                }
            })
            .collect()
    }

    pub fn drain_all(&mut self, reason: &str) -> Vec<PastOpponent> {
        let mut keys: Vec<PeerKey> = self.live.keys().copied().collect();
        keys.sort_by_key(|k| self.live.get(k).map(|r| r.last.order).unwrap_or(0));
        let mut out = Vec::new();
        for k in keys {
            if let Some(rec) = self.live.remove(&k) {
                if let Some(e) = finalize(rec, reason) {
                    out.push(e);
                }
            }
        }
        out
    }
}

fn finalize(rec: LiveRecord, reason: &str) -> Option<PastOpponent> {
    if rec.last.packets < MIN_PACKETS_TO_RECORD {
        return None;
    }
    let ping_avg = if rec.ping_n > 0 {
        Some(rec.ping_sum as f64 / rec.ping_n as f64)
    } else {
        None
    };
    let loss_pct = crate::json_log::compute_packet_loss_pct(rec.last.packets, rec.last.lost);
    let jitter_ms = compute_record_jitter(&rec);
    let quality = crate::json_log::compute_connection_quality(
        &rec.stability,
        rec.last.dq.is_dq_level(),
        loss_pct,
        ping_avg,
        jitter_ms,
        rec.last.flags,
    );
    Some(PastOpponent {
        tag: clean_field(&rec.tag, MAX_TAG_CHARS),
        session: rec.session,
        net: rec.net,
        stability: rec.stability,
        spikes: rec.last.flags,
        late: rec.last.late,
        ooo: rec.last.ooo,
        packets: rec.last.packets,
        ping_ms: rec.last_ping,
        ping_min_ms: rec.ping_min,
        ping_max_ms: rec.ping_max,
        ping_avg_ms: ping_avg,
        size: rec.last.last_size,
        avg5_ms: rec.last.avg_last5_ms,
        avg_ms: rec.last.avg_all_ms,
        win_spikes: rec.last.dq.flags_in_window,
        win_late: rec.last.dq.late_in_window,
        win_ooo: rec.last.dq.ooo_in_window,
        high: rec.last.dq.is_dq_level(),
        duration_s: (rec.last_seen - rec.first_seen).max(0.0),
        peer: rec.last.key.masked_ip(),
        end_reason: reason.to_string(),
        region: if rec.region.is_empty() {
            "--".to_string()
        } else {
            rec.region.clone()
        },
        lost_packets: rec.last.lost,
        dup_packets: rec.last.dups,
        packet_loss_pct: loss_pct,
        jitter_ms,
        connection_quality: quality,
        match_mode: rec.match_mode,
    })
}

fn compute_record_jitter(rec: &LiveRecord) -> Option<f64> {
    if rec.jitter_n > 0 {
        Some(rec.jitter_sum / rec.jitter_n as f64)
    } else if let (Some(a5), Some(all)) = (rec.last.avg_last5_ms, rec.last.avg_all_ms) {
        Some((a5 - all).abs())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::DqWarning;

    fn snap(ip: u8, order: u32, packets: u64, flags: u32) -> PeerSnapshot {
        PeerSnapshot {
            key: PeerKey::new([203, 0, 113, ip], 50000),
            order,
            packets,
            flags,
            late: 2,
            ooo: 1,
            lost: 0,
            dups: 0,
            last_size: 120,
            avg_last5_ms: Some(16.7),
            avg_all_ms: Some(16.6),
            quiet_sec: 0.0,
            version: Some(5),
            dq: DqWarning {
                flags_in_window: flags,
                late_in_window: 1,
                ooo_in_window: 0,
                flags_exceeded: flags >= 10,
                late_exceeded: false,
                ooo_exceeded: false,
            },
        }
    }

    fn st(name: &str, rtt: u64) -> Option<StationInfo> {
        Some(StationInfo {
            name: name.to_string(),
            net: "WiFi".to_string(),
            stability: "Stable".to_string(),
            rtt_ms: Some(rtt),
        })
    }

    fn fb(i: usize, p: &PeerSnapshot) -> String {
        format!("P{} {}", i + 1, p.key.masked_ip())
    }

    #[test]
    fn records_opponent_when_peer_leaves_with_name_tag() {
        let mut t = PastOpponentsTracker::new();
        assert!(t.observe(0.0, 1, &[snap(1, 0, 10, 0)], &[st("MoonyFan", 40)], fb).is_empty());
        assert!(t.observe(1.0, 1, &[snap(1, 0, 60, 1)], &[st("MoonyFan", 55)], fb).is_empty());
        assert!(t.observe(2.0, 1, &[snap(1, 0, 120, 3)], &[st("MoonyFan", 47)], fb).is_empty());
        let done = t.observe(7.0, 1, &[], &[], fb);
        assert_eq!(done.len(), 1);
        let e = &done[0];
        assert_eq!(e.tag, "MoonyFan");
        assert_eq!(e.spikes, 3);
        assert_eq!(e.packets, 120);
        assert_eq!(e.ping_min_ms, Some(40));
        assert_eq!(e.ping_max_ms, Some(55));
        assert_eq!(e.ping_ms, Some(47));
        assert!((e.ping_avg_ms.unwrap() - 47.333).abs() < 0.01);
        assert_eq!(e.net, "WiFi");
        assert_eq!(e.peer, "203.0.x.x");
        assert_eq!(e.end_reason, "peer left");
    }

    #[test]
    fn keeps_last_real_name_if_station_metadata_drops_at_end() {
        let mut t = PastOpponentsTracker::new();
        t.observe(0.0, 1, &[snap(1, 0, 50, 0)], &[st("TagX", 40)], fb);
        t.observe(1.0, 1, &[snap(1, 0, 90, 0)], &[None], fb);
        let done = t.observe(2.0, 2, &[], &[], fb);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].tag, "TagX");
    }

    #[test]
    fn fallback_label_when_no_name_available() {
        let mut t = PastOpponentsTracker::new();
        t.observe(0.0, 1, &[snap(7, 0, 50, 0)], &[], fb);
        let done = t.observe(5.0, 1, &[], &[], fb);
        assert_eq!(done[0].tag, "P1 203.0.x.x");
    }

    #[test]
    fn session_change_finalizes_and_new_opponent_is_tracked() {
        let mut t = PastOpponentsTracker::new();
        t.observe(0.0, 1, &[snap(1, 0, 100, 2)], &[st("A", 30)], fb);
        // Lobby change: new session id, different opponent, old one gone.
        let done = t.observe(3.0, 2, &[snap(2, 0, 40, 0)], &[st("B", 30)], fb);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].tag, "A");
        assert_eq!(done[0].session, 1);
        assert_eq!(done[0].end_reason, "session end");
        let done = t.observe(9.0, 2, &[], &[], fb);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].tag, "B");
    }

    #[test]
    fn session_change_keeps_carried_over_peer_accumulating() {
        let mut t = PastOpponentsTracker::new();
        t.observe(0.0, 1, &[snap(1, 0, 100, 2), snap(2, 1, 100, 0)], &[st("Stay", 30), st("Gone", 30)], fb);
        // Lobby change: peer 2 left, peer 1 carried over into session 2.
        let done = t.observe(3.0, 2, &[snap(1, 0, 150, 2)], &[st("Stay", 30)], fb);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].tag, "Gone");
        assert_eq!(t.live_count(), 1);
        let done = t.observe(8.0, 2, &[], &[], fb);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].tag, "Stay");
        assert_eq!(done[0].session, 2);
    }

    #[test]
    fn tiny_peers_are_not_recorded() {
        let mut t = PastOpponentsTracker::new();
        t.observe(0.0, 1, &[snap(1, 0, 5, 0)], &[st("Noise", 30)], fb);
        assert!(t.observe(1.0, 1, &[], &[], fb).is_empty());
    }

    #[test]
    fn ring_is_newest_first_and_capped() {
        let mut t = PastOpponentsTracker::new();
        t.observe(0.0, 1, &[snap(1, 0, 100, 0)], &[st("X", 30)], fb);
        let e = t.observe(1.0, 1, &[], &[], fb).remove(0);
        let mut list = PastOpponents::new();
        for i in 0..(MAX_PAST_OPPONENTS + 5) {
            let mut x = e.clone();
            x.tag = format!("T{i}");
            list.push_newest(x);
        }
        assert_eq!(list.len(), MAX_PAST_OPPONENTS);
        assert_eq!(list.entries()[0].tag, format!("T{}", MAX_PAST_OPPONENTS + 4));
    }

    #[test]
    fn serialize_parse_roundtrip() {
        let mut t = PastOpponentsTracker::new();
        t.observe(0.0, 3, &[snap(1, 0, 100, 12), snap(2, 1, 100, 0)], &[st("Alpha\tName", 30), None], fb);
        t.observe(4.0, 3, &[snap(1, 0, 300, 12), snap(2, 1, 300, 1)], &[st("Alpha\tName", 35), st("Beta", 60)], fb);
        let done = t.observe(5.0, 3, &[], &[], fb);
        assert_eq!(done.len(), 2);
        let mut list = PastOpponents::new();
        for d in done.into_iter().rev() {
            list.push_newest(d);
        }
        let text = serialize(&list);
        let (back, skipped) = parse(&text);
        assert_eq!(skipped, 0);
        assert_eq!(back.len(), 2);
        for (a, b) in list.entries().iter().zip(back.entries()) {
            assert_eq!(a.tag, b.tag);
            assert!(!b.tag.contains('\t'));
            assert_eq!(a.session, b.session);
            assert_eq!(a.spikes, b.spikes);
            assert_eq!(a.ping_min_ms, b.ping_min_ms);
            assert_eq!(a.ping_max_ms, b.ping_max_ms);
            assert_eq!(a.high, b.high);
            assert_eq!(a.peer, b.peer);
            assert_eq!(a.end_reason, b.end_reason);
            assert!((a.duration_s - b.duration_s).abs() <= 0.5);
        }
        assert!(list.entries().iter().any(|e| e.high));
    }

    #[test]
    fn corrupt_files_never_panic_and_skip_bad_lines() {
        for bad in [
            "",
            "garbage",
            "\0\0\0\u{fffd}",
            "# header only\n",
            "a\tb\tc\n",
            "tag\tnotanumber\tWiFi\tStable\t1\t2\t3\t4\t5\t6\t7\t8\t9\t1\t1\t1/1/1\t0\t1\tp\te\n",
            "tag\t1\tWiFi\tStable\t1\t2\t3\t4\t5\t6\t7\t8\t9\t1\t1\tbad\t0\t1\tp\te\n",
            "\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\n",
        ] {
            let (list, _) = parse(bad);
            assert!(list.len() <= MAX_PAST_OPPONENTS);
        }
        let mut t = PastOpponentsTracker::new();
        t.observe(0.0, 1, &[snap(1, 0, 100, 0)], &[st("Good", 30)], fb);
        let e = t.observe(1.0, 1, &[], &[], fb).remove(0);
        let mut list = PastOpponents::new();
        list.push_newest(e);
        let mut text = serialize(&list);
        text.push_str("broken line\n");
        text.push_str("trunc\t1\tWiFi");
        let (back, skipped) = parse(&text);
        assert_eq!(back.len(), 1);
        assert_eq!(back.entries()[0].tag, "Good");
        assert_eq!(skipped, 2);

        // Huge junk file
        let huge = "x\ty\n".repeat(500_000);
        let (back, _) = parse(&huge);
        assert!(back.is_empty());
    }

    #[test]
    fn parse_caps_entries() {
        let mut t = PastOpponentsTracker::new();
        t.observe(0.0, 1, &[snap(1, 0, 100, 0)], &[st("X", 30)], fb);
        let e = t.observe(1.0, 1, &[], &[], fb).remove(0);
        let mut list = PastOpponents::new();
        list.push_newest(e);
        let one = serialize(&list);
        let line = one.lines().nth(2).unwrap().to_string();
        let many = format!("{HEADER}\n{}\n", vec![line; 100].join("\n"));
        let (back, _) = parse(&many);
        assert_eq!(back.len(), MAX_PAST_OPPONENTS);
    }
}

#[cfg(test)]
mod region_tests {
    use super::*;

    fn sample() -> PastOpponent {
        PastOpponent {
            tag: "MoonyFan".into(), session: 2, net: "WiFi".into(), stability: "Stable".into(),
            spikes: 3, late: 1, ooo: 0, packets: 500, ping_ms: Some(40), ping_min_ms: Some(38),
            ping_max_ms: Some(60), ping_avg_ms: Some(44.0), size: 120, avg5_ms: Some(16.7),
            avg_ms: Some(16.6), win_spikes: 1, win_late: 0, win_ooo: 0, high: false,
            duration_s: 95.0, peer: "203.0.x.x".into(), end_reason: "peer left".into(),
            region: "NJ, US".into(),
            lost_packets: 2, dup_packets: 0, packet_loss_pct: 0.4,
            jitter_ms: Some(3.2), connection_quality: "Good".into(),
            match_mode: "Casual".into(),
        }
    }

    #[test]
    fn region_roundtrip_and_v110_backcompat() {
        let mut list = PastOpponents::new();
        list.push_newest(sample());
        let text = serialize(&list);
        let (back, skipped) = parse(&text);
        assert_eq!(skipped, 0);
        assert_eq!(back.entries()[0].region, "NJ, US");

        // v1.1.0 line: strip the 21st column.
        let mut old = String::new();
        for line in text.lines() {
            if line.starts_with('#') || line.is_empty() { old.push_str(line); old.push('\n'); continue; }
            let cols: Vec<&str> = line.split('\t').collect();
            assert_eq!(cols.len(), 21);
            old.push_str(&cols[..20].join("\t"));
            old.push('\n');
        }
        let (back, skipped) = parse(&old);
        assert_eq!(skipped, 0);
        assert_eq!(back.len(), 1);
        assert_eq!(back.entries()[0].tag, "MoonyFan");
        assert_eq!(back.entries()[0].region, "--");
    }

    #[test]
    fn tracker_records_region_and_never_raw_ip() {
        let mut t = PastOpponentsTracker::new();
        let p = PeerSnapshot {
            key: PeerKey::new([8, 8, 8, 8], 50000), order: 0, packets: 100, flags: 0, late: 0,
            ooo: 0, lost: 0, dups: 0, last_size: 100, avg_last5_ms: None, avg_all_ms: None,
            quiet_sec: 0.0, version: None,
            dq: crate::monitor::DqWarning { flags_in_window: 0, late_in_window: 0, ooo_in_window: 0,
                flags_exceeded: false, late_exceeded: false, ooo_exceeded: false },
        };
        let fb = |i: usize, p: &PeerSnapshot| format!("P{} {}", i + 1, p.key.masked_ip());
        t.observe_with_regions(0.0, 1, &[p.clone()], &[], &["CA, US".to_string()], fb);
        let done = t.observe_with_regions(5.0, 1, &[], &[], &[], fb);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].region, "CA, US");
        assert_eq!(done[0].peer, "8.8.x.x");
    }
}
