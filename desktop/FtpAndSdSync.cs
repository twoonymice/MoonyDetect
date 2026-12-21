using System;
using System.Collections.Generic;
using System.IO;
using System.Net;
using System.Text;

namespace MoonyDetectDesktop
{
    public static class FtpAndSdSync
    {
        public const string RemotePastOpponentsPath = "/ultimate/moonydetect/past_opponents.json";
        public const string RemoteLiveStatePath = "/ultimate/moonydetect/live_state.json";

        /// <summary>
        /// Strictly READ-ONLY FTP download from Switch. Never uploads, modifies, or deletes anything on the Switch.
        /// Never logs or exposes credentials.
        /// </summary>
        public static bool TryDownloadFtpText(AppConfig cfg, string remotePath, int timeoutMs, out string content, out string error)
        {
            content = null;
            error = "";
            if (cfg == null || string.IsNullOrWhiteSpace(cfg.FtpHost))
            {
                error = "FTP host is not configured.";
                return false;
            }
            int port = cfg.FtpPort > 0 && cfg.FtpPort <= 65535 ? cfg.FtpPort : 5000;
            string cleanPath = remotePath.StartsWith("/") ? remotePath : ("/" + remotePath);
            string uriStr = string.Format("ftp://{0}:{1}{2}", cfg.FtpHost.Trim(), port, cleanPath);
            try
            {
                FtpWebRequest req = (FtpWebRequest)WebRequest.Create(uriStr);
                req.Method = WebRequestMethods.Ftp.DownloadFile;
                req.UseBinary = true;
                req.UsePassive = true;
                req.KeepAlive = false;
                req.Timeout = timeoutMs;
                req.ReadWriteTimeout = timeoutMs;
                if (!string.IsNullOrEmpty(cfg.FtpUser) || !string.IsNullOrEmpty(cfg.FtpPassword))
                {
                    req.Credentials = new NetworkCredential(cfg.FtpUser ?? "", cfg.FtpPassword ?? "");
                }
                else
                {
                    req.Credentials = new NetworkCredential("anonymous", "");
                }

                using (FtpWebResponse resp = (FtpWebResponse)req.GetResponse())
                using (Stream st = resp.GetResponseStream())
                using (StreamReader sr = new StreamReader(st, Encoding.UTF8))
                {
                    content = sr.ReadToEnd();
                    return true;
                }
            }
            catch (WebException wex)
            {
                FtpWebResponse resp = wex.Response as FtpWebResponse;
                if (resp != null && resp.StatusCode == FtpStatusCode.ActionNotTakenFileUnavailable)
                {
                    error = "File not found on Switch yet (" + cleanPath + ").";
                }
                else
                {
                    error = "Could not reach Switch FTP (" + wex.Status.ToString() + ").";
                }
                return false;
            }
            catch (Exception ex)
            {
                error = "FTP error: " + ex.Message;
                return false;
            }
        }

        /// <summary>
        /// Auto-detects removable/fixed drives containing \ultimate\moonydetect\past_opponents.json.
        /// </summary>
        public static List<string> FindSdCardJsonPaths()
        {
            List<string> found = new List<string>();
            try
            {
                foreach (DriveInfo drv in DriveInfo.GetDrives())
                {
                    try
                    {
                        if (!drv.IsReady) continue;
                        if (drv.DriveType != DriveType.Removable && drv.DriveType != DriveType.Fixed) continue;
                        string candidate = Path.Combine(drv.RootDirectory.FullName, "ultimate", "moonydetect", "past_opponents.json");
                        if (File.Exists(candidate))
                            found.Add(candidate);
                    }
                    catch { }
                }
            }
            catch { }
            return found;
        }
    }
}
