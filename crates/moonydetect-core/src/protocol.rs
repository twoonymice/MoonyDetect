//! Nintendo PIA packet header parsing.
//!
//! Reference: kinnay/NintendoClients wiki ("Pia Protocol").
//! Every PIA UDP datagram begins with the unencrypted 4-byte magic `32 AB 98 64`.
//! The header carries a 16-bit packet id that increments by 1 per packet per
//! connection, skipping 0 on rollover (`65535 -> 1`).

use crate::config::{Endian, SequenceOffset};

pub const PIA_MAGIC: [u8; 4] = [0x32, 0xAB, 0x98, 0x64];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PiaHeader {
    pub is_pia: bool,
    pub version: Option<u8>,
    pub encrypted: Option<bool>,
    /// Sequence/packet ID (`None` when connection id / packet id is 0 or unparseable).
    pub seq: Option<u32>,
    pub seq_offset: Option<usize>,
}

pub fn header_version(payload: &[u8]) -> Option<u8> {
    let b = *payload.get(4)?;
    if b == 1 || b == 2 {
        Some(b)
    } else {
        Some(b & 0x7F)
    }
}

pub fn auto_seq_offset(version: Option<u8>) -> Option<usize> {
    match version? {
        1 | 2 | 3 | 4 | 5 => Some(0x6),
        9 => Some(0xD),
        11 | 12 | 13 => Some(0x9),
        15 | 16 => Some(0xA),
        _ => None,
    }
}

pub fn parse(
    payload: &[u8],
    magic: &[u8; 4],
    require_magic: bool,
    seq_offset: SequenceOffset,
    seq_size: usize,
    endian: Endian,
) -> PiaHeader {
    let is_pia = payload.len() >= magic.len() && &payload[..magic.len()] == magic;
    if require_magic && !is_pia {
        return PiaHeader {
            is_pia: false,
            version: None,
            encrypted: None,
            seq: None,
            seq_offset: None,
        };
    }

    let version = if is_pia { header_version(payload) } else { None };
    let encrypted = match version {
        Some(1) => Some(false),
        Some(2) => Some(true),
        _ if is_pia && payload.len() > 4 => Some((payload[4] & 0x80) != 0),
        _ => None,
    };

    let off = match seq_offset {
        SequenceOffset::Fixed(o) => Some(o),
        SequenceOffset::Auto => auto_seq_offset(version),
    };

    let mut seq = None;
    if let Some(o) = off {
        if seq_size > 0 && seq_size <= 4 && payload.len() >= o + seq_size {
            let slice = &payload[o..o + seq_size];
            let raw = read_uint(slice, endian);
            // Packet ID 0 is reserved (connection id 0 / addressed packet)
            if raw != 0 {
                seq = Some(raw);
            }
        }
    }

    PiaHeader {
        is_pia: is_pia || !require_magic,
        version,
        encrypted,
        seq,
        seq_offset: off,
    }
}

fn read_uint(bytes: &[u8], endian: Endian) -> u32 {
    match (bytes.len(), endian) {
        (1, _) => bytes[0] as u32,
        (2, Endian::Big) => u16::from_be_bytes([bytes[0], bytes[1]]) as u32,
        (2, Endian::Little) => u16::from_le_bytes([bytes[0], bytes[1]]) as u32,
        (4, Endian::Big) => u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        (4, Endian::Little) => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        _ => 0,
    }
}

pub fn next_seq(seq: u32, size: usize) -> u32 {
    let top: u64 = (1u64 << (8 * size.min(4))) - 1;
    if (seq as u64) >= top {
        1
    } else {
        seq + 1
    }
}

/// Signed distance from `prev` to `cur` in the `1..=max` ring (0 is skipped).
pub fn seq_distance(prev: u32, cur: u32, size: usize) -> i32 {
    let mod_val: i64 = (1i64 << (8 * size.min(4))) - 1; // 65535 for 2-byte ids
    let a = (prev as i64) - 1;
    let b = (cur as i64) - 1;
    let mut d = (b - a).rem_euclid(mod_val);
    if d > mod_val / 2 {
        d -= mod_val;
    }
    d as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_pia(seq: u16, ver: u8) -> Vec<u8> {
        let mut buf = vec![0u8; 40];
        buf[..4].copy_from_slice(&PIA_MAGIC);
        buf[4] = if ver == 1 || ver == 2 { ver } else { 0x80 | ver };
        let off = auto_seq_offset(Some(ver)).unwrap_or(0x9);
        buf[off..off + 2].copy_from_slice(&seq.to_be_bytes());
        buf
    }

    #[test]
    fn test_magic_required() {
        let zeros = [0u8; 20];
        assert!(
            !parse(&zeros, &PIA_MAGIC, true, SequenceOffset::Auto, 2, Endian::Big).is_pia
        );
        let p = make_pia(5, 13);
        assert!(parse(&p, &PIA_MAGIC, true, SequenceOffset::Auto, 2, Endian::Big).is_pia);
    }

    #[test]
    fn test_auto_offsets_by_version() {
        let cases = [
            (1u8, 0x6usize),
            (3, 0x6),
            (5, 0x6),
            (9, 0xD),
            (11, 0x9),
            (13, 0x9),
            (15, 0xA),
            (16, 0xA),
        ];
        for (ver, expected_off) in cases {
            let p = make_pia(1234, ver);
            let h = parse(&p, &PIA_MAGIC, true, SequenceOffset::Auto, 2, Endian::Big);
            assert_eq!(h.version, Some(ver));
            assert_eq!(h.seq, Some(1234));
            assert_eq!(h.seq_offset, Some(expected_off));
        }
    }

    #[test]
    fn test_override_offset_and_zero_id() {
        let mut p = make_pia(77, 13);
        p[20..22].copy_from_slice(&9u16.to_be_bytes());
        let h = parse(&p, &PIA_MAGIC, true, SequenceOffset::Fixed(20), 2, Endian::Big);
        assert_eq!(h.seq, Some(9));

        let z = make_pia(0, 13);
        let hz = parse(&z, &PIA_MAGIC, true, SequenceOffset::Auto, 2, Endian::Big);
        assert_eq!(hz.seq, None);
    }

    #[test]
    fn test_rollover_skips_zero() {
        assert_eq!(next_seq(65535, 2), 1);
        assert_eq!(seq_distance(65535, 1, 2), 1);
        assert_eq!(seq_distance(65534, 1, 2), 2);
        assert_eq!(seq_distance(10, 9, 2), -1);
    }
}
