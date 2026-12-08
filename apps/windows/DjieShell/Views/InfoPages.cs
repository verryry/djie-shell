using System;
using System.Globalization;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using uniffi.djie_core;
using Point = Windows.Foundation.Point;

namespace DjieShell.Views;

/// <summary>Server yang sudah dipercaya (%USERPROFILE%\.ssh\known_hosts).</summary>
internal sealed class KnownHostsPage : PageBase
{
    private readonly StackPanel _list = Ui.Col(8);
    private string _query = "";

    public KnownHostsPage() : base("data")
    {
        var header = Ui.Header("Known Hosts", L.T("Fingerprint server yang sudah dipercaya — %USERPROFILE%\\.ssh\\known_hosts"),
            Ui.Search(L.T("Cari host…"), "", q => { _query = q; Render(); }, 180),
            Ui.IconBtn(G.Refresh, L.T("Muat ulang"), Render).With(b => b.Background = Theme.Ink(0.07)));
        Children.Add(Ui.Scroll(Ui.Col(22, header, _list)));
        Render();
    }

    protected override void Render()
    {
        _list.Children.Clear();
        var entries = KnownHostsFile.Read();
        if (entries.Count == 0)
        {
            _list.Children.Add(Ui.EmptyState(G.Fingerprint, L.T("Belum ada known host"), L.T("Fingerprint server otomatis tercatat di sini saat pertama kali kamu connect.")));
            return;
        }
        var q = _query.ToLowerInvariant();
        var shown = entries.Where(e => q.Length == 0 || e.Hosts.ToLowerInvariant().Contains(q) || e.KeyType.ToLowerInvariant().Contains(q)).ToList();
        for (int i = 0; i < shown.Count; i++)
        {
            var e = shown[i];
            var icon = new Border { Width = 34, Height = 34, CornerRadius = new CornerRadius(9), Background = Theme.Ink(0.06), Child = new FontIcon { Glyph = G.Fingerprint, FontSize = 17, Foreground = Theme.BrandGradient } };
            var info = Ui.Col(3, Ui.Row(8, Ui.Text(e.Display(M.HideAddresses), 13, FontWeights.SemiBold), Ui.Badge(e.ShortType, Theme.Accent2)),
                Ui.Text(e.Fingerprint, 11, fg: Theme.Text2, mono: true).With(t => { t.IsTextSelectionEnabled = true; t.TextTrimming = TextTrimming.CharacterEllipsis; }));
            var del = Ui.IconBtn(G.Delete, L.T("Hapus dari known hosts"), async () =>
            {
                if (!await Ui.Confirm(L.T("Hapus fingerprint ini?"), L.T("Saat connect berikutnya, fingerprint server akan dicatat ulang. Hapus hanya jika kamu yakin server memang berganti kunci."))) return;
                try { KnownHostsFile.Remove(e.Line); M.Flash(L.T("Fingerprint dihapus")); } catch (Exception ex) { M.Flash(L.Msg(ex.Message)); }
                Render();
            }, Theme.Brush("#E5484D"));
            var card = Ui.HoverCard(Ui.Columns("Auto,*,Auto", 12, icon, info, del), 12);
            _list.Children.Add(card);
            Ui.StaggerIn(card, i);
        }
    }
}

/// <summary>Riwayat sesi SSH: kapan, ke mana, berapa lama, dan hasilnya.</summary>
internal sealed class LogsPage : PageBase
{
    private readonly StackPanel _list = Ui.Col(18);
    private static readonly CultureInfo Id = new(L10n.English ? "en-US" : "id-ID");

    public LogsPage() : base("data", "logs", "sessions")
    {
        var clear = Ui.Secondary(L.T("Bersihkan"), G.Delete, async () =>
        {
            if (await Ui.Confirm(L.T("Hapus semua riwayat sesi?"), L.T("Riwayat di semua perangkat yang tersinkron ikut terhapus."), L.T("Hapus semua"))) M.ClearLogs();
        });
        var header = Ui.Header(L.T("Logs"), L.T("Riwayat sesi SSH di semua perangkat yang tersinkron"), clear);
        Children.Add(Ui.Scroll(Ui.Col(22, header, _list)));
        Render();
    }

