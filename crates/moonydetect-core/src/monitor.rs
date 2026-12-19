//! Core MoonyDetect monitoring engine.
//!
//! Tracks per-peer packet arrival statistics (`F`, `L`, `O`, `P`, `D`, `T`, `t`),
//! automatic tick-rate detection (60/30/20 Hz), spectator corroboration,
//! rolling 60-second DQ threshold warnings, flag log entries, and automatic
//! 4-second peer timeout + lobby-change session reset (stale-spectator fix).

use std::collections::{HashMap, VecDeque};
use std::fmt;

use crate::config::{Config, DisplayMode, SpectatorCheck, TickMode};
use crate::protocol;

const TICKS_MS: [f64; 3] = [1000.0 / 60.0, 1000.0 / 30.0, 1000.0 / 20.0];
const MAX_DELTAS_ALL: usize = 600;
const MAX_RECENT_ARRIVALS: usize = 512;
const MAX_FLAG_LOG_ENTRIES: usize = 128;

/// Unique network endpoint for a remote Switch peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PeerKey {
    pub ip: [u8; 4],
    pub port: u16,
}

impl PeerKey {
    pub const fn new(ip: [u8; 4], port: u16) -> Self {
        Self { ip, port }
    }

    pub fn ip_string(&self) -> String {
        format!("{}.{}.{}.{}", self.ip[0], self.ip[1], self.ip[2], self.ip[3])
    }

    pub fn masked_ip(&self) -> String {
        format!("{}.{}.x.x", self.ip[0], self.ip[1])
    }
}

impl fmt::Display for PeerKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}.{}.{}.{}:{}",
            self.ip[0], self.ip[1], self.ip[2], self.ip[3], self.port
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    Flag,
    SessionStart,
    SessionEnd,
    PeerJoin,
    PeerExpire,
    Log,
}

#[derive(Debug, Clone)]
pub struct Event {
    pub kind: EventKind,
    pub peer: Option<PeerKey>,
    pub session: u32,
    pub detail: String,
    pub time_sec: f64,
}

#[derive(Debug, Clone)]
pub struct FlagLogEntry {
    pub session: u32,
    pub time_sec: f64,
    pub peer: PeerKey,
    pub flags: u32,
    pub late: u32,
    pub ooo: u32,
    pub tick_ms: f64,
    pub adjust: i32,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DqWarning {
    pub flags_in_window: u32,
    pub late_in_window: u32,
    pub ooo_in_window: u32,
    pub flags_exceeded: bool,
    pub late_exceeded: bool,
    pub ooo_exceeded: bool,
}

impl DqWarning {
    pub fn is_dq_level(&self) -> bool {
        self.flags_exceeded || self.late_exceeded || self.ooo_exceeded
    }
}

#[derive(Debug, Clone)]
pub struct PeerStats {
    pub key: PeerKey,
    pub first_seen: f64,
    pub last_seen: f64,
    pub order: u32,
    pub packets: u64,
    /// `F`: Detected network interruptions (flags).
    pub flags: u32,
    /// `L`: Packets that arrived over a tick late.
    pub late: u32,
    /// `O`: Packets that arrived out of order.
    pub ooo: u32,
    /// Forward sequence gaps (packets never observed).
    pub lost: u64,
    /// Exact duplicate packet IDs ignored.
    pub dups: u64,
    pub last_seq: Option<u32>,
    /// `D`: Last UDP payload size in bytes.
    pub last_size: usize,
    pub total_delta_ms: f64,
    deltas_last5: VecDeque<f64>,
    recent_arrivals: VecDeque<f64>,
    flag_times: VecDeque<f64>,
    late_times: VecDeque<f64>,
    ooo_times: VecDeque<f64>,
    pub logged: bool,
    pub version: Option<u8>,
}

impl PeerStats {
    fn new(key: PeerKey, now: f64, order: u32) -> Self {
        Self {
            key,
            first_seen: now,
            last_seen: now,
            order,
            packets: 0,
            flags: 0,
            late: 0,
            ooo: 0,
            lost: 0,
            dups: 0,
            last_seq: None,
            last_size: 0,
            total_delta_ms: 0.0,
            deltas_last5: VecDeque::with_capacity(5),
            recent_arrivals: VecDeque::with_capacity(64),
            flag_times: VecDeque::new(),
            late_times: VecDeque::new(),
            ooo_times: VecDeque::new(),
            logged: false,
            version: None,
        }
    }

