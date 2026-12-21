using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Net;
using System.Runtime.InteropServices;
using System.Threading;

namespace MoonyDetectDesktop
{
    public class CaptureAdapterInfo
    {
        public string DeviceName { get; set; }
        public string Description { get; set; }
        public override string ToString()
        {
            if (!string.IsNullOrWhiteSpace(Description)) return Description;
            return DeviceName ?? "(Unknown Adapter)";
        }
    }

    public struct ParsedPiaPacket
    {
        public bool IsPia;
        public byte[] SrcIp;
        public byte[] DstIp;
        public ushort SrcPort;
        public ushort DstPort;
        public int PayloadLen;
        public byte Version;
        public uint? Seq;
    }

    /// <summary>
    /// Clean-room Nintendo PIA UDP packet parser & Modless Mode telemetry analyzer
    /// inspired by SableDetect (by nerf_0). Works on completely unmodded Switches
    /// routed through a Windows PC via Ethernet ICS/Bridge or Windows Mobile Hotspot.
    /// </summary>
    public static class PiaPacketParser
    {
        public static readonly byte[] PiaMagic = new byte[] { 0x32, 0xAB, 0x98, 0x64 };

        public static int AutoSeqOffset(byte ver)
        {
            if (ver >= 1 && ver <= 5) return 0x6;
            if (ver == 9) return 0xD;
            if (ver >= 11 && ver <= 13) return 0x9;
            if (ver == 15 || ver == 16) return 0xA;
            return -1;
        }

        public static int SeqDistance16(uint prev, uint cur)
        {
            const int modVal = 65535; // 1..=65535 ring (0 skipped)
            int a = (int)prev - 1;
            int b = (int)cur - 1;
            int d = ((b - a) % modVal + modVal) % modVal;
            if (d > modVal / 2) d -= modVal;
            return d;
        }

        /// <summary>
        /// Parse an Ethernet (or raw IPv4) frame into a PIA UDP packet if it matches magic 32 AB 98 64.
        /// Automatically excludes DNS, HTTP, STUN, and non-PIA Nintendo matchmaking traffic.
        /// </summary>
        public static ParsedPiaPacket ParseEthernetFrame(byte[] frame, int len)
        {
            ParsedPiaPacket res = new ParsedPiaPacket();
            if (frame == null || len < 14 + 20 + 8 + 4) return res;

            int offset = 0;
            ushort ethType = (ushort)((frame[12] << 8) | frame[13]);
            if (ethType == 0x8100 && len >= 18 + 20 + 8 + 4)
            {
                // 802.1Q VLAN tag
                ethType = (ushort)((frame[16] << 8) | frame[17]);
                offset = 18;
            }
            else if (ethType == 0x0800)
            {
                offset = 14;
            }
            else if ((frame[0] >> 4) == 4)
            {
                // Raw IPv4 (loopback/tunnel)
                offset = 0;
            }
            else
            {
                return res;
            }

            if (offset + 20 > len) return res;
            byte verIhl = frame[offset];
            if ((verIhl >> 4) != 4) return res;
            int ihl = (verIhl & 0x0F) * 4;
            if (ihl < 20 || offset + ihl + 8 > len) return res;
            if (frame[offset + 9] != 17) return res; // UDP only

            byte[] srcIp = new byte[4];
            byte[] dstIp = new byte[4];
            Buffer.BlockCopy(frame, offset + 12, srcIp, 0, 4);
            Buffer.BlockCopy(frame, offset + 16, dstIp, 0, 4);

            int udpOff = offset + ihl;
            ushort srcPort = (ushort)((frame[udpOff] << 8) | frame[udpOff + 1]);
            ushort dstPort = (ushort)((frame[udpOff + 2] << 8) | frame[udpOff + 3]);
            int udpLen = (frame[udpOff + 4] << 8) | frame[udpOff + 5];
            int payOff = udpOff + 8;
            int payLen = Math.Min(len - payOff, Math.Max(0, udpLen - 8));
            if (payLen < 5) return res;

            if (frame[payOff] != PiaMagic[0] || frame[payOff + 1] != PiaMagic[1]
                || frame[payOff + 2] != PiaMagic[2] || frame[payOff + 3] != PiaMagic[3])
            {
                return res;
            }

            byte b4 = frame[payOff + 4];
            byte piaVer = (b4 == 1 || b4 == 2) ? b4 : (byte)(b4 & 0x7F);
            int seqOff = AutoSeqOffset(piaVer);
            uint? seq = null;
            if (seqOff >= 0 && payLen >= seqOff + 2)
            {
                ushort rawSeq = (ushort)((frame[payOff + seqOff] << 8) | frame[payOff + seqOff + 1]);
                if (rawSeq != 0) seq = rawSeq;
            }

            res.IsPia = true;
            res.SrcIp = srcIp;
            res.DstIp = dstIp;
            res.SrcPort = srcPort;
            res.DstPort = dstPort;
            res.PayloadLen = payLen;
            res.Version = piaVer;
            res.Seq = seq;
            return res;
        }

