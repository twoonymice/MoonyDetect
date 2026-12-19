#!/usr/bin/env python3
"""Build MoonyDetect's compact offline GeoIP database (geoip.bin).

Source: DB-IP IP to City Lite (https://db-ip.com/db/download/ip-to-city-lite),
licensed CC BY 4.0. Attribution: "IP Geolocation by DB-IP" (https://db-ip.com).

Usage:
  python3 scripts/build_geoip.py                      # downloads the current month's DB-IP City Lite
  python3 scripts/build_geoip.py --csv dbip-city-lite-2026-12.csv.gz --out dist/geoip.bin
  python3 scripts/build_geoip.py --lookup dist/geoip.bin 8.8.8.8 1.1.1.1 192.168.1.20

Labels are State/Region + Country, e.g. "NJ, US", "ON, CA", "Tokyo, JP", "England, GB", or
just the country code ("DE") when the dataset has no region. Adjacent IPv4 ranges with the
same label are merged.

Format "MDGP" v2 (compact, block-indexed; still O(log N)), all little-endian:
  Header (40 bytes):
    0  4  magic "MDGP"
    4  2  version = 2
    6  2  flags (bit 0 = region table has centroids)
    8  4  record_count   (merged ranges incl. unknown gaps)
    12 4  region_count   (region id 0 = unknown, stored too)
    16 2  block_records  (records per block, default 64)
    18 2  reserved
    20 4  block_count
    24 4  blocks_offset
    28 4  data_offset
    32 4  regions_offset
    36 4  file_size
  Blocks: block_count * 8 bytes: u32 first_start_ip, u32 offset (absolute, into data).
  Data: records in order. Ranges are contiguous and cover 0.0.0.0-255.255.255.255, so each
  record's end = next record's start - 1. The first record of a block has no delta.
    delta code (not for a block's first record):
      0x00..0x7E : delta = (b + 1) * 256
      0x80..0xFE : delta = b - 0x7F            (1..127)
      0x7F       : escape, next byte tag:
                   0x01 + u16 q : delta = q * 256
                   0x02 + u16 d : delta = d
                   0x03 + u32 d : delta = d
    then u16 region_id (0 = unknown)
  Regions: region_count * 10 bytes: u32 label_offset (absolute), u16 label_len,
           i16 lat_e2, i16 lon_e2 (address-weighted centroid * 100; -32768 = unknown).
  Labels: UTF-8.
"""
import argparse
import csv
import datetime
import gzip
import hashlib
import io
import ipaddress
import os
import struct
import sys
import urllib.request

MAGIC = b"MDGP"
VERSION = 2
HEADER_LEN = 40
BLOCK = 64
NO_COORD = -32768
MAX_LABEL = 40

US_STATES = {
    "Alabama": "AL", "Alaska": "AK", "Arizona": "AZ", "Arkansas": "AR", "California": "CA",
    "Colorado": "CO", "Connecticut": "CT", "Delaware": "DE", "District of Columbia": "DC",
    "Florida": "FL", "Georgia": "GA", "Hawaii": "HI", "Idaho": "ID", "Illinois": "IL",
    "Indiana": "IN", "Iowa": "IA", "Kansas": "KS", "Kentucky": "KY", "Louisiana": "LA",
    "Maine": "ME", "Maryland": "MD", "Massachusetts": "MA", "Michigan": "MI", "Minnesota": "MN",
    "Mississippi": "MS", "Missouri": "MO", "Montana": "MT", "Nebraska": "NE", "Nevada": "NV",
    "New Hampshire": "NH", "New Jersey": "NJ", "New Mexico": "NM", "New York": "NY",
    "North Carolina": "NC", "North Dakota": "ND", "Ohio": "OH", "Oklahoma": "OK", "Oregon": "OR",
    "Pennsylvania": "PA", "Rhode Island": "RI", "South Carolina": "SC", "South Dakota": "SD",
    "Tennessee": "TN", "Texas": "TX", "Utah": "UT", "Vermont": "VT", "Virginia": "VA",
    "Washington": "WA", "West Virginia": "WV", "Wisconsin": "WI", "Wyoming": "WY",
}
CA_PROVINCES = {
    "Alberta": "AB", "British Columbia": "BC", "Manitoba": "MB", "New Brunswick": "NB",
    "Newfoundland and Labrador": "NL", "Northwest Territories": "NT", "Nova Scotia": "NS",
    "Nunavut": "NU", "Ontario": "ON", "Prince Edward Island": "PE", "Quebec": "QC",
    "Saskatchewan": "SK", "Yukon": "YT", "Yukon Territory": "YT",
}