    protected override void Render()
    {
        _list.Children.Clear();
        if (M.Logs.Length == 0)
        {
            _list.Children.Add(Ui.EmptyState(G.Clock, L.T("Belum ada riwayat"), L.T("Setiap sesi SSH yang kamu buka akan tercatat di sini.")));
            return;
        }
        int n = 0;
        foreach (var day in M.Logs.GroupBy(l => Ui.FromMs(l.StartedAt).LocalDateTime.Date).OrderByDescending(g => g.Key))
        {
            var title = day.Key == DateTime.Today ? L.T("Hari ini") : day.Key == DateTime.Today.AddDays(-1) ? L.T("Kemarin") : day.Key.ToString("dddd, d MMMM yyyy", Id);
            var col = Ui.Col(6, Ui.Caps(title));
            foreach (var l in day)
            {
                var row = Row(l);
                col.Children.Add(row);
                Ui.StaggerIn(row, n++);
            }
            _list.Children.Add(col);
        }
    }

    private FrameworkElement Row(SessionLog l)
    {
        var host = M.HostById(l.HostId);
        (string text, string color) status;
        if (l.EndedAt == null)
        {
            var live = M.Sessions.Any(s => s.Host.Id == l.HostId && s.State != TerminalSession.Status.Connecting);
            status = live ? (L.T("Berjalan"), Theme.Green) : (L.T("Terputus"), "#94A3B8");
        }
        else status = l.ExitCode switch
        {
            0 => (L.T("Selesai"), Theme.Accent),
            255 => (L.T("Gagal connect"), Theme.Orange),
            int c => (L.T("Keluar ({})", c), "#EAB308"),
            null => (L.T("Ditutup"), "#94A3B8"),
        };
        var start = Ui.FromMs(l.StartedAt);
        var end = l.EndedAt is { } e ? Ui.FromMs(e) : DateTimeOffset.Now;
        var secs = Math.Max(0, (end - start).TotalSeconds);
        var dur = secs >= 3600 ? L.T("{}j {}m", (int)(secs / 3600), (int)(secs % 3600 / 60)) : L.T("{}m {}d", (int)(secs / 60), (int)(secs % 60));
        var addr = l.Address;
        if (M.HideAddresses && addr.IndexOf('@') is var at and >= 0) addr = addr[..(at + 1)] + "••••••••";
        var dot = new Border { Width = 10, Height = 10, CornerRadius = new CornerRadius(5), Background = Theme.Brush(host?.Color ?? "#94A3B8") };
        var info = Ui.Col(2, Ui.Text(l.HostLabel, 13, FontWeights.SemiBold), Ui.Text(addr, 11, fg: Theme.Text2, mono: true));
        var time = Ui.Text(start.LocalDateTime.ToString(L10n.English ? "HH:mm" : "HH.mm", Id), 12, fg: Theme.Text2);
        var duration = Ui.Text(dur, 12, fg: Theme.Text2, mono: true).With(t => { t.Width = 70; t.TextAlignment = TextAlignment.Right; });
        var badge = new Border { Width = 110, Child = Ui.Badge(status.text, status.color).With(b => b.HorizontalAlignment = HorizontalAlignment.Right) };
        UIElement? again = host == null ? null : Ui.IconBtn(G.Bolt, L.T("Connect lagi"), () => M.Connect([host.Id]), Theme.AccentBrush);
        return Ui.HoverCard(Ui.Columns("Auto,*,Auto,Auto,Auto,Auto", 12, dot, info, time, duration, badge, again ?? new Border { Width = 30 }), 12);
    }
}

/// <summary>Profil akun, status sync, Windows Hello, kunci & keluar.</summary>
internal sealed class AccountPage : PageBase
{
    private readonly StackPanel _body = Ui.Col(18);