        /// <summary>
        /// Build a deterministic Ethernet + IPv4 + UDP + Nintendo PIA frame for self-testing.
        /// </summary>
        public static byte[] BuildSyntheticPiaFrame(byte[] srcIp, ushort srcPort, byte[] dstIp, ushort dstPort, ushort seq, byte piaVersion, int payloadSize)
        {
            if (payloadSize < 24) payloadSize = 24;
            int totalLen = 14 + 20 + 8 + payloadSize;
            byte[] buf = new byte[totalLen];
            // Ethernet IPv4
            buf[12] = 0x08; buf[13] = 0x00;
            // IPv4 header
            buf[14] = 0x45;
            ushort ipLen = (ushort)(20 + 8 + payloadSize);
            buf[16] = (byte)(ipLen >> 8); buf[17] = (byte)(ipLen & 0xFF);
            buf[22] = 64; // TTL
            buf[23] = 17; // UDP
            Buffer.BlockCopy(srcIp, 0, buf, 26, 4);
            Buffer.BlockCopy(dstIp, 0, buf, 30, 4);
            // UDP header
            int u = 34;
            buf[u] = (byte)(srcPort >> 8); buf[u + 1] = (byte)(srcPort & 0xFF);
            buf[u + 2] = (byte)(dstPort >> 8); buf[u + 3] = (byte)(dstPort & 0xFF);
            ushort uLen = (ushort)(8 + payloadSize);
            buf[u + 4] = (byte)(uLen >> 8); buf[u + 5] = (byte)(uLen & 0xFF);
            // PIA payload
            int p = 42;
            Buffer.BlockCopy(PiaMagic, 0, buf, p, 4);
            buf[p + 4] = (piaVersion == 1 || piaVersion == 2) ? piaVersion : (byte)(0x80 | piaVersion);
            int seqOff = AutoSeqOffset(piaVersion);
            if (seqOff < 0) seqOff = 0x9;
            buf[p + seqOff] = (byte)(seq >> 8);
            buf[p + seqOff + 1] = (byte)(seq & 0xFF);
            return buf;
        }
    }

    public class ModlessAnalyzer
    {
        private const double TickMs = 1000.0 / 60.0; // 16.67ms SSBU 60Hz tick
        private const double FlagGapMs = 60.0;
        private const double PeerTimeoutSec = 4.0;
        private const long MinPacketsToRecord = 15;

        private class PeerTrack
        {
            public string Ip;
            public string MaskedIp;
            public string Region;
            public string CountryCode;
            public double FirstSeen;
            public double LastSeen;
            public double LastInboundTime;
            public double LastOutboundTime;
            public bool HasOutboundPending;
            public long Packets;
            public long Lost;
            public long Dups;
            public int Spikes;
            public int Late;
            public int Ooo;
            public uint? LastSeq;
            public int LastSize;
            public double TotalDeltaMs;
            public Queue<double> Last5Deltas = new Queue<double>();
            public Queue<double> SpikeTimes = new Queue<double>();
            public Queue<double> LateTimes = new Queue<double>();
            public Queue<double> OooTimes = new Queue<double>();
            public double JitterMs;
            public bool HasJitter;
            public double PrevDeltaMs;
            public bool HasPrevDelta;
            public long? LastPingMs;
            public long? MinPingMs;
            public long? MaxPingMs;
            public double PingSum;
            public long PingN;
        }

