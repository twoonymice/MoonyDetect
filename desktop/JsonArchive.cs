using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Web.Script.Serialization;

namespace MoonyDetectDesktop
{
    public static class JsonArchive
    {
        private static JavaScriptSerializer CreateSerializer()
        {
            JavaScriptSerializer ser = new JavaScriptSerializer();
            ser.MaxJsonLength = 16 * 1024 * 1024;
            return ser;
        }

        private static string GetStr(IDictionary<string, object> d, string key, string def)
        {
            object v;
            if (d == null || !d.TryGetValue(key, out v) || v == null) return def;
            return Convert.ToString(v, CultureInfo.InvariantCulture) ?? def;
        }

        private static double? GetOptDouble(IDictionary<string, object> d, string key)
        {
            object v;
            if (d == null || !d.TryGetValue(key, out v) || v == null) return null;
            try
            {
                double val = Convert.ToDouble(v, CultureInfo.InvariantCulture);
                if (double.IsNaN(val) || double.IsInfinity(val)) return null;
                return val;
            }
            catch { return null; }
        }

        private static long? GetOptLong(IDictionary<string, object> d, string key)
        {
            double? dv = GetOptDouble(d, key);
            return dv.HasValue ? (long?)Math.Round(dv.Value) : null;
        }

        private static int GetInt(IDictionary<string, object> d, string key, int def)
        {
            long? lv = GetOptLong(d, key);
            return lv.HasValue ? (int)lv.Value : def;
        }

        private static long GetLong(IDictionary<string, object> d, string key, long def)
        {
            long? lv = GetOptLong(d, key);
            return lv.HasValue ? lv.Value : def;
        }

        private static double GetDouble(IDictionary<string, object> d, string key, double def)
        {
            double? dv = GetOptDouble(d, key);
            return dv.HasValue ? dv.Value : def;
        }

        private static bool GetBool(IDictionary<string, object> d, string key, bool def)
        {
            object v;
            if (d == null || !d.TryGetValue(key, out v) || v == null) return def;
            if (v is bool) return (bool)v;
            bool parsed;
            if (bool.TryParse(Convert.ToString(v, CultureInfo.InvariantCulture), out parsed)) return parsed;
            return def;
        }

        public static string MakeOpponentId(string tag, string peer)
        {
            string t = (tag ?? "").Trim().ToLowerInvariant();
            string p = (peer ?? "").Trim().ToLowerInvariant();
            if (string.IsNullOrEmpty(t) || t.StartsWith("p1 ") || t.StartsWith("p2 ") || t.StartsWith("p3 ") || t.StartsWith("p4 "))
                return "peer:" + p;
            return "tag:" + t + "|" + p;
        }