    public AccountPage() : base("data", "sync")
    {
        Children.Add(Ui.Scroll(_body));
        Render();
    }

    protected override void Render()
    {
        _body.Children.Clear();
        _body.MaxWidth = 720;
        _body.HorizontalAlignment = HorizontalAlignment.Left;

        // Profil
        var avatar = Ui.Avatar(M.ProfileName, M.AccountEmail, 64);
        var name = Ui.Col(3, Ui.Text(M.ProfileName ?? M.AccountEmail ?? L.T("Tanpa akun"), 22, FontWeights.Bold),
            Ui.Secondary(M.AccountEmail ?? L.T("Data hanya tersimpan di PC ini. Hubungkan Google untuk sync antar perangkat."), 13, true));
        _body.Children.Add(Ui.Card(Ui.Columns("Auto,*", 16, avatar, name), 20, 16));

        // Statistik
        var stats = new Grid { ColumnSpacing = 10 };
        (string label, int value, string glyph, string tint)[] items =
        [
            (L10n.English ? "Hosts" : "Host", M.Hosts.Length, G.Server, "#3B82F6"), (L10n.English ? "SSH keys" : "SSH key", M.Keys.Length, G.Key, "#F59E0B"),
            (L10n.English ? "Snippets" : "Snippet", M.Snippets.Length, G.Code, "#8B5CF6"), (L10n.English ? "Databases" : "Database", M.Databases.Length, G.Database, "#F97316"),
        ];
        for (int i = 0; i < items.Length; i++)
        {
            stats.ColumnDefinitions.Add(new ColumnDefinition());
            var it = items[i];
            var c = Ui.Card(Ui.Col(6, Ui.TintIcon(it.glyph, it.tint, 26, 12), Ui.Text(it.value.ToString(), 20, FontWeights.Bold), Ui.Secondary(it.label, 12)), 14, 12);
            Grid.SetColumn(c, i);
            stats.Children.Add(c);
        }
        _body.Children.Add(stats);

        // Sync
        var syncCol = Ui.Col(10, Ui.Text("Sync Google Drive", 15, FontWeights.SemiBold));
        if (M.AccountEmail == null)
        {
            syncCol.Children.Add(Ui.Secondary(L.T("Vault terenkripsi disimpan di folder tersembunyi Google Drive milikmu (appDataFolder). Google tidak bisa membacanya."), 12.5, true));
            syncCol.Children.Add(Ui.Primary(L.T("Hubungkan Google Drive"), G.Cloud, () => _ = Connect()).With(b => b.HorizontalAlignment = HorizontalAlignment.Left));
        }
        else
        {
            var st = Ui.Row(8, Ui.Icon(M.Sync is SyncKind.Failed or SyncKind.NeedsLogin ? G.Warning : G.Cloud, 14,
                M.Sync is SyncKind.Failed or SyncKind.NeedsLogin ? Theme.Brush(Theme.Orange) : Theme.AccentBrush), Ui.Text(M.SyncStatusText, 13));
            syncCol.Children.Add(st);
            if (M.SyncError is { } err) syncCol.Children.Add(Ui.Text(err, 12, fg: Theme.Brush(Theme.Orange), wrap: true));
            var row = Ui.Row(8);
            if (M.Sync == SyncKind.NeedsLogin) row.Children.Add(Ui.Primary(L.T("Masuk ulang Google"), G.Globe, () => _ = Connect()));
            else row.Children.Add(Ui.Secondary(L.T("Sinkronkan sekarang"), G.Sync, M.SyncNow));
            row.Children.Add(Ui.Secondary(L.T("Putuskan akun Google"), null, M.DisconnectGoogle, Theme.Brush("#E5484D")));
            syncCol.Children.Add(row);
        }
        _body.Children.Add(Ui.Card(syncCol, 18, 14));

        // Keamanan, tema, bahasa & terminal pindah ke halaman Pengaturan
        var setCol = Ui.Col(10, Ui.Text(L.T("Keamanan"), 15, FontWeights.SemiBold),
            Ui.Secondary(L.T("Windows Hello, kunci otomatis, tema, bahasa, dan terminal kini ada di Pengaturan."), 12.5, true),
            Ui.Secondary(L.T("Buka Pengaturan  (Ctrl+,)"), G.Settings, () => M.Navigate(Section.Settings)).With(b => b.HorizontalAlignment = HorizontalAlignment.Left));
        _body.Children.Add(Ui.Card(setCol, 18, 14));

        // Keluar
        var outCol = Ui.Col(10, Ui.Text(L.T("Keluar"), 15, FontWeights.SemiBold),
            Ui.Secondary(L.T("Keluar memutus login Google dan mengunci vault. Pilih hapus jika PC ini bukan milikmu."), 12.5, true),
            Ui.Row(8,
                Ui.Secondary(L.T("Keluar"), G.SignOut, async () => { if (await Ui.Confirm(L.T("Keluar dari akun?"), L.T("Vault dikunci dan login Google diputus. Data tetap terenkripsi di PC ini."), L.T("Keluar"), false)) M.SignOut(false); }),
                Ui.Secondary(L.T("Keluar & hapus data dari PC ini"), G.Delete, async () =>
                {
                    if (await Ui.Confirm(L.T("Hapus semua data dari PC ini?"), L.T("Vault lokal dan kunci Windows Hello dihapus. Salinan di Google Drive tidak dihapus, jadi bisa dipulihkan dengan login lagi."), L.T("Hapus & keluar")))
                        M.SignOut(true);
                }, Theme.Brush("#E5484D"))));
        _body.Children.Add(Ui.Card(outCol, 18, 14));
        Ui.StaggerIn(_body, 0);
    }

