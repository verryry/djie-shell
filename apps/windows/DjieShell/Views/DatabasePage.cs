using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using uniffi.djie_core;
using Popup = Microsoft.UI.Xaml.Controls.Primitives.Popup;

namespace DjieShell.Views;

/// <summary>Database: daftar koneksi, atau workspace ala phpMyAdmin untuk koneksi yang terbuka.</summary>
internal sealed class DatabasePage : PageBase
{
    private DbWorkspace? _ws;
    private readonly Action _wsChanged;
    private string _treeFilter = "";
    private string _overviewFilter = "";
    private TextBox? _sqlBox;
    private readonly Action _targetChanged;
    private DispatcherQueueTimer? _adviceTimer;
    // Bagian target database tab SQL yang sedang tampil: diperbarui langsung tanpa membangun ulang editor
    private DropDownButton? _dbBtn;
    private TextBlock? _dbName;
    private TextBlock? _hint;
    private ProgressRing? _catalogRing;
    private TextBlock? _targetMode;
    private FrameworkElement? _autoBtn;
    private StackPanel? _targetNotes;
    private Button? _runBtn;
    // Saran nama tabel: daftar yang muncul tepat di bawah kursor
    private Popup? _acPopup;
    private StackPanel? _acList;
    private List<AcItem> _acItems = [];
    private int _acIndex;
    private Action<AcItem>? _acAccept;
    /// <summary>Isi editor tepat setelah saran dipilih: TextChanged untuk teks ini tidak membuka saran lagi.</summary>
    private string? _acInserted;
    private (double W, double H) _mono;

    public DatabasePage() : base("data", "db", "nav", "backup")
    {
        _wsChanged = () => DispatcherQueue.TryEnqueue(RenderWorkspace);
        _targetChanged = () => DispatcherQueue.TryEnqueue(UpdateTargetUi);
        Unloaded += (_, _) => { if (_ws != null) { _ws.Changed -= _wsChanged; _ws.SqlTargetChanged -= _targetChanged; } _adviceTimer?.Stop(); HideAutocomplete(); };
        Render();
    }

    protected override void Render()
    {
        if (_ws != M.DbWorkspace)
        {
            if (_ws != null) { _ws.Changed -= _wsChanged; _ws.SqlTargetChanged -= _targetChanged; }
            _ws = M.DbWorkspace;
            if (_ws != null) { _ws.Changed += _wsChanged; _ws.SqlTargetChanged += _targetChanged; }
        }
        if (_ws == null) RenderList(); else RenderWorkspace();
    }

    // MARK: Daftar koneksi

    private static Border EngineBadge(DbPreset p, double size = 40) => new()
    {
        Width = size, Height = size, CornerRadius = new CornerRadius(size * 0.26), Background = Theme.TintGradient(p.Color),
        Child = new TextBlock { Text = p.Abbr, FontSize = size * 0.36, FontWeight = FontWeights.Bold, Foreground = Theme.TintFg(p.Color), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center }
    };

    private void RenderList()
    {
        Children.Clear();
        var header = Ui.Header("Database", L.T("PostgreSQL, MySQL, SQL Server, SQLite, Redis, MongoDB, ClickHouse — langsung atau lewat tunnel SSH."),
            Ui.Primary(L.T("Koneksi Baru"), G.Add, () => _ = PickEngine()));
        var col = Ui.Col(22, header);
        if (M.Databases.Length == 0)
            col.Children.Add(Ui.EmptyState(G.Database, L.T("Belum ada koneksi database"), L.T("Simpan koneksi database (password ikut terenkripsi di vault), lalu jelajahi tabelnya seperti phpMyAdmin."),
                Ui.Primary(L.T("Koneksi Baru"), G.Add, () => _ = PickEngine())));
        else
        {
            var rep = new ItemsRepeater
            {
                Layout = new UniformGridLayout { MinItemWidth = 280, MinItemHeight = 160, MinColumnSpacing = 14, MinRowSpacing = 14, ItemsStretch = UniformGridLayoutItemsStretch.Fill },
                ItemsSource = M.Databases.Select((c, i) => (object)Card(c, i)).ToList()
            };
            col.Children.Add(rep);
        }
        Children.Add(Ui.Scroll(col));
    }

    private FrameworkElement Card(DbConnection c, int index)
    {
        var p = DbPreset.Find(c);
        var where = c.Engine == DbEngine.Sqlite ? c.FilePath : (M.HideAddresses && c.Host != "127.0.0.1" && c.Host != "localhost" ? "••••••••" : c.Host) + (c.Port > 0 ? $":{c.Port}" : "");
        var tunnel = M.HostById(c.SshHostId);
        var info = Ui.Col(3, Ui.Text(c.Title(), 15, FontWeights.SemiBold), Ui.Text(p.Name, 11.5, fg: Theme.Text2));
        UIElement? backup = null;
        if (DjieCoreMethods.BackupSupported(c.Engine))
        {
            var sched = M.Backups.Schedule(c.Id);
            backup = M.Backups.Jobs.ContainsKey(c.Id)
                ? new ProgressRing { Width = 16, Height = 16, IsActive = true, Margin = new Thickness(6) }
                : Ui.IconBtn(sched.Frequency != "off" ? "\uE823" : G.Download, sched.Frequency != "off" ? L.T("Backup terjadwal") : L.T("Backup & restore"),
                    () => new BackupDialog(c).Show(), sched.LastError != null ? Theme.Brush(Theme.Red) : sched.Frequency != "off" ? Theme.Brush(Theme.Accent) : null);
        }
        var top = Ui.Columns("Auto,*,Auto", 12, EngineBadge(p), info, Ui.Row(2, backup,
            Ui.IconBtn(G.Edit, "Edit", () => _ = Editor(c)),
            Ui.IconBtn(G.Delete, L.T("Hapus"), async () => { if (await Ui.Confirm(L.T("Hapus koneksi “{}”?", c.Title()), L.T("Koneksi dan password-nya dihapus dari vault."))) M.Delete(c); }, Theme.Brush("#E5484D"))));
        var meta = Ui.Col(4,
            Ui.Row(6, Ui.Icon(c.Engine == DbEngine.Sqlite ? G.Document : G.Globe, 11, Theme.Text3), Ui.Text(where, 11.5, fg: Theme.Text2, mono: true)),
            tunnel != null ? Ui.Row(6, Ui.Icon(G.Forward, 11, Theme.Text3), Ui.Text(L.T("Tunnel SSH lewat {}", tunnel.Title()), 11.5, fg: Theme.Text2)) : null,
            string.IsNullOrEmpty(c.Database) ? null : Ui.Row(6, Ui.Icon(G.Database, 11, Theme.Text3), Ui.Text(c.Database, 11.5, fg: Theme.Text2)));
        var open = Ui.Primary(L10n.English ? "Open" : "Buka", G.Bolt, () => _ = M.OpenDatabase(c)).With(b => b.HorizontalAlignment = HorizontalAlignment.Stretch);
        var card = Ui.HoverCard(Ui.Col(12, top, meta, open), 16, 16);
        card.DoubleTapped += (_, _) => _ = M.OpenDatabase(c);
        Ui.HoverLift(card);
        Ui.StaggerIn(card, index);
        return card;
    }

    private async Task PickEngine()
    {
        ContentDialog? d = null;
        var grid = new ItemsRepeater
        {
            Layout = new UniformGridLayout { MinItemWidth = 168, MinItemHeight = 64, MinColumnSpacing = 8, MinRowSpacing = 8, ItemsStretch = UniformGridLayoutItemsStretch.Fill },
            ItemsSource = DbPreset.All.Select(p =>
            {
                var row = Ui.Columns("Auto,*", 10, EngineBadge(p, 34), Ui.Col(1, Ui.Text(p.Name, 12.5, FontWeights.SemiBold), Ui.Text(L.T(p.Hint), 10.5, fg: Theme.Text2)));
                var b = Ui.Plain(row, () => { d?.Hide(); _ = Editor(DbExt.Blank(p)); }, new Thickness(10));
                b.Background = Theme.Card; b.BorderBrush = Theme.CardStroke; b.BorderThickness = new Thickness(1); b.CornerRadius = new CornerRadius(10);
                b.HorizontalAlignment = HorizontalAlignment.Stretch;
                return (object)b;
            }).ToList()
        };
        var content = new ScrollViewer { Content = grid, Height = 420, Width = 560 };
        d = Ui.Dialog(L.T("Pilih database"), content, null);
        d.Resources["ContentDialogMaxWidth"] = 640.0;
        await d.ShowAsync();
    }