        public static List<OpponentRecord> ParsePastOpponentsJson(string json, out string updatedAt, out bool ok)
        {
            updatedAt = "";
            ok = false;
            List<OpponentRecord> list = new List<OpponentRecord>();
            if (string.IsNullOrWhiteSpace(json)) return list;
            try
            {
                object raw = CreateSerializer().DeserializeObject(json);
                IDictionary<string, object> root = raw as IDictionary<string, object>;
                if (root == null) return list;
                updatedAt = GetStr(root, "updated_at", "");
                object oppObj;
                if (!root.TryGetValue("opponents", out oppObj)) return list;
                IEnumerable arr = oppObj as IEnumerable;
                if (arr == null || oppObj is string) return list;

                foreach (object item in arr)
                {
                    IDictionary<string, object> d = item as IDictionary<string, object>;
                    if (d == null) continue;
                    string tag = GetStr(d, "tag", "");
                    string peer = GetStr(d, "peer", "");
                    string ip = GetStr(d, "ip", peer);
                    if (string.IsNullOrEmpty(tag) && string.IsNullOrEmpty(peer) && string.IsNullOrEmpty(ip)) continue;

                    OpponentRecord rec = new OpponentRecord();
                    rec.Tag = string.IsNullOrEmpty(tag) ? ip : tag;
                    rec.Peer = string.IsNullOrEmpty(peer) ? ip : peer;
                    rec.Ip = string.IsNullOrEmpty(ip) ? rec.Peer : ip;
                    string id = GetStr(d, "id", "");
                    rec.Id = string.IsNullOrEmpty(id) ? MakeOpponentId(rec.Tag, rec.Peer) : id;
                    rec.Region = GetStr(d, "region", "--");
                    rec.City = GetStr(d, "city", "");
                    rec.Country = GetStr(d, "country", "");
                    rec.CountryCode = GetStr(d, "country_code", "");
                    if (string.IsNullOrEmpty(rec.CountryCode) && !string.IsNullOrEmpty(rec.Region))
                    {
                        string regPart, ccPart;
                        GeoIpDb.SplitRegionCountry(rec.Region, out regPart, out ccPart);
                        if (!string.IsNullOrEmpty(ccPart)) rec.CountryCode = ccPart;
                    }
                    rec.Isp = GetStr(d, "isp", "");
                    rec.Net = GetStr(d, "net", "---");
                    rec.Stability = GetStr(d, "stability", "---");
                    rec.LastPingMs = GetOptLong(d, "last_ping_ms") ?? GetOptLong(d, "ping_ms");
                    rec.AvgPingMs = GetOptDouble(d, "avg_ping_ms");
                    rec.MinPingMs = GetOptLong(d, "min_ping_ms");
                    rec.MaxPingMs = GetOptLong(d, "max_ping_ms");
                    rec.JitterMs = GetOptDouble(d, "jitter_ms");
                    rec.Packets = GetLong(d, "packets", 0);
                    rec.LostPackets = GetLong(d, "lost_packets", 0);
                    rec.DupPackets = GetLong(d, "dup_packets", 0);
                    double? lossOpt = GetOptDouble(d, "packet_loss_pct");
                    rec.PacketLossPct = lossOpt.HasValue
                        ? lossOpt.Value
                        : TelemetryMath.ComputePacketLossPct(rec.Packets, rec.LostPackets);
                    rec.Spikes = GetInt(d, "spikes", 0);
                    rec.Late = GetInt(d, "late", 0);
                    rec.Ooo = GetInt(d, "ooo", 0);
                    rec.WinSpikes = GetInt(d, "win_spikes", 0);
                    rec.WinLate = GetInt(d, "win_late", 0);
                    rec.WinOoo = GetInt(d, "win_ooo", 0);
                    rec.HighDq = GetBool(d, "high_dq", false);
                    rec.ConnectionQuality = GetStr(d, "connection_quality", "");
                    if (string.IsNullOrEmpty(rec.ConnectionQuality))
                    {
                        rec.ConnectionQuality = TelemetryMath.ComputeConnectionQuality(
                            rec.Stability, rec.HighDq, rec.PacketLossPct, rec.AvgPingMs, rec.JitterMs, rec.Spikes);
                    }
                    rec.Avg5Ms = GetOptDouble(d, "avg5_ms");
                    rec.AvgMs = GetOptDouble(d, "avg_ms");
                    rec.LastSize = GetInt(d, "last_size", 0);
                    rec.DurationS = Math.Max(0.0, GetDouble(d, "duration_s", 0.0));
                    rec.MatchMode = GetStr(d, "match_mode", "Normal");
                    rec.EndReason = GetStr(d, "end_reason", "peer left");
                    rec.Source = GetStr(d, "source", "Modded");
                    rec.EncounterCount = Math.Max(1, GetInt(d, "encounter_count", 1));
                    rec.FirstSeen = GetStr(d, "first_seen", updatedAt);
                    rec.LastSeen = GetStr(d, "last_seen", updatedAt);
                    rec.Notes = GetStr(d, "notes", "");

                    object qtObj;
                    if (d.TryGetValue("quick_tags", out qtObj) && qtObj is IEnumerable && !(qtObj is string))
                    {
                        foreach (object t in (IEnumerable)qtObj)
                        {
                            string ts = Convert.ToString(t, CultureInfo.InvariantCulture);
                            if (!string.IsNullOrWhiteSpace(ts) && !rec.QuickTags.Contains(ts))
                                rec.QuickTags.Add(ts);
                        }
                    }

                    object encObj;
                    if (d.TryGetValue("encounters", out encObj) && encObj is IEnumerable && !(encObj is string))
                    {
                        foreach (object eo in (IEnumerable)encObj)
                        {
                            IDictionary<string, object> ed = eo as IDictionary<string, object>;
                            if (ed == null) continue;
                            EncounterRecord er = new EncounterRecord();
                            er.Timestamp = GetStr(ed, "timestamp", rec.LastSeen);
                            er.Session = GetInt(ed, "session", 0);
                            er.DurationS = Math.Max(0.0, GetDouble(ed, "duration_s", 0.0));
                            er.Net = GetStr(ed, "net", rec.Net);
                            er.Stability = GetStr(ed, "stability", rec.Stability);
                            er.ConnectionQuality = GetStr(ed, "connection_quality", rec.ConnectionQuality);
                            er.LastPingMs = GetOptLong(ed, "last_ping_ms");
                            er.AvgPingMs = GetOptDouble(ed, "avg_ping_ms");
                            er.MinPingMs = GetOptLong(ed, "min_ping_ms");
                            er.MaxPingMs = GetOptLong(ed, "max_ping_ms");
                            er.JitterMs = GetOptDouble(ed, "jitter_ms");
                            er.Packets = GetLong(ed, "packets", 0);
                            er.LostPackets = GetLong(ed, "lost_packets", 0);
                            er.DupPackets = GetLong(ed, "dup_packets", 0);
                            double? eloss = GetOptDouble(ed, "packet_loss_pct");
                            er.PacketLossPct = eloss.HasValue ? eloss.Value : TelemetryMath.ComputePacketLossPct(er.Packets, er.LostPackets);
                            er.Spikes = GetInt(ed, "spikes", 0);
                            er.Late = GetInt(ed, "late", 0);
                            er.Ooo = GetInt(ed, "ooo", 0);
                            er.HighDq = GetBool(ed, "high_dq", false);
                            er.Region = GetStr(ed, "region", rec.Region);
                            er.MatchMode = GetStr(ed, "match_mode", rec.MatchMode);
                            er.EndReason = GetStr(ed, "end_reason", rec.EndReason);
                            rec.Encounters.Add(er);
                        }
                    }

                    list.Add(rec);
                }
                ok = true;
                return list;
            }
            catch
            {
                ok = false;
                return new List<OpponentRecord>();
            }
        }