        private readonly object _lock = new object();
        private readonly Dictionary<string, PeerTrack> _peers = new Dictionary<string, PeerTrack>();
        private readonly GeoIpDb _geo;
        private string _switchIpFilter;
        private int _sessionId = 1;

        public ModlessAnalyzer(GeoIpDb geo, string switchIpFilter)
        {
            _geo = geo;
            _switchIpFilter = (switchIpFilter ?? "").Trim();
        }

        public void SetSwitchIpFilter(string ip)
        {
            lock (_lock) { _switchIpFilter = (ip ?? "").Trim(); }
        }

        private static string IpStr(byte[] ip)
        {
            return string.Format("{0}.{1}.{2}.{3}", ip[0], ip[1], ip[2], ip[3]);
        }

        private static string MaskedIpStr(byte[] ip)
        {
            return string.Format("{0}.{1}.x.x", ip[0], ip[1]);
        }

        private static void PruneWindow(Queue<double> q, double cutoff)
        {
            while (q.Count > 0 && q.Peek() < cutoff) q.Dequeue();
        }

        /// <summary>
        /// Feed one raw captured frame with timestamp in seconds (monotonic).
        /// </summary>
        public void ProcessFrame(byte[] frame, int len, double nowSec)
        {
            ParsedPiaPacket pkt = PiaPacketParser.ParseEthernetFrame(frame, len);
            if (!pkt.IsPia) return;

            bool srcLocal = GeoIpDb.IsLocalOrReserved(pkt.SrcIp);
            bool dstLocal = GeoIpDb.IsLocalOrReserved(pkt.DstIp);
            if (srcLocal == dstLocal) return; // Require one local (Switch) and one public (Opponent)

            string localIp = srcLocal ? IpStr(pkt.SrcIp) : IpStr(pkt.DstIp);
            byte[] remoteBytes = srcLocal ? pkt.DstIp : pkt.SrcIp;
            string remoteIp = IpStr(remoteBytes);
            bool isOutbound = srcLocal;

            lock (_lock)
            {
                if (!string.IsNullOrEmpty(_switchIpFilter) && !string.Equals(localIp, _switchIpFilter, StringComparison.Ordinal))
                    return;

                PeerTrack p;
                if (!_peers.TryGetValue(remoteIp, out p))
                {
                    string lbl = _geo != null ? _geo.LabelFor(remoteBytes) : "--";
                    string reg, cc;
                    GeoIpDb.SplitRegionCountry(lbl, out reg, out cc);
                    p = new PeerTrack();
                    p.Ip = remoteIp;
                    p.MaskedIp = MaskedIpStr(remoteBytes);
                    p.Region = lbl;
                    p.CountryCode = cc;
                    p.FirstSeen = nowSec;
                    p.LastSeen = nowSec;
                    _peers[remoteIp] = p;
                }

                p.LastSeen = nowSec;

                if (isOutbound)
                {
                    if (!p.HasOutboundPending)
                    {
                        p.LastOutboundTime = nowSec;
                        p.HasOutboundPending = true;
                    }
                    return;
                }

                // Inbound PIA packet from opponent -> Switch
                if (p.HasOutboundPending)
                {
                    double rttMs = (nowSec - p.LastOutboundTime) * 1000.0;
                    p.HasOutboundPending = false;
                    if (rttMs >= 4.0 && rttMs <= 450.0)
                    {
                        long rttLong = (long)Math.Round(rttMs);
                        p.LastPingMs = rttLong;
                        p.MinPingMs = p.MinPingMs.HasValue ? Math.Min(p.MinPingMs.Value, rttLong) : rttLong;
                        p.MaxPingMs = p.MaxPingMs.HasValue ? Math.Max(p.MaxPingMs.Value, rttLong) : rttLong;
                        p.PingSum += rttMs;
                        p.PingN++;
                    }
                }

                if (p.Packets > 0)
                {
                    double deltaMs = (nowSec - p.LastInboundTime) * 1000.0;
                    if (deltaMs >= 0.0)
                    {
                        p.TotalDeltaMs += deltaMs;
                        p.Last5Deltas.Enqueue(deltaMs);
                        while (p.Last5Deltas.Count > 5) p.Last5Deltas.Dequeue();

                        if (p.HasPrevDelta)
                        {
                            double dJit = Math.Abs(deltaMs - p.PrevDeltaMs);
                            p.JitterMs = p.HasJitter ? (p.JitterMs + (dJit - p.JitterMs) / 16.0) : dJit;
                            p.HasJitter = true;
                        }
                        p.PrevDeltaMs = deltaMs;
                        p.HasPrevDelta = true;

                        if (deltaMs >= FlagGapMs)
                        {
                            p.Spikes++;
                            p.SpikeTimes.Enqueue(nowSec);
                        }
                        else if (deltaMs > TickMs * 1.5)
                        {
                            p.Late++;
                            p.LateTimes.Enqueue(nowSec);
                        }
                    }
                }
                p.LastInboundTime = nowSec;
                p.LastSize = pkt.PayloadLen;

                if (pkt.Seq.HasValue)
                {
                    uint s = pkt.Seq.Value;
                    if (p.LastSeq.HasValue)
                    {
                        int dist = PiaPacketParser.SeqDistance16(p.LastSeq.Value, s);
                        if (dist == 0)
                        {
                            p.Dups++;
                            return;
                        }
                        else if (dist < 0)
                        {
                            p.Ooo++;
                            p.OooTimes.Enqueue(nowSec);
                        }
                        else if (dist > 1)
                        {
                            if (dist <= 64) p.Lost += (dist - 1);
                            p.LastSeq = s;
                        }
                        else
                        {
                            p.LastSeq = s;
                        }
                    }
                    else
                    {
                        p.LastSeq = s;
                    }
                }

                p.Packets++;
            }
        }