    /// `T`: Average time (ms) between the last 5 packets.
    pub fn avg_last5_ms(&self) -> Option<f64> {
        if self.deltas_last5.is_empty() {
            None
        } else {
            let sum: f64 = self.deltas_last5.iter().sum();
            Some(sum / (self.deltas_last5.len() as f64))
        }
    }

    /// `t`: Average time (ms) between all packets.
    pub fn avg_all_ms(&self) -> Option<f64> {
        if self.packets > 1 {
            Some(self.total_delta_ms / ((self.packets - 1) as f64))
        } else {
            None
        }
    }

    /// Rolling window counts `(flags, late, ooo)` within the last `window_sec` seconds.
    pub fn window_counts(&mut self, now: f64, window_sec: f64) -> (u32, u32, u32) {
        let cut = now - window_sec;
        prune_before(&mut self.flag_times, cut);
        prune_before(&mut self.late_times, cut);
        prune_before(&mut self.ooo_times, cut);
        (
            self.flag_times.len() as u32,
            self.late_times.len() as u32,
            self.ooo_times.len() as u32,
        )
    }

    /// Non-mutating rolling window count check for UI snapshots.
    pub fn peek_window_counts(&self, now: f64, window_sec: f64) -> (u32, u32, u32) {
        let cut = now - window_sec;
        let f = self.flag_times.iter().filter(|&&t| t >= cut).count() as u32;
        let l = self.late_times.iter().filter(|&&t| t >= cut).count() as u32;
        let o = self.ooo_times.iter().filter(|&&t| t >= cut).count() as u32;
        (f, l, o)
    }

    pub fn dq_warning(&self, now: f64, cfg: &Config) -> DqWarning {
        let (f, l, o) = self.peek_window_counts(now, cfg.window_seconds);
        DqWarning {
            flags_in_window: f,
            late_in_window: l,
            ooo_in_window: o,
            flags_exceeded: f >= cfg.dq_flags,
            late_exceeded: l >= cfg.dq_late,
            ooo_exceeded: o >= cfg.dq_ooo,
        }
    }

    pub fn snapshot(&self, now: f64, cfg: &Config) -> PeerSnapshot {
        PeerSnapshot {
            key: self.key,
            order: self.order,
            packets: self.packets,
            flags: self.flags,
            late: self.late,
            ooo: self.ooo,
            lost: self.lost,
            dups: self.dups,
            last_size: self.last_size,
            avg_last5_ms: self.avg_last5_ms(),
            avg_all_ms: self.avg_all_ms(),
            quiet_sec: (now - self.last_seen).max(0.0),
            version: self.version,
            dq: self.dq_warning(now, cfg),
        }
    }
}

/// Lightweight read-only snapshot of a peer for the ImGui render thread.
#[derive(Debug, Clone)]
pub struct PeerSnapshot {
    pub key: PeerKey,
    pub order: u32,
    pub packets: u64,
    pub flags: u32,
    pub late: u32,
    pub ooo: u32,
    pub lost: u64,
    pub dups: u64,
    pub last_size: usize,
    pub avg_last5_ms: Option<f64>,
    pub avg_all_ms: Option<f64>,
    pub quiet_sec: f64,
    pub version: Option<u8>,
    pub dq: DqWarning,
}

fn prune_before(dq: &mut VecDeque<f64>, cut: f64) {
    while let Some(&front) = dq.front() {
        if front < cut {
            dq.pop_front();
        } else {
            break;
        }
    }
}

pub struct Monitor {
    pub cfg: Config,
    pub peers: HashMap<PeerKey, PeerStats>,
    pub session_id: u32,
    pub session_start: Option<f64>,
    pub members_lost: bool,
    pub adjust: i32,
    pub mode: DisplayMode,
    order_counter: u32,
    deltas_all: VecDeque<f64>,
    pub ignored: u64,
    pub unparsed_seq: u64,
    pub flag_log: VecDeque<FlagLogEntry>,
    pub events: Vec<Event>,
    record_events: bool,
}

impl Monitor {
    pub fn new(cfg: Config) -> Self {
        let adjust = cfg.adjust;
        let mode = cfg.mode;
        Self {
            cfg,
            peers: HashMap::new(),
            session_id: 0,
            session_start: None,
            members_lost: false,
            adjust,
            mode,
            order_counter: 0,
            deltas_all: VecDeque::with_capacity(MAX_DELTAS_ALL),
            ignored: 0,
            unparsed_seq: 0,
            flag_log: VecDeque::with_capacity(MAX_FLAG_LOG_ENTRIES),
            events: Vec::new(),
            record_events: false,
        }
    }