        private static LiveOpponent ParseLiveOpponentDict(IDictionary<string, object> d)
        {
            if (d == null) return null;
            LiveOpponent o = new LiveOpponent();
            o.Tag = GetStr(d, "tag", "");
            o.Peer = GetStr(d, "peer", "");
            o.Ip = GetStr(d, "ip", o.Peer);
            o.Region = GetStr(d, "region", "--");
            o.City = GetStr(d, "city", "");
            o.Country = GetStr(d, "country", "");
            o.CountryCode = GetStr(d, "country_code", "");
            o.Isp = GetStr(d, "isp", "");
            o.Net = GetStr(d, "net", "---");
            o.Stability = GetStr(d, "stability", "---");
            o.PingMs = GetOptLong(d, "ping_ms");
            o.AvgPingMs = GetOptDouble(d, "avg_ping_ms");
            o.MinPingMs = GetOptLong(d, "min_ping_ms");
            o.MaxPingMs = GetOptLong(d, "max_ping_ms");
            o.JitterMs = GetOptDouble(d, "jitter_ms");
            o.Packets = GetLong(d, "packets", 0);
            o.LostPackets = GetLong(d, "lost_packets", 0);
            o.DupPackets = GetLong(d, "dup_packets", 0);
            double? lossOpt = GetOptDouble(d, "packet_loss_pct");
            o.PacketLossPct = lossOpt.HasValue ? lossOpt.Value : TelemetryMath.ComputePacketLossPct(o.Packets, o.LostPackets);
            o.Spikes = GetInt(d, "spikes", 0);
            o.Late = GetInt(d, "late", 0);
            o.Ooo = GetInt(d, "ooo", 0);
            o.WinSpikes = GetInt(d, "win_spikes", 0);
            o.WinLate = GetInt(d, "win_late", 0);
            o.WinOoo = GetInt(d, "win_ooo", 0);
            o.HighDq = GetBool(d, "high_dq", false);
            o.ConnectionQuality = GetStr(d, "connection_quality", "");
            if (string.IsNullOrEmpty(o.ConnectionQuality))
            {
                o.ConnectionQuality = TelemetryMath.ComputeConnectionQuality(
                    o.Stability, o.HighDq, o.PacketLossPct, o.AvgPingMs, o.JitterMs, o.Spikes);
            }
            o.Avg5Ms = GetOptDouble(d, "avg5_ms");
            o.AvgMs = GetOptDouble(d, "avg_ms");
            o.DurationS = Math.Max(0.0, GetDouble(d, "duration_s", 0.0));
            o.QuietSec = Math.Max(0.0, GetDouble(d, "quiet_sec", 0.0));
            return o;
        }