def label_for(country, region):
    country = (country or "").strip().upper()
    region = (region or "").strip()
    if not country or country == "ZZ":
        return None
    if country == "US" and region in US_STATES:
        return f"{US_STATES[region]}, US"
    if country == "CA" and region in CA_PROVINCES:
        return f"{CA_PROVINCES[region]}, CA"
    if not region:
        return country
    region = "".join(ch for ch in region if ch.isprintable() and ch != "\t")
    lab = f"{region}, {country}"
    while len(lab.encode("utf-8")) > MAX_LABEL and region:
        region = region[:-1]
        lab = f"{region.rstrip()}, {country}"
    return lab


def open_csv(path):
    if path.endswith(".gz"):
        return io.TextIOWrapper(gzip.open(path, "rb"), encoding="utf-8", newline="")
    return open(path, "r", encoding="utf-8", newline="")


def download(month, dest_dir):
    url = f"https://download.db-ip.com/free/dbip-city-lite-{month}.csv.gz"
    os.makedirs(dest_dir, exist_ok=True)
    dest = os.path.join(dest_dir, f"dbip-city-lite-{month}.csv.gz")
    if not os.path.exists(dest):
        print(f"Downloading {url}")
        req = urllib.request.Request(url, headers={"User-Agent": "MoonyDetect-geoip-builder"})
        with urllib.request.urlopen(req, timeout=120) as r, open(dest, "wb") as f:
            f.write(r.read())
    return dest


