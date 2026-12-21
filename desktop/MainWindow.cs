using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Shapes;
using System.Windows.Threading;
using Microsoft.Win32;

namespace MoonyDetectDesktop
{
    public class MainWindow : Window
    {
        public const string AppVersion = "1.3.0";
        public const string CreditText = "MoonyDetect by MoonySB (Discord) | Inspired by SableDetect by nerf_0";

        private readonly string _archivePath;
        private readonly string _configPath;
        private AppConfig _config;
        private GeoIpDb _geoIp;
        private List<OpponentRecord> _allOpponents = new List<OpponentRecord>();
        private ObservableCollection<OpponentRecord> _visibleOpponents = new ObservableCollection<OpponentRecord>();

        // Mode & Live Monitor
        private ComboBox _modeCombo;
        private CheckBox _liveMonitorCheck;
        private Ellipse _liveStatusDot;
        private TextBlock _liveStatusText;
        private TextBlock _liveSummaryText;
        private TextBlock _liveMetricsText;
        private Border _modlessBar;
        private ComboBox _adapterCombo;
        private TextBox _switchIpBox;
        private Button _captureToggleBtn;
        private Border _npcapBanner;
        private TextBlock _npcapBannerText;
        private List<CaptureAdapterInfo> _adapters = new List<CaptureAdapterInfo>();
        private NpcapCaptureService _npcap = new NpcapCaptureService();
        private ModlessAnalyzer _modlessAnalyzer;
        private DispatcherTimer _liveTimer;
        private volatile bool _ftpPollBusy;
        private bool _wasInMatch;
        private string _lastLiveOpponentKey = "";
        private Stopwatch _modlessClock = new Stopwatch();

        // Stats bar
        private TextBlock _statUnique;
        private TextBlock _statEncounters;
        private TextBlock _statAvgPing;
        private TextBlock _statAvgLoss;
        private TextBlock _statLastSync;

        // Search & Table
        private TextBox _searchBox;
        private ComboBox _filterCombo;
        private DataGrid _grid;

        // Detail panel
        private TextBlock _detailTitle;
        private TextBlock _detailSubtitle;
        private TextBlock _detailStats;
        private ListBox _encounterList;
        private WrapPanel _quickTagPanel;
        private TextBox _notesBox;
        private Button _saveNotesBtn;
        private TextBlock _footerStatus;

        private OpponentRecord _selected;
        private static readonly string[] QuickTagChoices = new string[]
        {
            "Wired", "WiFi", "Good Conn", "Lag", "Packet Loss", "Tournament", "Rematch"
        };

        public MainWindow(string customArchivePath, string customConfigPath, bool selfTestHidden)
        {
            string baseDir = AppDomain.CurrentDomain.BaseDirectory;
            _archivePath = string.IsNullOrEmpty(customArchivePath)
                ? System.IO.Path.Combine(baseDir, "local_past_opponents.json")
                : customArchivePath;
            _configPath = string.IsNullOrEmpty(customConfigPath)
                ? System.IO.Path.Combine(baseDir, "moony_desktop_config.json")
                : customConfigPath;

            _config = JsonArchive.LoadConfig(_configPath);
            _geoIp = GeoIpDb.TryLoadDefault();
            _allOpponents = JsonArchive.LoadLocalArchive(_archivePath);

            Title = "MoonyDetect Desktop v" + AppVersion;
            Width = 1260;
            Height = 720;
            MinWidth = 960;
            MinHeight = 600;
            Background = DarkTheme.BgWindow;
            Foreground = DarkTheme.TextPrimary;
            AllowDrop = true;
            Drop += OnWindowDrop;
            DragOver += OnWindowDragOver;

            if (selfTestHidden)
            {
                WindowStartupLocation = WindowStartupLocation.Manual;
                Left = -32000;
                Top = -32000;
                Opacity = 0;
                ShowInTaskbar = false;
            }
            else
            {
                WindowStartupLocation = WindowStartupLocation.CenterScreen;
            }

            BuildUi();
            ApplyModeUi(_config.Mode, !selfTestHidden);
            RefreshTableAndStats();

            _liveTimer = new DispatcherTimer();
            _liveTimer.Interval = TimeSpan.FromSeconds(2.0);
            _liveTimer.Tick += OnLiveTimerTick;
            if (!selfTestHidden)
            {
                _liveMonitorCheck.IsChecked = _config.LiveMonitorEnabled;
                if (_config.LiveMonitorEnabled && _config.Mode == "Modded")
                    _liveTimer.Start();
            }

            Closing += delegate
            {
                try { _liveTimer.Stop(); } catch { }
                StopModlessCapture(true);
                _npcap.Dispose();
            };
        }

        private void BuildUi()
        {
            DockPanel root = new DockPanel { Margin = new Thickness(12, 10, 12, 8) };

            // 1. Header toolbar
            Border headerCard = new Border
            {
                Background = DarkTheme.BgCard,
                BorderBrush = DarkTheme.BorderSubtle,
                BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(8),
                Padding = new Thickness(12, 8, 12, 8),
                Margin = new Thickness(0, 0, 0, 8)
            };
            DockPanel headerDock = new DockPanel();

            StackPanel titleStack = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
            titleStack.Children.Add(new TextBlock
            {
                Text = "MoonyDetect Desktop",
                FontSize = 17,
                FontWeight = FontWeights.Bold,
                Foreground = DarkTheme.AccentCyan,
                VerticalAlignment = VerticalAlignment.Center
            });
            titleStack.Children.Add(new TextBlock
            {
                Text = " v" + AppVersion,
                FontSize = 12,
                Foreground = DarkTheme.TextDim,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(4, 2, 14, 0)
            });

            _modeCombo = new ComboBox { Width = 175, FontSize = 12 };
            DarkTheme.ApplyDarkComboStyle(_modeCombo);
            _modeCombo.Items.Add("Modded Switch");
            _modeCombo.Items.Add("Modless (PC Capture)");
            _modeCombo.SelectedIndex = string.Equals(_config.Mode, "Modless", StringComparison.OrdinalIgnoreCase) ? 1 : 0;
            _modeCombo.SelectionChanged += delegate
            {
                string m = _modeCombo.SelectedIndex == 1 ? "Modless" : "Modded";
                _config.Mode = m;
                JsonArchive.SaveConfig(_configPath, _config);
                ApplyModeUi(m, true);
            };
            titleStack.Children.Add(_modeCombo);
            DockPanel.SetDock(titleStack, Dock.Left);
            headerDock.Children.Add(titleStack);

            StackPanel actions = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Center };
            Button syncFtpBtn = DarkTheme.MakeButton("Sync FTP", true);
            Button syncSdBtn = DarkTheme.MakeButton("Sync SD", false);
            Button openJsonBtn = DarkTheme.MakeButton("Open JSON", false);
            Button ftpCfgBtn = DarkTheme.MakeButton("FTP Settings", false);
            Button guideBtn = DarkTheme.MakeButton("Modless Guide", false);
            Button expCsvBtn = DarkTheme.MakeButton("Export CSV", false);
            Button expJsonBtn = DarkTheme.MakeButton("Export JSON", false);