        public static LiveState ParseLiveStateJson(string json, out bool ok)
        {
            ok = false;
            if (string.IsNullOrWhiteSpace(json)) return null;
            try
            {
                IDictionary<string, object> root = CreateSerializer().DeserializeObject(json) as IDictionary<string, object>;
                if (root == null) return null;
                LiveState st = new LiveState();
                st.SchemaVersion = GetInt(root, "schema_version", 1);
                st.PluginVersion = GetStr(root, "plugin_version", "1.3.0");
                st.UpdatedAt = GetStr(root, "updated_at", "");
                st.UptimeSec = GetDouble(root, "uptime_sec", 0.0);
                st.InMatch = GetBool(root, "in_match", false);
                st.SessionId = GetInt(root, "session_id", 0);
                st.MatchMode = GetStr(root, "match_mode", "Normal");
                st.PiaConnected = GetBool(root, "pia_connected", false);
                st.OverallRttMs = GetOptLong(root, "overall_rtt_ms");
                st.OverallStability = GetStr(root, "overall_stability", "Stable");
                st.Source = GetStr(root, "source", "Modded");

                object curObj;
                if (root.TryGetValue("current_opponent", out curObj) && curObj is IDictionary<string, object>)
                {
                    st.CurrentOpponent = ParseLiveOpponentDict((IDictionary<string, object>)curObj);
                }

                object arrObj;
                if (root.TryGetValue("opponents", out arrObj) && arrObj is IEnumerable && !(arrObj is string))
                {
                    foreach (object item in (IEnumerable)arrObj)
                    {
                        LiveOpponent lo = ParseLiveOpponentDict(item as IDictionary<string, object>);
                        if (lo != null) st.Opponents.Add(lo);
                    }
                }
                if (st.CurrentOpponent == null && st.Opponents.Count > 0)
                    st.CurrentOpponent = st.Opponents[0];
                ok = true;
                return st;
            }
            catch
            {
                ok = false;
                return null;
            }
        }

        private static string EncounterKey(EncounterRecord e)
        {
            return string.Format(CultureInfo.InvariantCulture, "{0}|{1}|{2}|{3:0}", e.Timestamp ?? "", e.Session, e.Packets, e.DurationS);
        }

