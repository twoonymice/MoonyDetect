using System;
using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media;

namespace MoonyDetectDesktop
{
    public static class DarkTheme
    {
        public static readonly SolidColorBrush BgWindow = new SolidColorBrush(Color.FromRgb(0x0D, 0x12, 0x1D));
        public static readonly SolidColorBrush BgCard = new SolidColorBrush(Color.FromArgb(0xE6, 0x15, 0x1C, 0x2C));
        public static readonly SolidColorBrush BgCardAlt = new SolidColorBrush(Color.FromArgb(0xE6, 0x1A, 0x23, 0x36));
        public static readonly SolidColorBrush BgInput = new SolidColorBrush(Color.FromRgb(0x1C, 0x22, 0x30));
        public static readonly SolidColorBrush BorderSubtle = new SolidColorBrush(Color.FromRgb(0x2A, 0x35, 0x4D));
        public static readonly SolidColorBrush TextPrimary = new SolidColorBrush(Color.FromRgb(0xE8, 0xEE, 0xF8));
        public static readonly SolidColorBrush TextDim = new SolidColorBrush(Color.FromRgb(0x94, 0xA3, 0xB8));
        public static readonly SolidColorBrush AccentCyan = new SolidColorBrush(Color.FromRgb(0x63, 0xB3, 0xED));
        public static readonly SolidColorBrush AccentGreen = new SolidColorBrush(Color.FromRgb(0x68, 0xD3, 0x91));
        public static readonly SolidColorBrush AccentYellow = new SolidColorBrush(Color.FromRgb(0xF6, 0xC9, 0x56));
        public static readonly SolidColorBrush AccentRed = new SolidColorBrush(Color.FromRgb(0xFC, 0x81, 0x81));
        public static readonly SolidColorBrush RowHover = new SolidColorBrush(Color.FromArgb(0x55, 0x3B, 0x82, 0xF6));
        public static readonly SolidColorBrush RowSelected = new SolidColorBrush(Color.FromArgb(0x88, 0x2B, 0x5C, 0xA8));

        private const string ComboItemXaml =
            "<Style xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' " +
            "xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='ComboBoxItem'>" +
            "<Setter Property='Background' Value='#FF1C2230'/>" +
            "<Setter Property='Foreground' Value='#FFE8EEF8'/>" +
            "<Setter Property='Padding' Value='8,4,8,4'/>" +
            "<Setter Property='BorderThickness' Value='0'/>" +
            "<Setter Property='Template'><Setter.Value>" +
            "<ControlTemplate TargetType='ComboBoxItem'>" +
            "<Border x:Name='Bd' Background='{TemplateBinding Background}' Padding='{TemplateBinding Padding}'>" +
            "<ContentPresenter VerticalAlignment='Center'/>" +
            "</Border>" +
            "<ControlTemplate.Triggers>" +
            "<Trigger Property='IsHighlighted' Value='True'><Setter TargetName='Bd' Property='Background' Value='#FF2B3A55'/></Trigger>" +
            "<Trigger Property='IsSelected' Value='True'><Setter TargetName='Bd' Property='Background' Value='#FF2B4C7E'/></Trigger>" +
            "</ControlTemplate.Triggers>" +
            "</ControlTemplate></Setter.Value></Setter></Style>";

        private const string ComboBoxXaml =
            "<Style xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' " +
            "xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='ComboBox'>" +
            "<Setter Property='Background' Value='#FF1C2230'/>" +
            "<Setter Property='Foreground' Value='#FFE8EEF8'/>" +
            "<Setter Property='BorderBrush' Value='#FF3A455C'/>" +
            "<Setter Property='BorderThickness' Value='1'/>" +
            "<Setter Property='Padding' Value='8,4,8,4'/>" +
            "<Setter Property='Template'><Setter.Value>" +
            "<ControlTemplate TargetType='ComboBox'>" +
            "<Grid>" +
            "<ToggleButton x:Name='ToggleBtn' Focusable='False' IsChecked='{Binding IsDropDownOpen, Mode=TwoWay, RelativeSource={RelativeSource TemplatedParent}}' ClickMode='Press'>" +
            "<ToggleButton.Template><ControlTemplate TargetType='ToggleButton'>" +
            "<Border x:Name='Bg' Background='#FF1C2230' BorderBrush='#FF3A455C' BorderThickness='1' CornerRadius='5'>" +
            "<Grid><Grid.ColumnDefinitions><ColumnDefinition Width='*'/><ColumnDefinition Width='22'/></Grid.ColumnDefinitions>" +
            "<Path Grid.Column='1' HorizontalAlignment='Center' VerticalAlignment='Center' Fill='#FFE8EEF8' Data='M 0 0 L 4 4 L 8 0 Z'/>" +
            "</Grid></Border>" +
            "<ControlTemplate.Triggers><Trigger Property='IsMouseOver' Value='True'><Setter TargetName='Bg' Property='Background' Value='#FF252E42'/></Trigger></ControlTemplate.Triggers>" +
            "</ControlTemplate></ToggleButton.Template></ToggleButton>" +
            "<ContentPresenter IsHitTestVisible='False' Content='{TemplateBinding SelectionBoxItem}' Margin='8,3,24,3' VerticalAlignment='Center' HorizontalAlignment='Left'/>" +
            "<Popup x:Name='Popup' Placement='Bottom' IsOpen='{TemplateBinding IsDropDownOpen}' AllowsTransparency='True' Focusable='False' PopupAnimation='Slide'>" +
            "<Border MinWidth='{TemplateBinding ActualWidth}' MaxHeight='240' Background='#FF1C2230' BorderBrush='#FF3A455C' BorderThickness='1' CornerRadius='5' Margin='0,2,0,0'>" +
            "<ScrollViewer><StackPanel IsItemsHost='True'/></ScrollViewer>" +
            "</Border></Popup>" +
            "</Grid></ControlTemplate></Setter.Value></Setter></Style>";