    private async Task Connect()
    {
        try { await M.SignInGoogle(); }
        catch (AuthCancelledException) { }
        catch (Exception e) { M.Flash(Errors.Text(e)); }
    }
}

/// <summary>Tentang Djie Shell: hero, keluarga produk Djie, riwayat versi, tautan & donasi.</summary>
internal sealed class AboutPage : PageBase
{
    /// <summary>Produk Djie (logo di Assets/products). <c>Current</c> = app ini.</summary>
    private sealed record Product(string Name, string Description, string[] Platforms, string Url, string Logo, bool Current = false);

    private static Product[] Products =>
    [
        new("Djie Shell", L.T("SSH client untuk Mac, Windows & Linux"), ["Mac", "Windows", "Linux"], Config.Website, "djie-shell.png", true),
        new("Djie Clean", L.T("Pembersih & perawatan Mac, gratis"), ["macOS"], "https://masadjie.github.io/djie-clean/", "djie-clean.png"),
        new("Djie Cast", L.T("Mirror & kontrol HP Android/iOS dari komputer"), ["Mac", "Windows"], "https://masadjie.github.io/djie-cast/", "djie-cast.png"),
        new("Djie CMS Pro", L.T("CMS modern untuk portal berita & website (self-hosted)"), ["Web"], "https://github.com/masadjie/djie-cms-pro", "djie-cms-pro.png"),
    ];

    public AboutPage() : base("update")
    {
        Render();
    }