        /// <summary>
        /// Merge incoming opponents into the local archive without losing local Notes, QuickTags, or older encounters.
        /// Idempotent when the same past_opponents.json is synced multiple times.
        /// </summary>
        public static List<OpponentRecord> MergeOpponents(List<OpponentRecord> local, List<OpponentRecord> incoming, out int addedCount, out int updatedCount)
        {
            addedCount = 0;
            updatedCount = 0;
            Dictionary<string, OpponentRecord> byId = new Dictionary<string, OpponentRecord>(StringComparer.OrdinalIgnoreCase);
            List<OpponentRecord> result = new List<OpponentRecord>();

            if (local != null)
            {
                foreach (OpponentRecord r in local)
                {
                    if (r == null) continue;
                    string id = string.IsNullOrEmpty(r.Id) ? MakeOpponentId(r.Tag, r.Peer) : r.Id;
                    r.Id = id;
                    if (!byId.ContainsKey(id))
                    {
                        byId[id] = r;
                        result.Add(r);
                    }
                }
            }

            if (incoming != null)
            {
                foreach (OpponentRecord inc in incoming)
                {
                    if (inc == null) continue;
                    string id = string.IsNullOrEmpty(inc.Id) ? MakeOpponentId(inc.Tag, inc.Peer) : inc.Id;
                    inc.Id = id;
                    OpponentRecord existing;
                    if (!byId.TryGetValue(id, out existing))
                    {
                        byId[id] = inc;
                        result.Add(inc);
                        addedCount++;
                        continue;
                    }

                    // Merge encounters deduplicated by EncounterKey
                    HashSet<string> seenKeys = new HashSet<string>(StringComparer.Ordinal);
                    foreach (EncounterRecord e in existing.Encounters) seenKeys.Add(EncounterKey(e));

                    int newEncs = 0;
                    foreach (EncounterRecord e in inc.Encounters)
                    {
                        string k = EncounterKey(e);
                        if (!seenKeys.Contains(k))
                        {
                            seenKeys.Add(k);
                            existing.Encounters.Add(e);
                            newEncs++;
                        }
                    }

                    existing.Encounters.Sort(delegate(EncounterRecord a, EncounterRecord b)
                    {
                        return string.Compare(b.Timestamp ?? "", a.Timestamp ?? "", StringComparison.Ordinal);
                    });
                    if (existing.Encounters.Count > 50) existing.Encounters.RemoveRange(50, existing.Encounters.Count - 50);

                    bool isNewer = string.Compare(inc.LastSeen ?? "", existing.LastSeen ?? "", StringComparison.Ordinal) > 0;
                    if (newEncs > 0 || isNewer)
                    {
                        updatedCount++;
                        if (!string.IsNullOrEmpty(inc.Tag)) existing.Tag = inc.Tag;
                        if (!string.IsNullOrEmpty(inc.Ip) && (string.IsNullOrEmpty(existing.Ip) || existing.Ip.Contains("x.x")))
                            existing.Ip = inc.Ip;
                        if (!string.IsNullOrEmpty(inc.Region) && inc.Region != "--") existing.Region = inc.Region;
                        if (!string.IsNullOrEmpty(inc.City)) existing.City = inc.City;
                        if (!string.IsNullOrEmpty(inc.Country)) existing.Country = inc.Country;
                        if (!string.IsNullOrEmpty(inc.CountryCode)) existing.CountryCode = inc.CountryCode;
                        if (!string.IsNullOrEmpty(inc.Isp)) existing.Isp = inc.Isp;
                        if (!string.IsNullOrEmpty(inc.Net) && inc.Net != "---") existing.Net = inc.Net;
                        if (!string.IsNullOrEmpty(inc.Stability) && inc.Stability != "---") existing.Stability = inc.Stability;
                        if (!string.IsNullOrEmpty(inc.ConnectionQuality)) existing.ConnectionQuality = inc.ConnectionQuality;
                        if (inc.LastPingMs.HasValue) existing.LastPingMs = inc.LastPingMs;
                        if (inc.MinPingMs.HasValue)
                            existing.MinPingMs = existing.MinPingMs.HasValue ? Math.Min(existing.MinPingMs.Value, inc.MinPingMs.Value) : inc.MinPingMs;
                        if (inc.MaxPingMs.HasValue)
                            existing.MaxPingMs = existing.MaxPingMs.HasValue ? Math.Max(existing.MaxPingMs.Value, inc.MaxPingMs.Value) : inc.MaxPingMs;
                        if (inc.AvgPingMs.HasValue) existing.AvgPingMs = inc.AvgPingMs;
                        if (inc.JitterMs.HasValue) existing.JitterMs = inc.JitterMs;
                        if (inc.Packets > existing.Packets || newEncs > 0)
                        {
                            if (existing.Encounters.Count > 0)
                            {
                                long sumPkts = 0, sumLost = 0, sumDup = 0;
                                int sumSpk = 0, sumLate = 0, sumOoo = 0;
                                double sumDur = 0;
                                foreach (EncounterRecord e in existing.Encounters)
                                {
                                    sumPkts += e.Packets;
                                    sumLost += e.LostPackets;
                                    sumDup += e.DupPackets;
                                    sumSpk += e.Spikes;
                                    sumLate += e.Late;
                                    sumOoo += e.Ooo;
                                    sumDur += e.DurationS;
                                }
                                existing.Packets = Math.Max(existing.Packets, sumPkts);
                                existing.LostPackets = Math.Max(existing.LostPackets, sumLost);
                                existing.DupPackets = Math.Max(existing.DupPackets, sumDup);
                                existing.Spikes = Math.Max(existing.Spikes, sumSpk);
                                existing.Late = Math.Max(existing.Late, sumLate);
                                existing.Ooo = Math.Max(existing.Ooo, sumOoo);
                                existing.DurationS = Math.Max(existing.DurationS, sumDur);
                            }
                            else
                            {
                                existing.Packets = Math.Max(existing.Packets, inc.Packets);
                                existing.LostPackets = Math.Max(existing.LostPackets, inc.LostPackets);
                                existing.Spikes = Math.Max(existing.Spikes, inc.Spikes);
                            }
                            existing.PacketLossPct = TelemetryMath.ComputePacketLossPct(existing.Packets, existing.LostPackets);
                        }
                        existing.HighDq = existing.HighDq || inc.HighDq;
                        existing.EncounterCount = Math.Max(Math.Max(existing.EncounterCount, inc.EncounterCount), existing.Encounters.Count);
                        if (string.IsNullOrEmpty(existing.FirstSeen) ||
                            (!string.IsNullOrEmpty(inc.FirstSeen) && string.Compare(inc.FirstSeen, existing.FirstSeen, StringComparison.Ordinal) < 0))
                        {
                            existing.FirstSeen = inc.FirstSeen;
                        }
                        if (isNewer) existing.LastSeen = inc.LastSeen;
                    }

                    // NEVER overwrite local Notes or QuickTags with empty incoming values
                    if (string.IsNullOrEmpty(existing.Notes) && !string.IsNullOrEmpty(inc.Notes))
                        existing.Notes = inc.Notes;
                    if (inc.QuickTags != null)
                    {
                        foreach (string qt in inc.QuickTags)
                        {
                            if (!string.IsNullOrWhiteSpace(qt) && !existing.QuickTags.Contains(qt))
                                existing.QuickTags.Add(qt);
                        }
                    }
                }
            }

            result.Sort(delegate(OpponentRecord a, OpponentRecord b)
            {
                return string.Compare(b.LastSeen ?? "", a.LastSeen ?? "", StringComparison.Ordinal);
            });
            return result;
        }