            syncFtpBtn.Click += delegate { SyncFromFtpAsync(false); };
            syncSdBtn.Click += delegate { SyncFromSdCard(); };
            openJsonBtn.Click += delegate { OpenJsonDialog(); };
            ftpCfgBtn.Click += delegate { OpenFtpSettings(); };
            guideBtn.Click += delegate { ModlessSetupDialog dlg = new ModlessSetupDialog { Owner = this }; dlg.ShowDialog(); };
            expCsvBtn.Click += delegate { ExportFilteredCsv(); };
            expJsonBtn.Click += delegate { ExportFilteredJson(); };

            actions.Children.Add(syncFtpBtn);
            actions.Children.Add(syncSdBtn);
            actions.Children.Add(openJsonBtn);
            actions.Children.Add(ftpCfgBtn);
            actions.Children.Add(guideBtn);
            actions.Children.Add(expCsvBtn);
            actions.Children.Add(expJsonBtn);
            headerDock.Children.Add(actions);

            headerCard.Child = headerDock;
            DockPanel.SetDock(headerCard, Dock.Top);
            root.Children.Add(headerCard);

            // 2. Live Match Telemetry Banner/Panel
            Border liveCard = new Border
            {
                Background = DarkTheme.BgCardAlt,
                BorderBrush = DarkTheme.BorderSubtle,
                BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(8),
                Padding = new Thickness(12, 8, 12, 8),
                Margin = new Thickness(0, 0, 0, 8)
            };
            StackPanel liveStack = new StackPanel();

            DockPanel liveTop = new DockPanel();
            StackPanel liveLeft = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
            _liveStatusDot = new Ellipse { Width = 10, Height = 10, Fill = DarkTheme.TextDim, Margin = new Thickness(0, 0, 7, 0) };
            _liveStatusText = new TextBlock { Text = "Offline", FontWeight = FontWeights.SemiBold, FontSize = 12, Foreground = DarkTheme.TextDim, Margin = new Thickness(0, 0, 12, 0) };
            _liveSummaryText = new TextBlock { Text = "Live Match Telemetry — enable Live Monitor (FTP) or Start Modless Capture", FontSize = 12, Foreground = DarkTheme.TextPrimary };
            liveLeft.Children.Add(_liveStatusDot);
            liveLeft.Children.Add(_liveStatusText);
            liveLeft.Children.Add(_liveSummaryText);
            DockPanel.SetDock(liveLeft, Dock.Left);
            liveTop.Children.Add(liveLeft);

            _liveMonitorCheck = new CheckBox
            {
                Content = "Live Monitor (FTP 2s)",
                Foreground = DarkTheme.TextPrimary,
                FontSize = 12,
                VerticalAlignment = VerticalAlignment.Center,
                HorizontalAlignment = HorizontalAlignment.Right
            };
            _liveMonitorCheck.Checked += delegate
            {
                _config.LiveMonitorEnabled = true;
                JsonArchive.SaveConfig(_configPath, _config);
                if (_config.Mode == "Modded")
                {
                    _liveTimer.Start();
                    PollFtpLiveStateAsync();
                }
            };
            _liveMonitorCheck.Unchecked += delegate
            {
                _config.LiveMonitorEnabled = false;
                JsonArchive.SaveConfig(_configPath, _config);
                if (_config.Mode == "Modded")
                {
                    _liveTimer.Stop();
                    SetLiveBadge("Offline", DarkTheme.TextDim, "Live Monitor paused");
                }
            };
            liveTop.Children.Add(_liveMonitorCheck);
            liveStack.Children.Add(liveTop);

            _liveMetricsText = new TextBlock
            {
                Text = "No active match detected.",
                FontSize = 12,
                Foreground = DarkTheme.TextDim,
                Margin = new Thickness(17, 4, 0, 0),
                TextWrapping = TextWrapping.Wrap
            };
            liveStack.Children.Add(_liveMetricsText);

            // Modless controls bar (visible in Modless mode)
            _modlessBar = new Border
            {
                Margin = new Thickness(0, 7, 0, 0),
                Padding = new Thickness(0, 6, 0, 0),
                BorderBrush = DarkTheme.BorderSubtle,
                BorderThickness = new Thickness(0, 1, 0, 0),
                Visibility = Visibility.Collapsed
            };
            StackPanel modlessOuter = new StackPanel();
            StackPanel modlessRow = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
            modlessRow.Children.Add(new TextBlock { Text = "Adapter:", Foreground = DarkTheme.TextDim, FontSize = 12, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 6, 0) });
            _adapterCombo = new ComboBox { Width = 340, FontSize = 12 };
            DarkTheme.ApplyDarkComboStyle(_adapterCombo);
            modlessRow.Children.Add(_adapterCombo);

            modlessRow.Children.Add(new TextBlock { Text = "Switch IP (optional):", Foreground = DarkTheme.TextDim, FontSize = 12, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(12, 0, 6, 0) });
            _switchIpBox = DarkTheme.MakeTextBox(_config.ModlessSwitchIp, 125);
            modlessRow.Children.Add(_switchIpBox);

            _captureToggleBtn = DarkTheme.MakeButton("Start Modless Capture", true);
            _captureToggleBtn.Margin = new Thickness(10, 0, 0, 0);
            _captureToggleBtn.Click += delegate
            {
                if (_npcap.IsRunning) StopModlessCapture(false);
                else StartModlessCapture();
            };
            modlessRow.Children.Add(_captureToggleBtn);