def encode_delta(d):
    if d <= 0:
        raise ValueError("non-increasing starts")
    if d % 256 == 0 and d // 256 <= 127:
        return bytes([d // 256 - 1])
    if d < 128:
        return bytes([0x7F + d])
    if d % 256 == 0 and d // 256 < 32768:
        return bytes([0x7F, 0x01]) + struct.pack("<H", d // 256)
    if d < 32768:
        return bytes([0x7F, 0x02]) + struct.pack("<H", d)
    return bytes([0x7F, 0x03]) + struct.pack("<I", d)


def build(csv_path, out_path):
    rows = []  # (start, end, label or None, lat, lon)
    with open_csv(csv_path) as f:
        for row in csv.reader(f):
            if len(row) < 4 or ":" in row[0]:
                continue
            try:
                s = int(ipaddress.IPv4Address(row[0]))
                e = int(ipaddress.IPv4Address(row[1]))
            except ValueError:
                continue
            if e < s:
                continue
            lab = label_for(row[3], row[4])
            try:
                lat = float(row[6]); lon = float(row[7])
                if not (-90 <= lat <= 90 and -180 <= lon <= 180) or (lat == 0 and lon == 0):
                    lat = lon = None
            except (ValueError, IndexError):
                lat = lon = None
            rows.append((s, e, lab, lat, lon))
    rows.sort()

    # Merge same-label neighbours and fill gaps with unknown (None).
    merged = []  # [start, label]
    cent = {}    # label -> [weight, lat*w, lon*w]
    cursor = 0
    for s, e, lab, lat, lon in rows:
        if s > cursor:
            if not (merged and merged[-1][1] is None):
                merged.append([cursor, None])
        if s < cursor:
            s = cursor  # overlap: clip (should not happen in DB-IP)
            if s > e:
                continue
        if merged and merged[-1][1] == lab:
            pass
        else:
            merged.append([s, lab])
        cursor = max(cursor, e + 1)
        if lab is not None and lat is not None:
            c = cent.setdefault(lab, [0.0, 0.0, 0.0])
            w = e - s + 1
            c[0] += w; c[1] += lat * w; c[2] += lon * w
    if cursor <= 0xFFFFFFFF:
        if not (merged and merged[-1][1] is None):
            merged.append([cursor, None])
    if merged[0][0] != 0:
        merged.insert(0, [0, None])

    labels = sorted({m[1] for m in merged if m[1] is not None})
    rid = {l: i + 1 for i, l in enumerate(labels)}  # 0 = unknown
    regions = [None] + labels
    if len(regions) > 65535:
        sys.exit("too many regions for u16 ids")

    n = len(merged)
    block_count = (n + BLOCK - 1) // BLOCK
    blocks_off = HEADER_LEN
    data_off = blocks_off + block_count * 8
    data = bytearray()
    blocks = bytearray()
    prev = 0
    for i, (s, lab) in enumerate(merged):
        if i % BLOCK == 0:
            blocks += struct.pack("<II", s, data_off + len(data))
        elif True:
            data += encode_delta(s - prev)
        prev = s
        data += struct.pack("<H", 0 if lab is None else rid[lab])
    regions_off = data_off + len(data)
    labels_off = regions_off + len(regions) * 10
    blob = bytearray()
    rrecs = bytearray()
    for l in regions:
        if l is None:
            rrecs += struct.pack("<IHhh", 0, 0, NO_COORD, NO_COORD)
            continue
        b = l.encode("utf-8")
        off = labels_off + len(blob)
        blob += b
        c = cent.get(l)
        if c and c[0] > 0:
            lat_e2 = max(-9000, min(9000, round(c[1] / c[0] * 100)))
            lon_e2 = max(-18000, min(18000, round(c[2] / c[0] * 100)))
        else:
            lat_e2 = lon_e2 = NO_COORD
        rrecs += struct.pack("<IHhh", off, len(b), lat_e2, lon_e2)
    total = labels_off + len(blob)
    header = struct.pack("<4sHHIIHHIIIII", MAGIC, VERSION, 1, n, len(regions), BLOCK, 0,
                         block_count, blocks_off, data_off, regions_off, total)
    out = header + blocks + data + rrecs + blob
    print(len(header), len(blocks), len(data), len(rrecs), len(blob), total, len(out), block_count*8, len(regions)*8)
    assert len(out) == total
    os.makedirs(os.path.dirname(os.path.abspath(out_path)), exist_ok=True)
    with open(out_path, "wb") as f:
        f.write(out)
    print(f"Wrote {out_path}: {len(out)} bytes ({len(out)/1048576:.2f} MiB), {n} ranges, "
          f"{len(labels)} regions, {block_count} blocks")
    print("SHA-256", hashlib.sha256(out).hexdigest())


class Db:
    def __init__(self, path):
        d = open(path, "rb").read()
        self.d = d
        (magic, ver, flags, self.n, self.rc, self.block, _r, self.bc, self.boff, self.doff,
         self.roff, size) = struct.unpack_from("<4sHHIIHHIIIII", d, 0)
        assert magic == MAGIC and ver == VERSION and size == len(d), "bad header"
        self.regions = []
        for i in range(self.rc):
            lo, ll, la, ln = struct.unpack_from("<IHhh", d, self.roff + i * 10)
            self.regions.append((d[lo:lo + ll].decode("utf-8") if ll else "", la, ln))

    def _decode_block(self, b):
        start, off = struct.unpack_from("<II", self.d, self.boff + b * 8)
        pos = off
        count = min(self.block, self.n - b * self.block)
        out = []
        cur = start
        for j in range(count):
            if j > 0:
                c = self.d[pos]; pos += 1
                if c <= 0x7E:
                    cur += (c + 1) * 256
                elif c >= 0x80:
                    cur += c - 0x7F
                else:
                    tag = self.d[pos]; pos += 1
                    if tag == 1:
                        cur += struct.unpack_from("<H", self.d, pos)[0] * 256; pos += 2
                    elif tag == 2:
                        cur += struct.unpack_from("<H", self.d, pos)[0]; pos += 2
                    elif tag == 3:
                        cur += struct.unpack_from("<I", self.d, pos)[0]; pos += 4
                    else:
                        raise ValueError("bad escape")
            r = struct.unpack_from("<H", self.d, pos)[0]; pos += 2
            out.append((cur, r))
        return out

    def lookup(self, ip):
        a = ipaddress.IPv4Address(ip)
        x = int(a)
        lo, hi = 0, self.bc
        while lo < hi:
            mid = (lo + hi) // 2
            if struct.unpack_from("<I", self.d, self.boff + mid * 8)[0] <= x:
                lo = mid + 1
            else:
                hi = mid
        if lo == 0:
            return None
        recs = self._decode_block(lo - 1)
        best = None
        for s, r in recs:
            if s <= x:
                best = r
            else:
                break
        if best is None or best == 0:
            return None
        return self.regions[best]


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--csv", help="DB-IP City Lite CSV (.csv or .csv.gz)")
    ap.add_argument("--month", default=datetime.date.today().strftime("%Y-%m"))
    ap.add_argument("--out", default=os.path.join(here, "..", "dist", "geoip.bin"))
    ap.add_argument("--lookup", nargs="+", metavar="ARGS", help="GEOIP_BIN IP [IP ...]")
    a = ap.parse_args()
    if a.lookup:
        db = Db(a.lookup[0])
        print(f"{db.n} ranges, {db.rc - 1} regions")
        for ip in a.lookup[1:]:
            addr = ipaddress.IPv4Address(ip)
            if addr.is_private or addr.is_loopback or addr.is_link_local:
                print(ip, "-> LAN"); continue
            r = db.lookup(ip)
            print(ip, "->", "--" if r is None else f"{r[0]}  (centroid {r[1]/100:.2f},{r[2]/100:.2f})")
        return
    csv_path = a.csv or download(a.month, os.path.join(here, "..", "dist"))
    build(csv_path, a.out)


if __name__ == "__main__":
    main()