        public static string SerializeOpponentsJson(IEnumerable<OpponentRecord> opponents)
        {
            List<Dictionary<string, object>> oppList = new List<Dictionary<string, object>>();
            foreach (OpponentRecord r in opponents)
            {
                List<Dictionary<string, object>> encList = new List<Dictionary<string, object>>();
                foreach (EncounterRecord e in r.Encounters)
                {
                    Dictionary<string, object> ed = new Dictionary<string, object>();
                    ed["timestamp"] = e.Timestamp ?? "";
                    ed["session"] = e.Session;
                    ed["duration_s"] = Math.Round(e.DurationS, 2);
                    ed["net"] = e.Net ?? "---";
                    ed["stability"] = e.Stability ?? "---";
                    ed["connection_quality"] = e.ConnectionQuality ?? "Good";
                    ed["last_ping_ms"] = e.LastPingMs;
                    ed["avg_ping_ms"] = e.AvgPingMs.HasValue ? (object)Math.Round(e.AvgPingMs.Value, 2) : null;
                    ed["min_ping_ms"] = e.MinPingMs;
                    ed["max_ping_ms"] = e.MaxPingMs;
                    ed["jitter_ms"] = e.JitterMs.HasValue ? (object)Math.Round(e.JitterMs.Value, 2) : null;
                    ed["packet_loss_pct"] = Math.Round(e.PacketLossPct, 2);
                    ed["lost_packets"] = e.LostPackets;
                    ed["dup_packets"] = e.DupPackets;
                    ed["packets"] = e.Packets;
                    ed["spikes"] = e.Spikes;
                    ed["late"] = e.Late;
                    ed["ooo"] = e.Ooo;
                    ed["high_dq"] = e.HighDq;
                    ed["region"] = e.Region ?? "--";
                    ed["match_mode"] = e.MatchMode ?? "Normal";
                    ed["end_reason"] = e.EndReason ?? "peer left";
                    encList.Add(ed);
                }

                Dictionary<string, object> d = new Dictionary<string, object>();
                d["id"] = r.Id ?? "";
                d["tag"] = r.Tag ?? "";
                d["peer"] = r.Peer ?? "";
                d["ip"] = r.Ip ?? "";
                d["region"] = r.Region ?? "--";
                d["city"] = r.City ?? "";
                d["country"] = r.Country ?? "";
                d["country_code"] = r.CountryCode ?? "";
                d["isp"] = r.Isp ?? "";
                d["net"] = r.Net ?? "---";
                d["stability"] = r.Stability ?? "---";
                d["connection_quality"] = r.ConnectionQuality ?? "Good";
                d["last_ping_ms"] = r.LastPingMs;
                d["avg_ping_ms"] = r.AvgPingMs.HasValue ? (object)Math.Round(r.AvgPingMs.Value, 2) : null;
                d["min_ping_ms"] = r.MinPingMs;
                d["max_ping_ms"] = r.MaxPingMs;
                d["jitter_ms"] = r.JitterMs.HasValue ? (object)Math.Round(r.JitterMs.Value, 2) : null;
                d["packet_loss_pct"] = Math.Round(r.PacketLossPct, 2);
                d["lost_packets"] = r.LostPackets;
                d["dup_packets"] = r.DupPackets;
                d["packets"] = r.Packets;
                d["spikes"] = r.Spikes;
                d["late"] = r.Late;
                d["ooo"] = r.Ooo;
                d["win_spikes"] = r.WinSpikes;
                d["win_late"] = r.WinLate;
                d["win_ooo"] = r.WinOoo;
                d["high_dq"] = r.HighDq;
                d["avg5_ms"] = r.Avg5Ms.HasValue ? (object)Math.Round(r.Avg5Ms.Value, 2) : null;
                d["avg_ms"] = r.AvgMs.HasValue ? (object)Math.Round(r.AvgMs.Value, 2) : null;
                d["last_size"] = r.LastSize;
                d["duration_s"] = Math.Round(r.DurationS, 2);
                d["match_mode"] = r.MatchMode ?? "Normal";
                d["end_reason"] = r.EndReason ?? "peer left";
                d["source"] = r.Source ?? "Modded";
                d["encounter_count"] = r.EncounterCount;
                d["first_seen"] = r.FirstSeen ?? "";
                d["last_seen"] = r.LastSeen ?? "";
                d["notes"] = r.Notes ?? "";
                d["quick_tags"] = r.QuickTags ?? new List<string>();
                d["encounters"] = encList;
                oppList.Add(d);
            }

            Dictionary<string, object> root = new Dictionary<string, object>();
            root["schema_version"] = 1;
            root["plugin_version"] = "1.3.0";
            root["updated_at"] = DateTime.UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ", CultureInfo.InvariantCulture);
            root["opponents"] = oppList;
            return CreateSerializer().Serialize(root);
        }

