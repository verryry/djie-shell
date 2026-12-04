using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DjieShell.Views;

/// <summary>Buat/ubah workspace: nama + host yang dibuka sekaligus (urutan = urutan dicentang).</summary>
internal static class WorkspaceDialog
{
    private static AppModel M => App.Model;

    public static async Task Show(Workspace w, bool isNew)
    {
        var name = Ui.Field(L.T("Nama workspace, mis. Produksi"), w.Name);
        var order = w.HostIds.ToList();
        var list = Ui.Col(2);
        var count = Ui.Secondary("", 12.5);
        ContentDialog? dialog = null;
        void Update()
        {
            count.Text = order.Count == 0 ? L.T("Pilih minimal 1 host")
                : order.Count > AppModel.MaxSplit ? L.T("{} host — {} pertama tampil dalam split, sisanya sebagai tab", order.Count, AppModel.MaxSplit)
                : L.T("{} host — dibuka sekaligus dalam split", order.Count);
            if (dialog != null) dialog.IsPrimaryButtonEnabled = order.Count > 0 && name.Text.Trim().Length > 0;
        }
        foreach (var h in M.Hosts.OrderBy(h => string.IsNullOrWhiteSpace(h.Group) ? "\uffff" : h.Group).ThenBy(h => h.Title(), StringComparer.OrdinalIgnoreCase))
        {
            var id = h.Id;
            var label = Ui.Row(8,
                new Microsoft.UI.Xaml.Shapes.Ellipse { Width = 7, Height = 7, Fill = Theme.Brush(h.Color), VerticalAlignment = VerticalAlignment.Center },
                Ui.Text(h.Title(), 13),
                Ui.Text(h.Group is { Length: > 0 } g ? g : h.DisplayAddress(M.HideAddresses), 12, fg: Theme.Text2));
            var cb = new CheckBox { Content = label, IsChecked = order.Contains(id), MinWidth = 0 };
            cb.Checked += (_, _) => { if (!order.Contains(id)) order.Add(id); Update(); };
            cb.Unchecked += (_, _) => { order.Remove(id); Update(); };
            list.Children.Add(cb);
        }
        name.TextChanged += (_, _) => Update();
        var content = Ui.Col(10, name, count,
            new ScrollViewer { Content = list, MaxHeight = 340, VerticalScrollBarVisibility = ScrollBarVisibility.Auto });
        content.Width = 420;
        dialog = Ui.Dialog(isNew ? L.T("Workspace baru") : L.T("Ubah workspace"), content, L.T("Simpan"));
        Update();
        name.Loaded += (_, _) => name.Focus(FocusState.Programmatic);
        if (await dialog.ShowAsync() != ContentDialogResult.Primary) return;
        // Susunan split tetap dipakai hanya bila daftar host tidak berubah
        var layout = order.SequenceEqual(w.HostIds) ? w.Layout : null;
        Workspaces.Save(w with { Name = name.Text.Trim(), HostIds = [.. order], Layout = layout });
        M.Raise("workspaces");
        M.Flash(L.T("Workspace “{}” disimpan", name.Text.Trim()));
    }

    public static Task New(IEnumerable<string> hostIds) => Show(new Workspace(Guid.NewGuid().ToString(), "", [.. hostIds]), true);

    public static async Task Delete(Workspace w)
    {
        if (!await Ui.Confirm(L.T("Hapus workspace “{}”?", w.Name), L.T("Host di dalamnya tidak ikut terhapus."))) return;
        Workspaces.Delete(w.Id);
        M.Raise("workspaces");
    }
}
