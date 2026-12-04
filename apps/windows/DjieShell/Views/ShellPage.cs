using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.UI;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;

namespace DjieShell.Views;

/// <summary>Dasar halaman: render ulang saat kategori perubahan tertentu terjadi.</summary>
internal abstract class PageBase : Grid
{
    protected readonly AppModel M = App.Model;
    private readonly HashSet<string> _watch;
    private bool _subscribed;

    protected PageBase(params string[] watch)
    {
        _watch = [.. watch];
        Subscribe();
        Loaded += (_, _) => Subscribe();
        Unloaded += (_, _) => { if (_subscribed) { M.Changed -= OnChange; _subscribed = false; } };
    }

    private void Subscribe()
    {
        if (_subscribed) return;
        M.Changed += OnChange;
        _subscribed = true;
    }

    private void OnChange(string what) { if (_watch.Contains(what)) OnModelChanged(what); }

    protected virtual void OnModelChanged(string what) => Render();

    protected abstract void Render();
}

/// <summary>Jendela utama setelah vault terbuka: sidebar, strip tab, konten, inspector host.</summary>
internal sealed class ShellPage : Grid
{
    private readonly AppModel M = App.Model;
    private readonly Border _sidebar = new();
    private readonly Border _tabStrip = new() { Height = 44 };
    private readonly Grid _content = new();
    private readonly Grid _terminals = new();
    // Lapisan di atas terminal, hanya tampil saat tab diseret (WebView2 tidak meneruskan event drag ke XAML)
    private readonly Grid _dropLayer = new() { AllowDrop = true, Visibility = Visibility.Collapsed, Background = new SolidColorBrush(Colors.Transparent) };
    private readonly Border _dropPreview = new()
    {
        HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top, CornerRadius = new CornerRadius(6),
        BorderThickness = new Thickness(2), IsHitTestVisible = false, Visibility = Visibility.Collapsed,
    };
    private Guid? _dragId;
    private (Guid Target, DropSide Side)? _pendingDrop;
    private readonly Border _inspector = new() { Width = 392 };
    private readonly Border _serverPanel = new() { Visibility = Visibility.Collapsed };
    private ServerStats? _shownStats;
    private readonly Border _toast = new()
    {
        HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Bottom,
        Margin = new Thickness(0, 0, 0, 26), Padding = new Thickness(16, 9, 16, 10), CornerRadius = new CornerRadius(20),
        Visibility = Visibility.Collapsed, IsHitTestVisible = false
    };
    private readonly Action<string> _onChange;
    private Section? _shownSection;
    private bool _shownHome = true;