    protected override void Render()
    {
        Children.Clear();
        var hero = Hero();
        var family = Family();

        var info = Ui.Col(0,
            InfoRow(L.T("Dibuat oleh"), "Adjie Kurniawan"), InfoRow(L.T("Antarmuka"), L.T("WinUI 3 (native Windows)")),
            InfoRow(L.T("Inti"), L.T("djie-core · Rust (vault, sync, keychain)")), InfoRow(L.T("Enkripsi"), "Argon2id + XChaCha20-Poly1305"),
            InfoRow("Terminal", "xterm.js · ConPTY · OpenSSH"), InfoRow("Sync", "Google Drive (appDataFolder), zero-knowledge", true));
        var infoCard = Ui.Card(info, 4);

        var changes = ChangelogPanel.Build().With(c => ((FrameworkElement)c).MaxWidth = double.PositiveInfinity);

        var links = Ui.Row(10,
            Ui.Secondary("Website", G.Globe, () => Ui.Open(Config.Website)),
            Ui.Secondary("GitHub", G.Code, () => Ui.Open(Config.GitHub)),
            Ui.Secondary(L.T("Catatan rilis"), G.Sparkle, () => Ui.Open(Config.Releases)),
            Ui.Secondary(L.T("Laporkan bug"), G.Bug, () => Ui.Open(Config.Issues)));
        links.HorizontalAlignment = HorizontalAlignment.Center;

        // Donasi
        var donate = Ui.Card(Ui.Columns("Auto,*,Auto", 14,
            Ui.TintIcon(G.Heart, "#F0616D", 40, 17, 11),
            Ui.Col(3, Ui.Text(L.T("Suka Djie Shell?"), 14, FontWeights.SemiBold),
                Ui.Secondary(L.T("Semua produk Djie dibuat sendiri dan dibagikan gratis. Traktir kopi lewat Saweria supaya fitur berikutnya lahir lebih cepat."), 12.5, true)),
            Ui.Primary(L.T("Dukung"), G.Heart, () => M.Navigate(Section.Donate))), 16, 14);

        var legal = Ui.Row(14,
            Ui.Plain(Ui.Text(L.T("Kebijakan Privasi"), 12, fg: Theme.AccentBrush), () => Ui.Open(Config.Privacy)),
            Ui.Plain(Ui.Text(L.T("Syarat Layanan"), 12, fg: Theme.AccentBrush), () => Ui.Open(Config.Terms)));
        legal.HorizontalAlignment = HorizontalAlignment.Center;
        var copy = Ui.Text(L.T("© 2026 Adjie Kurniawan · Lisensi MIT"), 11, fg: Theme.Text3).With(t => t.HorizontalAlignment = HorizontalAlignment.Center);

        var col = Ui.Col(22, hero, family, infoCard, changes, links, donate, legal, copy);
        col.MaxWidth = 820;
        col.HorizontalAlignment = HorizontalAlignment.Stretch;
        col.Padding = new Thickness(0, 4, 0, 24);
        for (int i = 0; i < col.Children.Count; i++) Ui.StaggerIn(col.Children[i], i);
        Children.Add(Ui.Scroll(col));
    }

    /// <summary>Hero: logo besar dengan cahaya aksen, nama, versi, tagline, dan tombol utama.
    /// Warna diambil dari Theme sehingga ikut gaya Tenang/Elegan/Aurora dan mode terang/gelap.</summary>
    private FrameworkElement Hero()
    {
        var dark = Theme.Dark;
        var hero = new Grid { CornerRadius = new CornerRadius(22), Background = Theme.Card, BorderBrush = Theme.CardStroke, BorderThickness = new Thickness(1) };

        // Lapisan 1: rona aksen lembut dari atas (Aurora: gradien tiga warna)
        var wash = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(Theme.Calm ? 0 : 1, 1) };
        if (Theme.Calm)
        {
            wash.GradientStops.Add(new GradientStop { Color = Theme.Hex(Theme.Accent, (byte)(dark ? 34 : 26)), Offset = 0 });
            wash.GradientStops.Add(new GradientStop { Color = Theme.Hex(Theme.Accent, 0), Offset = 0.75 });
        }
        else
        {
            wash.GradientStops.Add(new GradientStop { Color = Theme.Hex(Theme.Accent, (byte)(dark ? 46 : 34)), Offset = 0 });
            wash.GradientStops.Add(new GradientStop { Color = Theme.Hex(Theme.Accent2, (byte)(dark ? 30 : 22)), Offset = 0.5 });
            wash.GradientStops.Add(new GradientStop { Color = Theme.Hex(Theme.Accent3, (byte)(dark ? 34 : 24)), Offset = 1 });
        }
        hero.Children.Add(new Border { Background = wash, CornerRadius = new CornerRadius(22) });