            Button refreshAdaptersBtn = DarkTheme.MakeButton("Refresh", false);
            refreshAdaptersBtn.Click += delegate { RefreshNpcapAdapters(); };
            modlessRow.Children.Add(refreshAdaptersBtn);
            modlessOuter.Children.Add(modlessRow);

            // Friendly Npcap missing banner
            _npcapBanner = new Border
            {
                Background = new SolidColorBrush(Color.FromArgb(0x44, 0xF5, 0x9E, 0x0B)),
                BorderBrush = DarkTheme.AccentYellow,
                BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(5),
                Padding = new Thickness(8, 5, 8, 5),
                Margin = new Thickness(0, 6, 0, 0),
                Visibility = Visibility.Collapsed
            };
            DockPanel npDock = new DockPanel();
            Button installNpcapBtn = DarkTheme.MakeButton("Install Npcap (npcap.com)", true);
            installNpcapBtn.Click += delegate
            {
                try { Process.Start(new ProcessStartInfo("https://npcap.com/") { UseShellExecute = true }); } catch { }
            };
            DockPanel.SetDock(installNpcapBtn, Dock.Right);
            npDock.Children.Add(installNpcapBtn);
            _npcapBannerText = new TextBlock { Text = "", Foreground = DarkTheme.AccentYellow, FontSize = 12, VerticalAlignment = VerticalAlignment.Center, TextWrapping = TextWrapping.Wrap };
            npDock.Children.Add(_npcapBannerText);
            _npcapBanner.Child = npDock;
            modlessOuter.Children.Add(_npcapBanner);

            _modlessBar.Child = modlessOuter;
            liveStack.Children.Add(_modlessBar);

            liveCard.Child = liveStack;
            DockPanel.SetDock(liveCard, Dock.Top);
            root.Children.Add(liveCard);

            // 3. Summary stats bar + Search/Filter toolbar
            Grid topBarGrid = new Grid { Margin = new Thickness(0, 0, 0, 8) };
            topBarGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            topBarGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            StackPanel statsRow = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
            _statUnique = AddStatPill(statsRow, "Unique Opponents", "0");
            _statEncounters = AddStatPill(statsRow, "Encounters", "0");
            _statAvgPing = AddStatPill(statsRow, "Avg Ping", "--");
            _statAvgLoss = AddStatPill(statsRow, "Avg Loss", "0.0%");
            _statLastSync = AddStatPill(statsRow, "Last Synced", string.IsNullOrEmpty(_config.LastSyncUtc) ? "Never" : _config.LastSyncUtc);
            Grid.SetColumn(statsRow, 0);
            topBarGrid.Children.Add(statsRow);

