using System;
using System.Collections.Generic;
using System.Globalization;

namespace MoonyDetectDesktop
{
    public class EncounterRecord
    {
        public string Timestamp { get; set; }
        public int Session { get; set; }
        public double DurationS { get; set; }
        public string Net { get; set; }
        public string Stability { get; set; }
        public string ConnectionQuality { get; set; }
        public long? LastPingMs { get; set; }
        public double? AvgPingMs { get; set; }
        public long? MinPingMs { get; set; }
        public long? MaxPingMs { get; set; }
        public double? JitterMs { get; set; }
        public double PacketLossPct { get; set; }
        public long LostPackets { get; set; }
        public long DupPackets { get; set; }
        public long Packets { get; set; }
        public int Spikes { get; set; }
        public int Late { get; set; }
        public int Ooo { get; set; }
        public bool HighDq { get; set; }
        public string Region { get; set; }
        public string MatchMode { get; set; }
        public string EndReason { get; set; }

        public EncounterRecord()
        {
            Timestamp = "";
            Net = "---";
            Stability = "---";
            ConnectionQuality = "Good";
            Region = "--";
            MatchMode = "Normal";
            EndReason = "peer left";
        }

        public string SummaryLine
        {
            get
            {
                string ping = AvgPingMs.HasValue
                    ? string.Format(CultureInfo.InvariantCulture, "{0:0.0}ms", AvgPingMs.Value)
                    : (LastPingMs.HasValue ? string.Format("{0}ms", LastPingMs.Value) : "--");
                string jit = JitterMs.HasValue
                    ? string.Format(CultureInfo.InvariantCulture, "{0:0.1}ms", JitterMs.Value)
                    : "--";
                string ts = string.IsNullOrEmpty(Timestamp) ? "Unknown time" : Timestamp.Replace("T", " ").Replace("Z", " UTC");
                return string.Format(
                    CultureInfo.InvariantCulture,
                    "{0}  |  Ping {1}  |  Jit {2}  |  Loss {3:0.0}% ({4})  |  Spk {5}  |  {6}  ({7:0}s)",
                    ts, ping, jit, PacketLossPct, LostPackets, Spikes, ConnectionQuality, DurationS
                );
            }
        }
    }

    public class OpponentRecord
    {
        public string Id { get; set; }
        public string Tag { get; set; }
        public string Peer { get; set; }
        public string Ip { get; set; }
        public string Region { get; set; }
        public string City { get; set; }
        public string Country { get; set; }
        public string CountryCode { get; set; }
        public string Isp { get; set; }
        public string Net { get; set; }
        public string Stability { get; set; }
        public string ConnectionQuality { get; set; }
        public long? LastPingMs { get; set; }
        public double? AvgPingMs { get; set; }
        public long? MinPingMs { get; set; }
        public long? MaxPingMs { get; set; }
        public double? JitterMs { get; set; }
        public double PacketLossPct { get; set; }
        public long LostPackets { get; set; }
        public long DupPackets { get; set; }
        public long Packets { get; set; }
        public int Spikes { get; set; }
        public int Late { get; set; }
        public int Ooo { get; set; }
        public int WinSpikes { get; set; }
        public int WinLate { get; set; }
        public int WinOoo { get; set; }
        public bool HighDq { get; set; }
        public double? Avg5Ms { get; set; }
        public double? AvgMs { get; set; }
        public int LastSize { get; set; }
        public double DurationS { get; set; }
        public string MatchMode { get; set; }
        public string EndReason { get; set; }
        public string Source { get; set; }
        public int EncounterCount { get; set; }
        public string FirstSeen { get; set; }
        public string LastSeen { get; set; }
        public string Notes { get; set; }
        public List<string> QuickTags { get; set; }
        public List<EncounterRecord> Encounters { get; set; }

        public OpponentRecord()
        {
            Id = "";
            Tag = "";
            Peer = "";
            Ip = "";
            Region = "--";
            City = "";
            Country = "";
            CountryCode = "";
            Isp = "";
            Net = "---";
            Stability = "---";
            ConnectionQuality = "Good";
            MatchMode = "Normal";
            EndReason = "peer left";
            Source = "Modded";
            EncounterCount = 1;
            FirstSeen = "";
            LastSeen = "";
            Notes = "";
            QuickTags = new List<string>();
            Encounters = new List<EncounterRecord>();
        }

        // Display & sort helpers for WPF DataGrid
        public double AvgPingSort { get { return AvgPingMs ?? (LastPingMs.HasValue ? (double)LastPingMs.Value : -1.0); } }
        public long MaxPingSort { get { return MaxPingMs ?? (LastPingMs ?? -1); } }
        public double JitterSort { get { return JitterMs ?? -1.0; } }

        public string AvgPingDisplay
        {
            get
            {
                if (AvgPingMs.HasValue) return string.Format(CultureInfo.InvariantCulture, "{0:0.0} ms", AvgPingMs.Value);
                if (LastPingMs.HasValue) return string.Format("{0} ms", LastPingMs.Value);
                return "--";
            }
        }

        public string MaxPingDisplay
        {
            get { return MaxPingMs.HasValue ? string.Format("{0} ms", MaxPingMs.Value) : "--"; }
        }

        public string JitterDisplay
        {
            get { return JitterMs.HasValue ? string.Format(CultureInfo.InvariantCulture, "{0:0.1} ms", JitterMs.Value) : "--"; }
        }

        public string LossDisplay
        {
            get { return string.Format(CultureInfo.InvariantCulture, "{0:0.0}%", PacketLossPct); }
        }