        // Lapisan 2: logo dengan cahaya aksen di belakangnya
        var glow = new Microsoft.UI.Xaml.Shapes.Ellipse
        {
            Width = 230, Height = 230, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center,
            Fill = new RadialGradientBrush
            {
                Center = new Point(0.5, 0.5), GradientOrigin = new Point(0.5, 0.5), RadiusX = 0.5, RadiusY = 0.5,
                GradientStops =
                {
                    new GradientStop { Color = Theme.Hex(Theme.Accent, (byte)(dark ? 120 : 90)), Offset = 0 },
                    new GradientStop { Color = Theme.Hex(Theme.Calm ? Theme.Accent : Theme.Accent3, (byte)(dark ? 40 : 28)), Offset = 0.55 },
                    new GradientStop { Color = Theme.Hex(Theme.Accent, 0), Offset = 1 },
                }
            }
        };
        var logo = new Image
        {
            Source = new BitmapImage(new Uri("ms-appx:///Assets/logo.png")), Width = 120, Height = 120,
            HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center
        };
        var logoHost = new Grid { Width = 230, Height = 190, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 0, 0, -18) };
        logoHost.Children.Add(glow);
        logoHost.Children.Add(logo);
        Ui.Float(logo);

        var title = Ui.Title("Djie Shell", 44).With(t => t.HorizontalAlignment = HorizontalAlignment.Center);
        var version = new Border
        {
            Background = Theme.Brush(Theme.Accent, dark ? 0.16 : 0.12), BorderBrush = Theme.Brush(Theme.Accent, 0.4), BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(12), Padding = new Thickness(10, 3, 10, 4), VerticalAlignment = VerticalAlignment.Center,
            Child = Ui.Text("v" + Config.Version, 12, FontWeights.SemiBold, Theme.AccentBrush, mono: true)
        };
        var badges = Ui.Row(8, version, Ui.Pill($"core {DjieCoreMethods.CoreVersion()}"), Ui.Pill("MIT"), Ui.Pill("Open source"));
        badges.HorizontalAlignment = HorizontalAlignment.Center;
        var tagline = Ui.Text(L.T("SSH client untuk Mac, Windows & Linux — gratis & open source"), 15, fg: Theme.Text2, wrap: true)
            .With(t => { t.TextAlignment = TextAlignment.Center; t.HorizontalAlignment = HorizontalAlignment.Center; t.MaxWidth = 520; });

        UIElement updateBtn = M.Update is { } u
            ? Ui.Primary(L.T("Update ke {}", u.Version), G.Download, () => _ = M.InstallUpdate(), large: true)
            : Ui.Primary(L.T("Periksa pembaruan"), G.Sync, () => _ = M.CheckForUpdates(true), large: true);
        Button Ghost(string text, string glyph, string url) => Ui.Secondary(text, glyph, () => Ui.Open(url))
            .With(b => { b.Padding = new Thickness(16, 10, 16, 10); b.CornerRadius = new CornerRadius(10); });
        var buttons = Ui.Row(10, updateBtn, Ghost("GitHub", G.Code, Config.GitHub), Ghost("Website", G.Globe, Config.Website));
        buttons.HorizontalAlignment = HorizontalAlignment.Center;

        var status = M.Update is { } nu
            ? Ui.Row(6, Ui.Icon(G.Sparkle, 12, Theme.AccentBrush), Ui.Text(L.T("Versi {} tersedia", nu.Version), 12, FontWeights.SemiBold, Theme.AccentBrush))
            : Ui.Row(6, Ui.Icon(G.Check, 12, Theme.Text3), Ui.Text(L.T("Kamu memakai versi terbaru yang diketahui"), 12, fg: Theme.Text3));
        status.HorizontalAlignment = HorizontalAlignment.Center;

        var content = Ui.Col(12, logoHost, title, badges, tagline, buttons, status);
        content.Padding = new Thickness(28, 18, 28, 30);
        content.HorizontalAlignment = HorizontalAlignment.Center;
        hero.Children.Add(content);
        return hero;
    }

    /// <summary>"Keluarga Djie": kartu produk dalam grid yang menyesuaikan lebar (2 kolom saat lebar, 1 saat sempit).</summary>
    private FrameworkElement Family()
    {
        var head = Ui.Col(3,
            Ui.Text(L.T("Keluarga Djie"), 18, FontWeights.Bold).With(t => t.FontFamily = Theme.TitleFont),
            Ui.Secondary(L.T("Produk Djie lainnya — semuanya gratis, dibuat oleh Adjie Kurniawan."), 13, true));
        var cards = Products.Select(ProductCard).ToList();
        var grid = new Grid { ColumnSpacing = 12, RowSpacing = 12 };
        var columns = 0;
        void Layout(int n)
        {
            if (n == columns) return;
            columns = n;
            grid.Children.Clear();
            grid.ColumnDefinitions.Clear();
            grid.RowDefinitions.Clear();
            for (var c = 0; c < n; c++) grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            for (var r = 0; r < (cards.Count + n - 1) / n; r++) grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            for (var i = 0; i < cards.Count; i++)
            {
                Grid.SetColumn(cards[i], i % n);
                Grid.SetRow(cards[i], i / n);
                grid.Children.Add(cards[i]);
            }
        }
        Layout(2);
        grid.SizeChanged += (_, e) => Layout(e.NewSize.Width >= 600 ? 2 : 1);
        return Ui.Col(12, head, grid);
    }

    private static FrameworkElement ProductCard(Product p)
    {
        var logo = new Border
        {
            Width = 56, Height = 56, CornerRadius = new CornerRadius(14), VerticalAlignment = VerticalAlignment.Top,
            Background = new ImageBrush { ImageSource = new BitmapImage(new Uri("ms-appx:///Assets/products/" + p.Logo)), Stretch = Stretch.UniformToFill },
            BorderBrush = Theme.Ink(0.08), BorderThickness = new Thickness(1)
        };
        var name = Ui.Row(8, Ui.Text(p.Name, 15, FontWeights.SemiBold), p.Current ? Ui.Badge(L.T("Sedang dipakai")) : null);
        var desc = Ui.Secondary(p.Description, 12.5, true).With(t => t.MaxLines = 2);
        var chips = Ui.Row(6);
        foreach (var pl in p.Platforms) chips.Children.Add(Ui.Pill(pl));
        var open = Ui.Secondary(L.T("Buka"), G.Link, () => Ui.Open(p.Url));
        ToolTipService.SetToolTip(open, p.Url);
        var footer = Ui.Columns("*,Auto", 8, chips, open);
        var body = Ui.Col(6, name, desc, footer.With(f => f.Margin = new Thickness(0, 4, 0, 0)));
        var card = Ui.HoverCard(Ui.Columns("Auto,*", 14, logo, body), 16, 14);
        card.HorizontalAlignment = HorizontalAlignment.Stretch;
        card.VerticalAlignment = VerticalAlignment.Stretch;
        if (p.Current)
        {
            card.BorderBrush = Theme.Brush(Theme.Accent, 0.45);
            card.PointerExited += (_, _) => card.BorderBrush = Theme.Brush(Theme.Accent, 0.45);
        }
        Ui.HoverLift(card);
        return card;
    }

    private static UIElement InfoRow(string label, string value, bool last = false) => new Border
    {
        Padding = new Thickness(14, 11, 14, 11), BorderBrush = Theme.Ink(0.06), BorderThickness = new Thickness(0, 0, 0, last ? 0 : 1),
        Child = Ui.Columns("140,*", 10, Ui.Text(label, 13, fg: Theme.Text2), Ui.Text(value, 13, FontWeights.Medium))
    };
}

