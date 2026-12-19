//! Configuration for MoonyDetect.
//!
//! Plain `key=value` format, readable and editable on a PC or the SD card
//! (`key=value` format, unknown keys ignored).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
    /// Compact in-game HUD: per-player F/L/O/P/D/T/t + Adj header.
    Normal,
    /// Full tournament HUD: named players, 60s rolling DQ breakdown, and live flag log.
    Tournament,
}

impl DisplayMode {
    pub fn label(self) -> &'static str {
        match self {
            DisplayMode::Normal => "NORMAL",
            DisplayMode::Tournament => "TOURNAMENT",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            DisplayMode::Normal => DisplayMode::Tournament,
            DisplayMode::Tournament => DisplayMode::Normal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TickMode {
    Auto,
    FixedMs(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpectatorCheck {
    /// Apply spectator corroboration automatically when 2+ peers are active.
    Auto,
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SequenceOffset {
    Auto,
    Fixed(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endian {
    Big,
    Little,
}

#[derive(Debug, Clone)]
pub struct Config {
    // --- flagging ---
    /// `Adj`: ms added to the flag gap threshold (hotkeys move it by `adjust_step`).
    pub adjust: i32,
    pub adjust_step: i32,
    /// Flags needed before a player is written to the flag log.
    pub flag_log_threshold: u32,
    /// Optional fixed base gap in ms before `Adj`; `None` means `flag_base_ticks * tick_ms`.
    pub flag_base_ms: Option<f64>,
    pub flag_base_ticks: f64,
    /// A packet is Late when it arrives more than `(1 + late_ticks) * tick_ms` after the previous one.
    pub late_ticks: f64,
    pub tick_mode: TickMode,
    pub spectator_check: SpectatorCheck,

    // --- session tracking (stale-spectator fix) ---
    /// Seconds without packets before a peer is expired and dropped.
    pub peer_timeout_sec: f64,
    /// If a new peer appears while an existing peer has been quiet for this long, start a new session.
    pub new_peer_stale_sec: f64,
    /// Sequence jump larger than this = peer reconnected; re-baseline instead of counting O.
    pub seq_resync: i32,

    // --- packet format ---
    pub pia_magic: [u8; 4],
    pub require_magic: bool,
    pub sequence_offset: SequenceOffset,
    pub sequence_size: usize,
    pub sequence_endian: Endian,

    // --- DQ thresholds (rolling window) ---
    pub window_seconds: f64,
    pub dq_flags: u32,
    pub dq_late: u32,
    pub dq_ooo: u32,

    // --- display ---
    pub mode: DisplayMode,
    pub show_ip: bool,
    /// Show the HUD as soon as the game boots. Default `false`: hidden until toggled.
    pub start_visible: bool,
    /// v1.2.0: optional home region label for rough distance estimates (e.g. `NJ, US`).
    pub home_region: String,
    /// v1.2.0: optional exact home coordinates (used before `home_region`).
    pub home_lat: Option<f64>,
    pub home_lon: Option<f64>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            adjust: -5,
            adjust_step: 5,
            flag_log_threshold: 5,
            flag_base_ms: None,
            flag_base_ticks: 6.0,
            late_ticks: 1.0,
            tick_mode: TickMode::Auto,
            spectator_check: SpectatorCheck::Auto,
            peer_timeout_sec: 4.0,
            new_peer_stale_sec: 1.5,
            seq_resync: 1000,
            pia_magic: crate::protocol::PIA_MAGIC,
            require_magic: true,
            sequence_offset: SequenceOffset::Auto,
            sequence_size: 2,
            sequence_endian: Endian::Big,
            window_seconds: 60.0,
            dq_flags: 10,
            dq_late: 100,
            dq_ooo: 50,
            mode: DisplayMode::Normal,
            show_ip: false,
            start_visible: false,
            home_region: String::new(),
            home_lat: None,
            home_lon: None,
        }
    }
}

impl Config {
    /// Parse a `key=value` config string (comments starting with `#` or `;` ignored).
    pub fn parse_kv(text: &str) -> Self {
        let mut cfg = Self::default();
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "adjust" => {
                    if let Ok(n) = val.parse::<i32>() {
                        cfg.adjust = n;
                    }
                }
                "adjust_step" => {
                    if let Ok(n) = val.parse::<i32>() {
                        if n > 0 {
                            cfg.adjust_step = n;
                        }
                    }
                }
                "flag_log_threshold" => {
                    if let Ok(n) = val.parse::<u32>() {
                        cfg.flag_log_threshold = n;
                    }
                }
                "flag_base_ms" => {
                    if val.eq_ignore_ascii_case("auto") || val.is_empty() {
                        cfg.flag_base_ms = None;
                    } else if let Ok(n) = val.parse::<f64>() {
                        cfg.flag_base_ms = Some(n);
                    }
                }
                "flag_base_ticks" => {
                    if let Ok(n) = val.parse::<f64>() {
                        cfg.flag_base_ticks = n;
                    }
                }
                "late_ticks" => {
                    if let Ok(n) = val.parse::<f64>() {
                        cfg.late_ticks = n;
                    }
                }
                "tick_ms" => {
                    if val.eq_ignore_ascii_case("auto") || val.is_empty() {
                        cfg.tick_mode = TickMode::Auto;
                    } else if let Ok(n) = val.parse::<f64>() {
                        if n > 0.0 {
                            cfg.tick_mode = TickMode::FixedMs(n);
                        }
                    }
                }
                "spectator_check" => match val.to_ascii_lowercase().as_str() {
                    "on" | "true" | "1" => cfg.spectator_check = SpectatorCheck::On,
                    "off" | "false" | "0" => cfg.spectator_check = SpectatorCheck::Off,
                    _ => cfg.spectator_check = SpectatorCheck::Auto,
                },
                "peer_timeout" => {
                    if let Ok(n) = val.parse::<f64>() {
                        if n > 0.0 {
                            cfg.peer_timeout_sec = n;
                        }
                    }
                }
                "new_peer_stale" => {
                    if let Ok(n) = val.parse::<f64>() {
                        if n > 0.0 {
                            cfg.new_peer_stale_sec = n;
                        }
                    }
                }
                "seq_resync" => {
                    if let Ok(n) = val.parse::<i32>() {
                        if n > 0 {
                            cfg.seq_resync = n;
                        }
                    }
                }
                "require_magic" => {
                    cfg.require_magic = parse_bool(val);
                }
                "sequence_offset" => {
                    if val.eq_ignore_ascii_case("auto") || val.is_empty() {
                        cfg.sequence_offset = SequenceOffset::Auto;
                    } else if let Ok(n) = parse_usize_hex_or_dec(val) {
                        cfg.sequence_offset = SequenceOffset::Fixed(n);
                    }
                }
                "sequence_size" => {
                    if let Ok(n) = val.parse::<usize>() {
                        if n == 1 || n == 2 || n == 4 {
                            cfg.sequence_size = n;
                        }
                    }
                }
                "sequence_endian" => {
                    if val.eq_ignore_ascii_case("little") {
                        cfg.sequence_endian = Endian::Little;
                    } else {
                        cfg.sequence_endian = Endian::Big;
                    }
                }
                "window_seconds" => {
                    if let Ok(n) = val.parse::<f64>() {
                        if n > 0.0 {
                            cfg.window_seconds = n;
                        }
                    }
                }
                "dq_flags" => {
                    if let Ok(n) = val.parse::<u32>() {
                        cfg.dq_flags = n;
                    }
                }
                "dq_late" => {
                    if let Ok(n) = val.parse::<u32>() {
                        cfg.dq_late = n;
                    }
                }
                "dq_ooo" => {
                    if let Ok(n) = val.parse::<u32>() {
                        cfg.dq_ooo = n;
                    }
                }
                "mode" => {
                    if val.eq_ignore_ascii_case("tournament") {
                        cfg.mode = DisplayMode::Tournament;
                    } else {
                        cfg.mode = DisplayMode::Normal;
                    }
                }
                "show_full_ip" | "show_ip" => {
                    cfg.show_ip = parse_bool(val);
                }
                "start_visible" => {
                    cfg.start_visible = parse_bool(val);
                }
                "home_region" => {
                    let v: String = val.chars().filter(|c| !c.is_control()).take(40).collect();
                    cfg.home_region = v.trim().to_string();
                }
                "home_lat" => {
                    cfg.home_lat = val.parse::<f64>().ok().filter(|v| v.is_finite() && (-90.0..=90.0).contains(v));
                }
                "home_lon" => {
                    cfg.home_lon = val.parse::<f64>().ok().filter(|v| v.is_finite() && (-180.0..=180.0).contains(v));
                }
                _ => {}
            }
        }
        cfg
    }

    pub fn to_kv(&self) -> String {
        let mut out = String::new();
        out.push_str("# MoonyDetect Switch config
");
        out.push_str(&format!("adjust={}
", self.adjust));
        out.push_str(&format!("adjust_step={}
", self.adjust_step));
        out.push_str(&format!("flag_log_threshold={}
", self.flag_log_threshold));
        match self.flag_base_ms {
            Some(ms) => out.push_str(&format!("flag_base_ms={ms}
")),
            None => out.push_str("flag_base_ms=auto
"),
        }
        out.push_str(&format!("flag_base_ticks={}
", self.flag_base_ticks));
        out.push_str(&format!("late_ticks={}
", self.late_ticks));
        match self.tick_mode {
            TickMode::Auto => out.push_str("tick_ms=auto
"),
            TickMode::FixedMs(ms) => out.push_str(&format!("tick_ms={ms}
")),
        }
        out.push_str(&format!(
            "spectator_check={}
",
            match self.spectator_check {
                SpectatorCheck::Auto => "auto",
                SpectatorCheck::On => "on",
                SpectatorCheck::Off => "off",
            }
        ));
        out.push_str(&format!("peer_timeout={}
", self.peer_timeout_sec));
        out.push_str(&format!("new_peer_stale={}
", self.new_peer_stale_sec));
        out.push_str(&format!("seq_resync={}
", self.seq_resync));
        out.push_str(&format!("require_magic={}
", self.require_magic));
        match self.sequence_offset {
            SequenceOffset::Auto => out.push_str("sequence_offset=auto
"),
            SequenceOffset::Fixed(off) => out.push_str(&format!("sequence_offset=0x{off:x}
")),
        }
        out.push_str(&format!("sequence_size={}
", self.sequence_size));
        out.push_str(&format!(
            "sequence_endian={}
",
            match self.sequence_endian {
                Endian::Big => "big",
                Endian::Little => "little",
            }
        ));
        out.push_str(&format!("window_seconds={}
", self.window_seconds));
        out.push_str(&format!("dq_flags={}
", self.dq_flags));
        out.push_str(&format!("dq_late={}
", self.dq_late));
        out.push_str(&format!("dq_ooo={}
", self.dq_ooo));
        out.push_str(&format!("mode={}
", self.mode.label().to_ascii_lowercase()));
        out.push_str(&format!("show_ip={}
", self.show_ip));
        out.push_str(&format!("start_visible={}
", self.start_visible));
        out.push_str("# Optional (v1.2.0): home location for rough GeoIP distance estimates.
");
        out.push_str("# home_region=NJ, US   or   home_lat=40.7  home_lon=-74.0
");
        out.push_str(&format!("home_region={}
", self.home_region));
        if let (Some(lat), Some(lon)) = (self.home_lat, self.home_lon) {
            out.push_str(&format!("home_lat={lat}
home_lon={lon}
"));
        }
        out
    }
}

fn parse_bool(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on" | "y"
    )
}

fn parse_usize_hex_or_dec(s: &str) -> Result<usize, std::num::ParseIntError> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        usize::from_str_radix(hex, 16)
    } else {
        s.parse::<usize>()
    }
}

impl fmt::Display for DisplayMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}