        public static void ApplyDarkComboStyle(ComboBox cb)
        {
            cb.Style = (Style)XamlReader.Parse(ComboBoxXaml);
            cb.ItemContainerStyle = (Style)XamlReader.Parse(ComboItemXaml);
        }

        public static Button MakeButton(string text, bool primary)
        {
            Button b = new Button();
            b.Content = text;
            b.Foreground = TextPrimary;
            b.Background = primary
                ? new SolidColorBrush(Color.FromRgb(0x25, 0x63, 0xEB))
                : new SolidColorBrush(Color.FromRgb(0x1E, 0x29, 0x3B));
            b.BorderBrush = primary
                ? new SolidColorBrush(Color.FromRgb(0x3B, 0x82, 0xF6))
                : BorderSubtle;
            b.BorderThickness = new Thickness(1);
            b.Padding = new Thickness(10, 5, 10, 5);
            b.Margin = new Thickness(3, 0, 3, 0);
            b.FontSize = 12;
            b.Cursor = System.Windows.Input.Cursors.Hand;
            return b;
        }

        public static TextBox MakeTextBox(string text, double width)
        {
            TextBox tb = new TextBox();
            tb.Text = text ?? "";
            if (width > 0) tb.Width = width;
            tb.Background = BgInput;
            tb.Foreground = TextPrimary;
            tb.CaretBrush = TextPrimary;
            tb.BorderBrush = BorderSubtle;
            tb.BorderThickness = new Thickness(1);
            tb.Padding = new Thickness(7, 4, 7, 4);
            tb.FontSize = 12;
            return tb;
        }

        public static SolidColorBrush QualityBrush(string quality)
        {
            if (string.Equals(quality, "Excellent", StringComparison.OrdinalIgnoreCase)) return AccentGreen;
            if (string.Equals(quality, "Good", StringComparison.OrdinalIgnoreCase)) return AccentCyan;
            if (string.Equals(quality, "Fair", StringComparison.OrdinalIgnoreCase)) return AccentYellow;
            return AccentRed;
        }
    }

    public class FtpSettingsDialog : Window
    {
        private readonly TextBox _hostBox;
        private readonly TextBox _portBox;
        private readonly TextBox _userBox;
        private readonly PasswordBox _passBox;
        private readonly TextBlock _statusLbl;
        public AppConfig ResultConfig { get; private set; }

        public FtpSettingsDialog(AppConfig current)
        {
            Title = "Switch Wi-Fi FTP Settings (Read-Only)";
            Width = 430;
            Height = 320;
            WindowStartupLocation = WindowStartupLocation.CenterOwner;
            ResizeMode = ResizeMode.NoResize;
            Background = DarkTheme.BgWindow;
            Foreground = DarkTheme.TextPrimary;

            StackPanel root = new StackPanel { Margin = new Thickness(18) };
            root.Children.Add(new TextBlock
            {
                Text = "Configure Switch FTP (sys-ftpd / ftpd)",
                FontSize = 15,
                FontWeight = FontWeights.SemiBold,
                Foreground = DarkTheme.AccentCyan,
                Margin = new Thickness(0, 0, 0, 4)
            });
            root.Children.Add(new TextBlock
            {
                Text = "MoonyDetect Desktop only READS past_opponents.json & live_state.json. Saved locally, never shipped.",
                FontSize = 11,
                Foreground = DarkTheme.TextDim,
                TextWrapping = TextWrapping.Wrap,
                Margin = new Thickness(0, 0, 0, 12)
            });

            Grid grid = new Grid();
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(110) });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            for (int i = 0; i < 4; i++) grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

