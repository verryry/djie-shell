using System.Collections.Generic;
using System.Threading.Tasks;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Windows.System;
using Windows.UI.Core;

namespace DjieShell.Views;

/// <summary>Popup saran di bawah kursor editor SQL. ↑/↓ pilih, Enter/Tab pakai, Esc tutup, Ctrl+Space munculkan.</summary>
internal sealed class SqlAutocomplete
{
    private readonly TextBox _box;
    private readonly DbWorkspace _ws;
    private readonly ListView _list = new()
    {
        MaxHeight = 240, MinWidth = 240, SelectionMode = ListViewSelectionMode.Single, IsItemClickEnabled = true,
        AllowFocusOnInteraction = false, // klik saran tidak memindahkan fokus dari editor
        FontFamily = Theme.MonoFont, FontSize = 12.5,
        ItemContainerStyle = new Style(typeof(ListViewItem))
        {
            Setters = { new Setter(FrameworkElement.MinHeightProperty, 26), new Setter(Control.PaddingProperty, new Thickness(10, 0, 10, 0)) }
        },
    };
    private readonly Popup _pop = new();
    private int _start, _version;
    private string? _skipText;

    public static void Attach(TextBox box, DbWorkspace ws) => _ = new SqlAutocomplete(box, ws);

    private SqlAutocomplete(TextBox box, DbWorkspace ws)
    {
        _box = box; _ws = ws;
        _pop.Child = new Border { Child = _list, Padding = new Thickness(4), CornerRadius = new CornerRadius(8), BorderThickness = new Thickness(1) };
        _list.ItemClick += (_, e) => Accept((string)e.ClickedItem);
        box.TextChanged += (_, _) => _ = Update(false);
        box.PreviewKeyDown += OnKey;
        box.LostFocus += (_, _) => Close();
        box.Unloaded += (_, _) => Close();
#if DEBUG
        // DJIE_DEMO_SQLTYPE="SELECT * FROM main." : isi editor seolah diketik (tes popup saran)
        if (System.Environment.GetEnvironmentVariable("DJIE_DEMO_SQLTYPE") is { Length: > 0 } demo)
            box.Loaded += async (_, _) => { await Task.Delay(4000); if (!box.IsLoaded) return; box.Focus(FocusState.Programmatic); box.Text = demo; box.SelectionStart = demo.Length; _ = Update(false); };
#endif
    }

    private static bool Down(VirtualKey k) => InputKeyboardSource.GetKeyStateForCurrentThread(k).HasFlag(CoreVirtualKeyStates.Down);

    private void OnKey(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Space && Down(VirtualKey.Control)) { e.Handled = true; _ = Update(true); return; }
        if (!_pop.IsOpen || _list.Items.Count == 0) return;
        switch (e.Key)
        {
            case VirtualKey.Down: Move(1); break;
            case VirtualKey.Up: Move(-1); break;
            case VirtualKey.Escape: Close(); break;
            case VirtualKey.Tab:
            case VirtualKey.Enter when !Down(VirtualKey.Control): // Ctrl+Enter tetap menjalankan query
                if (_list.SelectedItem is string pick) Accept(pick); break;
            default: return;
        }
        e.Handled = true;
    }

    private void Move(int d)
    {
        _list.SelectedIndex = (_list.SelectedIndex + d + _list.Items.Count) % _list.Items.Count;
        _list.ScrollIntoView(_list.SelectedItem);
    }

    private async Task Update(bool force)
    {
        var ver = ++_version;
        var text = _box.Text;
        if (text == _skipText) { _skipText = null; Close(); return; }
        var caret = _box.SelectionStart;
        var (quals, prefix, start) = SqlSuggest.Token(text, caret);
        if (!force && quals.Length == 0 && prefix.Length == 0) { Close(); return; }
        var found = await SqlSuggest.Candidates(_ws, quals);
        if (ver != _version) return; // sudah ada ketikan yang lebih baru
        List<string> items = SqlSuggest.Filter(found, prefix);
        if (items.Count == 0 || (items.Count == 1 && items[0].Equals(prefix, System.StringComparison.OrdinalIgnoreCase))) { Close(); return; }
        _start = start;
        _list.ItemsSource = items;
        _list.SelectedIndex = 0;
        var r = text.Length == 0 ? new Windows.Foundation.Rect(0, 0, 0, 20) : _box.GetRectFromCharacterIndex(System.Math.Max(0, caret - 1), caret > 0);
        var p = _box.TransformToVisual(null).TransformPoint(new Windows.Foundation.Point(r.X, r.Bottom + 4));
        // Popup di luar pohon visual: tanpa ini ia memakai tema Windows, bukan tema app (teks putih di latar putih).
        var border = (Border)_pop.Child;
        border.RequestedTheme = _box.ActualTheme;
        border.BorderBrush = Theme.Ink(0.12);
        border.Background = Theme.Dark ? Theme.Brush("#1A1F27") : new Microsoft.UI.Xaml.Media.SolidColorBrush(Microsoft.UI.Colors.White);
        _pop.XamlRoot = _box.XamlRoot;
        _pop.HorizontalOffset = p.X;
        _pop.VerticalOffset = p.Y;
        _pop.IsOpen = true;
    }

    private void Accept(string item)
    {
        var text = _box.Text;
        var caret = System.Math.Clamp(_box.SelectionStart, _start, text.Length);
        var ins = SqlSuggest.Quote(_ws.Conn.Engine, item);
        _skipText = text[.._start] + ins + text[caret..];
        _box.Text = _skipText;
        _box.SelectionStart = _start + ins.Length;
        Close();
    }

    private void Close()
    {
        _version++;
        _pop.IsOpen = false;
    }
}
