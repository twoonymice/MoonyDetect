using System;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Windows;

[assembly: AssemblyTitle("MoonyDetect Desktop")]
[assembly: AssemblyDescription("MoonyDetect Desktop Companion & Modless Packet Analyzer for SSBU")]
[assembly: AssemblyVersion("1.3.0.0")]
[assembly: AssemblyFileVersion("1.3.0.0")]

namespace MoonyDetectDesktop
{
    public static class Program
    {
        [DllImport("kernel32.dll")]
        private static extern bool AttachConsole(int dwProcessId);

        [STAThread]
        public static int Main(string[] args)
        {
            bool isSelfTest = false;
            if (args != null)
            {
                for (int i = 0; i < args.Length; i++)
                {
                    if (string.Equals(args[i], "--self-test", StringComparison.OrdinalIgnoreCase))
                        isSelfTest = true;
                }
            }

            if (isSelfTest)
            {
                try { AttachConsole(-1); } catch { }
                Application app = new Application();
                app.ShutdownMode = ShutdownMode.OnExplicitShutdown;
                int code = SelfTest.RunAll();
                app.Shutdown(code);
                return code;
            }

            Application wpfApp = new Application();
            MainWindow main = new MainWindow(null, null, false);
            wpfApp.Run(main);
            return 0;
        }
    }
}
