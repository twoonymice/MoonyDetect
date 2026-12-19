//! Offline GeoIP lookup for MoonyDetect (v1.2.0).
//!
//! Reads the compact `geoip.bin` (format "MDGP" v2, built by `scripts/build_geoip.py`
//! from DB-IP City Lite, CC BY 4.0) fully in memory and answers State/Region + Country
//! labels such as `NJ, US`, `ON, CA`, `Tokyo, JP` with an O(log N) block binary search
//! plus a short decode of at most 64 records.
//!
//! Every read is bounds-checked: a missing, truncated, or corrupt file yields `None`
//! from [`GeoIpDb::parse`] and the HUD simply shows `--`. No network calls.

/// Largest geoip.bin accepted (defensive cap).
pub const MAX_GEOIP_BYTES: usize = 16 * 1024 * 1024;
const HEADER_LEN: usize = 40;
const NO_COORD: i16 = -32768;
const MAX_LABEL_LEN: usize = 64;

/// Label for private / loopback / link-local addresses.
pub const LAN: &str = "LAN";
/// Label when nothing is known.
pub const UNKNOWN: &str = "--";

#[derive(Debug, Clone)]
struct Region {
    label: String,
    lat: Option<f64>,
    lon: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct GeoIpDb {
    data: Vec<u8>,
    records: usize,
    block_records: usize,
    block_count: usize,
    blocks_off: usize,
    regions: Vec<Region>,
}

fn rd_u16(d: &[u8], off: usize) -> Option<u16> {
    let b = d.get(off..off.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}
fn rd_i16(d: &[u8], off: usize) -> Option<i16> {
    rd_u16(d, off).map(|v| v as i16)
}
fn rd_u32(d: &[u8], off: usize) -> Option<u32> {
    let b = d.get(off..off.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub fn ip_to_u32(ip: [u8; 4]) -> u32 {
    u32::from_be_bytes(ip)
}

/// True for addresses that are never geolocated (RFC 1918, loopback, link-local,
/// CGNAT 100.64/10, 0/8, broadcast/multicast/reserved).
pub fn is_local_or_reserved(ip: [u8; 4]) -> bool {
    let [a, b, _, _] = ip;
    a == 0
        || a == 10
        || a == 127
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && b == 168)
        || (a == 169 && b == 254)
        || (a == 100 && (64..=127).contains(&b))
        || a >= 224
}

impl GeoIpDb {
    /// Parse and validate a geoip.bin image. Returns `None` on any inconsistency.
    pub fn parse(bytes: &[u8]) -> Option<GeoIpDb> {
        if bytes.len() < HEADER_LEN || bytes.len() > MAX_GEOIP_BYTES {
            return None;
        }
        if &bytes[0..4] != b"MDGP" || rd_u16(bytes, 4)? != 2 {
            return None;
        }
        let records = rd_u32(bytes, 8)? as usize;
        let region_count = rd_u32(bytes, 12)? as usize;
        let block_records = rd_u16(bytes, 16)? as usize;
        let block_count = rd_u32(bytes, 20)? as usize;
        let blocks_off = rd_u32(bytes, 24)? as usize;
        let data_off = rd_u32(bytes, 28)? as usize;
        let regions_off = rd_u32(bytes, 32)? as usize;
        let file_size = rd_u32(bytes, 36)? as usize;
        if file_size != bytes.len()
            || records == 0
            || region_count == 0
            || region_count > 65536
            || block_records == 0
            || block_records > 4096
            || block_count != records.div_ceil(block_records)
            || blocks_off < HEADER_LEN
        {
            return None;
        }
        let blocks_end = blocks_off.checked_add(block_count.checked_mul(8)?)?;
        if blocks_end > bytes.len() || data_off < blocks_end || regions_off < data_off {
            return None;
        }
        let regions_end = regions_off.checked_add(region_count.checked_mul(10)?)?;
        if regions_end > bytes.len() {
            return None;
        }
        // Block index must be strictly increasing in start IP and offsets must be inside data.
        let mut prev_start: Option<u32> = None;
        for b in 0..block_count {
            let s = rd_u32(bytes, blocks_off + b * 8)?;
            let o = rd_u32(bytes, blocks_off + b * 8 + 4)? as usize;
            if o < data_off || o >= regions_off.max(data_off + 1) {
                return None;
            }
            if let Some(p) = prev_start {
                if s <= p {
                    return None;
                }
            }
            prev_start = Some(s);
        }
        if rd_u32(bytes, blocks_off)? != 0 {
            return None;
        }
        let mut regions = Vec::with_capacity(region_count);
        for i in 0..region_count {
            let base = regions_off + i * 10;
            let lo = rd_u32(bytes, base)? as usize;
            let ll = rd_u16(bytes, base + 4)? as usize;
            let la = rd_i16(bytes, base + 6)?;
            let ln = rd_i16(bytes, base + 8)?;
            let label = if ll == 0 {
                String::new()
            } else {
                if ll > MAX_LABEL_LEN || lo < regions_end {
                    return None;
                }
                let raw = bytes.get(lo..lo.checked_add(ll)?)?;
                let s = std::str::from_utf8(raw).ok()?;
                if s.chars().any(|c| c.is_control()) {
                    return None;
                }
                s.to_string()
            };
            let (lat, lon) = if la == NO_COORD || ln == NO_COORD {
                (None, None)
            } else {
                let (lat, lon) = (la as f64 / 100.0, ln as f64 / 100.0);
                if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
                    (None, None)
                } else {
                    (Some(lat), Some(lon))
                }
            };
            regions.push(Region { label, lat, lon });
        }
        Some(GeoIpDb {
            data: bytes.to_vec(),
            records,
            block_records,
            block_count,
            blocks_off,
            regions,
        })
    }

    pub fn range_count(&self) -> usize {
        self.records
    }

    pub fn region_count(&self) -> usize {
        self.regions.len().saturating_sub(1)
    }

    fn block_start(&self, b: usize) -> u32 {
        rd_u32(&self.data, self.blocks_off + b * 8).unwrap_or(0)
    }

    /// Region id for an IPv4 address (0 = unknown), or None if the data is malformed.
    fn region_id_for(&self, x: u32) -> Option<u16> {
        // Last block whose first start <= x.
        let (mut lo, mut hi) = (0usize, self.block_count);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.block_start(mid) <= x {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let b = lo.checked_sub(1)?;
        let mut pos = rd_u32(&self.data, self.blocks_off + b * 8 + 4)? as usize;
        let mut cur = self.block_start(b);
        let count = self.block_records.min(self.records - b * self.block_records);
        let mut best: Option<u16> = None;
        for j in 0..count {
            if j > 0 {
                let c = *self.data.get(pos)?;
                pos += 1;
                let delta: u32 = if c <= 0x7E {
                    (c as u32 + 1) * 256
                } else if c >= 0x80 {
                    c as u32 - 0x7F
                } else {
                    let tag = *self.data.get(pos)?;
                    pos += 1;
                    match tag {
                        1 => {
                            let q = rd_u16(&self.data, pos)? as u32;
                            pos += 2;
                            q * 256
                        }
                        2 => {
                            let d = rd_u16(&self.data, pos)? as u32;
                            pos += 2;
                            d
                        }
                        3 => {
                            let d = rd_u32(&self.data, pos)?;
                            pos += 4;
                            d
                        }
                        _ => return None,
                    }
                };
                if delta == 0 {
                    return None;
                }
                cur = cur.checked_add(delta)?;
            }
            let rid = rd_u16(&self.data, pos)?;
            pos += 2;
            if rid as usize >= self.regions.len() {
                return None;
            }
            if cur <= x {
                best = Some(rid);
            } else {
                break;
            }
        }
        best
    }

    /// Region label for a public IPv4 address, e.g. `NJ, US`. `None` if unknown.
    pub fn lookup(&self, ip: [u8; 4]) -> Option<&str> {
        let rid = self.region_id_for(ip_to_u32(ip))?;
        if rid == 0 {
            return None;
        }
        let l = &self.regions.get(rid as usize)?.label;
        if l.is_empty() {
            None
        } else {
            Some(l.as_str())
        }
    }

    /// Display label: `LAN` for local/reserved, the region, or `--`.
    pub fn label_for(&self, ip: [u8; 4]) -> String {
        if is_local_or_reserved(ip) {
            return LAN.to_string();
        }
        self.lookup(ip).unwrap_or(UNKNOWN).to_string()
    }

    /// Centroid (lat, lon) of a region label (case-insensitive), if known.
    pub fn centroid_of_label(&self, label: &str) -> Option<(f64, f64)> {
        let want = label.trim();
        self.regions
            .iter()
            .find(|r| !r.label.is_empty() && r.label.eq_ignore_ascii_case(want))
            .and_then(|r| Some((r.lat?, r.lon?)))
    }

    /// Centroid of the region containing `ip`.
    pub fn centroid_for_ip(&self, ip: [u8; 4]) -> Option<(f64, f64)> {
        let rid = self.region_id_for(ip_to_u32(ip))?;
        let r = self.regions.get(rid as usize)?;
        Some((r.lat?, r.lon?))
    }

    /// Centroid for a stored label; `LAN` has none.
    pub fn centroid_for_label_or_none(&self, label: &str) -> Option<(f64, f64)> {
        if label == LAN || label == UNKNOWN || label.is_empty() {
            return None;
        }
        self.centroid_of_label(label)
    }
}

/// Great-circle distance in miles.
pub fn distance_miles(a: (f64, f64), b: (f64, f64)) -> f64 {
    let r = 3958.8;
    let (la1, lo1) = (a.0.to_radians(), a.1.to_radians());
    let (la2, lo2) = (b.0.to_radians(), b.1.to_radians());
    let dlat = la2 - la1;
    let dlon = lo2 - lo1;
    let h = (dlat / 2.0).sin().powi(2) + la1.cos() * la2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * r * h.sqrt().clamp(0.0, 1.0).asin()
}

/// Rough distance text such as `~780 mi`.
pub fn distance_label(miles: f64) -> String {
    if !miles.is_finite() || miles < 0.0 {
        return String::new();
    }
    if miles < 10.0 {
        "~<10 mi".to_string()
    } else {
        let rounded = (miles / 10.0).round() * 10.0;
        format!("~{} mi", rounded as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db_bytes() -> Option<Vec<u8>> {
        let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../dist/geoip.bin");
        std::fs::read(p).ok()
    }

    #[test]
    fn real_db_known_lookups() {
        let Some(bytes) = db_bytes() else { eprintln!("dist/geoip.bin missing; skipped"); return };
        let db = GeoIpDb::parse(&bytes).expect("parse");
        assert!(db.range_count() > 1_000_000);
        assert_eq!(db.lookup([8, 8, 8, 8]), Some("CA, US"));
        assert_eq!(db.lookup([1, 1, 1, 1]), Some("New South Wales, AU"));
        assert_eq!(db.label_for([192, 168, 1, 20]), "LAN");
        assert_eq!(db.label_for([10, 0, 0, 5]), "LAN");
        assert_eq!(db.label_for([127, 0, 0, 1]), "LAN");
        assert_eq!(db.label_for([172, 16, 5, 5]), "LAN");
        assert_eq!(db.lookup([126, 0, 0, 1]), Some("Tokyo, JP"));
        assert_eq!(db.lookup([24, 114, 0, 1]), Some("ON, CA"));
        let nj = db.centroid_of_label("NJ, US").expect("NJ centroid");
        let ca = db.centroid_of_label("ca, us").expect("CA centroid");
        let d = distance_miles(nj, ca);
        assert!(d > 2300.0 && d < 2700.0, "NJ-CA distance {d}");
        assert_eq!(distance_label(d).starts_with('~'), true);
    }

    #[test]
    fn corrupt_or_truncated_never_panics() {
        assert!(GeoIpDb::parse(&[]).is_none());
        assert!(GeoIpDb::parse(b"MDGP").is_none());
        assert!(GeoIpDb::parse(&[0u8; 64]).is_none());
        let Some(bytes) = db_bytes() else { return };
        for cut in [10usize, 39, 40, 41, 1000, 50_000, bytes.len() / 2, bytes.len() - 1] {
            let _ = GeoIpDb::parse(&bytes[..cut]);
            assert!(GeoIpDb::parse(&bytes[..cut]).is_none(), "cut {cut}");
        }
        // Flip bytes throughout: parse may fail or succeed, but lookups must never panic.
        for stride in [1usize, 997, 65_537] {
            let mut b = bytes.clone();
            let mut i = 0;
            while i < b.len() {
                b[i] ^= 0xA5;
                i += stride;
            }
            if let Some(db) = GeoIpDb::parse(&b) {
                for k in 0..2000u32 {
                    let x = k.wrapping_mul(2_654_435_761);
                    let _ = db.label_for(x.to_be_bytes());
                }
            }
        }
        // Corrupt header fields
        let mut b = bytes.clone();
        b[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(GeoIpDb::parse(&b).is_none());
        let mut b = bytes.clone();
        b[4] = 9;
        assert!(GeoIpDb::parse(&b).is_none());
        let mut b = bytes.clone();
        b[0] = b'X';
        assert!(GeoIpDb::parse(&b).is_none());
    }

    #[test]
    fn distance_labels() {
        assert_eq!(distance_label(783.2), "~780 mi");
        assert_eq!(distance_label(3.0), "~<10 mi");
        assert_eq!(distance_miles((40.0, -74.0), (40.0, -74.0)), 0.0);
    }
}
