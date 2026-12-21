using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;

namespace MoonyDetectDesktop
{
    public static class SelfTest
    {
        private static int _passed;
        private static int _failed;

        private static void Check(string name, bool cond, string detail)
        {
            if (cond)
            {
                _passed++;
                Console.WriteLine("[PASS] " + name);
            }
            else
            {
                _failed++;
                Console.WriteLine("[FAIL] " + name + (string.IsNullOrEmpty(detail) ? "" : (" -> " + detail)));
            }
        }

        public static int RunAll()
        {
            _passed = 0;
            _failed = 0;
            string tempDir = Path.Combine(Path.GetTempPath(), "moonydetect_selftest_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);

            try
            {
                Console.WriteLine("=== MoonyDetect Desktop v1.3.0 Automated Self-Test ===");

                // Test 1: Parse past_opponents.json v1 schema (including packet_loss_pct, jitter_ms, spikes, encounters)
                string sampleJson = @"{
                  ""schema_version"": 1,
                  ""plugin_version"": ""1.3.0"",
                  ""updated_at"": ""2026-12-21T04:00:00Z"",
                  ""opponents"": [
                    {
                      ""id"": ""tag:moonyrival|203.0.x.x"",
                      ""tag"": ""MoonyRival"",
                      ""peer"": ""203.0.x.x"",
                      ""ip"": ""203.0.x.x"",
                      ""region"": ""NJ, US"",
                      ""country_code"": ""US"",
                      ""isp"": ""Verizon Fios"",
                      ""net"": ""Wired"",
                      ""stability"": ""Stable"",
                      ""connection_quality"": ""Good"",
                      ""last_ping_ms"": 38,
                      ""avg_ping_ms"": 41.5,
                      ""min_ping_ms"": 34,
                      ""max_ping_ms"": 56,
                      ""jitter_ms"": 3.4,
                      ""packet_loss_pct"": 1.25,
                      ""lost_packets"": 10,
                      ""dup_packets"": 1,
                      ""packets"": 790,
                      ""spikes"": 2,
                      ""late"": 3,
                      ""ooo"": 1,
                      ""win_spikes"": 1,
                      ""win_late"": 0,
                      ""win_ooo"": 0,
                      ""high_dq"": false,
                      ""duration_s"": 145.0,
                      ""match_mode"": ""Tournament"",
                      ""source"": ""Modded"",
                      ""encounter_count"": 2,
                      ""first_seen"": ""2026-12-20T22:00:00Z"",
                      ""last_seen"": ""2026-12-21T04:00:00Z"",
                      ""encounters"": [
                        { ""timestamp"": ""2026-12-21T04:00:00Z"", ""session"": 5, ""duration_s"": 145.0, ""avg_ping_ms"": 41.5, ""jitter_ms"": 3.4, ""packet_loss_pct"": 1.25, ""lost_packets"": 10, ""packets"": 790, ""spikes"": 2 }
                      ]
                    },
                    {
                      ""id"": ""tag:laggywifi|198.51.x.x"",
                      ""tag"": ""LaggyWifi"",
                      ""peer"": ""198.51.x.x"",
                      ""ip"": ""198.51.x.x"",
                      ""region"": ""CA, US"",
                      ""country_code"": ""US"",
                      ""net"": ""WiFi"",
                      ""stability"": ""Unstable"",
                      ""connection_quality"": ""Unstable"",
                      ""last_ping_ms"": 112,
                      ""avg_ping_ms"": 105.0,
                      ""min_ping_ms"": 88,
                      ""max_ping_ms"": 164,
                      ""jitter_ms"": 28.0,
                      ""packet_loss_pct"": 6.5,
                      ""lost_packets"": 65,
                      ""packets"": 935,
                      ""spikes"": 14,
                      ""high_dq"": true,
                      ""source"": ""Modded"",
                      ""encounter_count"": 1,
                      ""first_seen"": ""2026-12-21T03:00:00Z"",
                      ""last_seen"": ""2026-12-21T03:00:00Z"",
                      ""encounters"": []
                    }
                  ]
                }";
                string updatedAt; bool ok;
                List<OpponentRecord> parsed = JsonArchive.ParsePastOpponentsJson(sampleJson, out updatedAt, out ok);
                Check("1. Parse past_opponents.json v1 schema",
                    ok && parsed.Count == 2 && parsed[0].Tag == "MoonyRival"
                    && Math.Abs(parsed[0].PacketLossPct - 1.25) < 0.01
                    && parsed[0].LostPackets == 10
                    && parsed[0].JitterMs.HasValue && Math.Abs(parsed[0].JitterMs.Value - 3.4) < 0.01,
                    "count=" + parsed.Count);

                // Test 2: Defensive parsing of empty/malformed/edge JSON
                bool badOk1, badOk2, badOk3; string dummyTs;
                JsonArchive.ParsePastOpponentsJson("", out dummyTs, out badOk1);
                JsonArchive.ParsePastOpponentsJson("{ broken json", out dummyTs, out badOk2);
                JsonArchive.ParsePastOpponentsJson("{\"opponents\":[]}", out dummyTs, out badOk3);
                Check("2. Defensive empty/malformed JSON handling", !badOk1 && !badOk2 && badOk3, "");

                // Test 3: Merge into local archive preserving local Notes, QuickTags, and older Encounters + idempotency
                parsed[0].Notes = "Great neutral, solid Fox";
                parsed[0].QuickTags.Add("Wired");
                parsed[0].Encounters.Add(new EncounterRecord { Timestamp = "2026-12-20T22:00:00Z", Session = 2, Packets = 500, LostPackets = 2, PacketLossPct = 0.4, DurationS = 90 });

                string incomingUpdateJson = sampleJson.Replace("2026-12-21T04:00:00Z", "2026-12-21T04:30:00Z").Replace("\"session\": 5", "\"session\": 6");
                List<OpponentRecord> incoming = JsonArchive.ParsePastOpponentsJson(incomingUpdateJson, out dummyTs, out ok);
                int added, updated;
                List<OpponentRecord> merged = JsonArchive.MergeOpponents(parsed, incoming, out added, out updated);
                OpponentRecord rival = merged.First(delegate(OpponentRecord r) { return r.Tag == "MoonyRival"; });
                int added2, updated2;
                List<OpponentRecord> mergedAgain = JsonArchive.MergeOpponents(merged, incoming, out added2, out updated2);
                Check("3. Merge preserves local notes, tags & older encounters (idempotent)",
                    rival.Notes == "Great neutral, solid Fox"
                    && rival.QuickTags.Contains("Wired")
                    && rival.Encounters.Count == 3
                    && added2 == 0 && updated2 == 0 && mergedAgain.Count == 2,
                    "encs=" + rival.Encounters.Count + " notes=" + rival.Notes);

                // Test 4: Parse live_state.json (active match AND idle states)
                string liveActiveJson = @"{
                  ""schema_version"": 1, ""plugin_version"": ""1.3.0"", ""updated_at"": ""2026-12-21T04:35:00Z"",
                  ""in_match"": true, ""session_id"": 9, ""match_mode"": ""Tournament"", ""pia_connected"": true,
                  ""overall_rtt_ms"": 42, ""overall_stability"": ""Stable"",
                  ""current_opponent"": {
                    ""tag"": ""LiveFox"", ""peer"": ""192.0.x.x"", ""ip"": ""192.0.x.x"", ""region"": ""NY, US"",
                    ""net"": ""Wired"", ""stability"": ""Stable"", ""connection_quality"": ""Excellent"",
                    ""ping_ms"": 42, ""avg_ping_ms"": 40.5, ""min_ping_ms"": 36, ""max_ping_ms"": 49,
                    ""jitter_ms"": 2.1, ""packet_loss_pct"": 0.5, ""lost_packets"": 3, ""packets"": 597,
                    ""spikes"": 0, ""late"": 1, ""ooo"": 0, ""duration_s"": 65.0
                  },
                  ""opponents"": []
                }";
                string liveIdleJson = @"{""schema_version"":1,""plugin_version"":""1.3.0"",""updated_at"":""2026-12-21T04:36:00Z"",""in_match"":false,""current_opponent"":null,""opponents"":[]}";
                bool okAct, okIdle;
                LiveState actState = JsonArchive.ParseLiveStateJson(liveActiveJson, out okAct);
                LiveState idleState = JsonArchive.ParseLiveStateJson(liveIdleJson, out okIdle);
                Check("4. Parse live_state.json (active + idle states with loss %)",
                    okAct && actState.InMatch && actState.CurrentOpponent != null && actState.CurrentOpponent.Tag == "LiveFox"
                    && Math.Abs(actState.CurrentOpponent.PacketLossPct - 0.5) < 0.01
                    && okIdle && !idleState.InMatch && idleState.CurrentOpponent == null,
                    "");

                // Test 5: Search & Filter logic
                List<OpponentRecord> fRepeat = JsonArchive.FilterOpponents(merged, "", "Repeat Opponents");
                List<OpponentRecord> fHighPing = JsonArchive.FilterOpponents(merged, "", "High Ping (>80ms)");
                List<OpponentRecord> fLoss = JsonArchive.FilterOpponents(merged, "", "Packet Loss (>1%)");
                List<OpponentRecord> fNotes = JsonArchive.FilterOpponents(merged, "fox", "With Notes");
                Check("5. Search & Filter modes (Repeat, High Ping, Packet Loss, Notes)",
                    fRepeat.Count == 1 && fHighPing.Count == 1 && fHighPing[0].Tag == "LaggyWifi"
                    && fLoss.Count >= 1 && fNotes.Count == 1 && fNotes[0].Tag == "MoonyRival",
                    "");

                // Test 6: CSV & JSON Export
                string csvPath = Path.Combine(tempDir, "export.csv");
                string jsonPath = Path.Combine(tempDir, "export.json");
                JsonArchive.ExportCsv(merged, csvPath);
                File.WriteAllText(jsonPath, JsonArchive.SerializeOpponentsJson(merged), new UTF8Encoding(false));
                string csvText = File.ReadAllText(csvPath, Encoding.UTF8);
                string jsonText = File.ReadAllText(jsonPath, Encoding.UTF8);
                Check("6. CSV & JSON Export (includes PacketLossPct, JitterMs, Notes)",
                    csvText.Contains("PacketLossPct") && csvText.Contains("MoonyRival") && csvText.Contains("Great neutral, solid Fox")
                    && jsonText.Contains("\"packet_loss_pct\"") && jsonText.Contains("\"schema_version\":1"),
                    "");

                // Test 7: Offline GeoIP (geoip.bin MDGP v2)
                GeoIpDb geo = GeoIpDb.TryLoadDefault();
                bool geoOk = geo != null && geo.LabelFor(new byte[] { 192, 168, 1, 10 }) == "LAN"
                    && geo.LabelFor(new byte[] { 8, 8, 8, 8 }) != "--";
                Check("7. Offline geoip.bin (MDGP v2) lookup",
                    geoOk,
                    geo == null ? "geoip.bin not found next to exe" : ("8.8.8.8 -> " + geo.LabelFor(new byte[] { 8, 8, 8, 8 })));

                // Test 8: Modless Mode synthetic PIA UDP packet stream (IP extraction, RTT, jitter, packet loss %, spikes, GeoIP, archive merge)
                ModlessAnalyzer analyzer = new ModlessAnalyzer(geo, "192.168.137.10");
                byte[] switchIp = new byte[] { 192, 168, 137, 10 };
                byte[] oppIp = new byte[] { 8, 8, 8, 8 };
                double t = 1.0;
                ushort seq = 100;
                for (int i = 0; i < 30; i++)
                {
                    // Outbound Switch -> Opponent
                    byte[] outFrame = PiaPacketParser.BuildSyntheticPiaFrame(switchIp, 50000, oppIp, 51000, (ushort)(500 + i), 12, 64);
                    analyzer.ProcessFrame(outFrame, outFrame.Length, t);
                    // Simulate 34ms..46ms RTT + one 90ms spike on i==15 + 2 lost packets on i==10
                    double rttSec = (i == 15) ? 0.095 : (0.034 + (i % 4) * 0.004);
                    if (i == 10) seq += 2; // 2 lost packets!
                    byte[] inFrame = PiaPacketParser.BuildSyntheticPiaFrame(oppIp, 51000, switchIp, 50000, seq++, 12, 96);
                    analyzer.ProcessFrame(inFrame, inFrame.Length, t + rttSec);
                    t += (i == 15) ? 0.090 : 0.017;
                }
                LiveState modlessLive = analyzer.BuildLiveState(t + 0.1);
                List<OpponentRecord> modlessDone = analyzer.TickAndFinalizeExpired(t + 5.0);
                int mAdd, mUpd;
                List<OpponentRecord> unified = JsonArchive.MergeOpponents(merged, modlessDone, out mAdd, out mUpd);
                OpponentRecord modlessRec = modlessDone.Count > 0 ? modlessDone[0] : null;
                Check("8. Modless Mode PIA packet stream -> RTT/Jitter/Loss%/GeoIP -> Unified Archive",
                    modlessLive.InMatch && modlessLive.CurrentOpponent != null
                    && modlessRec != null && modlessRec.Source == "Modless"
                    && modlessRec.Ip == "8.8.8.8"
                    && modlessRec.LostPackets == 2 && modlessRec.PacketLossPct > 5.0
                    && modlessRec.AvgPingMs.HasValue && modlessRec.AvgPingMs.Value >= 30.0 && modlessRec.AvgPingMs.Value <= 60.0
                    && modlessRec.JitterMs.HasValue && modlessRec.JitterMs.Value > 0.0
                    && modlessRec.Spikes >= 1
                    && unified.Count == 3 && mAdd == 1,
                    modlessRec == null ? "no record finalized" : string.Format("ip={0} lost={1} loss={2:0.0}% ping={3} spikes={4}", modlessRec.Ip, modlessRec.LostPackets, modlessRec.PacketLossPct, modlessRec.AvgPingMs, modlessRec.Spikes));

                // Test 9: Hidden off-screen WPF MainWindow instantiation, 1366px fit, Loss % column, Live Panel updates & Note saving
                string testArchive = Path.Combine(tempDir, "local_past_opponents.json");
                string testConfig = Path.Combine(tempDir, "moony_desktop_config.json");
                JsonArchive.SaveLocalArchive(testArchive, unified);

                MainWindow win = new MainWindow(testArchive, testConfig, true);
                win.Show();
                win.UpdateLayout();

                List<string> cols = win.GetColumnHeaders();
                win.ApplyLiveState(actState);
                bool activeUiOk = win.LiveStatusLabelText == "In Match" && win.LiveMetricsLabelText.Contains("Loss: 0.5%");
                win.ApplyLiveState(idleState);
                bool idleUiOk = win.LiveStatusLabelText == "Searching";
                win.SetMode("Modless");
                win.SetMode("Modded");
                win.SelectFirstAndSaveNote("Verified in self-test");
                List<OpponentRecord> reloaded = JsonArchive.LoadLocalArchive(testArchive);
                bool notePersisted = reloaded.Any(delegate(OpponentRecord r) { return r.Notes == "Verified in self-test"; });
                bool layoutOk = win.Width <= 1366 && win.ActualWidth <= 1366 && win.VisibleRowCount == 3;
                win.Close();

                Check("9. Hidden WPF UI (1366px fit, Loss % column, Live Panel active/idle, Mode switch, Notes persist)",
                    layoutOk && cols.Contains("Loss %") && cols.Contains("Jitter") && activeUiOk && idleUiOk && notePersisted,
                    string.Format("w={0} rows={1} act={2} idle={3} note={4}", win.Width, win.VisibleRowCount, activeUiOk, idleUiOk, notePersisted));

                Console.WriteLine(string.Format("=== Self-Test Result: {0} passed, {1} failed ===", _passed, _failed));
                return _failed == 0 ? 0 : 1;
            }
            catch (Exception ex)
            {
                Console.WriteLine("[FAIL] Unhandled exception in self-test: " + ex.ToString());
                return 1;
            }
            finally
            {
                try { Directory.Delete(tempDir, true); } catch { }
            }
        }
    }
}