        private OpponentRecord FinalizePeer(PeerTrack p, string reason)
        {
            if (p.Packets < MinPacketsToRecord) return null;
            double? avgPing = p.PingN > 0 ? (double?)(p.PingSum / p.PingN) : null;
            double? jitter = p.HasJitter ? (double?)Math.Round(p.JitterMs, 2) : null;
            double lossPct = TelemetryMath.ComputePacketLossPct(p.Packets, p.Lost);
            bool highDq = p.SpikeTimes.Count >= 6 || lossPct >= 5.0;
            string stab = highDq ? "Unstable" : (p.Spikes >= 3 || lossPct >= 1.5 ? "Inconsistent" : "Stable");
            string quality = TelemetryMath.ComputeConnectionQuality(stab, highDq, lossPct, avgPing, jitter, p.Spikes);
            double? avg5 = null;
            if (p.Last5Deltas.Count > 0)
            {
                double s = 0; foreach (double v in p.Last5Deltas) s += v;
                avg5 = s / p.Last5Deltas.Count;
            }
            double? avgAll = p.Packets > 1 ? (double?)(p.TotalDeltaMs / (p.Packets - 1)) : null;
            double dur = Math.Max(0.0, p.LastSeen - p.FirstSeen);
            string ts = DateTime.UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ", CultureInfo.InvariantCulture);

            OpponentRecord rec = new OpponentRecord();
            rec.Tag = "Opponent (" + p.Ip + ")";
            rec.Peer = p.MaskedIp;
            rec.Ip = p.Ip;
            rec.Id = "modless:" + p.Ip;
            rec.Region = p.Region;
            rec.CountryCode = p.CountryCode;
            rec.Net = "P2P";
            rec.Stability = stab;
            rec.ConnectionQuality = quality;
            rec.LastPingMs = p.LastPingMs;
            rec.AvgPingMs = avgPing;
            rec.MinPingMs = p.MinPingMs;
            rec.MaxPingMs = p.MaxPingMs;
            rec.JitterMs = jitter;
            rec.Packets = p.Packets;
            rec.LostPackets = p.Lost;
            rec.DupPackets = p.Dups;
            rec.PacketLossPct = lossPct;
            rec.Spikes = p.Spikes;
            rec.Late = p.Late;
            rec.Ooo = p.Ooo;
            rec.WinSpikes = p.SpikeTimes.Count;
            rec.WinLate = p.LateTimes.Count;
            rec.WinOoo = p.OooTimes.Count;
            rec.HighDq = highDq;
            rec.Avg5Ms = avg5;
            rec.AvgMs = avgAll;
            rec.LastSize = p.LastSize;
            rec.DurationS = dur;
            rec.MatchMode = "Modless P2P";
            rec.EndReason = reason;
            rec.Source = "Modless";
            rec.EncounterCount = 1;
            rec.FirstSeen = ts;
            rec.LastSeen = ts;

            EncounterRecord enc = new EncounterRecord();
            enc.Timestamp = ts;
            enc.Session = _sessionId;
            enc.DurationS = dur;
            enc.Net = "P2P";
            enc.Stability = stab;
            enc.ConnectionQuality = quality;
            enc.LastPingMs = p.LastPingMs;
            enc.AvgPingMs = avgPing;
            enc.MinPingMs = p.MinPingMs;
            enc.MaxPingMs = p.MaxPingMs;
            enc.JitterMs = jitter;
            enc.PacketLossPct = lossPct;
            enc.LostPackets = p.Lost;
            enc.DupPackets = p.Dups;
            enc.Packets = p.Packets;
            enc.Spikes = p.Spikes;
            enc.Late = p.Late;
            enc.Ooo = p.Ooo;
            enc.HighDq = highDq;
            enc.Region = p.Region;
            enc.MatchMode = "Modless P2P";
            enc.EndReason = reason;
            rec.Encounters.Add(enc);
            return rec;
        }