    pub fn with_event_recording(mut self, enabled: bool) -> Self {
        self.record_events = enabled;
        self
    }

    // ------------------------------------------------------------ tick & thresholds

    pub fn tick_ms(&self) -> f64 {
        if let TickMode::FixedMs(ms) = self.cfg.tick_mode {
            return ms;
        }
        if self.deltas_all.len() < 30 {
            return TICKS_MS[0];
        }
        let mut sorted: Vec<f64> = self.deltas_all.iter().copied().collect();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let mid = sorted.len() / 2;
        let med = if sorted.len() % 2 == 0 {
            (sorted[mid - 1] + sorted[mid]) * 0.5
        } else {
            sorted[mid]
        };
        let mut best = TICKS_MS[0];
        let mut best_diff = (best - med).abs();
        for &t in &TICKS_MS[1..] {
            let diff = (t - med).abs();
            if diff < best_diff {
                best = t;
                best_diff = diff;
            }
        }
        best
    }

    pub fn flag_gap_ms(&self) -> f64 {
        let tick = self.tick_ms();
        let base = self
            .cfg
            .flag_base_ms
            .unwrap_or(self.cfg.flag_base_ticks * tick);
        (base + self.adjust as f64).max(tick * 1.5)
    }

    pub fn late_ms(&self) -> f64 {
        self.tick_ms() * (1.0 + self.cfg.late_ticks)
    }

    pub fn change_adjust(&mut self, direction: i32) -> i32 {
        self.adjust += direction * self.cfg.adjust_step;
        self.adjust
    }

    pub fn toggle_mode(&mut self) -> DisplayMode {
        self.mode = self.mode.toggle();
        self.mode
    }

    // ------------------------------------------------------------ sessions

    fn emit(&mut self, kind: EventKind, peer: Option<PeerKey>, time_sec: f64, detail: String) {
        if kind == EventKind::Log {
            if let Some(key) = peer {
                if let Some(p) = self.peers.get(&key) {
                    if self.flag_log.len() >= MAX_FLAG_LOG_ENTRIES {
                        self.flag_log.pop_front();
                    }
                    self.flag_log.push_back(FlagLogEntry {
                        session: self.session_id,
                        time_sec,
                        peer: key,
                        flags: p.flags,
                        late: p.late,
                        ooo: p.ooo,
                        tick_ms: self.tick_ms(),
                        adjust: self.adjust,
                        detail: detail.clone(),
                    });
                }
            }
        }
        if self.record_events {
            self.events.push(Event {
                kind,
                peer,
                session: self.session_id,
                detail,
                time_sec,
            });
        }
    }

    fn end_session(&mut self, now: f64, reason: &str) {
        if self.session_start.is_none() {
            return;
        }
        let to_log: Vec<PeerKey> = self
            .peers
            .values()
            .filter(|p| p.flags >= self.cfg.flag_log_threshold)
            .map(|p| p.key)
            .collect();
        for key in to_log {
            self.emit(EventKind::Log, Some(key), now, "session end".to_string());
        }
        self.emit(EventKind::SessionEnd, None, now, reason.to_string());
        self.peers.clear();
        self.session_start = None;
        self.members_lost = false;
        self.deltas_all.clear();
    }

    fn start_session(&mut self, now: f64, reason: &str) {
        self.end_session(now, reason);
        self.session_id += 1;
        self.session_start = Some(now);
        self.members_lost = false;
        self.order_counter = 0;
        self.emit(EventKind::SessionStart, None, now, reason.to_string());
    }