        public string LocationDisplay
        {
            get
            {
                if (!string.IsNullOrEmpty(City) && !string.IsNullOrEmpty(Region) && Region != "--")
                    return City + ", " + Region;
                if (!string.IsNullOrEmpty(Region) && Region != "--")
                    return Region;
                if (!string.IsNullOrEmpty(Country))
                    return Country;
                return "--";
            }
        }

        public string IpDisplay
        {
            get { return !string.IsNullOrEmpty(Ip) ? Ip : Peer; }
        }

        public string LastSeenDisplay
        {
            get
            {
                if (string.IsNullOrEmpty(LastSeen)) return "--";
                if (LastSeen.Length >= 16 && LastSeen.Contains("T"))
                    return LastSeen.Substring(0, 16).Replace("T", " ");
                return LastSeen;
            }
        }

        public string NotesPreview
        {
            get
            {
                string tags = (QuickTags != null && QuickTags.Count > 0) ? "[" + string.Join(", ", QuickTags.ToArray()) + "] " : "";
                string n = Notes ?? "";
                if (n.Length > 48) n = n.Substring(0, 48) + "...";
                return (tags + n).Trim();
            }
        }
    }

    public class LiveOpponent
    {
        public string Tag { get; set; }
        public string Peer { get; set; }
        public string Ip { get; set; }
        public string Region { get; set; }
        public string City { get; set; }
        public string Country { get; set; }
        public string CountryCode { get; set; }
        public string Isp { get; set; }
        public string Net { get; set; }
        public string Stability { get; set; }
        public string ConnectionQuality { get; set; }
        public long? PingMs { get; set; }
        public double? AvgPingMs { get; set; }
        public long? MinPingMs { get; set; }
        public long? MaxPingMs { get; set; }
        public double? JitterMs { get; set; }
        public double PacketLossPct { get; set; }
        public long LostPackets { get; set; }
        public long DupPackets { get; set; }
        public long Packets { get; set; }
        public int Spikes { get; set; }
        public int Late { get; set; }
        public int Ooo { get; set; }
        public int WinSpikes { get; set; }
        public int WinLate { get; set; }
        public int WinOoo { get; set; }
        public bool HighDq { get; set; }
        public double? Avg5Ms { get; set; }
        public double? AvgMs { get; set; }
        public double DurationS { get; set; }
        public double QuietSec { get; set; }

        public LiveOpponent()
        {
            Tag = "";
            Peer = "";
            Ip = "";
            Region = "--";
            City = "";
            Country = "";
            CountryCode = "";
            Isp = "";
            Net = "---";
            Stability = "---";
            ConnectionQuality = "Good";
        }
    }

    public class LiveState
    {
        public int SchemaVersion { get; set; }
        public string PluginVersion { get; set; }
        public string UpdatedAt { get; set; }
        public double UptimeSec { get; set; }
        public bool InMatch { get; set; }
        public int SessionId { get; set; }
        public string MatchMode { get; set; }
        public bool PiaConnected { get; set; }
        public long? OverallRttMs { get; set; }
        public string OverallStability { get; set; }
        public string Source { get; set; }
        public LiveOpponent CurrentOpponent { get; set; }
        public List<LiveOpponent> Opponents { get; set; }

        public LiveState()
        {
            SchemaVersion = 1;
            PluginVersion = "1.3.0";
            UpdatedAt = "";
            MatchMode = "Normal";
            OverallStability = "Stable";
            Source = "Modded";
            Opponents = new List<LiveOpponent>();
        }
    }

    public class AppConfig
    {
        public string FtpHost { get; set; }
        public int FtpPort { get; set; }
        public string FtpUser { get; set; }
        public string FtpPassword { get; set; }
        public string Mode { get; set; }
        public string ModlessAdapter { get; set; }
        public string ModlessSwitchIp { get; set; }
        public bool LiveMonitorEnabled { get; set; }
        public string LastSyncUtc { get; set; }

        public AppConfig()
        {
            FtpHost = "";
            FtpPort = 5000;
            FtpUser = "";
            FtpPassword = "";
            Mode = "Modded";
            ModlessAdapter = "";
            ModlessSwitchIp = "";
            LiveMonitorEnabled = false;
            LastSyncUtc = "";
        }
    }

    public static class TelemetryMath
    {
        public static double ComputePacketLossPct(long packets, long lost)
        {
            long total = packets + lost;
            if (total <= 0) return 0.0;
            double pct = (lost * 100.0) / total;
            if (pct < 0.0) return 0.0;
            if (pct > 100.0) return 100.0;
            return pct;
        }

        public static string ComputeConnectionQuality(
            string stability,
            bool highDq,
            double lossPct,
            double? pingAvg,
            double? jitterMs,
            int spikes)
        {
            if (highDq
                || string.Equals(stability, "Unstable", StringComparison.OrdinalIgnoreCase)
                || lossPct >= 5.0
                || spikes >= 10)
            {
                return "Unstable";
            }
            double ping = pingAvg ?? 0.0;
            double jitter = jitterMs ?? 0.0;
            if (string.Equals(stability, "Inconsistent", StringComparison.OrdinalIgnoreCase)
                || lossPct >= 2.0
                || ping >= 120.0
                || jitter >= 25.0
                || spikes >= 5)
            {
                return "Poor";
            }
            if (lossPct >= 0.5 || ping >= 80.0 || jitter >= 12.0 || spikes >= 2)
            {
                return "Fair";
            }
            if (ping > 0.0 && ping <= 45.0 && jitter <= 5.0 && lossPct < 0.1 && spikes == 0)
            {
                return "Excellent";
            }
            return "Good";
        }
    }
}