        public static void SaveLocalArchive(string path, IEnumerable<OpponentRecord> opponents)
        {
            string dir = Path.GetDirectoryName(path);
            if (!string.IsNullOrEmpty(dir)) Directory.CreateDirectory(dir);
            string tmp = path + ".tmp";
            File.WriteAllText(tmp, SerializeOpponentsJson(opponents), new UTF8Encoding(false));
            if (File.Exists(path)) File.Delete(path);
            File.Move(tmp, path);
        }

        public static List<OpponentRecord> LoadLocalArchive(string path)
        {
            if (!File.Exists(path)) return new List<OpponentRecord>();
            string updatedAt;
            bool ok;
            return ParsePastOpponentsJson(File.ReadAllText(path, Encoding.UTF8), out updatedAt, out ok);
        }

        public static AppConfig LoadConfig(string path)
        {
            AppConfig cfg = new AppConfig();
            if (!File.Exists(path)) return cfg;
            try
            {
                IDictionary<string, object> d = CreateSerializer().DeserializeObject(File.ReadAllText(path, Encoding.UTF8)) as IDictionary<string, object>;
                if (d == null) return cfg;
                cfg.FtpHost = GetStr(d, "ftp_host", "");
                cfg.FtpPort = GetInt(d, "ftp_port", 5000);
                cfg.FtpUser = GetStr(d, "ftp_user", "");
                cfg.FtpPassword = GetStr(d, "ftp_password", "");
                cfg.Mode = GetStr(d, "mode", "Modded");
                cfg.ModlessAdapter = GetStr(d, "modless_adapter", "");
                cfg.ModlessSwitchIp = GetStr(d, "modless_switch_ip", "");
                cfg.LiveMonitorEnabled = GetBool(d, "live_monitor_enabled", false);
                cfg.LastSyncUtc = GetStr(d, "last_sync_utc", "");
            }
            catch { }
            return cfg;
        }

        public static void SaveConfig(string path, AppConfig cfg)
        {
            string dir = Path.GetDirectoryName(path);
            if (!string.IsNullOrEmpty(dir)) Directory.CreateDirectory(dir);
            Dictionary<string, object> d = new Dictionary<string, object>();
            d["ftp_host"] = cfg.FtpHost ?? "";
            d["ftp_port"] = cfg.FtpPort;
            d["ftp_user"] = cfg.FtpUser ?? "";
            d["ftp_password"] = cfg.FtpPassword ?? "";
            d["mode"] = cfg.Mode ?? "Modded";
            d["modless_adapter"] = cfg.ModlessAdapter ?? "";
            d["modless_switch_ip"] = cfg.ModlessSwitchIp ?? "";
            d["live_monitor_enabled"] = cfg.LiveMonitorEnabled;
            d["last_sync_utc"] = cfg.LastSyncUtc ?? "";
            File.WriteAllText(path, CreateSerializer().Serialize(d), new UTF8Encoding(false));
        }