        public List<OpponentRecord> TickAndFinalizeExpired(double nowSec)
        {
            List<OpponentRecord> finished = new List<OpponentRecord>();
            lock (_lock)
            {
                List<string> expired = new List<string>();
                foreach (KeyValuePair<string, PeerTrack> kv in _peers)
                {
                    PruneWindow(kv.Value.SpikeTimes, nowSec - 60.0);
                    PruneWindow(kv.Value.LateTimes, nowSec - 60.0);
                    PruneWindow(kv.Value.OooTimes, nowSec - 60.0);
                    if (nowSec - kv.Value.LastSeen >= PeerTimeoutSec)
                        expired.Add(kv.Key);
                }
                foreach (string key in expired)
                {
                    OpponentRecord rec = FinalizePeer(_peers[key], "peer left");
                    if (rec != null) finished.Add(rec);
                    _peers.Remove(key);
                }
                if (expired.Count > 0 && _peers.Count == 0) _sessionId++;
            }
            return finished;
        }

        public List<OpponentRecord> DrainAll(string reason)
        {
            List<OpponentRecord> finished = new List<OpponentRecord>();
            lock (_lock)
            {
                foreach (PeerTrack p in _peers.Values)
                {
                    OpponentRecord rec = FinalizePeer(p, reason);
                    if (rec != null) finished.Add(rec);
                }
                _peers.Clear();
                _sessionId++;
            }
            return finished;
        }