    /// Expire peers that have been silent for longer than `peer_timeout_sec`.
    /// Call periodically from the UI loop so expiry happens even when no packets arrive.
    pub fn tick(&mut self, now: f64) {
        let timeout = self.cfg.peer_timeout_sec;
        let dead: Vec<PeerKey> = self
            .peers
            .iter()
            .filter(|(_, p)| now - p.last_seen > timeout)
            .map(|(&k, _)| k)
            .collect();

        if dead.is_empty() {
            return;
        }

        let mut logged_keys = Vec::new();
        for &k in &dead {
            if let Some(p) = self.peers.get(&k) {
                if p.flags >= self.cfg.flag_log_threshold {
                    logged_keys.push(k);
                }
            }
        }
        for k in logged_keys {
            self.emit(EventKind::Log, Some(k), now, "peer left".to_string());
        }
        for k in dead {
            self.peers.remove(&k);
            self.members_lost = true;
            self.emit(EventKind::PeerExpire, Some(k), now, String::new());
        }
        if self.peers.is_empty() {
            self.end_session(now, "all peers quiet");
        }
    }

    pub fn reset(&mut self, now: f64) {
        self.end_session(now, "manual reset");
    }

    pub fn active_peers(&self) -> Vec<&PeerStats> {
        let mut list: Vec<&PeerStats> = self.peers.values().collect();
        list.sort_by_key(|p| p.order);
        list
    }

    pub fn snapshots(&self, now: f64) -> Vec<PeerSnapshot> {
        self.active_peers()
            .into_iter()
            .map(|p| p.snapshot(now, &self.cfg))
            .collect()
    }

    // ------------------------------------------------------------ spectator corroboration

    fn spectator_check_on(&self) -> bool {
        match self.cfg.spectator_check {
            SpectatorCheck::On => true,
            SpectatorCheck::Off => false,
            SpectatorCheck::Auto => self.peers.len() >= 2,
        }
    }

    fn others_sent_during(&self, me: PeerKey, start: f64, end: f64) -> bool {
        let margin = self.tick_ms() / 1000.0;
        let lo = start + margin;
        let hi = end - margin;
        if hi <= lo {
            return false;
        }
        for (&k, p) in &self.peers {
            if k == me {
                continue;
            }
            for &ts in p.recent_arrivals.iter().rev() {
                if ts < lo {
                    break;
                }
                if ts <= hi {
                    return true;
                }
            }
        }
        false
    }

    // ------------------------------------------------------------ packet ingestion

    pub fn on_packet(&mut self, now: f64, key: PeerKey, payload: &[u8]) -> Option<&PeerStats> {
        let hdr = protocol::parse(
            payload,
            &self.cfg.pia_magic,
            self.cfg.require_magic,
            self.cfg.sequence_offset,
            self.cfg.sequence_size,
            self.cfg.sequence_endian,
        );
        if !hdr.is_pia {
            self.ignored += 1;
            return None;
        }

        self.tick(now);

        if !self.peers.contains_key(&key) {
            if self.session_start.is_none() {
                self.start_session(now, "new game");
            } else {
                let stale_cut = self.cfg.new_peer_stale_sec;
                let has_stale = self
                    .peers
                    .values()
                    .any(|q| now - q.last_seen > stale_cut);
                if self.members_lost || has_stale {
                    let keep: Vec<(PeerKey, f64)> = self
                        .peers
                        .values()
                        .filter(|q| now - q.last_seen <= stale_cut)
                        .map(|q| (q.key, q.last_seen))
                        .collect();
                    self.start_session(now, "lobby changed");
                    for (k, last_seen) in keep {
                        self.add_peer(k, last_seen);
                    }
                }
            }
            self.add_peer(key, now);
            self.account(key, now, hdr, payload.len(), true);
            return self.peers.get(&key);
        }

        // Exact duplicate check
        if let Some(seq) = hdr.seq {
            if let Some(p) = self.peers.get_mut(&key) {
                if p.last_seq == Some(seq) {
                    p.dups += 1;
                    return self.peers.get(&key);
                }
            }
        }

        self.account(key, now, hdr, payload.len(), false);
        self.peers.get(&key)
    }

