using System;
using System.Collections.Generic;
using System.Linq;

namespace DjieShell;

internal enum DropSide { Left, Right, Top, Bottom }

/// <summary>Tata letak split sebagai pohon: daun = sesi, simpul = bagi dua (A kiri/atas, B kanan/bawah).</summary>
internal abstract record SplitNode
{
    public sealed record Leaf(Guid Id) : SplitNode;
    /// <param name="Vertical">true = A di atas B; false = A di kiri B.</param>
    /// <param name="Ratio">Bagian A (0–1).</param>
    public sealed record Pair(bool Vertical, SplitNode A, SplitNode B, double Ratio = 0.5) : SplitNode;
}

internal static class SplitLayout
{
    /// <summary>Tata letak bawaan (sama seperti sebelumnya): 2–3 berdampingan, 4 = 2×2.</summary>
    public static SplitNode Default(IReadOnlyList<Guid> ids)
    {
        SplitNode L(int i) => new SplitNode.Leaf(ids[i]);
        return ids.Count switch
        {
            1 => L(0),
            2 => new SplitNode.Pair(false, L(0), L(1)),
            3 => new SplitNode.Pair(false, L(0), new SplitNode.Pair(false, L(1), L(2)), 1 / 3.0),
            _ => new SplitNode.Pair(true, new SplitNode.Pair(false, L(0), L(1)), new SplitNode.Pair(false, L(2), L(3))),
        };
    }

    public static IEnumerable<Guid> Leaves(SplitNode n) => n switch
    {
        SplitNode.Leaf l => [l.Id],
        SplitNode.Pair p => Leaves(p.A).Concat(Leaves(p.B)),
        _ => [],
    };

    /// <summary>Buang satu panel; saudaranya mengambil tempatnya. null bila pohon jadi kosong.</summary>
    public static SplitNode? Without(SplitNode n, Guid id)
    {
        if (n is SplitNode.Leaf l) return l.Id == id ? null : l;
        var p = (SplitNode.Pair)n;
        var a = Without(p.A, id);
        var b = Without(p.B, id);
        return a == null ? b : b == null ? a : p with { A = a, B = b };
    }

    /// <summary>Taruh <paramref name="id"/> di sisi <paramref name="side"/> panel <paramref name="target"/> (panel target dibagi dua).</summary>
    public static SplitNode Insert(SplitNode n, Guid target, Guid id, DropSide side)
    {
        if (n is SplitNode.Leaf l)
        {
            if (l.Id != target) return l;
            var add = new SplitNode.Leaf(id);
            return side switch
            {
                DropSide.Left => new SplitNode.Pair(false, add, l),
                DropSide.Right => new SplitNode.Pair(false, l, add),
                DropSide.Top => new SplitNode.Pair(true, add, l),
                _ => new SplitNode.Pair(true, l, add),
            };
        }
        var p = (SplitNode.Pair)n;
        return p with { A = Insert(p.A, target, id, side), B = Insert(p.B, target, id, side) };
    }

    /// <summary>Pohon yang dipakai: pohon kustom dipangkas ke <paramref name="ids"/>; jika ada panel baru di luar pohon, pakai bawaan.</summary>
    public static SplitNode Effective(SplitNode? tree, IReadOnlyList<Guid> ids)
    {
        var set = ids.ToHashSet();
        var t = tree;
        if (t != null) foreach (var id in Leaves(t).Where(x => !set.Contains(x)).ToList()) t = t == null ? null : Without(t, id);
        return t != null && Leaves(t).ToHashSet().SetEquals(set) ? t : Default(ids);
    }

    /// <summary>Semua garis bagi: jalur simpul ("" = akar, "a"/"b" = anak), arah, kotak simpul (0–1), dan rasionya.</summary>
    public static List<(string Path, bool Vertical, double X, double Y, double W, double H, double Ratio)> Dividers(SplitNode n)
    {
        var list = new List<(string, bool, double, double, double, double, double)>();
        void Walk(SplitNode s, string path, double x, double y, double w, double h)
        {
            if (s is not SplitNode.Pair p) return;
            list.Add((path, p.Vertical, x, y, w, h, p.Ratio));
            if (p.Vertical) { Walk(p.A, path + "a", x, y, w, h * p.Ratio); Walk(p.B, path + "b", x, y + h * p.Ratio, w, h * (1 - p.Ratio)); }
            else { Walk(p.A, path + "a", x, y, w * p.Ratio, h); Walk(p.B, path + "b", x + w * p.Ratio, y, w * (1 - p.Ratio), h); }
        }
        Walk(n, "", 0, 0, 1, 1);
        return list;
    }

    /// <summary>Ubah rasio simpul di <paramref name="path"/> (lihat <see cref="Dividers"/>).</summary>
    public static SplitNode WithRatio(SplitNode n, string path, double ratio) => n switch
    {
        SplitNode.Pair p when path.Length == 0 => p with { Ratio = ratio },
        SplitNode.Pair p when path[0] == 'a' => p with { A = WithRatio(p.A, path[1..], ratio) },
        SplitNode.Pair p => p with { B = WithRatio(p.B, path[1..], ratio) },
        _ => n,
    };

    /// <summary>Kotak tiap panel dalam satuan 0–1 (x, y, lebar, tinggi).</summary>
    public static Dictionary<Guid, (double X, double Y, double W, double H)> Rects(SplitNode n)
    {
        var into = new Dictionary<Guid, (double, double, double, double)>();
        void Walk(SplitNode s, double x, double y, double w, double h)
        {
            if (s is SplitNode.Leaf l) { into[l.Id] = (x, y, w, h); return; }
            var p = (SplitNode.Pair)s;
            if (p.Vertical) { Walk(p.A, x, y, w, h * p.Ratio); Walk(p.B, x, y + h * p.Ratio, w, h * (1 - p.Ratio)); }
            else { Walk(p.A, x, y, w * p.Ratio, h); Walk(p.B, x + w * p.Ratio, y, w * (1 - p.Ratio), h); }
        }
        Walk(n, 0, 0, 1, 1);
        return into;
    }
}
