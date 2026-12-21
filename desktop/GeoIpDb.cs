using System;
using System.Collections.Generic;
using System.IO;
using System.Text;

namespace MoonyDetectDesktop
{
    /// <summary>
    /// Clean-room C# reader for MoonyDetect's offline geoip.bin ("MDGP" v2 format).
    /// Zero network calls, O(log N) block binary search + short record scan.
    /// </summary>
    public class GeoIpDb
    {
        private const int MaxBytes = 16 * 1024 * 1024;
        private const int HeaderLen = 40;
        private const short NoCoord = -32768;

        private struct RegionEntry
        {
            public string Label;
            public double? Lat;
            public double? Lon;
        }

        private readonly byte[] _data;
        private readonly int _records;
        private readonly int _blockRecords;
        private readonly int _blockCount;
        private readonly int _blocksOff;
        private readonly RegionEntry[] _regions;

        private GeoIpDb(byte[] data, int records, int blockRecords, int blockCount, int blocksOff, RegionEntry[] regions)
        {
            _data = data;
            _records = records;
            _blockRecords = blockRecords;
            _blockCount = blockCount;
            _blocksOff = blocksOff;
            _regions = regions;
        }

        public int RangeCount { get { return _records; } }
        public int RegionCount { get { return _regions.Length > 0 ? _regions.Length - 1 : 0; } }

        private static ushort RdU16(byte[] d, int off)
        {
            return (ushort)(d[off] | (d[off + 1] << 8));
        }

        private static short RdI16(byte[] d, int off)
        {
            return (short)RdU16(d, off);
        }

        private static uint RdU32(byte[] d, int off)
        {
            return (uint)(d[off] | (d[off + 1] << 8) | (d[off + 2] << 16) | (d[off + 3] << 24));
        }

        public static uint IpToU32(byte[] ip)
        {
            if (ip == null || ip.Length < 4) return 0;
            return ((uint)ip[0] << 24) | ((uint)ip[1] << 16) | ((uint)ip[2] << 8) | ip[3];
        }

        public static bool IsLocalOrReserved(byte[] ip)
        {
            if (ip == null || ip.Length < 4) return true;
            byte a = ip[0], b = ip[1];
            return a == 0
                || a == 10
                || a == 127
                || (a == 172 && b >= 16 && b <= 31)
                || (a == 192 && b == 168)
                || (a == 169 && b == 254)
                || (a == 100 && b >= 64 && b <= 127)
                || a >= 224;
        }

        public static void SplitRegionCountry(string label, out string region, out string countryCode)
        {
            region = (label ?? "").Trim();
            countryCode = "";
            if (string.IsNullOrEmpty(region) || region == "--" || region == "LAN") return;
            int distIdx = region.IndexOf(" (~", StringComparison.Ordinal);
            string baseStr = distIdx >= 0 ? region.Substring(0, distIdx).Trim() : region;
            int comma = baseStr.LastIndexOf(',');
            if (comma > 0)
            {
                string cc = baseStr.Substring(comma + 1).Trim();
                if (cc.Length == 2 && char.IsLetter(cc[0]) && char.IsLetter(cc[1]))
                {
                    region = baseStr.Substring(0, comma).Trim();
                    countryCode = cc.ToUpperInvariant();
                    return;
                }
            }
            if (baseStr.Length == 2 && char.IsLetter(baseStr[0]) && char.IsLetter(baseStr[1]))
            {
                region = baseStr.ToUpperInvariant();
                countryCode = baseStr.ToUpperInvariant();
            }
        }

        public static GeoIpDb TryLoadFromFile(string path)
        {
            try
            {
                if (string.IsNullOrEmpty(path) || !File.Exists(path)) return null;
                FileInfo fi = new FileInfo(path);
                if (fi.Length < HeaderLen || fi.Length > MaxBytes) return null;
                return Parse(File.ReadAllBytes(path));
            }
            catch
            {
                return null;
            }
        }

        public static GeoIpDb TryLoadDefault()
        {
            string baseDir = AppDomain.CurrentDomain.BaseDirectory;
            string[] candidates = new string[]
            {
                Path.Combine(baseDir, "geoip.bin"),
                Path.Combine(baseDir, "plugin", "geoip.bin"),
                Path.Combine(baseDir, "..", "dist", "geoip.bin")
            };
            for (int i = 0; i < candidates.Length; i++)
            {
                GeoIpDb db = TryLoadFromFile(candidates[i]);
                if (db != null) return db;
            }
            return null;
        }

