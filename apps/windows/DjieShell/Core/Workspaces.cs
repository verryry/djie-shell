using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace DjieShell;

/// <summary>Kumpulan host yang dibuka sekaligus (connect semua + split). Layout = susunan split, host dirujuk lewat indeks di HostIds.</summary>
internal sealed record Workspace(string Id, string Name, string[] HostIds, string? Layout = null);

/// <summary>Workspace disimpan lokal di settings.json (per PC, tidak ikut sinkron vault).</summary>
internal static class Workspaces
{
    private const string Key = "workspaces";

    public static List<Workspace> All()
    {
        try { return JsonSerializer.Deserialize<List<Workspace>>(Settings.Str(Key) ?? "[]") ?? []; }
        catch { return []; }
    }

    public static void Save(Workspace w)
    {
        var list = All();
        var i = list.FindIndex(x => x.Id == w.Id);
        if (i >= 0) list[i] = w; else list.Add(w);
        Settings.Set(Key, JsonSerializer.Serialize(list));
    }

    public static void Delete(string id) => Settings.Set(Key, JsonSerializer.Serialize(All().Where(x => x.Id != id).ToList()));

    // Susunan split sebagai teks: daun = indeks host, simpul = "V0.5(A,B)" (atas/bawah) atau "H0.5(A,B)" (kiri/kanan)

    public static string Encode(SplitNode n, Func<Guid, int> index) => n switch
    {
        SplitNode.Leaf l => index(l.Id).ToString(CultureInfo.InvariantCulture),
        SplitNode.Pair p => $"{(p.Vertical ? 'V' : 'H')}{p.Ratio.ToString("0.####", CultureInfo.InvariantCulture)}({Encode(p.A, index)},{Encode(p.B, index)})",
        _ => "",
    };

    /// <summary>null bila teks rusak atau indeks tidak dikenal.</summary>
    public static SplitNode? Decode(string? text, Func<int, Guid?> session)
    {
        if (string.IsNullOrEmpty(text)) return null;
        var pos = 0;
        SplitNode? Node()
        {
            if (pos >= text.Length) return null;
            if (text[pos] is 'V' or 'H')
            {
                var vertical = text[pos++] == 'V';
                var open = text.IndexOf('(', pos);
                if (open < 0 || !double.TryParse(text[pos..open], NumberStyles.Float, CultureInfo.InvariantCulture, out var ratio)) return null;
                pos = open + 1;
                var a = Node();
                if (a == null || pos >= text.Length || text[pos++] != ',') return null;
                var b = Node();
                if (b == null || pos >= text.Length || text[pos++] != ')') return null;
                return new SplitNode.Pair(vertical, a, b, Math.Clamp(ratio, 0.12, 0.88));
            }
            var start = pos;
            while (pos < text.Length && char.IsDigit(text[pos])) pos++;
            return int.TryParse(text[start..pos], out var i) && session(i) is { } id ? new SplitNode.Leaf(id) : null;
        }
        var node = Node();
        return pos == text.Length ? node : null;
    }
}