    public ShellPage()
    {
        ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(236) });
        ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        SetColumn(_sidebar, 0);
        var body = new Grid { Children = { _content, _terminals, _handleLayer, _dropLayer, _serverPanel } };
        SetupDropLayer();
        _terminals.SizeChanged += (_, _) => RenderSplitHandles();
        body.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        body.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        SetColumnSpan(_content, 2);
        SetColumn(_serverPanel, 1);
        var main = Ui.Rows("Auto,*", 0, _tabStrip, body);
        SetColumn(main, 1);
        SetColumn(_inspector, 2);
        Children.Add(_sidebar);
        Children.Add(main);
        Children.Add(_inspector);
        var toastLayer = new Grid { IsHitTestVisible = false, Children = { _toast } };
        SetColumnSpan(toastLayer, 3);
        Children.Add(toastLayer);

        _onChange = OnChange;
        M.Changed += _onChange;
        Retheme();
        SyncTerminals();
    }

    public void Detach() => M.Changed -= _onChange;

    /// <summary>Gambar ulang semua bagian (mis. setelah ganti tema terang/gelap). View terminal tidak dibuat ulang.</summary>
    public void Retheme()
    {
        Background = Theme.Bg;
        _sidebar.Background = Theme.Panel;
        _sidebar.BorderBrush = Theme.Ink(0.06);
        _sidebar.BorderThickness = new Thickness(0, 0, 1, 0);
        _inspector.Background = Theme.Panel;
        _inspector.BorderBrush = Theme.Ink(0.07);
        _inspector.BorderThickness = new Thickness(1, 0, 0, 0);
        _toast.Background = Theme.Dark ? Theme.Brush("#1B222C", 0.97) : Theme.Brush("#FFFFFF", 0.98);
        _toast.BorderBrush = Theme.Ink(0.1);
        _toast.BorderThickness = new Thickness(1);
        _shownSection = null;
        RenderSidebar();
        RenderTabs();
        RenderContent();
        RenderInspector();
        foreach (var s in M.Sessions) if (s.ThemeId == null) s.PushTheme();
    }

    private void OnChange(string what)
    {
        switch (what)
        {
            case "theme": Retheme(); break;
            case "nav": RenderSidebar(); RenderTabs(); RenderContent(); break;
            case "data": case "sync": case "update": RenderSidebar(); RenderTabs(); break;
            case "sessions": SyncTerminals(); RenderTabs(); RenderContent(); M.SyncServerStats(); RenderServerPanel(); break;
            case "serverinfo": RenderTabs(); RenderServerPanel(); break;
            case "session": RenderTabs(); break;
            case "editing": RenderInspector(); break;
            case "toast": RenderToast(); break;
            case "db": if (M.Section == Section.Database) { _shownSection = null; RenderContent(); } break;
        }
    }

    // MARK: Sidebar

    private void RenderSidebar()
    {
        var logo = new Image { Source = new Microsoft.UI.Xaml.Media.Imaging.BitmapImage(new Uri("ms-appx:///Assets/logo.png")), Width = 34, Height = 34 };
        var version = new Border
        {
            Background = Theme.Brush(Theme.Accent, 0.14), CornerRadius = new CornerRadius(8), Padding = new Thickness(5, 0, 5, 1),
            Child = new TextBlock { Text = Config.Version, FontSize = 9.5, FontFamily = Theme.MonoFont, FontWeight = FontWeights.SemiBold, Foreground = Theme.AccentBrush }
        };
        var name = Ui.Col(1, Ui.Text("Djie Shell", 15, FontWeights.Bold), Ui.Row(5, Ui.Text("SSH Client", 10.5, fg: Theme.Text2), version));
        var gear = Ui.IconBtn(G.Settings, L.T("Pengaturan (Ctrl+,)"), () => M.Navigate(Section.Settings));
        var header = Ui.Columns("Auto,*,Auto", 10, logo, name, gear);
        header.Margin = new Thickness(16, 2, 10, 16);

        var list = Ui.Col(3);
        var first = true;
        foreach (var (id, title, items) in SectionInfo.Groups.Append(("community", "Komunitas", SectionInfo.Community)))
        {
            // Grup bisa dilipat (diingat); grup berisi menu aktif tetap terbuka
            var folded = Collapsed.Contains(id) && !items.Contains(M.Section);
            var chevron = Ui.Icon(folded ? G.ChevronRight : G.ChevronDown, 8, Theme.Text3);
            chevron.Opacity = folded ? 1 : 0;
            var head = Ui.Columns("*,Auto", 6, Ui.Caps(L.T(title)), chevron);
            var btn = Ui.Plain(head, () => ToggleGroup(id), new Thickness(10, 3, 10, 3));
            btn.HorizontalAlignment = HorizontalAlignment.Stretch;
            btn.HorizontalContentAlignment = HorizontalAlignment.Stretch;
            btn.Margin = new Thickness(0, first ? 0 : 10, 0, 1);
            btn.PointerEntered += (_, _) => chevron.Opacity = 1;
            btn.PointerExited += (_, _) => chevron.Opacity = folded ? 1 : 0;
            ToolTipService.SetToolTip(btn, folded ? L.T("Buka grup") : L.T("Lipat grup"));
            list.Children.Add(btn);
            if (!folded) foreach (var s in items) list.Children.Add(SidebarRow(s));
            first = false;
        }
        var scroll = new ScrollViewer { Content = list, Padding = new Thickness(10, 0, 10, 0), VerticalScrollBarVisibility = ScrollBarVisibility.Hidden };

        var bottom = Ui.Col(0);
        if (M.Update is { } u && !M.UpdateDismissed) bottom.Children.Add(UpdateCard(u));
        bottom.Children.Add(AccountFooter());

        _sidebar.Child = Ui.Rows("Auto,*,Auto", 0, header, scroll, bottom);
    }

    private static HashSet<string> Collapsed => [.. (Settings.Str("sidebar.collapsed") ?? "").Split(',', StringSplitOptions.RemoveEmptyEntries)];

    private void ToggleGroup(string id)
    {
        var set = Collapsed;
        if (!set.Remove(id)) set.Add(id);
        Settings.Set("sidebar.collapsed", string.Join(",", set.OrderBy(x => x)));
        RenderSidebar();
    }

    private int Badge(Section s) => s switch
    {
        Section.Dashboard => M.Dashboard.Attention, Section.Hosts => M.Hosts.Length, Section.Team => M.Teams.Length, Section.Keychain => M.Keys.Length, Section.Snippets => M.Snippets.Length,
        Section.Forwarding => M.Forwards.Length, Section.Database => M.Databases.Length, Section.LocalServer => M.Stack.Services.Count(x => x.Running), _ => 0,
    };

    private UIElement SidebarRow(Section s)
    {
        var selected = M.ActiveSessionId == null && M.Section == s;
        // Gaya Tenang: ikon garis satu warna (aksen saat dipilih); Aurora: kotak warna-warni
        UIElement icon = Theme.Calm
            ? new FontIcon { Glyph = s.Glyph(), FontSize = 14, Width = 20, Foreground = selected ? Theme.AccentBrush : Theme.Text2 }
            : Ui.TintIcon(s.Glyph(), s.Tint());
        var title = Ui.Text(s.Title(), 13, selected ? FontWeights.SemiBold : FontWeights.Medium, selected ? Theme.Text : Theme.Text2);
        var n = Badge(s);
        UIElement? badge = n > 0 ? Ui.Pill(n.ToString()) : null;
        var row = Ui.Columns("Auto,*,Auto", 11, icon, title, badge);
        var bar = new Border { Width = 3, Height = 16, CornerRadius = new CornerRadius(2), Background = Theme.Brush(s.Tint()), HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(-8, 0, 0, 0), Visibility = selected && !Theme.Calm ? Visibility.Visible : Visibility.Collapsed };
        var b = Ui.Plain(new Grid { Children = { row, bar } }, () => { M.Navigate(s); }, new Thickness(8, 6, 8, 6));
        b.Height = Theme.Calm ? 34 : 38;
        b.HorizontalAlignment = HorizontalAlignment.Stretch;
        b.Background = selected ? Theme.Ink(Theme.Calm ? 0.075 : 0.09) : new SolidColorBrush(Colors.Transparent);
        b.CornerRadius = new CornerRadius(Theme.Calm ? 7 : 10);
        return b;
    }

    /// <summary>Simpan pilihan bahasa; berlaku setelah app dibuka ulang (teks dibaca sekali saat mulai).</summary>
    internal static async System.Threading.Tasks.Task SetLanguage(string choice)
    {
        if (L10n.Choice == choice) return;
        L10n.Choice = choice;
        var d = Ui.Dialog(L.T("Bahasa / Language"), Ui.Secondary(L.T("Bahasa diterapkan setelah Djie Shell dibuka ulang."), 13, true), L.T("Buka ulang sekarang"), L.T("Nanti"));
        if (await d.ShowAsync() != ContentDialogResult.Primary) return;
        try
        {
            if (Environment.ProcessPath is { } exe) System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(exe) { UseShellExecute = false });
            Application.Current.Exit();
        }
        catch (Exception e) { App.Model.Flash(Errors.Text(e)); }
    }

    private UIElement UpdateCard(AvailableUpdate u)
    {
        var close = Ui.IconBtn(G.Close, L.T("Tutup"), () => { M.UpdateDismissed = true; RenderSidebar(); }, size: 9);
        var top = Ui.Columns("Auto,*,Auto", 6, Ui.Icon(G.Sparkle, 13, Theme.BrandGradient), Ui.Text(L.T("Versi {} tersedia", u.Version), 12, FontWeights.SemiBold), close);
        UIElement buttons = M.UpdateProgress is { } p
            ? Ui.Col(6, Ui.Secondary(L.T("Mengunduh update… {}%", (int)Math.Round(p * 100)), 11), new ProgressBar { Minimum = 0, Maximum = 1, Value = p, IsIndeterminate = p <= 0 })
            : Ui.Row(6, Ui.Primary(L.T("Update sekarang"), null, () => _ = M.InstallUpdate()), Ui.Secondary(L.T("Catatan"), null, () => Ui.Open(u.Page)));
        return new Border
        {
            Margin = new Thickness(10, 8, 10, 0), Padding = new Thickness(12), CornerRadius = new CornerRadius(10),
            Background = Theme.Brush(Theme.Accent, 0.08), BorderBrush = Theme.Brush(Theme.Accent, 0.35), BorderThickness = new Thickness(1),
            Child = Ui.Col(8, top, Ui.Secondary(L.T("Kamu memakai {}.", Config.Version), 11), buttons)
        };
    }

    private UIElement AccountFooter()
    {
        var avatar = Ui.Avatar(M.ProfileName, M.AccountEmail, 30);
        var failed = M.Sync is SyncKind.Failed or SyncKind.NeedsLogin;
        var status = Ui.Text(M.SyncStatusText, 11, fg: failed ? Theme.Brush(Theme.Orange) : Theme.Text2);
        var text = Ui.Col(1, Ui.Text(M.ProfileName ?? M.AccountEmail ?? L.T("Tanpa akun"), 12, FontWeights.Medium), status);
        var menu = Ui.IconBtn(G.More, L.T("Akun"), () => { });
        var f = new MenuFlyout();
        void Item(string t, Action a) { var i = new MenuFlyoutItem { Text = L.T(t) }; i.Click += (_, _) => a(); f.Items.Add(i); }
        if (M.AccountEmail == null) Item("Hubungkan Google Drive…", () => _ = ConnectGoogle());
        else if (M.Sync == SyncKind.NeedsLogin) Item("Masuk ulang Google…", () => _ = ConnectGoogle());
        else { Item("Sinkronkan sekarang", M.SyncNow); f.Items.Add(new MenuFlyoutSeparator()); Item("Putuskan akun Google", M.DisconnectGoogle); }
        f.Items.Add(new MenuFlyoutSeparator());
        Item("Lihat profil", () => M.Navigate(Section.Account));
        Item("Kunci vault", M.Lock);
        menu.Flyout = f;
        var row = Ui.Columns("Auto,*,Auto", 10, avatar, text, menu);
        var card = Ui.Plain(row, () => M.Navigate(Section.Account), new Thickness(12));
        card.Background = Theme.Ink(0.03);
        card.CornerRadius = new CornerRadius(10);
        card.Margin = new Thickness(10);
        card.HorizontalAlignment = HorizontalAlignment.Stretch;
        if (M.SyncError is { } err) ToolTipService.SetToolTip(card, err);
        return card;
    }

    private async System.Threading.Tasks.Task ConnectGoogle()
    {
        try { await M.SignInGoogle(); }
        catch (AuthCancelledException) { }
        catch (Exception e) { M.Flash(Errors.Text(e)); }
    }

    // MARK: Strip tab

    private bool _tabsStale;

    private void RenderTabs()
    {
        // Selama tab diseret, tab sumbernya tidak boleh dibuang dari pohon visual (WinUI crash); gambar ulang sesudahnya
        if (_dragId != null) { _tabsStale = true; return; }
        _tabsStale = false;
        var home = TabChip(M.ActiveSessionId == null, Ui.Icon(G.Apps, 13), M.ShowHome, null);
        ToolTipService.SetToolTip(home, L.T("Daftar host (Ctrl+Shift+0)"));
        var tabs = Ui.Row(6);
        for (int i = 0; i < M.Sessions.Count; i++) tabs.Children.Add(SessionTab(M.Sessions[i], i));
        var tabScroll = new ScrollViewer
        {
            Content = tabs, HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled,
            HorizontalScrollMode = ScrollMode.Enabled, VerticalScrollMode = ScrollMode.Disabled
        };
        var right = Ui.Row(6);
        if (M.ActiveSession is { IsLocal: false })
        {
            var on = M.ShowServerInfo;
            var info = Ui.Plain(Ui.Row(6, Ui.Icon("\uE9D9", 12, on ? Theme.AccentBrush : Theme.Text2), Ui.Text(L.T("Info server"), 12, on ? Microsoft.UI.Text.FontWeights.SemiBold : Microsoft.UI.Text.FontWeights.Normal, on ? Theme.AccentBrush : Theme.Text2)),
                () => M.ToggleServerInfo(), new Thickness(10, 5, 10, 5));
            if (on) info.Background = Theme.Brush(Theme.Accent, 0.14);
            ToolTipService.SetToolTip(info, L.T("Spesifikasi & grafik server (Ctrl+Shift+I)"));
            right.Children.Add(info);
        }
        if (M.ActiveSessionId != null)
        {
            right.Children.Add(SplitMenu());
            if (M.SplitVisible)
            {
                var on = M.Broadcast;
                var bc = Ui.Plain(Ui.Row(6, Ui.Icon("\uE95A", 12, on ? Theme.Brush(Theme.Orange) : Theme.Text2),
                        Ui.Text("Broadcast", 12, on ? FontWeights.SemiBold : FontWeights.Normal, on ? Theme.Brush(Theme.Orange) : Theme.Text2)),
                    M.ToggleBroadcast, new Thickness(10, 5, 10, 5));
                if (on) bc.Background = Theme.Brush(Theme.Orange, 0.16);
                ToolTipService.SetToolTip(bc, L.T("Ketik sekali, kirim ke semua panel split (Ctrl+Shift+B)"));
                right.Children.Add(bc);
            }
            right.Children.Add(AutocompleteMenu());
            if (M.Snippets.Length > 0)
            {
                var sn = new DropDownButton { Content = Ui.Row(6, Ui.Icon(G.Code, 12), Ui.Text("Snippet", 12)), Background = new SolidColorBrush(Colors.Transparent), BorderThickness = new Thickness(0) };
                var f = new MenuFlyout();
                foreach (var s in M.Snippets)
                {
                    var item = new MenuFlyoutItem { Text = s.Label };
                    item.Click += (_, _) => M.RunInActiveSession(s);
                    f.Items.Add(item);
                }
                sn.Flyout = f;
                ToolTipService.SetToolTip(sn, L.T("Jalankan snippet di tab ini"));
                right.Children.Add(sn);
            }
        }
        // Klik = pilih host untuk tab baru; panah = terminal lokal (pilihan shell diingat, Ctrl+Shift+T tetap shell bawaan)
        var add = new SplitButton { Content = Ui.Icon(G.Add, 12), Padding = new Thickness(8, 4, 8, 4), Height = 30 };
        add.Click += (_, _) => HostPicker().ShowAt(add);
        var addMenu = new MenuFlyout();
        foreach (var sh in LocalShell.Available)
        {
            var it = new MenuFlyoutItem { Text = sh.Name + (sh.Id == LocalShell.Default.Id ? L.T("  (bawaan)") : "") };
            it.Click += (_, _) => { Settings.Set(Settings.LocalShell, sh.Id); M.OpenLocalTerminal(sh); };
            addMenu.Items.Add(it);
        }
        add.Flyout = addMenu;
        ToolTipService.SetToolTip(add, L.T("Tab host baru · panah: terminal lokal (Ctrl+Shift+T)"));
        var tabsAndAdd = Ui.Columns("Auto,Auto", 6, tabScroll, add);
        tabsAndAdd.HorizontalAlignment = HorizontalAlignment.Left;
        var strip = Ui.Columns("Auto,*,Auto", 6, home, tabsAndAdd, right);
        strip.Padding = new Thickness(10, 0, 10, 0);
        _tabStrip.Child = strip;
        _tabStrip.Background = Theme.Dark ? Theme.Brush("#0D1117") : Theme.Brush("#EEF1F5");
        _tabStrip.BorderBrush = Theme.Ink(0.07);
        _tabStrip.BorderThickness = new Thickness(0, 0, 0, 1);
    }

    /// <summary>Daftar host (dengan cari) untuk membuka tab baru. Enter = host teratas.</summary>
    private Flyout HostPicker()
    {
        var search = new TextBox { PlaceholderText = L.T("Cari host…"), Margin = new Thickness(0, 0, 0, 6) };
        var list = new ListView { IsItemClickEnabled = true, SelectionMode = ListViewSelectionMode.None, MaxHeight = 380 };
        var empty = Ui.Secondary(L.T("Tidak ada host"), 12.5).With(t => t.Margin = new Thickness(8));
        var flyout = new Flyout { Content = Ui.Col(0, search, list, empty).With(p => p.Width = 320) };
        void Open(uniffi.djie_core.Host h) { flyout.Hide(); M.Connect([h.Id]); }
        void Fill()
        {
            var q = search.Text.Trim();
            list.Items.Clear();
            // Workspace dulu: sekali klik membuka semua host-nya dalam split
            foreach (var w in Workspaces.All().Where(w => q.Length == 0 || w.Name.Contains(q, StringComparison.OrdinalIgnoreCase)).OrderBy(w => w.Name, StringComparer.OrdinalIgnoreCase))
            {
                var icon = Ui.Icon("\uE8A9", 12, Theme.AccentBrush).With(i => i.VerticalAlignment = VerticalAlignment.Center);
                var text = Ui.Col(0, Ui.Text(w.Name, 13, FontWeights.Medium),
                    Ui.Text(L.T("Workspace · {} host", w.HostIds.Length), 11.5, fg: Theme.AccentBrush));
                list.Items.Add(Ui.Row(10, icon, text).With(r => r.Tag = w));
            }
            foreach (var h in M.Hosts.Where(h => q.Length == 0 || h.Title().Contains(q, StringComparison.OrdinalIgnoreCase)
                         || h.Hostname.Contains(q, StringComparison.OrdinalIgnoreCase) || (h.Group ?? "").Contains(q, StringComparison.OrdinalIgnoreCase))
                     .OrderBy(h => h.Group ?? "\uffff").ThenBy(h => h.Title(), StringComparer.OrdinalIgnoreCase))
            {
                var dot = new Border { Width = 7, Height = 7, CornerRadius = new CornerRadius(4), Background = Theme.Brush(h.Color), VerticalAlignment = VerticalAlignment.Center };
                var text = Ui.Col(0, Ui.Text(h.Title(), 13, FontWeights.Medium),
                    Ui.Text((h.Group is { Length: > 0 } g ? g + " · " : "") + h.DisplayAddress(M.HideAddresses), 11.5, fg: Theme.Text2).With(t => t.TextTrimming = TextTrimming.CharacterEllipsis));
                list.Items.Add(Ui.Row(10, dot, text).With(r => r.Tag = h));
            }
            empty.Visibility = list.Items.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        }
        list.ItemClick += (_, e) =>
        {
            if (e.ClickedItem is FrameworkElement { Tag: uniffi.djie_core.Host h }) Open(h);
            else if (e.ClickedItem is FrameworkElement { Tag: Workspace w }) { flyout.Hide(); M.OpenWorkspace(w); }
        };
        search.TextChanged += (_, _) => Fill();
        search.KeyDown += (_, e) =>
        {
            if (e.Key != Windows.System.VirtualKey.Enter || list.Items.FirstOrDefault() is not FrameworkElement { Tag: var tag }) return;
            e.Handled = true;
            if (tag is uniffi.djie_core.Host h) Open(h);
            else if (tag is Workspace w) { flyout.Hide(); M.OpenWorkspace(w); }
        };
        flyout.Opened += (_, _) => search.Focus(FocusState.Programmatic);
        Fill();
        return flyout;
    }

    private static Button TabChip(bool active, UIElement content, Action select, string? tip)
    {
        var b = Ui.Plain(content, select, new Thickness(10, 0, 10, 0));
        b.Height = 30;
        b.Background = active ? Theme.Ink(0.1) : new SolidColorBrush(Colors.Transparent);
        b.BorderBrush = active ? Theme.Ink(0.08) : new SolidColorBrush(Colors.Transparent);
        b.BorderThickness = new Thickness(1);
        if (tip != null) ToolTipService.SetToolTip(b, tip);
        return b;
    }

    private UIElement SessionTab(TerminalSession s, int index)
    {
        var active = M.ActiveSessionId == s.Id;
        var dot = new Border { Width = 7, Height = 7, CornerRadius = new CornerRadius(4) };
        dot.Background = s.State switch
        {
            TerminalSession.Status.Connected => Theme.Brush(Theme.Green),
            TerminalSession.Status.Connecting => Theme.Brush(s.Host.Color, 0.7),
            _ => Theme.Ink(0.3),
        };
        if (s.State == TerminalSession.Status.Connecting && !s.IsLocal) Ui.Pulse(dot);
        UIElement mark = s.IsLocal ? Ui.Icon(G.Terminal, 11, active ? Theme.Text : Theme.Text2) : dot;
        var title = Ui.Text(s.Title, 12, FontWeights.Medium, active ? Theme.Text : Theme.Text2).With(t => t.MaxWidth = 150);
        var close = Ui.IconBtn(G.Close, L.T("Tutup tab (Ctrl+Shift+W)"), () => M.Close(s), size: 8);
        close.Padding = new Thickness(4);
        close.Opacity = active ? 1 : 0.5;
        var tip = s.Host.DisplayAddress(M.HideAddresses) + (index < 9 ? $"  ·  Ctrl+Shift+{index + 1}" : "");
        if (s.IsLocal) tip = s.Local!.Name + (index < 9 ? $"  ·  Ctrl+Shift+{index + 1}" : "");
        var chip = TabChip(active, Ui.Row(7, mark, title, close), () => M.Activate(s), tip);
        // Klik tengah menutup tab, seperti di browser. handledEventsToo: Button menelan event pointer-nya.
        chip.AddHandler(PointerReleasedEvent, new Microsoft.UI.Xaml.Input.PointerEventHandler((_, e) =>
        {
            if (e.GetCurrentPoint(chip).Properties.PointerUpdateKind != Microsoft.UI.Input.PointerUpdateKind.MiddleButtonReleased) return;
            e.Handled = true;
            M.Close(s);
        }), true);
        // Seret tab ke area terminal untuk split atas/bawah/kiri/kanan. Mulai manual: Button menahan pointer, CanDrag tidak andal.
        Windows.Foundation.Point? down = null;
        chip.AddHandler(PointerPressedEvent, new Microsoft.UI.Xaml.Input.PointerEventHandler((_, e) =>
        {
            var pt = e.GetCurrentPoint(chip);
            if (pt.Properties.IsLeftButtonPressed) down = pt.Position;
        }), true);
        chip.AddHandler(PointerReleasedEvent, new Microsoft.UI.Xaml.Input.PointerEventHandler((_, _) => down = null), true);
        chip.AddHandler(PointerMovedEvent, new Microsoft.UI.Xaml.Input.PointerEventHandler(async (_, e) =>
        {
            if (down is not { } d || M.ActiveSessionId == null) return;
            var pt = e.GetCurrentPoint(chip);
            if (!pt.Properties.IsLeftButtonPressed) { down = null; return; }
            if (Math.Abs(pt.Position.X - d.X) < 8 && Math.Abs(pt.Position.Y - d.Y) < 8) return;
            down = null;
            _dragId = s.Id;
            _pendingDrop = null;
            _dropLayer.Visibility = Visibility.Visible;
            try { await chip.StartDragAsync(pt); }
            catch { }
            var drop = _pendingDrop;
            EndDrag();
            // Terapkan sesudah operasi drag selesai sepenuhnya (lihat _dropLayer.Drop)
            if (drop is { } d2) DispatcherQueue.TryEnqueue(() => M.DropTab(s.Id, d2.Target, d2.Side));
        }), true);
        chip.DragStarting += (_, e) => { e.Data.SetText(s.Title); e.Data.RequestedOperation = Windows.ApplicationModel.DataTransfer.DataPackageOperation.Move; };
        var menu = new MenuFlyout();
        void Item(string t, Action a) { var i = new MenuFlyoutItem { Text = L.T(t) }; i.Click += (_, _) => a(); menu.Items.Add(i); }
        Item(s.IsLocal ? "Buka ulang" : "Sambung ulang", s.Reconnect);
        Item("Duplikat tab", () => { if (s.Local is { } l) M.OpenLocalTerminal(l); else M.Connect([s.Host.Id]); });
        if (!s.IsLocal) Item("Buka SFTP", () => _ = M.OpenSftp(s.Host));
        menu.Items.Add(new MenuFlyoutSeparator());
        Item("Tutup", () => M.Close(s));
        chip.ContextFlyout = menu;
        return chip;
    }

    /// <summary>Menu Split: duplikat tab, gabung tab lain, atau host baru.</summary>
    private UIElement SplitMenu()
    {
        var f = new MenuFlyout();
        void Item(string text, Action a, bool enabled = true)
        {
            var i = new MenuFlyoutItem { Text = L.T(text), IsEnabled = enabled };
            i.Click += (s, e) => a();
            f.Items.Add(i);
        }
        Item("Duplikat tab ini  (Ctrl+Shift+D)", M.SplitDuplicate, M.CanSplit);
        var others = M.Sessions.Where(x => x.Id != M.ActiveSessionId && !(M.SplitVisible && M.SplitIds.Contains(x.Id))).ToList();
        if (others.Count > 0)
        {
            var sub = new MenuFlyoutSubItem { Text = L.T("Gabung tab"), IsEnabled = M.CanSplit };
            foreach (var o in others) { var it = new MenuFlyoutItem { Text = o.Title }; it.Click += (s, e) => M.SplitWith(o); sub.Items.Add(it); }
            f.Items.Add(sub);
        }
        if (M.Hosts.Length > 0)
        {
            var sub = new MenuFlyoutSubItem { Text = L.T("Host baru"), IsEnabled = M.CanSplit };
            foreach (var h in M.Hosts) { var it = new MenuFlyoutItem { Text = h.Title() }; it.Click += (s, e) => M.SplitNew(h); sub.Items.Add(it); }
            f.Items.Add(sub);
        }
        if (M.SplitVisible)
        {
            f.Items.Add(new MenuFlyoutSeparator());
            Item(M.Broadcast ? "Matikan broadcast" : "Broadcast ke semua panel", M.ToggleBroadcast);
            Item("Simpan split sebagai workspace…", () =>
            {
                if (M.SplitAsWorkspace("") is { } w) _ = WorkspaceDialog.Show(w, true);
                else M.Flash(L.T("Split ini hanya berisi terminal lokal"));
            });
            Item("Keluar dari split", M.Unsplit);
        }
        var b = new DropDownButton
        {
            Content = Ui.Row(6, Ui.Icon("\uE89F", 12), Ui.Text(M.SplitVisible ? $"Split · {M.SplitIds.Count}" : "Split", 12)),
            Background = new SolidColorBrush(Colors.Transparent), BorderThickness = new Thickness(0), Flyout = f,
        };
        ToolTipService.SetToolTip(b, L.T("Bagi layar: 2–4 terminal berdampingan"));
        return b;
    }

    private UIElement AutocompleteMenu()
    {
        var on = Settings.Bool(Settings.Autocomplete, true);
        var b = new DropDownButton
        {
            Content = Ui.Row(6, Ui.Icon(on ? "" : "", 12, on ? Theme.AccentBrush : Theme.Text2), Ui.Text("Autocomplete", 12, fg: on ? Theme.AccentBrush : Theme.Text2)),
            Background = new SolidColorBrush(Colors.Transparent), BorderThickness = new Thickness(0)
        };
        var f = new MenuFlyout();
        var toggle = new ToggleMenuFlyoutItem { Text = L.T("Saran perintah saat mengetik"), IsChecked = on };
        toggle.Click += (_, _) => { Settings.Set(Settings.Autocomplete, toggle.IsChecked); M.PushAutocompleteConfig(); RenderTabs(); };
        var clear = new MenuFlyoutItem { Text = L.T("Hapus riwayat perintah ({})", CommandHistory.Count), Icon = new FontIcon { Glyph = G.Delete } };
        clear.Click += async (_, _) =>
        {
            if (await Ui.Confirm(L.T("Hapus semua riwayat perintah?"), L.T("Riwayat hanya tersimpan di PC ini dan dipakai untuk saran autocomplete.")))
            { CommandHistory.Clear(); M.PushAutocompleteConfig(); }
        };
        f.Items.Add(toggle); f.Items.Add(new MenuFlyoutSeparator()); f.Items.Add(clear);
        b.Flyout = f;
        ToolTipService.SetToolTip(b, L.T("Saran perintah dari riwayat, snippet, dan perintah umum"));
        return b;
    }

    // MARK: Konten

    private void RenderServerPanel()
    {
        var st = M.ActiveSessionId != null ? M.ServerStats : null;
        if (st == _shownStats) return;
        _shownStats = st;
        _serverPanel.Child = st == null ? null : new ServerInfoPanel(st);
        _serverPanel.Visibility = st == null ? Visibility.Collapsed : Visibility.Visible;
        if (st != null) Ui.StaggerIn(_serverPanel, 0);
    }

    private readonly List<UIElement> _splitChrome = [];
    private Dictionary<Guid, (double X, double Y, double W, double H)> _paneRects = [];

    /// <summary>
    /// Tampilkan tab aktif penuh, atau panel split dalam grid (2 kolom, 3 kolom, 2×2).
    /// WebView2 tiap sesi tidak pernah dipindah induknya — hanya sel grid & margin yang berubah.
    /// </summary>
    private void SyncTerminals()
    {
        foreach (var s in M.Sessions)
            if (!_terminals.Children.Contains(s.View)) _terminals.Children.Add(s.View);
        foreach (var v in _terminals.Children.OfType<Microsoft.UI.Xaml.Controls.WebView2>().ToList())
            if (!M.Sessions.Any(s => s.View == v)) _terminals.Children.Remove(v);
        foreach (var c in _splitChrome) _terminals.Children.Remove(c);
        _splitChrome.Clear();

        var split = M.SplitVisible ? M.SplitIds.ToList() : [];
        // Kotak tiap panel (0–1) dari pohon susunan → garis batas unik jadi kolom/baris grid, panel memakai span
        _paneRects = M.SplitShape is { } shape ? SplitLayout.Rects(shape) : [];
        static List<double> Edges(IEnumerable<double> v) => v.Append(0).Append(1).Select(x => Math.Round(x, 6)).Distinct().OrderBy(x => x).ToList();
        var xs = Edges(_paneRects.Values.SelectMany(r => new[] { r.X, r.X + r.W }));
        var ys = Edges(_paneRects.Values.SelectMany(r => new[] { r.Y, r.Y + r.H }));
        int cols = xs.Count - 1, rows = ys.Count - 1;
        _terminals.ColumnDefinitions.Clear();
        _terminals.RowDefinitions.Clear();
        for (int c = 0; c < cols; c++) _terminals.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(xs[c + 1] - xs[c], GridUnitType.Star) });
        for (int r = 0; r < rows; r++) _terminals.RowDefinitions.Add(new RowDefinition { Height = new GridLength(ys[r + 1] - ys[r], GridUnitType.Star) });
        _terminals.ColumnSpacing = _terminals.RowSpacing = split.Count > 0 ? 4 : 0;
        void PlacePane(FrameworkElement e, Guid id)
        {
            var (x, y, w, h) = _paneRects[id];
            int c0 = xs.IndexOf(Math.Round(x, 6)), r0 = ys.IndexOf(Math.Round(y, 6));
            Place(e, c0, r0, xs.IndexOf(Math.Round(x + w, 6)) - c0, ys.IndexOf(Math.Round(y + h, 6)) - r0);
        }

        foreach (var s in M.Sessions)
        {
            var idx = split.IndexOf(s.Id);
            var active = s.Id == M.ActiveSessionId;
            if (idx >= 0)
            {
                PlacePane(s.View, s.Id);
                s.View.Margin = new Thickness(1, 27, 1, 1);
                s.View.Visibility = Visibility.Visible;
                var header = PaneHeader(s, active);
                var border = new Border
                {
                    BorderThickness = new Thickness(active || M.Broadcast ? 1.5 : 1), CornerRadius = new CornerRadius(3), IsHitTestVisible = false,
                    BorderBrush = M.Broadcast ? Theme.Brush(Theme.Orange, active ? 0.95 : 0.55) : active ? Theme.Brush(Theme.Accent, 0.85) : Theme.Ink(0.12),
                };
                foreach (var el in new FrameworkElement[] { header, border })
                {
                    PlacePane(el, s.Id);
                    _terminals.Children.Add(el);
                    _splitChrome.Add(el);
                }
            }
            else
            {
                Place(s.View, 0, 0, cols, rows);
                s.View.Margin = new Thickness(0);
                s.View.Visibility = active && split.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
            }
            if (active) s.Focus();
        }
        if (split.Count > 0 && M.Broadcast)
        {
            var banner = new Border
            {
                Background = Theme.Brush(Theme.Orange), CornerRadius = new CornerRadius(14), Padding = new Thickness(14, 6, 14, 7),
                HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(0, 0, 0, 16),
                IsHitTestVisible = false,
                Child = Ui.Row(8, Ui.Icon("\uE95A", 12, Theme.Brush("#000000", 0.8)),
                    Ui.Text(L.T("Broadcast aktif — ketikan dikirim ke {} terminal", split.Count), 12, FontWeights.SemiBold, Theme.Brush("#000000", 0.8))),
            };
            Place(banner, 0, 0, cols, rows);
            _terminals.Children.Add(banner);
            _splitChrome.Add(banner);
        }
        _terminals.Visibility = M.ActiveSessionId == null ? Visibility.Collapsed : Visibility.Visible;
        RenderSplitHandles();
    }

    // MARK: Garis bagi split (seret untuk ubah ukuran)

    /// <summary>Pegangan di garis bagi split. Dipakai ulang per jalur simpul supaya tangkapan pointer tidak putus saat panel ditata ulang.</summary>
    private sealed class SplitHandle : Grid
    {
        public readonly bool Vertical;
        public (double X, double Y, double W, double H) Box;
        public readonly Border Line;

        public SplitHandle(bool vertical)
        {
            Vertical = vertical;
            Background = new SolidColorBrush(Colors.Transparent);
            HorizontalAlignment = HorizontalAlignment.Left;
            VerticalAlignment = VerticalAlignment.Top;
            ProtectedCursor = Microsoft.UI.Input.InputSystemCursor.Create(vertical ? Microsoft.UI.Input.InputSystemCursorShape.SizeNorthSouth : Microsoft.UI.Input.InputSystemCursorShape.SizeWestEast);
            Line = new Border { Background = Theme.Brush(Theme.Accent), Opacity = 0, IsHitTestVisible = false };
            if (vertical) { Line.Height = 2; Line.VerticalAlignment = VerticalAlignment.Center; }
            else { Line.Width = 2; Line.HorizontalAlignment = HorizontalAlignment.Center; }
            Children.Add(Line);
        }
    }

    private readonly Grid _handleLayer = new();
    private readonly Dictionary<string, SplitHandle> _handles = [];

    private void RenderSplitHandles()
    {
        var divs = M.SplitShape is { } shape ? SplitLayout.Dividers(shape) : [];
        var keys = divs.Select(d => d.Path + (d.Vertical ? "v" : "h")).ToHashSet();
        foreach (var k in _handles.Keys.Where(k => !keys.Contains(k)).ToList()) { _handleLayer.Children.Remove(_handles[k]); _handles.Remove(k); }
        double W = _terminals.ActualWidth, H = _terminals.ActualHeight;
        const double grip = 8;
        foreach (var d in divs)
        {
            var key = d.Path + (d.Vertical ? "v" : "h");
            if (!_handles.TryGetValue(key, out var h)) { h = NewSplitHandle(d.Path, d.Vertical); _handles[key] = h; _handleLayer.Children.Add(h); }
            h.Box = (d.X, d.Y, d.W, d.H);
            if (d.Vertical)
            {
                h.Margin = new Thickness(d.X * W, (d.Y + d.H * d.Ratio) * H - grip / 2, 0, 0);
                h.Width = d.W * W; h.Height = grip;
            }
            else
            {
                h.Margin = new Thickness((d.X + d.W * d.Ratio) * W - grip / 2, d.Y * H, 0, 0);
                h.Width = grip; h.Height = d.H * H;
            }
        }
        _handleLayer.Visibility = _terminals.Visibility;
    }

    private SplitHandle NewSplitHandle(string path, bool vertical)
    {
        var h = new SplitHandle(vertical);
        var dragging = false;
        void Show(bool on) => h.Line.Opacity = on ? 0.9 : 0;
        h.PointerEntered += (_, _) => Show(true);
        h.PointerExited += (_, _) => { if (!dragging) Show(false); };
        h.PointerPressed += (_, e) =>
        {
            if (!e.GetCurrentPoint(h).Properties.IsLeftButtonPressed) return;
            dragging = h.CapturePointer(e.Pointer);
            // Lapisan jadi bisa disentuh selama seret, supaya terminal (WebView2) tidak merebut pointer
            if (dragging) _handleLayer.Background = new SolidColorBrush(Colors.Transparent);
            e.Handled = true;
        };
        h.PointerMoved += (_, e) =>
        {
            if (!dragging) return;
            var p = e.GetCurrentPoint(_terminals).Position;
            double W = _terminals.ActualWidth, H = _terminals.ActualHeight;
            if (W <= 0 || H <= 0) return;
            var (x, y, w, hh) = h.Box;
            M.SetSplitRatio(path, vertical ? (p.Y / H - y) / hh : (p.X / W - x) / w);
            SyncTerminals();
        };
        void End() { if (!dragging) return; dragging = false; _handleLayer.Background = null; Show(false); M.ActiveSession?.Focus(); }
        h.PointerReleased += (_, e) => { h.ReleasePointerCapture(e.Pointer); End(); };
        h.PointerCaptureLost += (_, _) => End();
        return h;
    }

    private void SetupDropLayer()
    {
        _dropLayer.Children.Add(_dropPreview);
        _dropPreview.BorderBrush = Theme.Brush(Theme.Accent, 0.9);
        _dropPreview.Background = Theme.Brush(Theme.Accent, 0.18);
        _dropLayer.DragOver += (_, e) =>
        {
            if (DropTarget(e.GetPosition(_dropLayer)) is not { } t)
            {
                e.AcceptedOperation = Windows.ApplicationModel.DataTransfer.DataPackageOperation.None;
                _dropPreview.Visibility = Visibility.Collapsed;
                return;
            }
            e.AcceptedOperation = Windows.ApplicationModel.DataTransfer.DataPackageOperation.Move;
            e.DragUIOverride.Caption = L.T(t.Side switch { DropSide.Left => "Split ke kiri", DropSide.Right => "Split ke kanan", DropSide.Top => "Split ke atas", _ => "Split ke bawah" });
            e.DragUIOverride.IsGlyphVisible = false;
            _dropPreview.Margin = new Thickness(t.Preview.X, t.Preview.Y, 0, 0);
            _dropPreview.Width = t.Preview.Width;
            _dropPreview.Height = t.Preview.Height;
            _dropPreview.Visibility = Visibility.Visible;
        };
        _dropLayer.DragLeave += (_, _) => _dropPreview.Visibility = Visibility.Collapsed;
        // Hanya dicatat: menyusun ulang tab saat drag belum usai menghapus elemen sumber drag → WinUI crash (0xc0000409)
        _dropLayer.Drop += (_, e) =>
        {
            _pendingDrop = DropTarget(e.GetPosition(_dropLayer)) is { } t ? (t.Target, t.Side) : null;
            _dropPreview.Visibility = Visibility.Collapsed;
        };
        // Pengaman: event pointer biasa tidak muncul selama drag; jika muncul, drag sudah usai — jangan halangi terminal
        _dropLayer.PointerMoved += (_, _) => EndDrag();
    }

    private void EndDrag()
    {
        var wasDragging = _dragId != null;
        _dragId = null;
        _pendingDrop = null;
        if (wasDragging && _tabsStale) DispatcherQueue.TryEnqueue(RenderTabs);
        _dropLayer.Visibility = _dropPreview.Visibility = Visibility.Collapsed;
    }

    /// <summary>Panel di bawah pointer, sisi terdekatnya, dan kotak pratinjau (setengah panel di sisi itu).</summary>
    private (Guid Target, DropSide Side, Windows.Foundation.Rect Preview)? DropTarget(Windows.Foundation.Point p)
    {
        if (_dragId is not { } dragged || M.ActiveSessionId is not { } active) return null;
        var rects = _paneRects.Count > 0 ? _paneRects : new() { [active] = (0, 0, 1, 1) };
        double W = _dropLayer.ActualWidth, H = _dropLayer.ActualHeight;
        foreach (var (id, r) in rects)
        {
            double x = r.X * W, y = r.Y * H, w = r.W * W, h = r.H * H;
            if (p.X < x || p.X > x + w || p.Y < y || p.Y > y + h) continue;
            if (id == dragged) return null;
            double fx = (p.X - x) / w, fy = (p.Y - y) / h;
            var side = new[] { (S: DropSide.Left, D: fx), (S: DropSide.Right, D: 1 - fx), (S: DropSide.Top, D: fy), (S: DropSide.Bottom, D: 1 - fy) }.MinBy(t => t.D).S;
            var pr = side switch
            {
                DropSide.Left => new Windows.Foundation.Rect(x, y, w / 2, h),
                DropSide.Right => new Windows.Foundation.Rect(x + w / 2, y, w / 2, h),
                DropSide.Top => new Windows.Foundation.Rect(x, y, w, h / 2),
                _ => new Windows.Foundation.Rect(x, y + h / 2, w, h / 2),
            };
            return (id, side, pr);
        }
        return null;
    }

    private static void Place(FrameworkElement e, int col, int row, int colSpan, int rowSpan)
    {
        Grid.SetColumn(e, col); Grid.SetRow(e, row);
        Grid.SetColumnSpan(e, colSpan); Grid.SetRowSpan(e, rowSpan);
    }

    /// <summary>Judul kecil di atas panel split: warna host, nama, keluarkan dari split.</summary>
    private FrameworkElement PaneHeader(TerminalSession s, bool active)
    {
        var remove = Ui.IconBtn("\uE738", L.T("Keluarkan dari split (tab tetap terbuka)"), () => M.RemoveFromSplit(s.Id), size: 10);
        var row = Ui.Columns("Auto,*,Auto,Auto", 7,
            new Border { Width = 7, Height = 7, CornerRadius = new CornerRadius(4), Background = Theme.Brush(s.Host.Color), VerticalAlignment = VerticalAlignment.Center },
            Ui.Text(s.Title, 11.5, active ? FontWeights.SemiBold : FontWeights.Normal, active ? null : Theme.Text2).With(t => t.TextTrimming = TextTrimming.CharacterEllipsis),
            M.Broadcast ? Ui.Icon("\uE95A", 10, Theme.Brush(Theme.Orange)) : null,
            remove);
        var b = Ui.Plain(row, () => M.Activate(s), new Thickness(10, 3, 6, 3));
        b.Height = 26;
        b.HorizontalAlignment = HorizontalAlignment.Stretch;
        b.HorizontalContentAlignment = HorizontalAlignment.Stretch;
        b.VerticalAlignment = VerticalAlignment.Top;
        b.CornerRadius = new CornerRadius(3, 3, 0, 0);
        b.Background = active ? Theme.Brush(Theme.Accent, 0.1) : Theme.Ink(0.04);
        return b;
    }

    private void RenderContent()
    {
        var home = M.ActiveSessionId == null;
        _terminals.Visibility = home ? Visibility.Collapsed : Visibility.Visible;
        _handleLayer.Visibility = _terminals.Visibility;
        if (!home) SyncTerminals();
        _content.Visibility = home ? Visibility.Visible : Visibility.Collapsed;
        if (!home) { _shownHome = false; return; }
        if (_shownSection == M.Section && _shownHome && _content.Children.Count > 0) return;
        _shownSection = M.Section;
        _shownHome = true;
        FrameworkElement page = M.Section switch
        {
            Section.Dashboard => new DashboardPage(),
            Section.ServerAdmin => new AdminPage(),
            Section.Hosts => new HostsPage(),
            Section.Team => new TeamPage(),
            Section.Keychain => new KeychainPage(),
            Section.Forwarding => new ForwardingPage(),
            Section.Sftp => new SftpPage(),
            Section.Database => new DatabasePage(),
            Section.LocalServer => new StackPage(),
            Section.Docker => new DockerPage(),
            Section.Snippets => new SnippetsPage(),
            Section.KnownHosts => new KnownHostsPage(),
            Section.Logs => new LogsPage(),
            Section.Donate => new DonatePage(),
            Section.About => new AboutPage(),
            Section.Settings => new SettingsPage(),
            _ => new AccountPage(),
        };
        _content.Children.Clear();
        _content.Children.Add(page);
        var v = Microsoft.UI.Xaml.Hosting.ElementCompositionPreview.GetElementVisual(page);
        var a = v.Compositor.CreateScalarKeyFrameAnimation();
        a.InsertKeyFrame(0, 0); a.InsertKeyFrame(1, 1);
        a.Duration = TimeSpan.FromMilliseconds(220);
        v.StartAnimation("Opacity", a);
    }

    private void RenderInspector()
    {
        if (M.EditingHost is { } h)
        {
            var wasHidden = _inspector.Visibility == Visibility.Collapsed || _inspector.Child == null;
            _inspector.Child = new HostEditor(h);
            _inspector.Visibility = Visibility.Visible;
            if (wasHidden)
            {
                var v = Microsoft.UI.Xaml.Hosting.ElementCompositionPreview.GetElementVisual(_inspector);
                Microsoft.UI.Xaml.Hosting.ElementCompositionPreview.SetIsTranslationEnabled(_inspector, true);
                var a = v.Compositor.CreateVector3KeyFrameAnimation();
                a.InsertKeyFrame(0, new System.Numerics.Vector3(60, 0, 0)); a.InsertKeyFrame(1, System.Numerics.Vector3.Zero);
                a.Duration = TimeSpan.FromMilliseconds(260);
                v.StartAnimation("Translation", a);
            }
        }
        else
        {
            _inspector.Child = null;
            _inspector.Visibility = Visibility.Collapsed;
        }
    }

    private void RenderToast()
    {
        if (M.Toast is { } t)
        {
            _toast.Child = Ui.Row(8, Ui.Icon(G.Info, 13, Theme.AccentBrush), Ui.Text(t, 13, FontWeights.Medium).With(x => x.MaxWidth = 560));
            _toast.Visibility = Visibility.Visible;
            Ui.StaggerIn(_toast, 0);
        }
        else _toast.Visibility = Visibility.Collapsed;
    }
}
