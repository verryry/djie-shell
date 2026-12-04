using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using uniffi.djie_core;

namespace DjieShell;

/// <summary>Saran autocomplete editor SQL: keyword, database, schema, tabel & kolom sesuai teks sebelum kursor.
/// Contoh: "FROM toko.dbo." → tabel di schema dbo database toko; "FROM dbo.orders o WHERE dbo.orders." → kolom.</summary>
internal static class SqlSuggest
{
    public static readonly string[] Keywords =
    [
        "SELECT", "FROM", "WHERE", "AND", "OR", "NOT", "NULL", "IS", "IN", "LIKE", "BETWEEN", "EXISTS", "AS", "DISTINCT",
        "JOIN", "INNER JOIN", "LEFT JOIN", "RIGHT JOIN", "FULL JOIN", "CROSS JOIN", "ON", "USING",
        "GROUP BY", "ORDER BY", "HAVING", "LIMIT", "OFFSET", "TOP", "ASC", "DESC", "UNION", "UNION ALL",
        "INSERT INTO", "VALUES", "UPDATE", "SET", "DELETE FROM", "CREATE TABLE", "ALTER TABLE", "DROP TABLE", "TRUNCATE TABLE",
        "CASE", "WHEN", "THEN", "ELSE", "END", "COUNT", "SUM", "AVG", "MIN", "MAX", "COALESCE", "CAST", "WITH",
    ];

    private static bool IsTokenChar(char c) => char.IsLetterOrDigit(c) || c is '_' or '$' or '.' or '[' or ']' or '"' or '`';
    private static string Unquote(string p) => p.Trim('[', ']', '"', '`');

    /// <summary>Kata yang sedang diketik di posisi kursor: bagian sebelum titik terakhir (qualifier) dan awalan.
    /// Start = posisi awal awalan di teks (yang diganti saat saran dipilih).</summary>
    public static (string[] Quals, string Prefix, int Start) Token(string text, int caret)
    {
        caret = Math.Clamp(caret, 0, text.Length);
        int s = caret;
        while (s > 0 && IsTokenChar(text[s - 1])) s--;
        var parts = text[s..caret].Split('.');
        return (parts[..^1].Select(Unquote).ToArray(), Unquote(parts[^1]), caret - parts[^1].Length);
    }

    /// <summary>Saran yang cocok dengan awalan: yang diawali awalan dulu, lalu yang mengandungnya.</summary>
    public static List<string> Filter(IEnumerable<string> items, string prefix, int max = 60)
    {
        var all = items.Where(x => x.Length > 0).Distinct(StringComparer.OrdinalIgnoreCase).ToList();
        if (prefix.Length == 0) return all.Take(max).ToList();
        return all.Where(x => x.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
            .Concat(all.Where(x => !x.StartsWith(prefix, StringComparison.OrdinalIgnoreCase) && x.Contains(prefix, StringComparison.OrdinalIgnoreCase)))
            .Take(max).ToList();
    }

    /// <summary>Nama non-biasa (spasi, angka di depan, dll.) diberi kutip sesuai engine.</summary>
    public static string Quote(DbEngine e, string name)
    {
        if (Regex.IsMatch(name, "^[A-Za-z_][A-Za-z0-9_$]*$") || Keywords.Contains(name)) return name;
        return e switch
        {
            DbEngine.Sqlserver => "[" + name.Replace("]", "]]") + "]",
            DbEngine.Mysql or DbEngine.Mariadb or DbEngine.Clickhouse => "`" + name.Replace("`", "``") + "`",
            _ => "\"" + name.Replace("\"", "\"\"") + "\"",
        };
    }

    public static async Task<List<string>> Candidates(DbWorkspace ws, string[] q)
    {
        static bool Eq(string a, string b) => a.Equals(b, StringComparison.OrdinalIgnoreCase);
        string? Db(string name) => ws.Databases.FirstOrDefault(d => Eq(d, name));
        var current = ws.SelectedDb ?? ws.ActiveDatabase;
        var here = current == null ? [] : await ws.SuggestTables(current);
        var list = new List<string>();
        switch (q.Length)
        {
            case 0:
                list.AddRange(Keywords);
                list.AddRange(here.Select(t => t.Name));
                list.AddRange(ws.Databases);
                break;
            case 1:
                if (Db(q[0]) is { } db)
                {
                    // SQL Server/Postgres: db.<schema>; MySQL (schema = database): langsung db.<tabel>
                    var tabs = await ws.SuggestTables(db);
                    list.AddRange(tabs.Select(t => t.Schema).Where(s => !Eq(s, db)));
                    list.AddRange(tabs.Where(t => Eq(t.Schema, db)).Select(t => t.Name));
                }
                list.AddRange(here.Where(t => Eq(t.Schema, q[0])).Select(t => t.Name));
                if (here.FirstOrDefault(t => Eq(t.Name, q[0])) is { } table) list.AddRange(await ws.SuggestColumns(table.Schema, table.Name));
                break;
            case 2:
                if (Db(q[0]) is { } db2)
                {
                    var tabs = await ws.SuggestTables(db2);
                    list.AddRange(tabs.Where(t => Eq(t.Schema, q[1])).Select(t => t.Name));
                    if (tabs.FirstOrDefault(t => Eq(t.Schema, db2) && Eq(t.Name, q[1])) is { } t2) list.AddRange(await ws.SuggestColumns(t2.Schema, t2.Name));
                }
                if (here.FirstOrDefault(t => Eq(t.Schema, q[0]) && Eq(t.Name, q[1])) is { } t3) list.AddRange(await ws.SuggestColumns(t3.Schema, t3.Name));
                break;
            default:
                // db.schema.tabel. → kolom (core membaca kolom dari database aktif)
                list.AddRange(await ws.SuggestColumns(q[^2], q[^1]));
                break;
        }
        return list;
    }
}