    private async Task Editor(DbConnection original)
    {
        var c = original;
        var p = DbPreset.Find(c);
        var label = Ui.Field(L.T("Nama (mis. DB produksi)"), c.Label);
        var file = Ui.Field(L.T("Path file .sqlite / .db"), c.FilePath, mono: true);
        var pickFile = Ui.Secondary(L.T("Pilih…"), null, async () =>
        {
            var picker = new Windows.Storage.Pickers.FileOpenPicker();
            WinRT.Interop.InitializeWithWindow.Initialize(picker, App.Window!.Hwnd);
            picker.FileTypeFilter.Add("*");
            var f = await picker.PickSingleFileAsync();
            if (f != null) { file.Text = f.Path; if (label.Text.Length == 0) label.Text = Path.GetFileNameWithoutExtension(f.Name); }
        });
        var host = Ui.Field(c.Engine == DbEngine.Mongodb ? L.T("Host atau URI mongodb+srv://") : "Host", c.Host, mono: true);
        var port = Ui.Number(c.Port, 0, 65535, 100);
        var user = Ui.Field("Username", c.Username);
        var pass = new PasswordBox { PlaceholderText = "Password", Password = c.Password ?? "", PasswordRevealMode = PasswordRevealMode.Peek };
        var db = Ui.Field(c.Engine == DbEngine.Redis ? L.T("Nomor database (0–15)") : L.T("Database (kosong = semua)"), c.Database);
        var tls = new ToggleSwitch { IsOn = c.Tls, OnContent = "TLS / SSL", OffContent = "TLS / SSL" };
        var tunnel = new ComboBox { HorizontalAlignment = HorizontalAlignment.Stretch };
        tunnel.Items.Add(new ComboBoxItem { Content = L.T("Tanpa tunnel — koneksi langsung"), Tag = "" });
        foreach (var h in M.Hosts) tunnel.Items.Add(new ComboBoxItem { Content = L.T("Lewat {}", h.Title()), Tag = h.Id });
        tunnel.SelectedItem = tunnel.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == (c.SshHostId ?? "")) ?? tunnel.Items[0];
        var tunnelNote = Ui.Secondary(L.T("Host & port di atas dilihat dari sisi server SSH, biasanya 127.0.0.1."), 11.5, true);
        void UpdateNote() => tunnelNote.Visibility = string.IsNullOrEmpty((tunnel.SelectedItem as ComboBoxItem)?.Tag as string) ? Visibility.Collapsed : Visibility.Visible;
        tunnel.SelectionChanged += (_, _) => UpdateNote();
        UpdateNote();
        var result = new InfoBar { IsOpen = false, IsClosable = false };
        var testing = new ProgressRing { Width = 14, Height = 14, IsActive = false };

        DbConnection Current() => c with
        {
            Label = label.Text.Trim(), FilePath = file.Text.Trim(), Host = host.Text.Trim(),
            Port = (ushort)(double.IsNaN(port.Value) ? 0 : port.Value), Username = user.Text.Trim(),
            Password = pass.Password.Length == 0 ? null : pass.Password, Database = db.Text.Trim(), Tls = tls.IsOn,
            SshHostId = (tunnel.SelectedItem as ComboBoxItem)?.Tag is string s && s.Length > 0 ? s : null,
        };

        var test = Ui.Secondary(L.T("Tes koneksi"), G.Forward, async () =>
        {
            testing.IsActive = true;
            try
            {
                var x = Current();
                var s = await DbSession.Connect(x, M.SshTarget(x.SshHostId));
                int n = 0;
                try { n = (await s.Tables()).Length; } catch { }
                result.Severity = InfoBarSeverity.Success;
                result.Message = L.T("Berhasil tersambung — {} tabel/koleksi/key ditemukan", n);
            }
            catch (Exception e)
            {
                result.Severity = InfoBarSeverity.Warning;
                result.Message = Errors.Text(e);
            }
            result.IsOpen = true;
            testing.IsActive = false;
        });