        public static GeoIpDb Parse(byte[] bytes)
        {
            if (bytes == null || bytes.Length < HeaderLen || bytes.Length > MaxBytes) return null;
            if (bytes[0] != (byte)'M' || bytes[1] != (byte)'D' || bytes[2] != (byte)'G' || bytes[3] != (byte)'P') return null;
            if (RdU16(bytes, 4) != 2) return null;

            int records = (int)RdU32(bytes, 8);
            int regionCount = (int)RdU32(bytes, 12);
            int blockRecords = RdU16(bytes, 16);
            int blockCount = (int)RdU32(bytes, 20);
            int blocksOff = (int)RdU32(bytes, 24);
            int dataOff = (int)RdU32(bytes, 28);
            int regionsOff = (int)RdU32(bytes, 32);
            int fileSize = (int)RdU32(bytes, 36);

            if (fileSize != bytes.Length || records <= 0 || regionCount <= 0 || regionCount > 65536
                || blockRecords <= 0 || blockRecords > 4096 || blocksOff < HeaderLen)
            {
                return null;
            }
            if ((long)blocksOff + (long)blockCount * 8 > bytes.Length) return null;
            if (dataOff < blocksOff + blockCount * 8 || regionsOff < dataOff) return null;
            if ((long)regionsOff + (long)regionCount * 10 > bytes.Length) return null;

            RegionEntry[] regions = new RegionEntry[regionCount];
            for (int i = 0; i < regionCount; i++)
            {
                int rbase = regionsOff + i * 10;
                int lo = (int)RdU32(bytes, rbase);
                int ll = RdU16(bytes, rbase + 4);
                short latRaw = RdI16(bytes, rbase + 6);
                short lonRaw = RdI16(bytes, rbase + 8);
                if (lo < 0 || ll < 0 || lo + ll > bytes.Length) return null;
                string label = ll > 0 ? Encoding.UTF8.GetString(bytes, lo, ll) : "";
                double? lat = (latRaw == NoCoord || lonRaw == NoCoord) ? (double?)null : (latRaw / 100.0);
                double? lon = (latRaw == NoCoord || lonRaw == NoCoord) ? (double?)null : (lonRaw / 100.0);
                regions[i] = new RegionEntry { Label = label, Lat = lat, Lon = lon };
            }

            return new GeoIpDb(bytes, records, blockRecords, blockCount, blocksOff, regions);
        }

        private uint BlockStart(int b)
        {
            return RdU32(_data, _blocksOff + b * 8);
        }

        private int RegionIdFor(uint x)
        {
            int lo = 0, hi = _blockCount;
            while (lo < hi)
            {
                int mid = (lo + hi) / 2;
                if (BlockStart(mid) <= x) lo = mid + 1;
                else hi = mid;
            }
            int b = lo - 1;
            if (b < 0) return -1;
            int pos = (int)RdU32(_data, _blocksOff + b * 8 + 4);
            uint cur = BlockStart(b);
            int count = Math.Min(_blockRecords, _records - b * _blockRecords);
            int best = -1;
            for (int j = 0; j < count; j++)
            {
                if (j > 0)
                {
                    if (pos >= _data.Length) return -1;
                    byte c = _data[pos++];
                    uint delta;
                    if (c <= 0x7E) delta = (uint)(c + 1) * 256u;
                    else if (c >= 0x80) delta = (uint)(c - 0x7F);
                    else
                    {
                        if (pos >= _data.Length) return -1;
                        byte tag = _data[pos++];
                        if (tag == 1)
                        {
                            if (pos + 2 > _data.Length) return -1;
                            delta = (uint)RdU16(_data, pos) * 256u;
                            pos += 2;
                        }
                        else if (tag == 2)
                        {
                            if (pos + 2 > _data.Length) return -1;
                            delta = RdU16(_data, pos);
                            pos += 2;
                        }
                        else if (tag == 3)
                        {
                            if (pos + 4 > _data.Length) return -1;
                            delta = RdU32(_data, pos);
                            pos += 4;
                        }
                        else return -1;
                    }
                    if (delta == 0) return -1;
                    cur += delta;
                }
                if (pos + 2 > _data.Length) return -1;
                ushort rid = RdU16(_data, pos);
                pos += 2;
                if (rid >= _regions.Length) return -1;
                if (cur <= x) best = rid;
                else break;
            }
            return best;
        }

        public string LabelFor(byte[] ip)
        {
            if (IsLocalOrReserved(ip)) return "LAN";
            int rid = RegionIdFor(IpToU32(ip));
            if (rid <= 0 || rid >= _regions.Length) return "--";
            string lbl = _regions[rid].Label;
            return string.IsNullOrEmpty(lbl) ? "--" : lbl;
        }

        public string LabelForString(string ipStr)
        {
            if (string.IsNullOrEmpty(ipStr)) return "--";
            string[] parts = ipStr.Trim().Split('.');
            if (parts.Length != 4) return "--";
            byte[] ip = new byte[4];
            for (int i = 0; i < 4; i++)
            {
                if (!byte.TryParse(parts[i], out ip[i])) return "--";
            }
            return LabelFor(ip);
        }
    }
}