        public LiveState BuildLiveState(double nowSec)
        {
            LiveState st = new LiveState();
            st.SchemaVersion = 1;
            st.PluginVersion = "1.3.0";
            st.UpdatedAt = DateTime.UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ", CultureInfo.InvariantCulture);
            st.UptimeSec = nowSec;
            st.MatchMode = "Modless P2P";
            st.Source = "Modless";

            lock (_lock)
            {
                st.SessionId = _sessionId;
                foreach (PeerTrack p in _peers.Values)
                {
                    PruneWindow(p.SpikeTimes, nowSec - 60.0);
                    PruneWindow(p.LateTimes, nowSec - 60.0);
                    PruneWindow(p.OooTimes, nowSec - 60.0);

                    double? avgPing = p.PingN > 0 ? (double?)(p.PingSum / p.PingN) : null;
                    double? jitter = p.HasJitter ? (double?)Math.Round(p.JitterMs, 2) : null;
                    double lossPct = TelemetryMath.ComputePacketLossPct(p.Packets, p.Lost);
                    bool highDq = p.SpikeTimes.Count >= 6 || lossPct >= 5.0;
                    string stab = highDq ? "Unstable" : (p.Spikes >= 3 || lossPct >= 1.5 ? "Inconsistent" : "Stable");
                    string quality = TelemetryMath.ComputeConnectionQuality(stab, highDq, lossPct, avgPing, jitter, p.Spikes);

                    LiveOpponent lo = new LiveOpponent();
                    lo.Tag = "Opponent (" + p.Ip + ")";
                    lo.Peer = p.MaskedIp;
                    lo.Ip = p.Ip;
                    lo.Region = p.Region;
                    lo.CountryCode = p.CountryCode;
                    lo.Net = "P2P";
                    lo.Stability = stab;
                    lo.ConnectionQuality = quality;
                    lo.PingMs = p.LastPingMs;
                    lo.AvgPingMs = avgPing;
                    lo.MinPingMs = p.MinPingMs;
                    lo.MaxPingMs = p.MaxPingMs;
                    lo.JitterMs = jitter;
                    lo.PacketLossPct = lossPct;
                    lo.LostPackets = p.Lost;
                    lo.DupPackets = p.Dups;
                    lo.Packets = p.Packets;
                    lo.Spikes = p.Spikes;
                    lo.Late = p.Late;
                    lo.Ooo = p.Ooo;
                    lo.WinSpikes = p.SpikeTimes.Count;
                    lo.WinLate = p.LateTimes.Count;
                    lo.WinOoo = p.OooTimes.Count;
                    lo.HighDq = highDq;
                    lo.DurationS = Math.Max(0.0, nowSec - p.FirstSeen);
                    lo.QuietSec = Math.Max(0.0, nowSec - p.LastSeen);
                    st.Opponents.Add(lo);
                }
            }

            st.InMatch = st.Opponents.Count > 0;
            st.PiaConnected = st.InMatch;
            if (st.Opponents.Count > 0)
            {
                st.CurrentOpponent = st.Opponents[0];
                st.OverallRttMs = st.CurrentOpponent.PingMs;
                st.OverallStability = st.CurrentOpponent.Stability;
            }
            return st;
        }
    }

    /// <summary>
    /// Safe Npcap (wpcap.dll) wrapper with graceful detection when Npcap is not installed.
    /// </summary>
    public class NpcapCaptureService : IDisposable
    {
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern bool SetDllDirectory(string lpPathName);