            _hostBox = DarkTheme.MakeTextBox(current.FtpHost, 0);
            _portBox = DarkTheme.MakeTextBox(current.FtpPort.ToString(), 0);
            _userBox = DarkTheme.MakeTextBox(current.FtpUser, 0);
            _passBox = new PasswordBox
            {
                Password = current.FtpPassword ?? "",
                Background = DarkTheme.BgInput,
                Foreground = DarkTheme.TextPrimary,
                CaretBrush = DarkTheme.TextPrimary,
                BorderBrush = DarkTheme.BorderSubtle,
                BorderThickness = new Thickness(1),
                Padding = new Thickness(7, 4, 7, 4),
                FontSize = 12
            };

            AddRow(grid, 0, "Switch IP:", _hostBox);
            AddRow(grid, 1, "Port:", _portBox);
            AddRow(grid, 2, "Username:", _userBox);
            AddRow(grid, 3, "Password:", _passBox);
            root.Children.Add(grid);

            _statusLbl = new TextBlock
            {
                Text = "",
                FontSize = 11,
                Foreground = DarkTheme.TextDim,
                Margin = new Thickness(0, 8, 0, 8),
                TextWrapping = TextWrapping.Wrap
            };
            root.Children.Add(_statusLbl);

            StackPanel btns = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 6, 0, 0) };
            Button testBtn = DarkTheme.MakeButton("Test Read", false);
            Button cancelBtn = DarkTheme.MakeButton("Cancel", false);
            Button saveBtn = DarkTheme.MakeButton("Save", true);

            testBtn.Click += delegate
            {
                AppConfig probe = BuildConfig(current);
                string content, err;
                if (FtpAndSdSync.TryDownloadFtpText(probe, FtpAndSdSync.RemotePastOpponentsPath, 4000, out content, out err)
                    || FtpAndSdSync.TryDownloadFtpText(probe, FtpAndSdSync.RemoteLiveStatePath, 4000, out content, out err))
                {
                    _statusLbl.Foreground = DarkTheme.AccentGreen;
                    _statusLbl.Text = "Connected! Read MoonyDetect JSON successfully.";
                }
                else
                {
                    _statusLbl.Foreground = DarkTheme.AccentYellow;
                    _statusLbl.Text = err;
                }
            };
            cancelBtn.Click += delegate { DialogResult = false; Close(); };
            saveBtn.Click += delegate { ResultConfig = BuildConfig(current); DialogResult = true; Close(); };

            btns.Children.Add(testBtn);
            btns.Children.Add(cancelBtn);
            btns.Children.Add(saveBtn);
            root.Children.Add(btns);
            Content = root;
        }

        private AppConfig BuildConfig(AppConfig baseCfg)
        {
            int port;
            if (!int.TryParse(_portBox.Text.Trim(), out port) || port <= 0 || port > 65535) port = 5000;
            return new AppConfig
            {
                FtpHost = _hostBox.Text.Trim(),
                FtpPort = port,
                FtpUser = _userBox.Text.Trim(),
                FtpPassword = _passBox.Password,
                Mode = baseCfg.Mode,
                ModlessAdapter = baseCfg.ModlessAdapter,
                ModlessSwitchIp = baseCfg.ModlessSwitchIp,
                LiveMonitorEnabled = baseCfg.LiveMonitorEnabled,
                LastSyncUtc = baseCfg.LastSyncUtc
            };
        }

        private static void AddRow(Grid g, int row, string label, UIElement ctrl)
        {
            TextBlock tb = new TextBlock
            {
                Text = label,
                Foreground = DarkTheme.TextDim,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(0, 4, 8, 4)
            };
            FrameworkElement fe = ctrl as FrameworkElement;
            if (fe != null) fe.Margin = new Thickness(0, 4, 0, 4);
            Grid.SetRow(tb, row); Grid.SetColumn(tb, 0);
            Grid.SetRow(ctrl, row); Grid.SetColumn(ctrl, 1);
            g.Children.Add(tb);
            g.Children.Add(ctrl);
        }
    }

    public class ModlessSetupDialog : Window
    {
        public ModlessSetupDialog()
        {
            Title = "Modless Mode Setup Guide (No Switch Mods Required)";
            Width = 620;
            Height = 520;
            WindowStartupLocation = WindowStartupLocation.CenterOwner;
            Background = DarkTheme.BgWindow;
            Foreground = DarkTheme.TextPrimary;

            DockPanel dock = new DockPanel { Margin = new Thickness(18) };

            StackPanel bottom = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 12, 0, 0) };
            Button npcapBtn = DarkTheme.MakeButton("Open npcap.com", true);
            npcapBtn.Click += delegate
            {
                try { Process.Start(new ProcessStartInfo("https://npcap.com/") { UseShellExecute = true }); } catch { }
            };
            Button closeBtn = DarkTheme.MakeButton("Close", false);
            closeBtn.Click += delegate { Close(); };
            bottom.Children.Add(npcapBtn);
            bottom.Children.Add(closeBtn);
            DockPanel.SetDock(bottom, Dock.Bottom);
            dock.Children.Add(bottom);

            ScrollViewer sv = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
            StackPanel sp = new StackPanel();

            sp.Children.Add(new TextBlock
            {
                Text = "Modless Mode — Track Any Switch Without CFW or Plugins",
                FontSize = 16,
                FontWeight = FontWeights.Bold,
                Foreground = DarkTheme.AccentCyan,
                Margin = new Thickness(0, 0, 0, 8)
            });

            AddStep(sp, "Step 1: Install Npcap on Windows",
                "1. Download and install Npcap from https://npcap.com/ (free for personal use).\n" +
                "2. During installation, check \"Install Npcap in WinPcap API-compatible Mode\".\n" +
                "3. Restart MoonyDetect Desktop (run as Administrator if adapters don't open).");

            AddStep(sp, "Step 2 (Option A — Recommended): Ethernet Internet Connection Sharing (ICS)",
                "Best stability and lowest jitter — routes your Switch's wired Ethernet through your Windows PC:\n" +
                "1. Connect your Switch (via USB-to-Ethernet adapter) to your PC's Ethernet port (or a second USB Ethernet adapter).\n" +
                "2. Press Win+R, type ncpa.cpl, and press Enter.\n" +
                "3. Right-click your PC's main Internet adapter -> Properties -> Sharing tab.\n" +
                "4. Check \"Allow other network users to connect through this computer's Internet connection\" and select the Switch Ethernet adapter.\n" +
                "5. On Switch: System Settings -> Internet -> Wired Connection (Automatic DHCP works; or Manual IP 192.168.137.10, Subnet 255.255.255.0, Gateway 192.168.137.1, DNS 1.1.1.1 / 8.8.8.8).");

            AddStep(sp, "Step 2 (Option B — No Extra Cables): Windows Mobile Hotspot",
                "1. Open Windows Settings -> Network & internet -> Mobile hotspot.\n" +
                "2. Turn on Mobile hotspot (Share over Wi-Fi).\n" +
                "3. Connect your Nintendo Switch to your PC's hotspot Wi-Fi network.\n" +
                "4. In MoonyDetect Desktop, select the \"Microsoft Wi-Fi Direct Virtual Adapter\" / \"Local Area Connection*\" adapter.");

            AddStep(sp, "Step 3: Start Capturing in MoonyDetect Desktop",
                "1. Switch the top mode selector to \"Modless (PC Capture)\".\n" +
                "2. Pick your shared Ethernet or Hotspot adapter in the dropdown.\n" +
                "3. (Optional) Enter your Switch's local IP (e.g. 192.168.137.10) to filter out other devices.\n" +
                "4. Click \"Start Capture\" and play SSBU online! MoonyDetect filters for Nintendo PIA UDP packets (32 AB 98 64), measures live Ping, Jitter, Packet Loss %, Spikes, and offline GeoIP (geoip.bin), and saves every match to your Past Opponents archive.");

            sv.Content = sp;
            dock.Children.Add(sv);
            Content = dock;
        }

        private static void AddStep(StackPanel parent, string heading, string body)
        {
            Border card = new Border
            {
                Background = DarkTheme.BgCard,
                BorderBrush = DarkTheme.BorderSubtle,
                BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(6),
                Padding = new Thickness(12),
                Margin = new Thickness(0, 0, 0, 10)
            };
            StackPanel inner = new StackPanel();
            inner.Children.Add(new TextBlock
            {
                Text = heading,
                FontSize = 13,
                FontWeight = FontWeights.SemiBold,
                Foreground = DarkTheme.AccentGreen,
                Margin = new Thickness(0, 0, 0, 4)
            });
            inner.Children.Add(new TextBlock
            {
                Text = body,
                FontSize = 12,
                Foreground = DarkTheme.TextPrimary,
                TextWrapping = TextWrapping.Wrap,
                LineHeight = 18
            });
            card.Child = inner;
            parent.Children.Add(card);
        }
    }
}