/// <summary>Donasi lewat Saweria (QRIS, GoPay, OVO, DANA, LinkAja).</summary>
internal sealed class DonatePage : PageBase
{
    public DonatePage() : base()
    {
        Render();
    }

    protected override void Render()
    {
        Children.Clear();
        var qrImage = new Image { Source = new BitmapImage(new Uri("ms-appx:///Assets/saweria-qr.png")), Stretch = Stretch.Uniform };
        var qr = new Border
        {
            Background = Theme.Brush("#FFFFFF"), CornerRadius = new CornerRadius(18), Padding = new Thickness(22), Width = 294,
            Child = Ui.Plain(qrImage, () => Ui.Open(Config.Saweria), new Thickness(0))
        };
        ToolTipService.SetToolTip(qr, L.T("Buka halaman Saweria"));
        Ui.Float(qr);
        var qrCol = Ui.Col(10, qr, Ui.Columns("*,Auto", 8, Ui.Text("Saweria", 10, fg: Theme.Text2, mono: true), Ui.Text("saweria.co/adjiedotapk", 10, fg: Theme.Text2, mono: true)).With(g => g.Width = 294));

        var heading = new TextBlock { Text = L.T("Traktir kopi\npembuatnya."), FontSize = 40, FontWeight = FontWeights.ExtraBold, LineHeight = 44, Foreground = Theme.Text };
        var para = new TextBlock { TextWrapping = TextWrapping.WrapWholeWords, Foreground = Theme.Text2, FontSize = 13.5 };
        para.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = L.T("Djie Shell dibuat oleh ") });
        para.Inlines.Add(new Microsoft.UI.Xaml.Documents.Bold { Inlines = { new Microsoft.UI.Xaml.Documents.Run { Text = "Adjie Kurniawan" } } });
        para.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = L.T(" dan dibagikan gratis. Donasi membantu fitur berikutnya lahir lebih cepat.") });
        UIElement Step(int n, string t) => Ui.Columns("Auto,*", 10, Ui.Text($"{n}.", 12, fg: Theme.AccentBrush, mono: true), Ui.Secondary(t, 13, true));
        var steps = Ui.Col(10,
            Step(1, L.T("Buka halaman Saweria Djie Shell, atau scan QR code dari HP.")),
            Step(2, L.T("Isi nominal seikhlasnya dan pesan (boleh pakai nama samaran).")),
            Step(3, L.T("Bayar lewat QRIS, GoPay, OVO, DANA, atau LinkAja — selesai, tanpa perlu kirim bukti transfer.")));
        Button copyBtn = null!;
        copyBtn = Ui.Secondary(L.T("Salin link"), G.Link, () =>
        {
            Ui.CopyText(Config.Saweria);
            copyBtn.Content = Ui.Row(7, Ui.Icon(G.Check, 13), Ui.Text(L.T("Tersalin!"), 13, FontWeights.SemiBold));
            _ = Task.Delay(1600).ContinueWith(_ => DispatcherQueue.TryEnqueue(() => copyBtn.Content = Ui.Row(7, Ui.Icon(G.Link, 13), Ui.Text(L.T("Salin link"), 13, FontWeights.SemiBold))));
        });
        var actions = Ui.Row(8, Ui.Primary(L.T("Dukung lewat Saweria"), G.Heart, () => Ui.Open(Config.Saweria), large: true), copyBtn);
        var right = Ui.Col(16,
            Ui.Text(L.T("DONASI"), 11, FontWeights.SemiBold, Theme.AccentBrush, mono: true).With(t => t.CharacterSpacing = 200),
            heading, para, steps, actions);
        right.MaxWidth = 440;
        var row = Ui.Row(44, qrCol, right);
        row.HorizontalAlignment = HorizontalAlignment.Center;
        row.VerticalAlignment = VerticalAlignment.Center;
        row.Padding = new Thickness(40);
        Ui.StaggerIn(qrCol, 0);
        Ui.StaggerIn(right, 2);
        Children.Add(new ScrollViewer { Content = row, VerticalScrollBarVisibility = ScrollBarVisibility.Auto });
    }
}