        [StructLayout(LayoutKind.Sequential)]
        private struct pcap_if
        {
            public IntPtr next;
            public IntPtr name;
            public IntPtr description;
            public IntPtr addresses;
            public uint flags;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct pcap_pkthdr
        {
            public int tv_sec;
            public int tv_usec;
            public uint caplen;
            public uint len;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct bpf_program
        {
            public uint bf_len;
            public IntPtr bf_insns;
        }

        [DllImport("wpcap.dll", CallingConvention = CallingConvention.Cdecl, CharSet = CharSet.Ansi)]
        private static extern int pcap_findalldevs(out IntPtr alldevs, byte[] errbuf);

        [DllImport("wpcap.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern void pcap_freealldevs(IntPtr alldevs);

        [DllImport("wpcap.dll", CallingConvention = CallingConvention.Cdecl, CharSet = CharSet.Ansi)]
        private static extern IntPtr pcap_open_live(string device, int snaplen, int promisc, int to_ms, byte[] errbuf);

        [DllImport("wpcap.dll", CallingConvention = CallingConvention.Cdecl, CharSet = CharSet.Ansi)]
        private static extern int pcap_compile(IntPtr p, ref bpf_program fp, string str, int optimize, uint netmask);

        [DllImport("wpcap.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int pcap_setfilter(IntPtr p, ref bpf_program fp);

        [DllImport("wpcap.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern void pcap_freecode(ref bpf_program fp);

        [DllImport("wpcap.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int pcap_next_ex(IntPtr p, out IntPtr pkt_header, out IntPtr pkt_data);

        [DllImport("wpcap.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern void pcap_close(IntPtr p);

        private static bool _dllPathInit;
        private Thread _thread;
        private volatile bool _running;
        private IntPtr _handle = IntPtr.Zero;

        private static void EnsureNpcapDllPath()
        {
            if (_dllPathInit) return;
            _dllPathInit = true;
            try
            {
                string npcapDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), "Npcap");
                if (Directory.Exists(npcapDir)) SetDllDirectory(npcapDir);
            }
            catch { }
        }

        public static bool CheckNpcapAvailable(out string statusMessage, out List<CaptureAdapterInfo> adapters)
        {
            adapters = new List<CaptureAdapterInfo>();
            EnsureNpcapDllPath();
            try
            {
                IntPtr alldevs;
                byte[] errbuf = new byte[256];
                int rc = pcap_findalldevs(out alldevs, errbuf);
                if (rc != 0)
                {
                    statusMessage = "Npcap returned an error listing adapters (try running as Administrator).";
                    return false;
                }
                IntPtr cur = alldevs;
                while (cur != IntPtr.Zero)
                {
                    pcap_if dev = (pcap_if)Marshal.PtrToStructure(cur, typeof(pcap_if));
                    string name = dev.name != IntPtr.Zero ? Marshal.PtrToStringAnsi(dev.name) : "";
                    string desc = dev.description != IntPtr.Zero ? Marshal.PtrToStringAnsi(dev.description) : name;
                    if (!string.IsNullOrEmpty(name))
                    {
                        adapters.Add(new CaptureAdapterInfo { DeviceName = name, Description = desc });
                    }
                    cur = dev.next;
                }
                pcap_freealldevs(alldevs);
                statusMessage = adapters.Count > 0
                    ? string.Format("Npcap ready ({0} adapters found).", adapters.Count)
                    : "Npcap installed, but no capture adapters found (try running as Administrator).";
                return adapters.Count > 0;
            }
            catch (DllNotFoundException)
            {
                statusMessage = "Npcap is not installed. Install Npcap (WinPcap API-compatible mode) from https://npcap.com/ to enable Modless Mode.";
                return false;
            }
            catch (Exception ex)
            {
                statusMessage = "Capture unavailable: " + ex.Message;
                return false;
            }
        }

        public bool IsRunning { get { return _running; } }

        public bool Start(string deviceName, ModlessAnalyzer analyzer, out string error)
        {
            error = "";
            Stop();
            EnsureNpcapDllPath();
            try
            {
                byte[] errbuf = new byte[256];
                IntPtr h = pcap_open_live(deviceName, 65536, 1, 250, errbuf);
                if (h == IntPtr.Zero)
                {
                    error = "Could not open adapter (try running MoonyDetect Desktop as Administrator).";
                    return false;
                }
                bpf_program fp = new bpf_program();
                if (pcap_compile(h, ref fp, "udp", 1, 0xFFFFFFFFu) == 0)
                {
                    pcap_setfilter(h, ref fp);
                    pcap_freecode(ref fp);
                }
                _handle = h;
                _running = true;
                _thread = new Thread(delegate()
                {
                    byte[] copyBuf = new byte[2048];
                    System.Diagnostics.Stopwatch sw = System.Diagnostics.Stopwatch.StartNew();
                    while (_running && _handle != IntPtr.Zero)
                    {
                        try
                        {
                            IntPtr hdrPtr, dataPtr;
                            int r = pcap_next_ex(_handle, out hdrPtr, out dataPtr);
                            if (r == 1 && hdrPtr != IntPtr.Zero && dataPtr != IntPtr.Zero)
                            {
                                pcap_pkthdr hdr = (pcap_pkthdr)Marshal.PtrToStructure(hdrPtr, typeof(pcap_pkthdr));
                                int capLen = (int)Math.Min((uint)copyBuf.Length, hdr.caplen);
                                if (capLen > 0)
                                {
                                    Marshal.Copy(dataPtr, copyBuf, 0, capLen);
                                    analyzer.ProcessFrame(copyBuf, capLen, sw.Elapsed.TotalSeconds);
                                }
                            }
                        }
                        catch
                        {
                            if (!_running) break;
                            Thread.Sleep(50);
                        }
                    }
                });
                _thread.IsBackground = true;
                _thread.Start();
                return true;
            }
            catch (DllNotFoundException)
            {
                error = "Npcap is not installed. Download from https://npcap.com/";
                return false;
            }
            catch (Exception ex)
            {
                error = "Failed to start capture: " + ex.Message;
                return false;
            }
        }

        public void Stop()
        {
            _running = false;
            if (_thread != null && _thread.IsAlive)
            {
                try { _thread.Join(500); } catch { }
            }
            _thread = null;
            if (_handle != IntPtr.Zero)
            {
                try { pcap_close(_handle); } catch { }
                _handle = IntPtr.Zero;
            }
        }

        public void Dispose()
        {
            Stop();
        }
    }
}