            StackPanel filterRow = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
            filterRow.Children.Add(new TextBlock { Text = "Search:", Foreground = DarkTheme.TextDim, FontSize = 12, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 6, 0) });
            _searchBox = DarkTheme.MakeTextBox("", 200);
            _searchBox.TextChanged += delegate { RefreshTableAndStats(); };
            filterRow.Children.Add(_searchBox);

            _filterCombo = new ComboBox { Width = 165, Margin = new Thickness(8, 0, 0, 0), FontSize = 12 };
            DarkTheme.ApplyDarkComboStyle(_filterCombo);
            _filterCombo.Items.Add("All");
            _filterCombo.Items.Add("Repeat Opponents");
            _filterCombo.Items.Add("High Ping (>80ms)");
            _filterCombo.Items.Add("Packet Loss (>1%)");
            _filterCombo.Items.Add("With Notes");
            _filterCombo.Items.Add("Modded");
            _filterCombo.Items.Add("Modless");
            _filterCombo.SelectedIndex = 0;
            _filterCombo.SelectionChanged += delegate { RefreshTableAndStats(); };
            filterRow.Children.Add(_filterCombo);

            Grid.SetColumn(filterRow, 1);
            topBarGrid.Children.Add(filterRow);
            DockPanel.SetDock(topBarGrid, Dock.Top);
            root.Children.Add(topBarGrid);

            // 4. Footer
            Border footer = new Border
            {
                Margin = new Thickness(0, 8, 0, 0),
                Padding = new Thickness(4, 4, 4, 0),
                BorderBrush = DarkTheme.BorderSubtle,
                BorderThickness = new Thickness(0, 1, 0, 0)
            };
            DockPanel footerDock = new DockPanel();
            TextBlock credit = new TextBlock { Text = CreditText, FontSize = 11, Foreground = DarkTheme.TextDim };
            DockPanel.SetDock(credit, Dock.Left);
            footerDock.Children.Add(credit);

            _footerStatus = new TextBlock
            {
                Text = "Drop past_opponents.json anywhere to import. GeoIP: " + (_geoIp != null ? (_geoIp.RegionCount + " regions loaded") : "offline db not found"),
                FontSize = 11,
                Foreground = DarkTheme.TextDim,
                HorizontalAlignment = HorizontalAlignment.Right
            };
            footerDock.Children.Add(_footerStatus);
            footer.Child = footerDock;
            DockPanel.SetDock(footer, Dock.Bottom);
            root.Children.Add(footer);

            // 5. Main Split: Past Opponents DataGrid (left) + Opponent Detail Panel (right)
            Grid split = new Grid();
            split.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(2.2, GridUnitType.Star) });
            split.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(10) });
            split.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1.0, GridUnitType.Star), MinWidth = 310 });

            Border gridCard = new Border
            {
                Background = DarkTheme.BgCard,
                BorderBrush = DarkTheme.BorderSubtle,
                BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(8),
                Padding = new Thickness(4)
            };
            _grid = BuildDataGrid();
            gridCard.Child = _grid;
            Grid.SetColumn(gridCard, 0);
            split.Children.Add(gridCard);

            Border detailCard = BuildDetailPanel();
            Grid.SetColumn(detailCard, 2);
            split.Children.Add(detailCard);

            root.Children.Add(split);
            Content = root;
        }

        private TextBlock AddStatPill(StackPanel parent, string label, string value)
        {
            Border b = new Border
            {
                Background = DarkTheme.BgCard,
                BorderBrush = DarkTheme.BorderSubtle,
                BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(6),
                Padding = new Thickness(9, 4, 9, 4),
                Margin = new Thickness(0, 0, 6, 0)
            };
            StackPanel sp = new StackPanel();
            sp.Children.Add(new TextBlock { Text = label, FontSize = 10, Foreground = DarkTheme.TextDim });
            TextBlock val = new TextBlock { Text = value, FontSize = 13, FontWeight = FontWeights.SemiBold, Foreground = DarkTheme.TextPrimary };
            sp.Children.Add(val);
            b.Child = sp;
            parent.Children.Add(b);
            return val;
        }

        private DataGrid BuildDataGrid()
        {
            DataGrid dg = new DataGrid
            {
                ItemsSource = _visibleOpponents,
                AutoGenerateColumns = false,
                IsReadOnly = true,
                CanUserAddRows = false,
                CanUserDeleteRows = false,
                CanUserReorderColumns = true,
                CanUserSortColumns = true,
                SelectionMode = DataGridSelectionMode.Single,
                HeadersVisibility = DataGridHeadersVisibility.Column,
                GridLinesVisibility = DataGridGridLinesVisibility.Horizontal,
                HorizontalGridLinesBrush = new SolidColorBrush(Color.FromRgb(0x1E, 0x29, 0x3B)),
                Background = Brushes.Transparent,
                RowBackground = Brushes.Transparent,
                AlternatingRowBackground = new SolidColorBrush(Color.FromArgb(0x22, 0xFF, 0xFF, 0xFF)),
                Foreground = DarkTheme.TextPrimary,
                BorderThickness = new Thickness(0),
                FontSize = 12,
                RowHeight = 28
            };

            // Column header dark style
            Style hdrStyle = new Style(typeof(DataGridColumnHeader));
            hdrStyle.Setters.Add(new Setter(Control.BackgroundProperty, new SolidColorBrush(Color.FromRgb(0x11, 0x18, 0x27))));
            hdrStyle.Setters.Add(new Setter(Control.ForegroundProperty, DarkTheme.AccentCyan));
            hdrStyle.Setters.Add(new Setter(Control.FontWeightProperty, FontWeights.SemiBold));
            hdrStyle.Setters.Add(new Setter(Control.PaddingProperty, new Thickness(7, 6, 7, 6)));
            hdrStyle.Setters.Add(new Setter(Control.BorderBrushProperty, DarkTheme.BorderSubtle));
            hdrStyle.Setters.Add(new Setter(Control.BorderThicknessProperty, new Thickness(0, 0, 1, 1)));
            dg.ColumnHeaderStyle = hdrStyle;

            // File Explorer-style subtle hover highlight on rows
            Style rowStyle = new Style(typeof(DataGridRow));
            rowStyle.Setters.Add(new Setter(Control.BackgroundProperty, Brushes.Transparent));
            rowStyle.Setters.Add(new Setter(Control.ForegroundProperty, DarkTheme.TextPrimary));
            Trigger hoverTrig = new Trigger { Property = UIElement.IsMouseOverProperty, Value = true };
            hoverTrig.Setters.Add(new Setter(Control.BackgroundProperty, DarkTheme.RowHover));
            rowStyle.Triggers.Add(hoverTrig);
            Trigger selTrig = new Trigger { Property = DataGridRow.IsSelectedProperty, Value = true };
            selTrig.Setters.Add(new Setter(Control.BackgroundProperty, DarkTheme.RowSelected));
            rowStyle.Triggers.Add(selTrig);
            dg.RowStyle = rowStyle;

            Style cellStyle = new Style(typeof(DataGridCell));
            cellStyle.Setters.Add(new Setter(Control.BorderThicknessProperty, new Thickness(0)));
            cellStyle.Setters.Add(new Setter(Control.PaddingProperty, new Thickness(6, 0, 6, 0)));
            cellStyle.Setters.Add(new Setter(Control.BackgroundProperty, Brushes.Transparent));
            cellStyle.Setters.Add(new Setter(Control.ForegroundProperty, DarkTheme.TextPrimary));
            dg.CellStyle = cellStyle;

            AddCol(dg, "Tag", "Tag", "Tag", 115);
            AddCol(dg, "Src", "Source", "Source", 58);
            AddCol(dg, "Enc", "EncounterCount", "EncounterCount", 42);
            AddCol(dg, "Avg Ping", "AvgPingDisplay", "AvgPingSort", 68);
            AddCol(dg, "Max Ping", "MaxPingDisplay", "MaxPingSort", 68);
            AddCol(dg, "Jitter", "JitterDisplay", "JitterSort", 58);
            AddCol(dg, "Loss %", "LossDisplay", "PacketLossPct", 58);
            AddCol(dg, "Spikes", "Spikes", "Spikes", 50);
            AddCol(dg, "Quality", "ConnectionQuality", "ConnectionQuality", 68);
            AddCol(dg, "Location", "LocationDisplay", "LocationDisplay", 90);
            AddCol(dg, "IP", "IpDisplay", "IpDisplay", 92);
            AddCol(dg, "Last Seen", "LastSeenDisplay", "LastSeen", 112);
            AddCol(dg, "Notes", "NotesPreview", "Notes", 110);

            dg.SelectionChanged += delegate { UpdateDetailPanel(dg.SelectedItem as OpponentRecord); };
            return dg;
        }

        private static void AddCol(DataGrid dg, string header, string bindPath, string sortPath, double width)
        {
            dg.Columns.Add(new DataGridTextColumn
            {
                Header = header,
                Binding = new Binding(bindPath),
                SortMemberPath = sortPath,
                Width = new DataGridLength(width)
            });
        }

        private Border BuildDetailPanel()
        {
            Border card = new Border
            {
                Background = DarkTheme.BgCard,
                BorderBrush = DarkTheme.BorderSubtle,
                BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(8),
                Padding = new Thickness(12)
            };

            DockPanel dock = new DockPanel();

            // Notes editor at bottom
            StackPanel notesArea = new StackPanel { Margin = new Thickness(0, 8, 0, 0) };
            notesArea.Children.Add(new TextBlock { Text = "Quick Tags", FontSize = 11, FontWeight = FontWeights.SemiBold, Foreground = DarkTheme.AccentCyan, Margin = new Thickness(0, 0, 0, 4) });
            _quickTagPanel = new WrapPanel { Margin = new Thickness(0, 0, 0, 6) };
            notesArea.Children.Add(_quickTagPanel);

            notesArea.Children.Add(new TextBlock { Text = "Local Notes (saved to local archive)", FontSize = 11, FontWeight = FontWeights.SemiBold, Foreground = DarkTheme.AccentCyan, Margin = new Thickness(0, 0, 0, 4) });
            _notesBox = DarkTheme.MakeTextBox("", 0);
            _notesBox.Height = 64;
            _notesBox.AcceptsReturn = true;
            _notesBox.TextWrapping = TextWrapping.Wrap;
            _notesBox.VerticalScrollBarVisibility = ScrollBarVisibility.Auto;
            notesArea.Children.Add(_notesBox);

            _saveNotesBtn = DarkTheme.MakeButton("Save Notes", true);
            _saveNotesBtn.HorizontalAlignment = HorizontalAlignment.Right;
            _saveNotesBtn.Margin = new Thickness(0, 6, 0, 0);
            _saveNotesBtn.Click += delegate { SaveCurrentNotes(); };
            notesArea.Children.Add(_saveNotesBtn);
            DockPanel.SetDock(notesArea, Dock.Bottom);
            dock.Children.Add(notesArea);

            // Header + telemetry stats at top
            StackPanel topInfo = new StackPanel();
            _detailTitle = new TextBlock { Text = "Select an Opponent", FontSize = 15, FontWeight = FontWeights.Bold, Foreground = DarkTheme.AccentCyan };
            _detailSubtitle = new TextBlock { Text = "Click any row to inspect full GeoIP, packet loss, jitter & encounter history.", FontSize = 11, Foreground = DarkTheme.TextDim, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 2, 0, 8) };
            _detailStats = new TextBlock { Text = "", FontSize = 12, Foreground = DarkTheme.TextPrimary, TextWrapping = TextWrapping.Wrap, LineHeight = 18, Margin = new Thickness(0, 0, 0, 8) };
            topInfo.Children.Add(_detailTitle);
            topInfo.Children.Add(_detailSubtitle);
            topInfo.Children.Add(_detailStats);
            topInfo.Children.Add(new TextBlock { Text = "Encounter Timeline", FontSize = 11, FontWeight = FontWeights.SemiBold, Foreground = DarkTheme.AccentCyan, Margin = new Thickness(0, 2, 0, 4) });
            DockPanel.SetDock(topInfo, Dock.Top);
            dock.Children.Add(topInfo);

            _encounterList = new ListBox
            {
                Background = DarkTheme.BgInput,
                Foreground = DarkTheme.TextPrimary,
                BorderBrush = DarkTheme.BorderSubtle,
                BorderThickness = new Thickness(1),
                FontSize = 11
            };
            dock.Children.Add(_encounterList);

            card.Child = dock;
            return card;
        }

        private void UpdateDetailPanel(OpponentRecord rec)
        {
            _selected = rec;
            _quickTagPanel.Children.Clear();
            _encounterList.Items.Clear();

            if (rec == null)
            {
                _detailTitle.Text = "Select an Opponent";
                _detailSubtitle.Text = "Click any row to inspect full GeoIP, packet loss, jitter & encounter history.";
                _detailStats.Text = "";
                _notesBox.Text = "";
                _notesBox.IsEnabled = false;
                _saveNotesBtn.IsEnabled = false;
                return;
            }

            _notesBox.IsEnabled = true;
            _saveNotesBtn.IsEnabled = true;
            _detailTitle.Text = rec.Tag;
            _detailSubtitle.Text = string.Format(
                "Source: {0}  |  Location: {1}  |  IP: {2}  |  Encounters: {3}",
                rec.Source, rec.LocationDisplay, rec.IpDisplay, rec.EncounterCount
            );

            string pingRange = (rec.MinPingMs.HasValue && rec.MaxPingMs.HasValue)
                ? string.Format("{0}–{1} ms", rec.MinPingMs.Value, rec.MaxPingMs.Value)
                : "--";
            string dqNote = rec.HighDq ? "HIGH (DQ level)" : "Normal";
            string ispLine = string.IsNullOrEmpty(rec.Isp) ? "--" : rec.Isp;

            _detailStats.Text = string.Format(
                CultureInfo.InvariantCulture,
                "Quality: {0} ({1}, {2})\n" +
                "Ping: Last {3}  |  Avg {4}  |  Range {5}\n" +
                "Jitter: {6}  |  Packet Loss: {7:0.00}% ({8} lost / {9} pkts, {10} dups)\n" +
                "Interruptions: {11} spikes, {12} late, {13} OOO  |  60s Window: {14}/{15}/{16} ({17})\n" +
                "ISP: {18}  |  Mode: {19}  |  First: {20}",
                rec.ConnectionQuality, rec.Stability, rec.Net,
                rec.LastPingMs.HasValue ? (rec.LastPingMs.Value + " ms") : "--",
                rec.AvgPingDisplay, pingRange,
                rec.JitterDisplay, rec.PacketLossPct, rec.LostPackets, rec.Packets, rec.DupPackets,
                rec.Spikes, rec.Late, rec.Ooo,
                rec.WinSpikes, rec.WinLate, rec.WinOoo, dqNote,
                ispLine, rec.MatchMode,
                string.IsNullOrEmpty(rec.FirstSeen) ? "--" : rec.FirstSeen.Replace("T", " ").Replace("Z", "")
            );

            foreach (string tag in QuickTagChoices)
            {
                bool active = rec.QuickTags != null && rec.QuickTags.Contains(tag);
                Button chip = new Button
                {
                    Content = tag,
                    FontSize = 10,
                    Padding = new Thickness(6, 2, 6, 2),
                    Margin = new Thickness(0, 0, 4, 4),
                    Foreground = DarkTheme.TextPrimary,
                    Background = active
                        ? new SolidColorBrush(Color.FromRgb(0x25, 0x63, 0xEB))
                        : new SolidColorBrush(Color.FromRgb(0x1E, 0x29, 0x3B)),
                    BorderBrush = active ? DarkTheme.AccentCyan : DarkTheme.BorderSubtle,
                    BorderThickness = new Thickness(1),
                    Cursor = Cursors.Hand
                };
                string capturedTag = tag;
                chip.Click += delegate
                {
                    if (_selected == null) return;
                    if (_selected.QuickTags == null) _selected.QuickTags = new List<string>();
                    if (_selected.QuickTags.Contains(capturedTag)) _selected.QuickTags.Remove(capturedTag);
                    else _selected.QuickTags.Add(capturedTag);
                    JsonArchive.SaveLocalArchive(_archivePath, _allOpponents);
                    UpdateDetailPanel(_selected);
                    RefreshTableAndStats();
                };
                _quickTagPanel.Children.Add(chip);
            }

            foreach (EncounterRecord enc in rec.Encounters)
            {
                _encounterList.Items.Add(enc.SummaryLine);
            }
            if (rec.Encounters.Count == 0)
            {
                _encounterList.Items.Add("No individual encounter timeline entries recorded.");
            }

            _notesBox.Text = rec.Notes ?? "";
        }

        public void SaveCurrentNotes()
        {
            if (_selected == null) return;
            _selected.Notes = _notesBox.Text ?? "";
            JsonArchive.SaveLocalArchive(_archivePath, _allOpponents);
            RefreshTableAndStats();
            _footerStatus.Text = "Saved notes for " + _selected.Tag + " to local archive.";
        }

        private void RefreshTableAndStats()
        {
            string q = _searchBox != null ? _searchBox.Text : "";
            string fm = (_filterCombo != null && _filterCombo.SelectedItem != null) ? _filterCombo.SelectedItem.ToString() : "All";
            List<OpponentRecord> filtered = JsonArchive.FilterOpponents(_allOpponents, q, fm);

            string keepId = _selected != null ? _selected.Id : null;
            _visibleOpponents.Clear();
            foreach (OpponentRecord r in filtered) _visibleOpponents.Add(r);

            if (keepId != null)
            {
                OpponentRecord found = _visibleOpponents.FirstOrDefault(delegate(OpponentRecord x) { return x.Id == keepId; });
                if (found != null) _grid.SelectedItem = found;
            }

            int totalEnc = 0;
            double pingSum = 0; int pingN = 0;
            double lossSum = 0;
            foreach (OpponentRecord r in _allOpponents)
            {
                totalEnc += r.EncounterCount;
                if (r.AvgPingSort > 0) { pingSum += r.AvgPingSort; pingN++; }
                lossSum += r.PacketLossPct;
            }
            _statUnique.Text = _allOpponents.Count.ToString();
            _statEncounters.Text = totalEnc.ToString();
            _statAvgPing.Text = pingN > 0 ? string.Format(CultureInfo.InvariantCulture, "{0:0.0} ms", pingSum / pingN) : "--";
            _statAvgLoss.Text = _allOpponents.Count > 0 ? string.Format(CultureInfo.InvariantCulture, "{0:0.1}%", lossSum / _allOpponents.Count) : "0.0%";
            _statLastSync.Text = string.IsNullOrEmpty(_config.LastSyncUtc) ? "Never" : _config.LastSyncUtc;
        }

        public void SetMode(string mode)
        {
            _config.Mode = string.Equals(mode, "Modless", StringComparison.OrdinalIgnoreCase) ? "Modless" : "Modded";
            _modeCombo.SelectedIndex = _config.Mode == "Modless" ? 1 : 0;
            ApplyModeUi(_config.Mode, false);
        }

        private void ApplyModeUi(string mode, bool probeNpcap)
        {
            bool isModless = string.Equals(mode, "Modless", StringComparison.OrdinalIgnoreCase);
            _modlessBar.Visibility = isModless ? Visibility.Visible : Visibility.Collapsed;
            _liveMonitorCheck.Visibility = isModless ? Visibility.Collapsed : Visibility.Visible;

            if (isModless)
            {
                if (!_npcap.IsRunning) _liveTimer.Stop();
                if (probeNpcap) RefreshNpcapAdapters();
            }
            else
            {
                StopModlessCapture(false);
                if (_liveMonitorCheck.IsChecked == true) _liveTimer.Start();
            }
        }

        private void RefreshNpcapAdapters()
        {
            string msg;
            List<CaptureAdapterInfo> devs;
            bool ok = NpcapCaptureService.CheckNpcapAvailable(out msg, out devs);
            _adapters = devs;
            _adapterCombo.Items.Clear();
            foreach (CaptureAdapterInfo a in devs) _adapterCombo.Items.Add(a);
            if (_adapterCombo.Items.Count > 0)
            {
                int idx = 0;
                if (!string.IsNullOrEmpty(_config.ModlessAdapter))
                {
                    for (int i = 0; i < devs.Count; i++)
                    {
                        if (devs[i].DeviceName == _config.ModlessAdapter) { idx = i; break; }
                    }
                }
                _adapterCombo.SelectedIndex = idx;
            }
            _npcapBanner.Visibility = ok ? Visibility.Collapsed : Visibility.Visible;
            _npcapBannerText.Text = msg;
            _captureToggleBtn.IsEnabled = ok;
        }

        private void StartModlessCapture()
        {
            CaptureAdapterInfo sel = _adapterCombo.SelectedItem as CaptureAdapterInfo;
            if (sel == null)
            {
                _footerStatus.Text = "Select a network adapter first.";
                return;
            }
            _config.ModlessAdapter = sel.DeviceName;
            _config.ModlessSwitchIp = _switchIpBox.Text.Trim();
            JsonArchive.SaveConfig(_configPath, _config);

            _modlessAnalyzer = new ModlessAnalyzer(_geoIp, _config.ModlessSwitchIp);
            string err;
            if (!_npcap.Start(sel.DeviceName, _modlessAnalyzer, out err))
            {
                _npcapBanner.Visibility = Visibility.Visible;
                _npcapBannerText.Text = err;
                SetLiveBadge("Offline", DarkTheme.AccentRed, err);
                return;
            }
            _modlessClock.Restart();
            _captureToggleBtn.Content = "Stop Capture";
            _liveTimer.Start();
            SetLiveBadge("Capturing", DarkTheme.AccentGreen, "Modless capture active on " + sel.ToString() + " — waiting for SSBU PIA match...");
        }

        private void StopModlessCapture(bool closing)
        {
            if (_npcap.IsRunning) _npcap.Stop();
            if (_modlessAnalyzer != null)
            {
                List<OpponentRecord> drained = _modlessAnalyzer.DrainAll("capture stopped");
                if (drained.Count > 0)
                {
                    int add, upd;
                    _allOpponents = JsonArchive.MergeOpponents(_allOpponents, drained, out add, out upd);
                    JsonArchive.SaveLocalArchive(_archivePath, _allOpponents);
                    if (!closing) RefreshTableAndStats();
                }
            }
            if (!closing)
            {
                _captureToggleBtn.Content = "Start Modless Capture";
                if (_config.Mode == "Modless")
                {
                    _liveTimer.Stop();
                    SetLiveBadge("Offline", DarkTheme.TextDim, "Modless capture stopped.");
                }
            }
        }

        private void OnLiveTimerTick(object sender, EventArgs e)
        {
            if (_config.Mode == "Modless" && _npcap.IsRunning && _modlessAnalyzer != null)
            {
                double now = _modlessClock.Elapsed.TotalSeconds;
                List<OpponentRecord> finished = _modlessAnalyzer.TickAndFinalizeExpired(now);
                if (finished.Count > 0)
                {
                    int add, upd;
                    _allOpponents = JsonArchive.MergeOpponents(_allOpponents, finished, out add, out upd);
                    _config.LastSyncUtc = DateTime.UtcNow.ToString("HH:mm:ss 'UTC'");
                    JsonArchive.SaveLocalArchive(_archivePath, _allOpponents);
                    JsonArchive.SaveConfig(_configPath, _config);
                    RefreshTableAndStats();
                }
                LiveState st = _modlessAnalyzer.BuildLiveState(now);
                ApplyLiveState(st);
            }
            else if (_config.Mode == "Modded" && _liveMonitorCheck.IsChecked == true)
            {
                PollFtpLiveStateAsync();
            }
        }

        private void PollFtpLiveStateAsync()
        {
            if (_ftpPollBusy) return;
            if (string.IsNullOrWhiteSpace(_config.FtpHost))
            {
                SetLiveBadge("Offline", DarkTheme.TextDim, "Configure Switch FTP Settings to enable Live Monitor.");
                return;
            }
            _ftpPollBusy = true;
            AppConfig snap = _config;
            ThreadPool.QueueUserWorkItem(delegate
            {
                string text, err;
                bool got = FtpAndSdSync.TryDownloadFtpText(snap, FtpAndSdSync.RemoteLiveStatePath, 3500, out text, out err);
                Dispatcher.BeginInvoke(new Action(delegate
                {
                    _ftpPollBusy = false;
                    if (!got)
                    {
                        SetLiveBadge("Offline", DarkTheme.AccentYellow, err);
                        return;
                    }
                    bool ok;
                    LiveState st = JsonArchive.ParseLiveStateJson(text, out ok);
                    if (!ok || st == null)
                    {
                        SetLiveBadge("Searching", DarkTheme.AccentYellow, "Waiting for valid live_state.json from Switch...");
                        return;
                    }
                    bool prevInMatch = _wasInMatch;
                    string curKey = st.CurrentOpponent != null ? (st.CurrentOpponent.Tag + "|" + st.CurrentOpponent.Ip) : "";
                    bool newOpponent = st.InMatch && !string.IsNullOrEmpty(curKey) && curKey != _lastLiveOpponentKey;
                    _wasInMatch = st.InMatch;
                    _lastLiveOpponentKey = curKey;

                    ApplyLiveState(st);

                    // Auto-refresh & merge past_opponents.json when match ends or new opponent appears
                    if ((prevInMatch && !st.InMatch) || newOpponent)
                    {
                        SyncFromFtpAsync(true);
                    }
                }));
            });
        }

        public void ApplyLiveState(LiveState st)
        {
            if (st == null)
            {
                SetLiveBadge("Offline", DarkTheme.TextDim, "No live state available.");
                return;
            }
            if (!st.InMatch || st.CurrentOpponent == null)
            {
                string badge = st.Source == "Modless" ? "Capturing" : "Searching";
                SetLiveBadge(badge, DarkTheme.AccentCyan, string.Format("Connected ({0}) — In menus / searching for match...", st.Source));
                _liveMetricsText.Text = string.Format("Mode: {0}  |  PIA Connected: {1}  |  Updated: {2}",
                    st.MatchMode, st.PiaConnected ? "Yes" : "No", st.UpdatedAt);
                return;
            }

            LiveOpponent o = st.CurrentOpponent;
            SetLiveBadge("In Match", DarkTheme.AccentGreen,
                string.Format("LIVE OPPONENT ({0}): {1}  —  {2}  ({3})  [{4}]",
                    st.Source, o.Tag, o.Region, string.IsNullOrEmpty(o.Ip) ? o.Peer : o.Ip, o.ConnectionQuality));

            string pingStr = o.PingMs.HasValue ? (o.PingMs.Value + " ms") : "--";
            string avgStr = o.AvgPingMs.HasValue ? string.Format(CultureInfo.InvariantCulture, "{0:0.0}", o.AvgPingMs.Value) : "--";
            string minMax = (o.MinPingMs.HasValue && o.MaxPingMs.HasValue) ? string.Format("{0}–{1}", o.MinPingMs.Value, o.MaxPingMs.Value) : "--";
            string jitStr = o.JitterMs.HasValue ? string.Format(CultureInfo.InvariantCulture, "{0:0.1} ms", o.JitterMs.Value) : "--";

            _liveMetricsText.Foreground = DarkTheme.QualityBrush(o.ConnectionQuality);
            _liveMetricsText.Text = string.Format(
                CultureInfo.InvariantCulture,
                "Ping: {0} (avg {1}, range {2} ms)  |  Jitter: {3}  |  Loss: {4:0.0}% ({5} lost / {6} pkts)  |  Spikes: {7}  Late: {8}  OOO: {9}  |  Net: {10} ({11})  |  {12:0}s",
                pingStr, avgStr, minMax, jitStr, o.PacketLossPct, o.LostPackets, o.Packets,
                o.Spikes, o.Late, o.Ooo, o.Net, o.Stability, o.DurationS
            );
        }

        private void SetLiveBadge(string label, SolidColorBrush color, string summary)
        {
            _liveStatusDot.Fill = color;
            _liveStatusText.Text = label;
            _liveStatusText.Foreground = color;
            _liveSummaryText.Text = summary;
        }

        private void SyncFromFtpAsync(bool silent)
        {
            if (string.IsNullOrWhiteSpace(_config.FtpHost))
            {
                if (!silent) OpenFtpSettings();
                return;
            }
            if (!silent) _footerStatus.Text = "Syncing past_opponents.json from Switch FTP...";
            AppConfig snap = _config;
            ThreadPool.QueueUserWorkItem(delegate
            {
                string json, err;
                bool ok = FtpAndSdSync.TryDownloadFtpText(snap, FtpAndSdSync.RemotePastOpponentsPath, 8000, out json, out err);
                Dispatcher.BeginInvoke(new Action(delegate
                {
                    if (!ok)
                    {
                        if (!silent) _footerStatus.Text = "FTP sync failed: " + err;
                        return;
                    }
                    ImportJsonContent(json, "Switch Wi-Fi FTP");
                }));
            });
        }

        private void SyncFromSdCard()
        {
            List<string> paths = FtpAndSdSync.FindSdCardJsonPaths();
            if (paths.Count > 0)
            {
                int totalAdded = 0, totalUpdated = 0;
                foreach (string p in paths)
                {
                    string updatedAt; bool ok;
                    List<OpponentRecord> inc = JsonArchive.ParsePastOpponentsJson(File.ReadAllText(p, Encoding.UTF8), out updatedAt, out ok);
                    if (ok)
                    {
                        int a, u;
                        _allOpponents = JsonArchive.MergeOpponents(_allOpponents, inc, out a, out u);
                        totalAdded += a; totalUpdated += u;
                    }
                }
                _config.LastSyncUtc = DateTime.UtcNow.ToString("HH:mm:ss 'UTC'");
                JsonArchive.SaveLocalArchive(_archivePath, _allOpponents);
                JsonArchive.SaveConfig(_configPath, _config);
                RefreshTableAndStats();
                _footerStatus.Text = string.Format("Synced from SD card ({0}): +{1} new, {2} updated.", paths[0], totalAdded, totalUpdated);
                return;
            }
            // Fallback: let user pick a file
            OpenJsonDialog();
        }

        private void OpenJsonDialog()
        {
            OpenFileDialog dlg = new OpenFileDialog
            {
                Title = "Open MoonyDetect past_opponents.json",
                Filter = "JSON files (*.json)|*.json|All files (*.*)|*.*"
            };
            if (dlg.ShowDialog(this) == true)
            {
                ImportJsonContent(File.ReadAllText(dlg.FileName, Encoding.UTF8), System.IO.Path.GetFileName(dlg.FileName));
            }
        }

        public void ImportJsonContent(string json, string sourceLabel)
        {
            string updatedAt;
            bool ok;
            List<OpponentRecord> inc = JsonArchive.ParsePastOpponentsJson(json, out updatedAt, out ok);
            if (!ok)
            {
                _footerStatus.Text = "Invalid past_opponents.json from " + sourceLabel + ".";
                return;
            }
            int added, updated;
            _allOpponents = JsonArchive.MergeOpponents(_allOpponents, inc, out added, out updated);
            _config.LastSyncUtc = DateTime.UtcNow.ToString("HH:mm:ss 'UTC'");
            JsonArchive.SaveLocalArchive(_archivePath, _allOpponents);
            JsonArchive.SaveConfig(_configPath, _config);
            RefreshTableAndStats();
            _footerStatus.Text = string.Format("Synced from {0}: +{1} new, {2} updated ({3} total).", sourceLabel, added, updated, _allOpponents.Count);
        }

        private void OpenFtpSettings()
        {
            FtpSettingsDialog dlg = new FtpSettingsDialog(_config) { Owner = this };
            if (dlg.ShowDialog() == true && dlg.ResultConfig != null)
            {
                _config = dlg.ResultConfig;
                JsonArchive.SaveConfig(_configPath, _config);
                _footerStatus.Text = "Saved FTP settings locally.";
            }
        }

        private void ExportFilteredCsv()
        {
            SaveFileDialog dlg = new SaveFileDialog
            {
                Title = "Export Past Opponents to CSV",
                Filter = "CSV files (*.csv)|*.csv",
                FileName = "moonydetect_past_opponents.csv"
            };
            if (dlg.ShowDialog(this) == true)
            {
                JsonArchive.ExportCsv(_visibleOpponents, dlg.FileName);
                _footerStatus.Text = "Exported " + _visibleOpponents.Count + " opponents to CSV.";
            }
        }

        private void ExportFilteredJson()
        {
            SaveFileDialog dlg = new SaveFileDialog
            {
                Title = "Export Past Opponents to JSON",
                Filter = "JSON files (*.json)|*.json",
                FileName = "moonydetect_past_opponents.json"
            };
            if (dlg.ShowDialog(this) == true)
            {
                File.WriteAllText(dlg.FileName, JsonArchive.SerializeOpponentsJson(_visibleOpponents), new UTF8Encoding(false));
                _footerStatus.Text = "Exported " + _visibleOpponents.Count + " opponents to JSON.";
            }
        }

        private void OnWindowDragOver(object sender, DragEventArgs e)
        {
            if (e.Data.GetDataPresent(DataFormats.FileDrop)) e.Effects = DragDropEffects.Copy;
            else e.Effects = DragDropEffects.None;
            e.Handled = true;
        }

        private void OnWindowDrop(object sender, DragEventArgs e)
        {
            if (!e.Data.GetDataPresent(DataFormats.FileDrop)) return;
            string[] files = e.Data.GetData(DataFormats.FileDrop) as string[];
            if (files == null) return;
            foreach (string f in files)
            {
                if (File.Exists(f) && f.EndsWith(".json", StringComparison.OrdinalIgnoreCase))
                {
                    ImportJsonContent(File.ReadAllText(f, Encoding.UTF8), System.IO.Path.GetFileName(f));
                }
            }
        }

        // Helpers for automated off-screen --self-test verification
        public string LiveStatusLabelText { get { return _liveStatusText.Text; } }
        public string LiveMetricsLabelText { get { return _liveMetricsText.Text; } }
        public int VisibleRowCount { get { return _visibleOpponents.Count; } }
        public List<string> GetColumnHeaders()
        {
            List<string> hdrs = new List<string>();
            foreach (DataGridColumn c in _grid.Columns) hdrs.Add(Convert.ToString(c.Header));
            return hdrs;
        }
        public void SelectFirstAndSaveNote(string note)
        {
            if (_visibleOpponents.Count == 0) return;
            _grid.SelectedIndex = 0;
            UpdateDetailPanel(_visibleOpponents[0]);
            _notesBox.Text = note;
            SaveCurrentNotes();
        }
    }
}