        public static List<OpponentRecord> FilterOpponents(IEnumerable<OpponentRecord> all, string search, string filterMode)
        {
            string q = (search ?? "").Trim().ToLowerInvariant();
            string fm = filterMode ?? "All";
            List<OpponentRecord> outList = new List<OpponentRecord>();
            foreach (OpponentRecord r in all)
            {
                if (fm == "Repeat Opponents" && r.EncounterCount < 2) continue;
                if (fm == "High Ping (>80ms)" && r.AvgPingSort <= 80.0) continue;
                if (fm == "Packet Loss (>1%)" && r.PacketLossPct <= 1.0) continue;
                if (fm == "With Notes" && string.IsNullOrWhiteSpace(r.Notes) && (r.QuickTags == null || r.QuickTags.Count == 0)) continue;
                if (fm == "Modded" && !string.Equals(r.Source, "Modded", StringComparison.OrdinalIgnoreCase)) continue;
                if (fm == "Modless" && !string.Equals(r.Source, "Modless", StringComparison.OrdinalIgnoreCase)) continue;

                if (!string.IsNullOrEmpty(q))
                {
                    bool hit =
                        (r.Tag ?? "").ToLowerInvariant().Contains(q)
                        || (r.Ip ?? "").ToLowerInvariant().Contains(q)
                        || (r.Peer ?? "").ToLowerInvariant().Contains(q)
                        || (r.LocationDisplay ?? "").ToLowerInvariant().Contains(q)
                        || (r.Isp ?? "").ToLowerInvariant().Contains(q)
                        || (r.Notes ?? "").ToLowerInvariant().Contains(q)
                        || (r.Source ?? "").ToLowerInvariant().Contains(q)
                        || (r.ConnectionQuality ?? "").ToLowerInvariant().Contains(q)
                        || (r.QuickTags != null && r.QuickTags.Any(delegate(string t) { return t.ToLowerInvariant().Contains(q); }));
                    if (!hit) continue;
                }
                outList.Add(r);
            }
            return outList;
        }

        private static string CsvEsc(string s)
        {
            if (s == null) return "";
            if (s.IndexOfAny(new char[] { ',', '"', '\n', '\r' }) >= 0)
                return "\"" + s.Replace("\"", "\"\"") + "\"";
            return s;
        }

        public static void ExportCsv(IEnumerable<OpponentRecord> items, string path)
        {
            StringBuilder sb = new StringBuilder();
            sb.AppendLine("Tag,Source,Encounters,AvgPingMs,MinPingMs,MaxPingMs,JitterMs,PacketLossPct,LostPackets,DupPackets,Packets,Spikes,Late,Ooo,HighDq,Quality,Stability,Net,Location,CountryCode,ISP,IP,MatchMode,FirstSeen,LastSeen,QuickTags,Notes");
            foreach (OpponentRecord r in items)
            {
                sb.Append(CsvEsc(r.Tag)).Append(',')
                  .Append(CsvEsc(r.Source)).Append(',')
                  .Append(r.EncounterCount).Append(',')
                  .Append(r.AvgPingMs.HasValue ? r.AvgPingMs.Value.ToString("0.00", CultureInfo.InvariantCulture) : "").Append(',')
                  .Append(r.MinPingMs.HasValue ? r.MinPingMs.Value.ToString(CultureInfo.InvariantCulture) : "").Append(',')
                  .Append(r.MaxPingMs.HasValue ? r.MaxPingMs.Value.ToString(CultureInfo.InvariantCulture) : "").Append(',')
                  .Append(r.JitterMs.HasValue ? r.JitterMs.Value.ToString("0.00", CultureInfo.InvariantCulture) : "").Append(',')
                  .Append(r.PacketLossPct.ToString("0.00", CultureInfo.InvariantCulture)).Append(',')
                  .Append(r.LostPackets).Append(',')
                  .Append(r.DupPackets).Append(',')
                  .Append(r.Packets).Append(',')
                  .Append(r.Spikes).Append(',')
                  .Append(r.Late).Append(',')
                  .Append(r.Ooo).Append(',')
                  .Append(r.HighDq ? "true" : "false").Append(',')
                  .Append(CsvEsc(r.ConnectionQuality)).Append(',')
                  .Append(CsvEsc(r.Stability)).Append(',')
                  .Append(CsvEsc(r.Net)).Append(',')
                  .Append(CsvEsc(r.LocationDisplay)).Append(',')
                  .Append(CsvEsc(r.CountryCode)).Append(',')
                  .Append(CsvEsc(r.Isp)).Append(',')
                  .Append(CsvEsc(r.IpDisplay)).Append(',')
                  .Append(CsvEsc(r.MatchMode)).Append(',')
                  .Append(CsvEsc(r.FirstSeen)).Append(',')
                  .Append(CsvEsc(r.LastSeen)).Append(',')
                  .Append(CsvEsc(r.QuickTags != null ? string.Join(";", r.QuickTags.ToArray()) : "")).Append(',')
                  .Append(CsvEsc(r.Notes)).AppendLine();
            }
            File.WriteAllText(path, sb.ToString(), new UTF8Encoding(false));
        }
    }
}
