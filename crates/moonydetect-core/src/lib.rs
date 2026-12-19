//! Core MoonyDetect packet-tracking and lag-detection engine.
//!
//! Pure Rust with zero Switch or OS dependencies so the entire protocol parser,
//! flagging engine, spectator corroboration, and stale-session expiry logic can
//! be thoroughly unit-tested on the host.

pub mod config;
pub mod monitor;
pub mod protocol;

pub use config::{Config, DisplayMode, Endian, SequenceOffset, SpectatorCheck, TickMode};
pub use monitor::{
    DqWarning, Event, EventKind, FlagLogEntry, Monitor, PeerKey, PeerSnapshot, PeerStats,
};
pub use protocol::{auto_seq_offset, header_version, next_seq, parse, seq_distance, PiaHeader, PIA_MAGIC};