    fn add_peer(&mut self, key: PeerKey, now: f64) {
        self.order_counter += 1;
        let p = PeerStats::new(key, now, self.order_counter);
        self.peers.insert(key, p);
        self.emit(EventKind::PeerJoin, Some(key), now, String::new());
    }

    fn account(&mut self, key: PeerKey, now: f64, hdr: protocol::PiaHeader, size: usize, first: bool) {
        let late_thresh = self.late_ms();
        let flag_thresh = self.flag_gap_ms();
        let spec_check = self.spectator_check_on();

        let (prev_seen, delta_ms) = {
            let p = self.peers.get(&key).expect("peer must exist");
            (p.last_seen, (now - p.last_seen) * 1000.0)
        };

        let corroborated = if !first && delta_ms > flag_thresh {
            !spec_check || self.others_sent_during(key, prev_seen, now)
        } else {
            false
        };

        let mut emit_flag = None;
        let mut emit_log = false;
        let mut unparsed = false;

        if !first && delta_ms < 1000.0 {
            if self.deltas_all.len() >= MAX_DELTAS_ALL {
                self.deltas_all.pop_front();
            }
            self.deltas_all.push_back(delta_ms);
        }

        let seq_size = self.cfg.sequence_size;
        let seq_resync = self.cfg.seq_resync;
        let flag_log_threshold = self.cfg.flag_log_threshold;

        if let Some(p) = self.peers.get_mut(&key) {
            p.last_size = size;
            p.version = hdr.version;

            if !first {
                if p.deltas_last5.len() >= 5 {
                    p.deltas_last5.pop_front();
                }
                p.deltas_last5.push_back(delta_ms);
                p.total_delta_ms += delta_ms;

                if delta_ms > late_thresh {
                    p.late += 1;
                    p.late_times.push_back(now);
                }

                if delta_ms > flag_thresh && corroborated {
                    p.flags += 1;
                    p.flag_times.push_back(now);
                    emit_flag = Some(format!("{delta_ms:.0}ms gap"));
                    if p.flags == flag_log_threshold && !p.logged {
                        p.logged = true;
                        emit_log = true;
                    }
                }
            }

            match hdr.seq {
                None => unparsed = true,
                Some(seq) => match p.last_seq {
                    None => p.last_seq = Some(seq),
                    Some(prev) => {
                        let d = protocol::seq_distance(prev, seq, seq_size);
                        if d.abs() > seq_resync {
                            p.last_seq = Some(seq);
                        } else if d != 1 {
                            p.ooo += 1;
                            p.ooo_times.push_back(now);
                            if d > 1 {
                                p.lost += (d - 1) as u64;
                                p.last_seq = Some(seq);
                            }
                        } else {
                            p.last_seq = Some(seq);
                        }
                    }
                },
            }

            p.packets += 1;
            p.last_seen = now;
            if p.recent_arrivals.len() >= MAX_RECENT_ARRIVALS {
                p.recent_arrivals.pop_front();
            }
            p.recent_arrivals.push_back(now);
        }

        if unparsed {
            self.unparsed_seq += 1;
        }
        if let Some(detail) = emit_flag {
            self.emit(EventKind::Flag, Some(key), now, detail);
        }
        if emit_log {
            self.emit(
                EventKind::Log,
                Some(key),
                now,
                "threshold reached".to_string(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: f64 = 1000.0 / 60.0;

    fn pia(seq: u16, size: usize) -> Vec<u8> {
        let mut buf = vec![0u8; size.max(16)];
        buf[..4].copy_from_slice(&protocol::PIA_MAGIC);
        buf[4] = 0x80 | 13; // Pia header version 13 (offset 0x9)
        buf[9..11].copy_from_slice(&seq.to_be_bytes());
        buf
    }

    struct Stream {
        key: PeerKey,
        t: f64,
        seq: u16,
    }

    impl Stream {
        fn new(ip: [u8; 4], port: u16, t: f64, seq: u16) -> Self {
            Self {
                key: PeerKey::new(ip, port),
                t,
                seq,
            }
        }

        fn send(&mut self, mon: &mut Monitor, n: usize, interval_ms: f64, size: usize) {
            for _ in 0..n {
                self.t += interval_ms / 1000.0;
                self.seq = protocol::next_seq(self.seq as u32, 2) as u16;
                let pkt = pia(self.seq, size);
                mon.on_packet(self.t, self.key, &pkt);
            }
        }
    }

    fn interleave(mon: &mut Monitor, streams: &mut [Stream], n: usize) {
        for _ in 0..n {
            for s in streams.iter_mut() {
                s.send(mon, 1, TICK, 120);
            }
        }
    }

    fn make_mon() -> Monitor {
        Monitor::new(Config::default()).with_event_recording(true)
    }

    #[test]
    fn test_steady_stream_is_clean() {
        let mut mon = make_mon();
        let mut a = Stream::new([203, 0, 113, 10], 50000, 1000.0, 100);
        a.send(&mut mon, 300, TICK, 120);
        let p = mon.peers.get(&a.key).unwrap();
        assert_eq!((p.flags, p.late, p.ooo), (0, 0, 0));
        assert!((p.avg_last5_ms().unwrap() - TICK).abs() < 0.01);
        assert!((p.avg_all_ms().unwrap() - TICK).abs() < 0.01);
        assert_eq!(p.last_size, 120);
    }

    #[test]
    fn test_gap_is_flagged() {
        let mut mon = make_mon();
        let mut a = Stream::new([203, 0, 113, 10], 50000, 1000.0, 100);
        a.send(&mut mon, 60, TICK, 120);
        a.send(&mut mon, 1, 250.0, 120);
        assert_eq!(mon.peers[&a.key].flags, 1);
        assert_eq!(mon.peers[&a.key].late, 1);
        a.send(&mut mon, 60, TICK, 120);
        assert_eq!(mon.peers[&a.key].flags, 1);
    }

    #[test]
    fn test_late_but_not_flagged() {
        let mut mon = make_mon();
        let mut a = Stream::new([203, 0, 113, 10], 50000, 1000.0, 100);
        a.send(&mut mon, 60, TICK, 120);
        a.send(&mut mon, 1, 45.0, 120);
        assert_eq!(mon.peers[&a.key].late, 1);
        assert_eq!(mon.peers[&a.key].flags, 0);
    }

    #[test]
    fn test_adjust_hotkey_moves_flag_gap() {
        let mut mon = make_mon();
        let g0 = mon.flag_gap_ms();
        mon.change_adjust(1);
        assert!((mon.flag_gap_ms() - (g0 + 5.0)).abs() < 1e-9);
        mon.change_adjust(-1);
        mon.change_adjust(-1);
        assert!((mon.flag_gap_ms() - (g0 - 5.0)).abs() < 1e-9);
    }

    #[test]
    fn test_out_of_order_and_loss() {
        let mut mon = make_mon();
        let mut a = Stream::new([203, 0, 113, 10], 50000, 1000.0, 100);
        a.send(&mut mon, 10, TICK, 120); // last seq 110
        let t = a.t;
        mon.on_packet(t + 0.016, a.key, &pia(112, 120)); // 111 missing -> O, lost 1
        mon.on_packet(t + 0.020, a.key, &pia(111, 120)); // late arrival -> O
        mon.on_packet(t + 0.033, a.key, &pia(113, 120));
        let p = &mon.peers[&a.key];
        assert_eq!(p.ooo, 2);
        assert_eq!(p.lost, 1);
        assert_eq!(p.last_seq, Some(113));
    }

    #[test]
    fn test_seq_rollover_not_out_of_order() {
        let mut mon = make_mon();
        let mut a = Stream::new([203, 0, 113, 10], 50000, 1000.0, 65530);
        a.send(&mut mon, 20, TICK, 120);
        assert_eq!(mon.peers[&a.key].ooo, 0);
    }

    #[test]
    fn test_seq_resync_on_reconnect() {
        let mut mon = make_mon();
        let mut a = Stream::new([203, 0, 113, 10], 50000, 1000.0, 100);
        a.send(&mut mon, 10, TICK, 120);
        a.seq = 40000;
        a.send(&mut mon, 5, TICK, 120);
        assert_eq!(mon.peers[&a.key].ooo, 0);
    }

    #[test]
    fn test_dq_window_counts() {
        let mut mon = make_mon();
        let mut a = Stream::new([203, 0, 113, 10], 50000, 1000.0, 100);
        for _ in 0..10 {
            a.send(&mut mon, 5, TICK, 120);
            a.send(&mut mon, 1, 200.0, 120);
        }
        let dq = mon.peers[&a.key].dq_warning(a.t, &mon.cfg);
        assert_eq!(dq.flags_in_window, 10);
        assert!(dq.is_dq_level());

        let dq_later = mon.peers[&a.key].dq_warning(a.t + 61.0, &mon.cfg);
        assert_eq!(dq_later.flags_in_window, 0);
        assert!(!dq_later.is_dq_level());
    }

    #[test]
    fn test_flaglog_event_at_threshold() {
        let mut mon = make_mon();
        let mut a = Stream::new([203, 0, 113, 10], 50000, 1000.0, 100);
        for _ in 0..mon.cfg.flag_log_threshold {
            a.send(&mut mon, 5, TICK, 120);
            a.send(&mut mon, 1, 200.0, 120);
        }
        let logs: Vec<_> = mon
            .events
            .iter()
            .filter(|e| e.kind == EventKind::Log)
            .collect();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].detail, "threshold reached");
        assert_eq!(mon.flag_log.len(), 1);
    }

    #[test]
    fn test_non_pia_ignored() {
        let mut mon = make_mon();
        let key = PeerKey::new([203, 0, 113, 10], 53);
        assert!(mon.on_packet(1.0, key, &[0x12, 0x34, 0x56, 0x78, 0, 0, 0, 0]).is_none());
        assert!(mon.active_peers().is_empty());
        assert_eq!(mon.ignored, 1);
    }

    #[test]
    fn test_spectator_flags_only_when_other_peer_still_sending() {
        let mut mon = make_mon();
        let mut streams = [
            Stream::new([203, 0, 113, 10], 50000, 1000.0, 100),
            Stream::new([198, 51, 100, 20], 50000, 1000.005, 100),
        ];
        interleave(&mut mon, &mut streams, 60);
        streams[1].send(&mut mon, 15, TICK, 120); // B keeps sending for 250ms
        streams[0].send(&mut mon, 1, 250.0, 120); // A was silent -> A's fault
        assert_eq!(mon.peers[&streams[0].key].flags, 1);
        assert_eq!(mon.peers[&streams[1].key].flags, 0);
    }

    #[test]
    fn test_spectator_no_flag_when_everyone_silent() {
        let mut mon = make_mon();
        let mut streams = [
            Stream::new([203, 0, 113, 10], 50000, 1000.0, 100),
            Stream::new([198, 51, 100, 20], 50000, 1000.005, 100),
        ];
        interleave(&mut mon, &mut streams, 60);
        streams[0].send(&mut mon, 1, 300.0, 120);
        streams[1].send(&mut mon, 1, 300.0, 120);
        assert_eq!(mon.peers[&streams[0].key].flags, 0);
        assert_eq!(mon.peers[&streams[1].key].flags, 0);
        assert_eq!(mon.peers[&streams[0].key].late, 1);
    }

    #[test]
    fn test_exact_duplicates_ignored() {
        let mut mon = make_mon();
        let mut a = Stream::new([203, 0, 113, 10], 50000, 1000.0, 100);
        a.send(&mut mon, 10, TICK, 120);
        mon.on_packet(a.t + 0.0001, a.key, &pia(a.seq, 120));
        let p = &mon.peers[&a.key];
        assert_eq!(p.dups, 1);
        assert_eq!(p.ooo, 0);
        assert_eq!(p.packets, 10);
    }

    #[test]
    fn test_peer_expires_and_session_ends() {
        let mut mon = make_mon();
        let mut a = Stream::new([203, 0, 113, 10], 50000, 1000.0, 100);
        a.send(&mut mon, 30, TICK, 120);
        mon.tick(a.t + mon.cfg.peer_timeout_sec - 0.5);
        assert_eq!(mon.active_peers().len(), 1);
        mon.tick(a.t + mon.cfg.peer_timeout_sec + 0.1);
        assert!(mon.active_peers().is_empty());
        let n = mon.events.len();
        assert_eq!(mon.events[n - 2].kind, EventKind::PeerExpire);
        assert_eq!(mon.events[n - 1].kind, EventKind::SessionEnd);
    }

    #[test]
    fn test_spectate_two_then_new_arena_after_timeout() {
        let mut mon = make_mon();
        let mut streams = [
            Stream::new([203, 0, 113, 10], 50000, 1000.0, 100),
            Stream::new([198, 51, 100, 20], 50000, 1000.003, 100),
        ];
        interleave(&mut mon, &mut streams, 300);
        for _ in 0..3 {
            streams[1].send(&mut mon, 15, TICK, 120);
            streams[0].send(&mut mon, 1, 250.0, 120);
        }
        assert_eq!(mon.peers[&streams[0].key].flags, 3);
        let sid = mon.session_id;
        let left = streams[0].t.max(streams[1].t);
        for i in 0..40 {
            mon.tick(left + (i as f64) * 0.25);
        }
        assert!(mon.active_peers().is_empty());
        let mut c = Stream::new([192, 0, 2, 30], 50123, left + 10.0, 100);
        c.send(&mut mon, 120, TICK, 120);
        assert_eq!(mon.active_peers().len(), 1);
        assert_eq!(mon.active_peers()[0].key, c.key);
        assert_eq!(mon.session_id, sid + 1);
        assert_eq!(mon.peers[&c.key].flags, 0);
        assert_eq!(mon.peers[&c.key].packets, 120);
    }

    #[test]
    fn test_new_arena_before_timeout() {
        let mut mon = make_mon();
        let mut streams = [
            Stream::new([203, 0, 113, 10], 50000, 1000.0, 100),
            Stream::new([198, 51, 100, 20], 50000, 1000.003, 100),
        ];
        interleave(&mut mon, &mut streams, 300);
        let sid = mon.session_id;
        let mut c = Stream::new([192, 0, 2, 30], 50000, streams[0].t.max(streams[1].t) + 2.0, 100);
        c.send(&mut mon, 1, TICK, 120);
        assert_eq!(mon.active_peers().len(), 1);
        assert_eq!(mon.active_peers()[0].key, c.key);
        assert_eq!(mon.session_id, sid + 1);
        c.send(&mut mon, 60, TICK, 120);
        assert_eq!(mon.active_peers()[0].packets, 61);
    }

    #[test]
    fn test_arena_rotation_keeps_staying_player_with_fresh_stats() {
        let mut mon = make_mon();
        let mut streams = [
            Stream::new([203, 0, 113, 10], 50000, 1000.0, 100),
            Stream::new([198, 51, 100, 20], 50000, 1000.003, 100),
        ];
        interleave(&mut mon, &mut streams, 200);
        let sid = mon.session_id;
        let n = ((mon.cfg.peer_timeout_sec + 0.5) * 60.0) as usize;
        streams[0].send(&mut mon, n, TICK, 120);
        assert_eq!(mon.active_peers().len(), 1);
        let c = Stream::new([192, 0, 2, 30], 50000, streams[0].t + 0.002, 100);
        let mut pair = [
            Stream::new([203, 0, 113, 10], 50000, streams[0].t, streams[0].seq),
            c,
        ];
        interleave(&mut mon, &mut pair, 10);
        assert_eq!(mon.active_peers().len(), 2);
        assert_eq!(mon.session_id, sid + 1);
        assert!(mon.peers[&pair[0].key].packets <= 11);
    }

    #[test]
    fn test_config_roundtrip() {
        let mut cfg = Config::default();
        cfg.adjust = -15;
        cfg.mode = DisplayMode::Tournament;
        cfg.peer_timeout_sec = 5.0;
        let kv = cfg.to_kv();
        let parsed = Config::parse_kv(&kv);
        assert_eq!(parsed.adjust, -15);
        assert_eq!(parsed.mode, DisplayMode::Tournament);
        assert!((parsed.peer_timeout_sec - 5.0).abs() < 1e-9);
    }

    #[test]
    fn test_start_visible_defaults_hidden_and_parses() {
        assert!(!Config::default().start_visible);
        assert!(Config::parse_kv("start_visible=true
").start_visible);
        assert!(!Config::parse_kv("start_visible=false
").start_visible);
        let mut cfg = Config::default();
        cfg.start_visible = true;
        assert!(Config::parse_kv(&cfg.to_kv()).start_visible);
    }
}