        var col = Ui.Col(10, Ui.Row(10, EngineBadge(p, 30), Ui.Text(p.Name, 14, FontWeights.SemiBold)), label);
        if (c.Engine == DbEngine.Sqlite) col.Children.Add(Ui.Columns("*,Auto", 8, file, pickFile));
        else
        {
            col.Children.Add(Ui.Columns("*,Auto", 8, host, port));
            if (c.Engine != DbEngine.Redis || true) col.Children.Add(Ui.Columns("*,*", 8, user, pass));
            col.Children.Add(db);
            col.Children.Add(tls);
            col.Children.Add(Ui.Card(Ui.Col(6, Ui.Text(L.T("Tunnel SSH"), 12, FontWeights.SemiBold), tunnel, tunnelNote), 12, 10));
        }
        col.Children.Add(result);
        col.Children.Add(Ui.Row(8, test, testing));
        col.Width = 480;
        var d = Ui.Dialog(string.IsNullOrEmpty(original.Id) ? L.T("Koneksi baru") : L.T("Edit koneksi"), new ScrollViewer { Content = col, MaxHeight = 560 }, L.T("Simpan & Buka"));
        d.SecondaryButtonText = L.T("Simpan");
        var r = await d.ShowAsync();
        if (r == ContentDialogResult.None) return;
        var saved = Current();
        if (saved.Label.Length == 0) saved = saved with { Label = saved.Title() };
        M.Save(saved);
        if (r == ContentDialogResult.Primary)
        {
            var conn = string.IsNullOrEmpty(original.Id)
                ? M.Databases.LastOrDefault(x => x.Label == saved.Label && x.Engine == saved.Engine)
                : M.Databases.FirstOrDefault(x => x.Id == original.Id);
            if (conn != null) await M.OpenDatabase(conn);
        }
    }

    // MARK: Workspace

    private void RenderWorkspace()
    {
        var ws = _ws;
        if (ws == null) { RenderList(); return; }
        HideAutocomplete();
        Children.Clear();
        if (ws.State == DbWorkspace.Status.Connecting)
        {
            Children.Add(Ui.Col(12, new ProgressRing { IsActive = true, Width = 34, Height = 34 }, Ui.Secondary(L.T("Menyambung ke {}…", ws.Conn.Title())))
                .With(c => { c.HorizontalAlignment = HorizontalAlignment.Center; c.VerticalAlignment = VerticalAlignment.Center; }));
            return;
        }
        if (ws.State == DbWorkspace.Status.Failed)
        {
            var col = Ui.Col(12,
                Ui.Icon(G.Warning, 34, Theme.Brush(Theme.Orange)).With(i => i.HorizontalAlignment = HorizontalAlignment.Center),
                Ui.Text(L.T("Gagal tersambung"), 18, FontWeights.Bold).With(t => t.HorizontalAlignment = HorizontalAlignment.Center),
                Ui.Secondary(ws.FailMessage ?? "", 13, true).With(t => { t.MaxWidth = 480; t.TextAlignment = TextAlignment.Center; t.HorizontalAlignment = HorizontalAlignment.Center; }),
                Ui.Row(8, Ui.Primary(L.T("Coba lagi"), G.Refresh, () => _ = ws.Connect(M.SshTarget(ws.Conn.SshHostId))), Ui.Secondary(L.T("Kembali"), null, M.CloseDatabase))
                    .With(r => r.HorizontalAlignment = HorizontalAlignment.Center));
            col.HorizontalAlignment = HorizontalAlignment.Center;
            col.VerticalAlignment = VerticalAlignment.Center;
            Children.Add(col);
            return;
        }
        var main = Main(ws);
        // Daftar database & tabel di kiri bisa disembunyikan (diingat antar sesi)
        var g = Settings.Bool(Settings.DbShowTree, true) ? Ui.Columns("268,*", 0, Tree(ws), main) : Ui.Columns("*", 0, main);
        Children.Add(g);
    }

    private UIElement Tree(DbWorkspace ws)
    {
        var p = DbPreset.Find(ws.Conn);
        var head = Ui.Columns("Auto,*,Auto", 10, EngineBadge(p, 30), Ui.Col(1, Ui.Text(ws.Conn.Title(), 13, FontWeights.SemiBold), Ui.Text(p.Name, 10.5, fg: Theme.Text2)),
            Ui.IconBtn(G.Close, L.T("Tutup koneksi"), M.CloseDatabase, size: 10));
        var list = Ui.Col(1);
        var search = new TextBox { PlaceholderText = L.T("Cari tabel…"), Text = _treeFilter };
        search.TextChanged += (_, _) => { _treeFilter = search.Text; RefreshTreeList(ws, list); };
        RefreshTreeList(ws, list);
        var root = Ui.Rows("Auto,Auto,*", 10, head, search, new ScrollViewer { Content = list, VerticalScrollBarVisibility = ScrollBarVisibility.Auto });
        root.Padding = new Thickness(12);
        return new Border { Child = root, Background = Theme.Panel, BorderBrush = Theme.Ink(0.07), BorderThickness = new Thickness(0, 0, 1, 0) };
    }

    private void RefreshTreeList(DbWorkspace ws, StackPanel list)
    {
        list.Children.Clear();
        list.Children.Add(Ui.Caps("Database").With(t => t.Margin = new Thickness(8, 4, 0, 4)));
        foreach (var db in ws.UserDatabases) AddDbNode(ws, list, db);
        var sys = ws.SystemDbs;
        if (sys.Count > 0)
        {
            var sysHead = Ui.Plain(Ui.Row(6, Ui.Icon(ws.ShowSystem ? G.ChevronDown : G.ChevronRight, 9, Theme.Text3), Ui.Caps(L.T("Sistem")), Ui.Pill(sys.Count.ToString())),
                () => { ws.ShowSystem = !ws.ShowSystem; RefreshTreeList(ws, list); }, new Thickness(8, 8, 8, 4));
            sysHead.HorizontalAlignment = HorizontalAlignment.Stretch;
            list.Children.Add(sysHead);
            if (ws.ShowSystem) foreach (var db in sys) AddDbNode(ws, list, db);
        }
    }

    private void AddDbNode(DbWorkspace ws, StackPanel list, string db)
    {
        var expanded = ws.Expanded.Contains(db);
        var tables = ws.DbTables.TryGetValue(db, out var t) ? t : null;
        var filter = _treeFilter.Trim();
        var shownTables = tables?.Where(x => filter.Length == 0 || x.Name.Contains(filter, StringComparison.OrdinalIgnoreCase)).ToList();
        if (filter.Length > 0 && shownTables is { Count: 0 } && !db.Contains(filter, StringComparison.OrdinalIgnoreCase)) return;
        var selected = ws.SelectedDb == db && ws.SelectedTable == null;
        var chevron = Ui.IconBtn(expanded ? G.ChevronDown : G.ChevronRight, expanded ? (L10n.English ? "Collapse" : "Tutup") : (L10n.English ? "Expand" : "Buka"), () => _ = ws.Toggle(db), size: 9);
        chevron.Padding = new Thickness(4);
        var count = tables != null ? Ui.Text(tables.Length.ToString(), 10, FontWeights.SemiBold, Theme.Text2) : ws.LoadingDbs.Contains(db) ? (UIElement)new ProgressRing { Width = 10, Height = 10, IsActive = true } : null;
        var label = Ui.Plain(Ui.Columns("Auto,*,Auto", 7, Ui.Icon(G.Database, 12, Theme.Brush(selected ? Theme.Accent : "#F97316")),
            Ui.Text(db, 12.5, selected ? FontWeights.SemiBold : FontWeights.Normal), count), () => _ = ws.SelectDatabase(db), new Thickness(6, 5, 8, 5));
        label.HorizontalAlignment = HorizontalAlignment.Stretch;
        label.Background = selected ? Theme.Brush(Theme.Accent, 0.12) : new SolidColorBrush(Microsoft.UI.Colors.Transparent);
        if (ws.ActiveDatabase == db) ToolTipService.SetToolTip(label, L.T("Database aktif"));
        list.Children.Add(Ui.Columns("Auto,*", 0, chevron, label));
        if (!expanded || shownTables == null) return;
        if (shownTables.Count == 0)
        {
            list.Children.Add(Ui.Text(L.T("Tidak ada tabel"), 11, fg: Theme.Text3).With(x => x.Margin = new Thickness(40, 2, 0, 4)));
            return;
        }
        foreach (var table in shownTables.Take(800))
        {
            var sel = ws.SelectedDb == db && ws.SelectedTable?.Name == table.Name && ws.SelectedTable?.Schema == table.Schema;
            var row = Ui.Columns("Auto,*,Auto", 7, Ui.Icon(table.IsView ? G.Eye : G.Table, 11, sel ? Theme.AccentBrush : Theme.Text2),
                Ui.Text(table.Name, 12, sel ? FontWeights.SemiBold : FontWeights.Normal, sel ? Theme.Text : Theme.Text2),
                table.RowsText() is { } rt ? Ui.Text(rt, 10, fg: Theme.Text3) : null);
            var b = Ui.Plain(row, () => _ = ws.OpenTable(table, db), new Thickness(30, 4, 8, 4));
            b.HorizontalAlignment = HorizontalAlignment.Stretch;
            b.Background = sel ? Theme.Brush(Theme.Accent, 0.12) : new SolidColorBrush(Microsoft.UI.Colors.Transparent);
            list.Children.Add(b);
        }
    }

    private UIElement Main(DbWorkspace ws)
    {
        // Breadcrumb
        var crumbs = Ui.Row(6, Ui.Plain(Ui.Row(6, Ui.Icon(G.Server, 11, Theme.Text2), Ui.Text("Server", 12.5, fg: Theme.Text2)), ws.ShowServer, new Thickness(4)));
        if (ws.SelectedDb is { } sdb)
        {
            crumbs.Children.Add(Ui.Icon(G.ChevronRight, 9, Theme.Text3));
            crumbs.Children.Add(Ui.Plain(Ui.Row(6, Ui.Icon(G.Database, 11, Theme.Brush("#F97316")), Ui.Text(sdb, 12.5, ws.SelectedTable == null ? FontWeights.SemiBold : FontWeights.Normal)),
                () => _ = ws.SelectDatabase(sdb), new Thickness(4)));
        }
        if (ws.SelectedTable is { } st)
        {
            crumbs.Children.Add(Ui.Icon(G.ChevronRight, 9, Theme.Text3));
            crumbs.Children.Add(Ui.Row(6, Ui.Icon(st.IsView ? G.Eye : G.Table, 11, Theme.AccentBrush), Ui.Text(st.Name, 12.5, FontWeights.SemiBold)));
        }
        var showTree = Settings.Bool(Settings.DbShowTree, true);
        var treeBtn = Ui.IconBtn(showTree ? "\uE89F" : "\uE8A0", showTree ? L.T("Sembunyikan daftar tabel (Ctrl+Alt+S)") : L.T("Tampilkan daftar tabel (Ctrl+Alt+S)"), ToggleTree);
        var treeKey = new Microsoft.UI.Xaml.Input.KeyboardAccelerator { Key = Windows.System.VirtualKey.S, Modifiers = Windows.System.VirtualKeyModifiers.Control | Windows.System.VirtualKeyModifiers.Menu };
        treeKey.Invoked += (_, e) => { e.Handled = true; ToggleTree(); };
        treeBtn.KeyboardAccelerators.Add(treeKey);
        treeBtn.KeyboardAcceleratorPlacementMode = Microsoft.UI.Xaml.Input.KeyboardAcceleratorPlacementMode.Hidden;
        crumbs.Children.Insert(0, treeBtn);
        // Tombol tutup koneksi ada di kepala daftar tabel; saat daftar disembunyikan, tampilkan di sini
        if (!showTree) crumbs.Children.Insert(0, Ui.IconBtn(G.Back, L.T("Tutup koneksi"), M.CloseDatabase));
        var actions = Ui.Row(6,
            ws.Running ? new ProgressRing { Width = 16, Height = 16, IsActive = true } : null,
            Ui.IconBtn(G.Refresh, L.T("Muat ulang"), () => _ = ws.Refresh()),
            ws.ShownResult is { Columns.Length: > 0 } ? Ui.Secondary(L.T("Ekspor CSV"), G.Export, () => _ = ExportCsv(ws)) : null);
        var top = Ui.Columns("*,Auto", 8, crumbs, actions);

        // Tab
        var tabs = Ui.Row(4);
        foreach (var t in ws.AvailableTabs)
        {
            var on = ws.CurrentTab == t;
            var b = Ui.Plain(Ui.Row(7, Ui.Icon(DbWorkspace.TabGlyph(t), 12, on ? Theme.AccentBrush : Theme.Text2), Ui.Text(DbWorkspace.TabTitle(t), 13, on ? FontWeights.SemiBold : FontWeights.Normal, on ? Theme.Text : Theme.Text2)),
                () => _ = ws.SetTab(t), new Thickness(12, 7, 12, 7));
            if (on) { b.Background = Theme.Ink(0.08); }
            tabs.Children.Add(b);
        }

        UIElement content = ws.CurrentTab switch
        {
            DbWorkspace.Tab.Browse => Browse(ws),
            DbWorkspace.Tab.Structure => ws.Structure is { } s ? new ResultGrid(s, 0, "Kunci", translateHeaders: true) : Loading(ws),
            DbWorkspace.Tab.Search => SearchForm(ws),
            DbWorkspace.Tab.Sql => Sql(ws),
            _ => ws.SelectedDb == null ? ServerOverview(ws) : DbOverview(ws),
        };
        var error = ws.Error is { } e ? new InfoBar { Severity = InfoBarSeverity.Error, Message = e, IsOpen = true, IsClosable = true }.With(i => i.Closed += (_, _) => ws.Error = null) : null;
        var root = Ui.Rows("Auto,Auto,Auto,*", 10, top, tabs, error, content);
        root.Padding = new Thickness(20, 14, 20, 16);
        return root;
    }

    private static UIElement Loading(DbWorkspace ws) => ws.Running
        ? new ProgressRing { IsActive = true, Width = 28, Height = 28, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center }
        : new Border();

    private UIElement Browse(DbWorkspace ws)
    {
        if (ws.Page is not { } page) return Loading(ws);
        var shown = (ulong)page.Rows.Length;
        var size = ws.PageSize;
        var total = ws.TotalRows;
        var id = new CultureInfo(L10n.English ? "en-US" : "id-ID");
        var range = shown == 0 ? L.T("0 baris") : L.T("Baris {}–{}", (ws.Offset + 1).ToString("N0", id), (ws.Offset + shown).ToString("N0", id));
        var rangeText = total is { } t ? L.T("{} dari {}", range, (ws.TotalIsEstimate ? "±" : "") + t.ToString("N0", id)) : range;
        var info = Ui.Row(6, Ui.Text(rangeText, 12.5, FontWeights.Medium), Ui.Text($"· {page.ElapsedMs} ms", 12, fg: Theme.Text2));
        var sizeBox = new ComboBox { MinWidth = 140 };
        foreach (var n in new uint[] { 25, 50, 100, 250, 500 }) sizeBox.Items.Add(new ComboBoxItem { Content = L.T("{} / halaman", n), Tag = n });
        sizeBox.SelectedItem = sizeBox.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (uint)i.Tag == size);
        sizeBox.SelectionChanged += (_, _) => { if (sizeBox.SelectedItem is ComboBoxItem { Tag: uint n } && n != ws.PageSize) _ = ws.SetPageSize(n); };
        var hasPrev = ws.Offset > 0;
        var hasNext = total is { } tt ? ws.Offset + shown < tt : shown == size;
        ulong lastOffset = total is { } t2 && t2 > 0 ? (t2 - 1) / size * size : ws.Offset;
        var pageNo = total is { } t3 ? $"{ws.Offset / size + 1} / {Math.Max(1, (t3 + size - 1) / size)}" : $"{ws.Offset / size + 1}";
        Button Nav(string g, string tip, bool en, Func<Task> a) => Ui.IconBtn(g, tip, () => _ = a()).With(b => b.IsEnabled = en);
        var pager = Ui.Row(2,
            Nav(G.First, L.T("Halaman pertama"), hasPrev, () => ws.GoToPage(0)),
            Nav(G.Prev, L.T("Sebelumnya"), hasPrev, () => ws.GoToPage(ws.Offset >= size ? ws.Offset - size : 0)),
            Ui.Text(pageNo, 12, fg: Theme.Text2).With(x => x.Margin = new Thickness(8, 0, 8, 0)),
            Nav(G.NextPage, L.T("Berikutnya"), hasNext, () => ws.GoToPage(ws.Offset + size)),
            Nav(G.Last, L.T("Halaman terakhir"), hasNext && total != null, () => ws.GoToPage(lastOffset)));
        // Edit sel ala Navicat: hanya tabel (bukan view) yang primary key-nya ada di hasil
        var editable = ws.EditableKind && ws.KeyColumns.Length > 0 && ws.KeyColumns.All(k => page.Columns.Contains(k));
        var readOnly = !editable && ws.EditableKind && ws.Structure != null ? L.T("Tabel tanpa primary key — hanya baca") : null;
        var navs = pager.Children.OfType<Button>().Select(b => (b, b.IsEnabled)).ToList();
        var (editInfo, cancelBtn, saveBtn, EditsChanged) = EditControls(ws, ws.Edits, editable, readOnly ?? "", ws.SaveEdits, n =>
        {
            // Pindah halaman/ukuran memuat ulang data dan membuang perubahan: kunci dulu sampai disimpan/batal
            sizeBox.IsEnabled = n == 0;
            foreach (var (b, en) in navs) b.IsEnabled = en && n == 0;
        });
        var bar = Ui.Columns("*,Auto,Auto,Auto,Auto,Auto", 10, info, editInfo, cancelBtn, saveBtn, sizeBox, pager);
        UIElement grid = page.Rows.Length == 0 && page.Columns.Length > 0 && ws.IsFiltered
            ? Ui.Secondary(L.T("Tidak ada baris yang cocok"), 13).With(x => { x.HorizontalAlignment = HorizontalAlignment.Center; x.VerticalAlignment = VerticalAlignment.Center; })
            : new ResultGrid(page, ws.Offset, edits: editable ? ws.Edits : null, editsChanged: EditsChanged, readOnlyReason: readOnly);
        return ws.Conn.Engine.IsSql()
            ? Ui.Rows("Auto,Auto,*", 10, BrowseBar(ws), bar, grid)
            : Ui.Rows("Auto,*", 10, bar, grid);
    }

    private void ToggleTree()
    {
        Settings.Set(Settings.DbShowTree, !Settings.Bool(Settings.DbShowTree, true));
        RenderWorkspace();
    }

    /// <summary>Cari cepat di semua kolom + keterangan filter aktif.</summary>
    private UIElement BrowseBar(DbWorkspace ws)
    {
        var box = new TextBox { PlaceholderText = L.T("Cari di tabel ini (semua kolom) — Enter"), Text = ws.QuickSearch, Width = 320 };
        box.TextChanged += (_, _) => ws.QuickSearch = box.Text;
        box.KeyDown += (_, e) => { if (e.Key == Windows.System.VirtualKey.Enter) { e.Handled = true; _ = ws.SubmitQuickSearch(); } };
        var left = Ui.Row(10, box);
        if (ws.IsFiltered)
        {
            var summary = Ui.Text(ws.FilterSummary, 12.5, fg: Theme.Text2).With(t => { t.TextTrimming = TextTrimming.CharacterEllipsis; t.MaxWidth = 420; });
            left.Children.Add(Ui.Row(6, Ui.Icon(G.Filter, 12, Theme.AccentBrush), summary,
                Ui.Plain(Ui.Text(L.T("Hapus filter"), 12.5, fg: Theme.AccentBrush), () => _ = ws.ClearFilters(), new Thickness(4))));
        }
        var perColumn = Ui.Plain(Ui.Row(6, Ui.Icon(G.Search, 12, Theme.Text2), Ui.Text(L.T("Cari per kolom"), 12.5, fg: Theme.Text2)),
            () => _ = ws.SetTab(DbWorkspace.Tab.Search), new Thickness(6, 4, 6, 4));
        return Ui.Columns("*,Auto", 10, left, perColumn);
    }

    /// <summary>Tab "Cari" ala phpMyAdmin: satu baris per kolom — operator & nilai — lalu Kirim.</summary>
    private UIElement SearchForm(DbWorkspace ws)
    {
        if (ws.SearchForm.Count == 0) return Loading(ws);
        const string cols = "170,120,170,*";
        var list = Ui.Col(0);
        list.Children.Add(Ui.Columns(cols, 12, Ui.Caps(L.T("Kolom")), Ui.Caps(L.T("Jenis")), Ui.Caps("Operator"), Ui.Caps(L.T("Nilai")))
            .With(g => g.Padding = new Thickness(14, 10, 14, 8)));
        var count = Ui.Text("", 12.5, fg: Theme.Text2);
        void UpdateCount()
        {
            var n = ws.SearchForm.Count(f => f.IsActive);
            count.Text = n == 0 ? L.T("Belum ada syarat — Kirim menampilkan semua baris") : L.T("{} syarat", n);
        }
        foreach (var f in ws.SearchForm)
        {
            var op = new ComboBox { HorizontalAlignment = HorizontalAlignment.Stretch };
            foreach (var o in f.Ops) op.Items.Add(o);
            op.SelectedItem = f.Op;
            var value = Ui.Field(Placeholder(f), f.Value, mono: true);
            value.IsEnabled = f.NeedsValue;
            op.SelectionChanged += (_, _) =>
            {
                f.Op = op.SelectedItem as string ?? "=";
                value.IsEnabled = f.NeedsValue;
                value.PlaceholderText = Placeholder(f);
                UpdateCount();
            };
            value.TextChanged += (_, _) => { f.Value = value.Text; UpdateCount(); };
            value.KeyDown += (_, e) => { if (e.Key == Windows.System.VirtualKey.Enter) { e.Handled = true; _ = ws.SubmitSearch(); } };
            var row = Ui.Columns(cols, 12,
                Ui.Text(f.Column, 13, FontWeights.SemiBold).With(t => t.TextTrimming = TextTrimming.CharacterEllipsis),
                Ui.Text(f.Type, 12, fg: Theme.Text2).With(t => { t.FontFamily = Theme.MonoFont; t.TextTrimming = TextTrimming.CharacterEllipsis; }),
                op, value);
            row.Padding = new Thickness(14, 5, 14, 5);
            list.Children.Add(new Border { Height = 1, Background = Theme.Ink(0.06) });
            list.Children.Add(row);
        }
        UpdateCount();
        var card = new Border { Child = list, Background = Theme.Card, BorderBrush = Theme.CardStroke, BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(12) };
        var hint = Ui.Row(8, Ui.Icon(G.Search, 12, Theme.Text2), Ui.Secondary(L.T("Kueri dengan contoh — isi kolom yang ingin dicari, kosongkan sisanya. Wildcard: %"), 12.5));
        var reset = Ui.Secondary("Reset", null, () => { foreach (var f in ws.SearchForm) f.Value = ""; RenderWorkspace(); });
        var send = Ui.Primary(L.T("Kirim"), G.Search, () => _ = ws.SubmitSearch());
        var footer = Ui.Columns("*,Auto,Auto", 8, count, reset, send);
        return Ui.Rows("Auto,*,Auto", 12, hint, Ui.Scroll(card, 0), footer);
    }

    private static string Placeholder(DbWorkspace.SearchField f) => f.Op switch
    {
        "IN (...)" or "NOT IN (...)" => L.T("nilai1, nilai2, …"),
        "BETWEEN" or "NOT BETWEEN" => L.T("awal, akhir"),
        "LIKE" or "NOT LIKE" => L.T("mis. abc%"),
        _ => f.NeedsValue ? "" : "—",
    };

    /// <summary>Info "N perubahan" + Batal + Simpan (Ctrl+S) untuk grid yang bisa diedit. Panggil fungsi yang dikembalikan saat isi edits berubah.</summary>
    private (TextBlock Info, Button Cancel, Button Save, Action Changed) EditControls(DbWorkspace ws, Dictionary<(int Row, int Col), string?> edits,
        bool editable, string readOnly, Func<Task> save, Action<int>? extra = null)
    {
        var info = Ui.Text("", 12.5, fg: Theme.Text2).With(t => { t.TextTrimming = TextTrimming.CharacterEllipsis; t.MaxWidth = 420; });
        var cancel = Ui.Secondary(L.T("Batal"), null, () => { edits.Clear(); RenderWorkspace(); });
        var saveBtn = Ui.Primary(L.T("Simpan"), G.Save, () => _ = save());
        ToolTipService.SetToolTip(saveBtn, "Ctrl+S");
        var key = new Microsoft.UI.Xaml.Input.KeyboardAccelerator { Key = Windows.System.VirtualKey.S, Modifiers = Windows.System.VirtualKeyModifiers.Control };
        key.Invoked += (s, e) => { e.Handled = true; _ = save(); };
        saveBtn.KeyboardAccelerators.Add(key);
        saveBtn.KeyboardAcceleratorPlacementMode = Microsoft.UI.Xaml.Input.KeyboardAcceleratorPlacementMode.Hidden;
        if (!editable) ToolTipService.SetToolTip(info, readOnly);
        void Changed()
        {
            var n = edits.Count;
            info.Text = !editable ? readOnly : n == 0 ? L.T("Klik dua kali sel untuk mengubah") : L.T("{} perubahan belum disimpan", n);
            info.Foreground = n > 0 ? Theme.Brush("#F59E0B") : Theme.Text2;
            cancel.Visibility = saveBtn.Visibility = n > 0 ? Visibility.Visible : Visibility.Collapsed;
            saveBtn.IsEnabled = n > 0 && !ws.Running;
            extra?.Invoke(n);
        }
        Changed();
        return (info, cancel, saveBtn, Changed);
    }

    private UIElement Sql(DbWorkspace ws)
    {
        HideAutocomplete();
        _dbBtn = null; _dbName = null; _hint = null; _catalogRing = null; _targetMode = null; _autoBtn = null; _targetNotes = null; _runBtn = null;
        _acPopup = null; _acList = null;
        var box = new TextBox
        {
            Text = ws.Query, PlaceholderText = ws.Conn.Engine.Placeholder(), AcceptsReturn = true, TextWrapping = TextWrapping.Wrap,
            FontFamily = Theme.MonoFont, FontSize = 13, Height = 130, IsSpellCheckEnabled = false
        };
        box.TextChanged += (_, _) =>
        {
            ws.Query = box.Text;
            if (ws.UsesSqlTarget) RestartAdviceTimer();
        };
        // Ctrl+Enter / F5 / Ctrl+R menjalankan; bila ada teks yang diblok, hanya bagian itu yang dijalankan
        void RunNow() { if (!ws.Running && ws.ResultEdits.Count == 0) _ = RunSql(ws, box.SelectionLength > 0 ? box.SelectedText : null); }
        // Jalankan query: F5 (seperti SSMS) atau Ctrl+Enter. ScopeOwner diisi di bawah supaya F5
        // hanya aktif selama fokus ada di area tab SQL, bukan di tab terminal yang sedang terbuka.
        var accelerators = new List<Microsoft.UI.Xaml.Input.KeyboardAccelerator>();
        foreach (var (key, mods) in new[]
                 {
                     (Windows.System.VirtualKey.F5, Windows.System.VirtualKeyModifiers.None),
                     (Windows.System.VirtualKey.Enter, Windows.System.VirtualKeyModifiers.Control),
                     (Windows.System.VirtualKey.R, Windows.System.VirtualKeyModifiers.Control),
                 })
        {
            var acc = new Microsoft.UI.Xaml.Input.KeyboardAccelerator { Key = key, Modifiers = mods };
            acc.Invoked += (s, e) => { e.Handled = true; RunNow(); };
            box.KeyboardAccelerators.Add(acc);
            accelerators.Add(acc);
        }
        box.KeyboardAcceleratorPlacementMode = Microsoft.UI.Xaml.Input.KeyboardAcceleratorPlacementMode.Hidden;
        if (ws.Conn.Engine is not (DbEngine.Redis or DbEngine.Mongodb)) SqlAutocomplete.Attach(box, ws);
        _sqlBox = box;
        var hist = new DropDownButton { Content = Ui.Row(6, Ui.Icon(G.History, 12), Ui.Text(L.T("Riwayat"), 12.5)), IsEnabled = ws.History.Count > 0 };
        var hf = new MenuFlyout();
        foreach (var h in ws.History)
        {
            var sql = h.Sql.Length > 90 ? h.Sql[..90] + "…" : h.Sql;
            var i = new MenuFlyoutItem { Text = h.Db != null ? $"[{h.Db}]  {sql}" : sql };
            i.Click += (_, _) =>
            {
                ws.Query = h.Sql; box.Text = h.Sql;
                if (h.Db != null && ws.UsesSqlTarget) ws.SetSqlTarget(h.Db, true);
            };
            hf.Items.Add(i);
        }
        hist.Flyout = hf;
        var runBtn = Ui.Primary(L.T("Jalankan"), G.Play, RunNow);
        ToolTipService.SetToolTip(runBtn, L.T("Ctrl+Enter / F5 / Ctrl+R — teks yang diblok saja bila ada"));
        runBtn.IsEnabled = !ws.Running && (!ws.UsesSqlTarget || ws.SqlTarget != null);
        _runBtn = runBtn;
        UIElement status = ws.Result is { } r
            ? Ui.Row(6, Ui.Text(r.Columns.Length == 0 ? (r.Affected is { } a ? L.T("{} baris terpengaruh", a) : L.T("Selesai")) : (L10n.English ? r.Rows.Length.ToString("N0") + " rows" : L.T("{} baris", r.Rows.Length.ToString("N0"))) + (r.Truncated ? " " + L.T("(dipotong)") : ""), 12.5, FontWeights.Medium),
                Ui.Text($"· {r.ElapsedMs} ms", 12, fg: Theme.Text2))
            : Ui.Text(L.T("Tulis query lalu tekan Jalankan"), 12, fg: Theme.Text2);
        // Edit hasil: hanya SELECT kolom dari satu tabel ber-primary key (lihat DbWorkspace.DetectResultSource)
        var editable = ws.ResultTable != null;
        var (editInfo, cancelBtn, saveBtn, editsChanged) = EditControls(ws, ws.ResultEdits, editable, ws.ResultReadOnlyReason ?? "", ws.SaveResultEdits,
            n => runBtn.IsEnabled = n == 0 && !ws.Running && (!ws.UsesSqlTarget || ws.SqlTarget != null)); // menjalankan ulang membuang perubahan
        var bar = Ui.Columns("*,Auto,Auto,Auto,Auto,Auto", 8, status, editInfo, cancelBtn, saveBtn, hist, runBtn);
        UIElement result = ws.Result is { } res
            ? new ResultGrid(res, edits: editable ? ws.ResultEdits : null, editsChanged: editsChanged, readOnlyReason: editable ? null : ws.ResultReadOnlyReason)
            : new Border();
        // F5 / Ctrl+Enter berlaku di seluruh area tab SQL (editor, dropdown target, tabel hasil)
        UIElement Scoped(FrameworkElement panel)
        {
            foreach (var a in accelerators) a.ScopeOwner = panel;
            return panel;
        }
        if (!ws.Conn.Engine.IsSql()) return Scoped(Ui.Rows("Auto,Auto,*", 10, box, bar, result));

        // Daftar saran nama tabel tepat di bawah kursor
        _acList = Ui.Col(1);
        _acList.Padding = new Thickness(4);
        _acPopup = new Popup
        {
            IsLightDismissEnabled = false,
            Child = new Border
            {
                Child = _acList, Background = Theme.Card, BorderBrush = Theme.CardStroke, BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(10), MinWidth = 340, MaxWidth = 520,
            },
        };
        // Popup satu Grid dengan editor, supaya offsetnya dihitung dari pojok kiri atas editor
        var editorHost = new Grid();
        editorHost.Children.Add(box);
        editorHost.Children.Add(_acPopup);
        if (!ws.UsesSqlTarget) return Scoped(Ui.Rows("Auto,Auto,*", 10, editorHost, bar, result));

        // SQL Server / MySQL / MariaDB: target database di atas editor + saran/peringatan
        var target = TargetBar(ws);
        _targetNotes = Ui.Col(6);
        UpdateTargetUi();
        return Scoped(Ui.Rows("Auto,Auto,Auto,Auto,*", 8, target, _targetNotes, editorHost, bar, result));
    }

    /// <summary>Baris "Database": tombol target (daftarnya bisa dicari) + jumlah tabel & cara pakai saran.</summary>
    private UIElement TargetBar(DbWorkspace ws)
    {
        _dbName = Ui.Text(ws.SqlTarget ?? L.T("Pilih database…"), 12.5);
        _dbName.TextTrimming = TextTrimming.CharacterEllipsis;
        var btn = new DropDownButton
        {
            Content = Ui.Row(8, Ui.Icon(G.Database, 13, Theme.AccentBrush), _dbName),
            MinWidth = 200, HorizontalContentAlignment = HorizontalAlignment.Left,
        };
        _dbBtn = btn;

        List<string> All() => ws.TargetDatabases.Count > 0 ? ws.TargetDatabases : ws.Databases;
        var search = Ui.Field(L.T("Cari database…"), width: 280);
        var list = new ListView { SelectionMode = ListViewSelectionMode.None, IsItemClickEnabled = true, MaxHeight = 320, Width = 280 };
        void Fill(string q) => list.ItemsSource = All().Where(d => q.Length == 0 || d.Contains(q, StringComparison.OrdinalIgnoreCase)).ToList();
        search.TextChanged += (_, _) => Fill(search.Text.Trim());
        var mode = Ui.Text("", 11.5, fg: Theme.Text2);
        var flyout = new Flyout { Content = Ui.Col(8, search, mode, list), Placement = Microsoft.UI.Xaml.Controls.Primitives.FlyoutPlacementMode.BottomEdgeAlignedLeft };
        // Enter di kotak cari: pilih database pertama yang cocok
        search.KeyDown += (_, e) =>
        {
            if (e.Key != Windows.System.VirtualKey.Enter || list.ItemsSource is not List<string> { Count: > 0 } shown) return;
            e.Handled = true;
            ws.SetSqlTarget(shown[0], true);
            flyout.Hide();
            _sqlBox?.Focus(FocusState.Programmatic);
        };
        list.ItemClick += (_, e) =>
        {
            if (e.ClickedItem is not string db) return;
            ws.SetSqlTarget(db, true);
            flyout.Hide();
            _sqlBox?.Focus(FocusState.Programmatic);
        };
        flyout.Opened += (_, _) =>
        {
            search.Text = ""; Fill("");
            mode.Text = ws.SqlTarget == null ? L.T("Belum ada target")
                : ws.SqlTargetManual ? L.T("Mode: manual — target tidak dipindah otomatis")
                : L.T("Mode: otomatis — target mengikuti tabel di query");
            search.Focus(FocusState.Programmatic);
        };
        btn.Flyout = flyout;

        _catalogRing = new ProgressRing { Width = 14, Height = 14 };
        ToolTipService.SetToolTip(_catalogRing, L.T("Memuat daftar tabel semua database…"));
        _hint = Ui.Text("", 11.5, fg: Theme.Text2);
        _hint.TextTrimming = TextTrimming.CharacterEllipsis;
        _targetMode = Ui.Text("", 11.5, fg: Theme.Text3);
        _autoBtn = Ui.Plain(Ui.Text(L.T("Kembali ke otomatis"), 12, fg: Theme.AccentBrush), ws.ClearManualTarget, new Thickness(4));
        ToolTipService.SetToolTip(_autoBtn, L.T("Target boleh dipindah lagi berdasarkan tabel di query"));
        return Ui.Row(10, Ui.Text("Database", 12.5, FontWeights.SemiBold), btn, _catalogRing, _hint, _targetMode, _autoBtn);
    }

    /// <summary>Perbarui dropdown, status, saran, dan tombol Jalankan sesuai target terbaru.</summary>
    private void UpdateTargetUi()
    {
        if (_ws is not { } ws || !ws.UsesSqlTarget || ws.CurrentTab != DbWorkspace.Tab.Sql || _dbBtn == null || _targetNotes == null) return;
        if (_dbName != null) _dbName.Text = ws.SqlTarget ?? L.T("Pilih database…");
        if (_hint != null)
        {
            var tables = ws.TargetTables().Length;
            _hint.Text = ws.SqlTarget == null ? ""
                : tables > 0 ? L.T("{} tabel · ketik sebagian nama tabel untuk saran (Tab untuk pilih)", tables.ToString("N0", new CultureInfo(L10n.English ? "en-US" : "id-ID")))
                : ws.CatalogLoading ? L.T("memuat daftar tabel…") : "";
        }
        if (_catalogRing != null) { _catalogRing.IsActive = ws.CatalogLoading; _catalogRing.Visibility = ws.CatalogLoading ? Visibility.Visible : Visibility.Collapsed; }
        if (_targetMode != null) _targetMode.Text = ws.SqlTarget == null ? "" : ws.SqlTargetManual ? L.T("dipilih manual") : L.T("otomatis");
        if (_autoBtn != null) _autoBtn.Visibility = ws.SqlTargetManual ? Visibility.Visible : Visibility.Collapsed;
        if (_runBtn != null)
        {
            _runBtn.IsEnabled = !ws.Running && ws.SqlTarget != null && ws.ResultEdits.Count == 0;
            ToolTipService.SetToolTip(_runBtn, ws.SqlTarget == null ? L.T("Pilih database target dulu") : "F5 · Ctrl+Enter");
        }

        _targetNotes.Children.Clear();
        InfoBar Note(string msg, InfoBarSeverity sev) => new() { Message = msg, Severity = sev, IsOpen = true, IsClosable = false };
        if (ws.TargetNotice is { } n) _targetNotes.Children.Add(Note(n, InfoBarSeverity.Informational));
        switch (ws.Advice)
        {
            case { Action: SqlTargetAction.Suggest, Database: { } db } a:
            {
                var note = Note(a.IsWrite
                    ? L.T("Tabel {} ada di database {}. Query ini mengubah data, jadi target tidak dipindah otomatis.", a.Table, db)
                    : L.T("Tabel {} tidak ada di {}, tapi ada di {}.", a.Table, ws.SqlTarget ?? "—", db), InfoBarSeverity.Warning);
                note.ActionButton = new Button { Content = L.T("Pakai {}", db) }.With(b => b.Click += (_, _) => ws.SetSqlTarget(db, true));
                _targetNotes.Children.Add(note);
                break;
            }
            case { Action: SqlTargetAction.Choose } a:
            {
                var note = Note(L.T("Tabel {} ada di beberapa database. Pilih target:", a.Table), a.IsWrite ? InfoBarSeverity.Warning : InfoBarSeverity.Informational);
                var choices = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, Margin = new Thickness(0, 0, 0, 8) };
                foreach (var c in a.Candidates.Take(8))
                    choices.Children.Add(new Button { Content = c }.With(b => b.Click += (_, _) => ws.SetSqlTarget(c, true)));
                if (a.Candidates.Length > 8) choices.Children.Add(Ui.Text(L.T("+{} lainnya — pilih lewat dropdown", a.Candidates.Length - 8), 11.5, fg: Theme.Text2).With(t => t.VerticalAlignment = VerticalAlignment.Center));
                note.Content = choices;
                _targetNotes.Children.Add(note);
                break;
            }
            case { Action: SqlTargetAction.Explicit, Database: { } db } when !db.Equals(ws.SqlTarget, StringComparison.OrdinalIgnoreCase):
                _targetNotes.Children.Add(Note(L.T("Query menyebut database {} sendiri, jadi yang tertulis di query yang diikuti.", db), InfoBarSeverity.Informational));
                break;
        }
        if (ws.SqlTarget == null) _targetNotes.Children.Add(Note(L.T("Pilih database target sebelum menjalankan query."), InfoBarSeverity.Warning));
        _targetNotes.Visibility = _targetNotes.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    /// <summary>Deteksi target dari isi query setelah user berhenti mengetik sebentar.</summary>
    private void RestartAdviceTimer()
    {
        if (_adviceTimer == null)
        {
            _adviceTimer = DispatcherQueue.CreateTimer();
            _adviceTimer.Interval = TimeSpan.FromMilliseconds(450);
            _adviceTimer.IsRepeating = false;
            _adviceTimer.Tick += (_, _) => _ws?.UpdateAdvice();
        }
        _adviceTimer.Stop();
        _adviceTimer.Start();
    }

    /// <summary>Jalankan query tab SQL. SQL Server: deteksi target terbaru, lalu konfirmasi untuk query yang mengubah data.</summary>
    private async Task RunSql(DbWorkspace ws, string? sql = null)
    {
        if (ws.Running) return;
        if (ws.UsesSqlTarget)
        {
            _adviceTimer?.Stop();
            ws.UpdateAdvice();
            if (ws.SqlTarget is not { } db) return;
            if (ws.Advice is { IsWrite: true } adv)
            {
                var shown = adv is { Action: SqlTargetAction.Explicit, Database: { } q } && !q.Equals(db, StringComparison.OrdinalIgnoreCase)
                    ? L.T("{} (ditulis di query)", q) : db;
                var ok = await Ui.Confirm(L.T("Jalankan query yang mengubah data?"),
                    L.T("Koneksi: {}\nDatabase: {}\n\nQuery ini bisa mengubah atau menghapus data. Pastikan targetnya benar.", ws.Conn.Title(), shown),
                    L.T("Jalankan"));
                if (!ok) return;
            }
        }
        await ws.Run(sql);
    }

    /// <summary>Satu baris saran tabel. <c>Db</c> = database tempat tabel itu (null = database yang sedang dipakai).</summary>
    private sealed record AcItem(string Schema, string Name, bool IsView, ulong? Rows, string? Db, bool ShowDb);

    /// <summary>Schema yang tidak perlu ditulis di depan nama tabel (default engine, atau sama dengan nama database di MySQL).</summary>
    private static bool PlainSchema(AcItem t) => t.Schema is "" or "dbo" or "public" or "main" || (t.Db != null && t.Schema == t.Db);

    /// <summary>Saran nama tabel, tampil sebagai daftar tepat di bawah kursor. SQL Server/MySQL/MariaDB: cari di semua
    /// database yang sudah dimuat (tabel bernama sama di beberapa database muncul per database); engine lain: tabel
    /// database yang sedang dibuka.</summary>
    private static readonly string[] TableWords = ["from", "join", "update", "into", "table", "truncate", "merge", "using", "describe"];
    private static readonly string[] NonTableWords =
    [
        "select", "where", "on", "and", "or", "set", "values", "group", "order", "by", "having", "limit", "top", "case", "when", "then",
        "else", "end", "not", "in", "is", "null", "like", "between", "union", "offset", "output", "returning", "with", "use", "exec",
        "execute", "declare", "if", "begin", "distinct", "count", "sum", "max", "min", "avg", "go",
    ];

    /// <summary>Teks sebelum kata yang diketik berada di tempat nama tabel? Telusuri mundur melewati nama tabel
    /// sebelumnya, alias, dan koma sampai ketemu kata kunci (sama dengan versi Linux).</summary>
    private static bool TableContext(string before)
    {
        var words = 0;
        var i = before.Length;
        while (i > 0)
        {
            while (i > 0 && !(char.IsLetterOrDigit(before[i - 1]) || before[i - 1] is '_' or '[' or ']' or '`' or '"' or '#' or '@' or '$')) i--;
            var end = i;
            while (i > 0 && (char.IsLetterOrDigit(before[i - 1]) || before[i - 1] is '_' or '[' or ']' or '`' or '"' or '#' or '@' or '$')) i--;
            if (end == i) break;
            var raw = before[i..end];
            var quoted = raw[0] is '[' or '`' or '"';
            var w = raw.Trim('[', ']', '`', '"').ToLowerInvariant();
            if (!quoted && TableWords.Contains(w)) return true;
            if (!quoted && NonTableWords.Contains(w)) return false;
            if (++words > 6) return false;
        }
        return false;
    }

    private void UpdateAutocomplete(DbWorkspace ws, TextBox box)
    {
        if (_acPopup == null || _acList == null) return;
        var text = box.Text;
        var caret = Math.Min(box.SelectionStart, text.Length);
        var start = caret;
        while (start > 0 && (char.IsLetterOrDigit(text[start - 1]) || text[start - 1] is '_' or '#' or '$')) start--;
        var word = text[start..caret];
        // Hanya di tempat nama tabel (setelah FROM, JOIN, UPDATE, INTO, …), supaya Enter tidak dibajak saat mengetik kata kunci/kolom
        var prefix = text[..start];
        if (prefix.EndsWith('.'))
        {
            var p = prefix.Length - 1;
            while (p > 0 && (char.IsLetterOrDigit(prefix[p - 1]) || prefix[p - 1] is '_' or '[' or ']' or '`' or '"')) p--;
            prefix = prefix[..p];
        }
        if (word.Length < 2 || !TableContext(prefix)) { HideAutocomplete(); return; }

        List<AcItem> matches = [];
        if (ws.UsesSqlTarget)
            matches = ws.SearchCatalog(word, 30)
                .Select(h => new AcItem(h.Schema, h.Name, h.IsView, h.Rows, h.Database,
                    h.Duplicated || !h.Database.Equals(ws.SqlTarget, StringComparison.OrdinalIgnoreCase)))
                .ToList();
        // Katalog belum dimuat / engine tanpa katalog lintas database: tabel database yang sedang dibuka (awalan nama)
        if (matches.Count == 0)
            matches = ws.LocalTables().Where(t => t.Name.StartsWith(word, StringComparison.OrdinalIgnoreCase))
                .OrderBy(t => t.Name.Length).ThenBy(t => t.Name, StringComparer.OrdinalIgnoreCase).Take(10)
                .Select(t => new AcItem(t.Schema, t.Name, t.IsView, t.Rows, null, false))
                .ToList();
        if (matches.Count == 0 || (matches.Count == 1 && matches[0].Name.Equals(word, StringComparison.OrdinalIgnoreCase) && !matches[0].ShowDb))
        {
            HideAutocomplete();
            return;
        }

        // Schema non-default ikut disisipkan, kecuali user sudah menulis "schema."
        var afterDot = start > 0 && text[start - 1] == '.';
        _acItems = matches;
        _acIndex = 0;
        _acAccept = t =>
        {
            var insert = afterDot || PlainSchema(t) ? t.Name : $"{t.Schema}.{t.Name}";
            var current = box.Text;
            // Pakai posisi kata saat daftar dibuat, asal teks sebelumnya tidak berubah
            if (current.Length < caret || current[..start] != text[..start]) current = text;
            var after = caret <= current.Length ? current[caret..] : "";
            var updated = current[..start] + insert + after;
            HideAutocomplete();
            _acInserted = updated;
            box.Text = updated;
            box.SelectionStart = start + insert.Length;
            box.Focus(FocusState.Programmatic);
            // Tabel ada di database lain: pindahkan target ke sana
            if (ws.UsesSqlTarget && t.Db != null && !t.Db.Equals(ws.SqlTarget, StringComparison.OrdinalIgnoreCase))
                ws.SetSqlTarget(t.Db, true, L.T("Target diubah ke {} karena tabel {} ada di sana", t.Db, t.Name));
        };
        DrawAutocomplete();

        // Editor pakai font monospace, jadi posisi kursor bisa dihitung dari jumlah karakter
        var (w, h) = MonoMetrics(box);
        var cols = Math.Max(10, (int)((box.ActualWidth - 18) / w));
        int row = 0, col = 0;
        for (var i = 0; i < start; i++)
        {
            if (text[i] == '\r' || (text[i] == '\n' && (i == 0 || text[i - 1] != '\r'))) { row++; col = 0; }
            else if (++col >= cols) { row++; col = 0; }
        }
        _acPopup.HorizontalOffset = Math.Max(0, Math.Min(col * w + 10, Math.Max(0, box.ActualWidth - 340)));
        _acPopup.VerticalOffset = (row + 1) * h + 12;
        _acPopup.IsOpen = true;
    }

    /// <summary>Gambar ulang isi daftar saran (dipakai lagi saat panah atas/bawah menggeser pilihan).</summary>
    private void DrawAutocomplete()
    {
        if (_acList == null) return;
        _acList.Children.Clear();
        for (var i = 0; i < _acItems.Count; i++)
        {
            var t = _acItems[i];
            var sel = i == _acIndex;
            var name = PlainSchema(t) ? t.Name : $"{t.Schema}.{t.Name}";
            var mark = new Border { Width = 3, CornerRadius = new CornerRadius(2), Background = sel ? Theme.AccentBrush : null };
            var rows = Ui.Text(t.Rows?.ToString("N0", new CultureInfo(L10n.English ? "en-US" : "id-ID")) ?? "", 11.5, fg: Theme.Text3);
            rows.HorizontalAlignment = HorizontalAlignment.Right;
            // Badge database: tabel dari database lain, atau nama tabel yang ada di beberapa database
            Border? badge = null;
            if (t.ShowDb && t.Db != null)
            {
                badge = Ui.Pill(t.Db, Theme.Text2);
                badge.MaxWidth = 170;
                if (badge.Child is TextBlock bt) { bt.TextTrimming = TextTrimming.CharacterEllipsis; bt.FontWeight = FontWeights.Normal; }
                ToolTipService.SetToolTip(badge, t.Db);
            }
            var line = Ui.Columns("3,Auto,*,Auto,Auto", 8, mark,
                Ui.Icon(t.IsView ? G.Eye : G.Table, 12, sel ? Theme.AccentBrush : Theme.Text3),
                Ui.Text(name, 12.5, fg: Theme.Text, mono: true),
                badge,
                rows);
            var item = Ui.Plain(line, () => _acAccept?.Invoke(t), new Thickness(8, 5, 10, 5));
            item.HorizontalAlignment = HorizontalAlignment.Stretch;
            if (sel) item.Background = Theme.Ink(0.08);
            _acList.Children.Add(item);
        }
    }

    private void HideAutocomplete()
    {
        if (_acPopup != null) _acPopup.IsOpen = false;
        _acItems = [];
        _acAccept = null;
    }

    /// <summary>Lebar & tinggi satu karakter di editor, diukur sekali.</summary>
    private (double W, double H) MonoMetrics(TextBox box)
    {
        if (_mono.W > 0) return _mono;
        var probe = new TextBlock { Text = new string('0', 10), FontFamily = Theme.MonoFont, FontSize = box.FontSize };
        probe.Measure(new Windows.Foundation.Size(double.PositiveInfinity, double.PositiveInfinity));
        var w = probe.DesiredSize.Width / 10;
        _mono = (w > 1 ? w : box.FontSize * 0.6, Math.Max(probe.DesiredSize.Height, box.FontSize * 1.35));
        return _mono;
    }

    private UIElement ServerOverview(DbWorkspace ws)
    {
        var head = Ui.Col(3, Ui.Text(L.T("Pilih database"), 18, FontWeights.Bold), Ui.Secondary(L.T("{} database pengguna · {} database sistem", ws.UserDatabases.Count, ws.SystemDbs.Count)));
        var rep = new ItemsRepeater
        {
            Layout = new UniformGridLayout { MinItemWidth = 200, MinItemHeight = 64, MinColumnSpacing = 10, MinRowSpacing = 10, ItemsStretch = UniformGridLayoutItemsStretch.Fill },
            ItemsSource = ws.UserDatabases.Concat(ws.ShowSystem ? ws.SystemDbs : []).Select((db, i) =>
            {
                var n = ws.DbTables.TryGetValue(db, out var t) ? L.T("{} tabel", t.Length) : "";
                var b = Ui.Plain(Ui.Columns("Auto,*", 10, Ui.TintIcon(G.Database, "#F97316", 32, 13, 9), Ui.Col(1, Ui.Text(db, 13, FontWeights.SemiBold), Ui.Text(n, 11, fg: Theme.Text2))),
                    () => _ = ws.SelectDatabase(db), new Thickness(12));
                b.Background = Theme.Card; b.BorderBrush = Theme.CardStroke; b.BorderThickness = new Thickness(1); b.CornerRadius = new CornerRadius(12);
                b.HorizontalAlignment = HorizontalAlignment.Stretch;
                Ui.StaggerIn(b, i);
                return (object)b;
            }).ToList()
        };
        return new ScrollViewer { Content = Ui.Col(16, head, rep) };
    }

    private UIElement DbOverview(DbWorkspace ws)
    {
        var db = ws.SelectedDb!;
        var tables = ws.DbTables.TryGetValue(db, out var t) ? t : null;
        if (tables == null) return Loading(ws);
        var totalRows = tables.Sum(x => (decimal)(x.Rows ?? 0));
        var totalSize = tables.Aggregate(0UL, (a, x) => a + (x.SizeBytes ?? 0));
        var id = new CultureInfo(L10n.English ? "en-US" : "id-ID");
        UIElement Stat(string label, string value, string glyph) => Ui.Card(Ui.Row(10, Ui.Icon(glyph, 16, Theme.AccentBrush), Ui.Col(1, Ui.Text(value, 16, FontWeights.Bold), Ui.Text(label, 11, fg: Theme.Text2))), 12, 12);
        var stats = Ui.Row(10, Stat(L.T("Tabel"), tables.Count(x => !x.IsView).ToString(), G.Table), Stat("View", tables.Count(x => x.IsView).ToString(), G.Eye),
            Stat(L.T("Perkiraan baris"), totalRows.ToString("N0", id), G.List), Stat(L.T("Ukuran"), totalSize > 0 ? Ui.Bytes(totalSize) : "—", G.Database));
        var filter = new TextBox { PlaceholderText = L.T("Filter tabel"), Text = _overviewFilter, Width = 220 };
        var listHost = new Border();
        void RenderRows()
        {
            var f = _overviewFilter.Trim();
            var shown = tables.Where(x => f.Length == 0 || x.Name.Contains(f, StringComparison.OrdinalIgnoreCase)).ToList();
            var header = Ui.Columns("*,80,110,100", 10, Ui.Caps(L.T("Tabel")), Ui.Caps(L.T("Tipe")), Ui.Caps(L.T("Baris")).With(x => x.HorizontalAlignment = HorizontalAlignment.Right), Ui.Caps(L.T("Ukuran")).With(x => x.HorizontalAlignment = HorizontalAlignment.Right));
            header.Padding = new Thickness(12, 0, 12, 4);
            var rows = new ItemsRepeater
            {
                ItemsSource = Enumerable.Range(0, shown.Count).ToList(),
                ItemTemplate = new RowFactory(i =>
                {
                    var x = shown[i];
                    var row = Ui.Columns("*,80,110,100", 10,
                        Ui.Row(8, Ui.Icon(x.IsView ? G.Eye : G.Table, 12, Theme.Text2), Ui.Text(x.Name, 12.5, FontWeights.Medium)),
                        Ui.Text(x.IsView ? "View" : L.T("Tabel"), 11.5, fg: Theme.Text2),
                        Ui.Text(x.RowsText() ?? "—", 11.5, fg: Theme.Text2, mono: true).With(y => y.HorizontalAlignment = HorizontalAlignment.Right),
                        Ui.Text(x.SizeText() ?? "—", 11.5, fg: Theme.Text2, mono: true).With(y => y.HorizontalAlignment = HorizontalAlignment.Right));
                    var b = Ui.Plain(row, () => _ = ws.OpenTable(x, db), new Thickness(12, 7, 12, 7));
                    b.HorizontalAlignment = HorizontalAlignment.Stretch;
                    ToolTipService.SetToolTip(b, L.T("Telusuri →"));
                    return b;
                })
            };
            listHost.Child = shown.Count == 0
                ? Ui.Secondary(tables.Length == 0 ? L.T("Database ini belum punya tabel") : L.T("Tidak ada tabel yang cocok")).With(x => { x.HorizontalAlignment = HorizontalAlignment.Center; x.Margin = new Thickness(0, 40, 0, 0); })
                : Ui.Rows("Auto,*", 0, header, new ScrollViewer { Content = rows });
        }
        filter.TextChanged += (_, _) => { _overviewFilter = filter.Text; RenderRows(); };
        RenderRows();
        var card = Ui.Card(Ui.Rows("Auto,*", 10, Ui.Columns("*,Auto", 8, Ui.Text(db, 15, FontWeights.SemiBold), filter), listHost), 12, 12);
        return Ui.Rows("Auto,*", 12, stats, card);
    }

    private async Task ExportCsv(DbWorkspace ws)
    {
        if (ws.ShownResult is not { } r || r.Columns.Length == 0) return;
        var picker = new Windows.Storage.Pickers.FileSavePicker { SuggestedFileName = (ws.SelectedTable?.Name ?? L.T("hasil")) };
        WinRT.Interop.InitializeWithWindow.Initialize(picker, App.Window!.Hwnd);
        picker.FileTypeChoices.Add("CSV", [".csv"]);
        var f = await picker.PickSaveFileAsync();
        if (f == null) return;
        await File.WriteAllTextAsync(f.Path, DbWorkspace.ToCsv(r), new System.Text.UTF8Encoding(true));
        M.Flash(L.T("Disimpan ke {}", f.Name));
    }
}
