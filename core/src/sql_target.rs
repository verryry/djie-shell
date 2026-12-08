//! Menentukan database target query di tab SQL dari isi query: tabel apa yang disebut,
//! ada di database mana, dan apakah query mengubah data (yang tidak boleh dipindah otomatis).

use std::collections::HashMap;

use crate::db::DbTable;

/// Apa yang sebaiknya dilakukan dengan target database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SqlTargetAction {
    /// Target sekarang sudah benar (atau tidak ada yang bisa disimpulkan): jangan pindah.
    Keep,
    /// Tabel hanya ada di satu database lain dan query hanya membaca: pindah otomatis.
    AutoSwitch,
    /// Tabel ada di satu database lain, tapi target dipilih manual atau query mengubah data: cukup sarankan.
    Suggest,
    /// Tabel ada di beberapa database: user yang memilih dari `candidates`.
    Choose,
    /// Query menyebut database sendiri (`USE db` atau `db.schema.tabel`): ikuti yang tertulis.
    Explicit,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SqlTargetAdvice {
    pub action: SqlTargetAction,
    /// Database yang disarankan / disebut query (kosong untuk Keep tanpa target dan Choose).
    pub database: Option<String>,
    /// Tabel yang dipakai untuk menyimpulkan.
    pub table: Option<String>,
    /// Database yang punya tabel itu (untuk Choose; juga terisi untuk Suggest/AutoSwitch).
    pub candidates: Vec<String>,
    /// Query mengubah data / struktur (INSERT, UPDATE, DELETE, MERGE, DROP, ALTER, TRUNCATE, EXEC, …).
    pub is_write: bool,
}

/// Satu tabel hasil pencarian lintas database (autocomplete tab SQL).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CatalogHit {
    pub database: String,
    pub schema: String,
    pub name: String,
    pub is_view: bool,
    pub rows: Option<u64>,
    /// Tabel dengan nama sama ada juga di database lain (tampilkan nama database-nya).
    pub duplicated: bool,
}

const WRITE_WORDS: &[&str] = &[
    "insert", "update", "delete", "merge", "drop", "alter", "truncate", "exec", "execute", "create", "grant", "revoke",
    "deny", "rename", "replace", "upsert", "call", "load",
];

/// Teks query tanpa komentar dan isi string, supaya kata di dalamnya tidak ikut dibaca.
fn strip(sql: &str) -> String {
    let b: Vec<char> = sql.chars().collect();
    let mut out = String::with_capacity(sql.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let next = b.get(i + 1).copied();
        if c == '-' && next == Some('-') || c == '#' {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
            out.push(' ');
        } else if c == '/' && next == Some('*') {
            i += 2;
            while i < b.len() && !(b[i] == '*' && b.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 2;
            out.push(' ');
        } else if c == '\'' {
            i += 1;
            while i < b.len() {
                if b[i] == '\'' {
                    if b.get(i + 1) == Some(&'\'') {
                        i += 2;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            i += 1;
            out.push_str("''");
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Token sederhana: kata/identifier (dengan kutip [x] `x` "x" dibuang kutipnya, ditandai quoted),
/// titik, dan tanda baca lain sebagai satu karakter.
#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(String, bool),
    Dot,
    Punct(char),
}

fn tokenize(s: &str) -> Vec<Tok> {
    let b: Vec<char> = s.chars().collect();
    let mut t = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '[' || c == '`' || c == '"' {
            let close = if c == '[' { ']' } else { c };
            let mut w = String::new();
            i += 1;
            while i < b.len() {
                if b[i] == close {
                    if b.get(i + 1) == Some(&close) {
                        w.push(close);
                        i += 2;
                        continue;
                    }
                    break;
                }
                w.push(b[i]);
                i += 1;
            }
            i += 1;
            t.push(Tok::Word(w, true));
        } else if c.is_alphanumeric() || c == '_' || c == '#' || c == '@' || c == '$' {
            let mut w = String::new();
            while i < b.len() && (b[i].is_alphanumeric() || matches!(b[i], '_' | '#' | '@' | '$')) {
                w.push(b[i]);
                i += 1;
            }
            t.push(Tok::Word(w, false));
        } else if c == '.' {
            t.push(Tok::Dot);
            i += 1;
        } else {
            t.push(Tok::Punct(c));
            i += 1;
        }
    }
    t
}

fn kw(t: &Tok, k: &str) -> bool {
    matches!(t, Tok::Word(w, false) if w.eq_ignore_ascii_case(k))
}

/// Nama bertitik mulai dari posisi `i`: bagian-bagiannya (kosong untuk `db..tabel`) dan posisi sesudahnya.
fn dotted(t: &[Tok], mut i: usize) -> (Vec<String>, usize) {
    let mut parts = Vec::new();
    loop {
        match t.get(i) {
            Some(Tok::Word(w, _)) => {
                parts.push(w.clone());
                i += 1;
            }
            Some(Tok::Dot) => parts.push(String::new()),
            _ => break,
        }
        if t.get(i) == Some(&Tok::Dot) {
            i += 1;
            // `db..tabel`: bagian schema kosong
            if t.get(i) == Some(&Tok::Dot) {
                parts.push(String::new());
                i += 1;
            }
        } else {
            break;
        }
    }
    (parts, i)
}

/// Referensi tabel dalam query: (database?, schema?, tabel).
#[derive(Debug, Clone, PartialEq)]
struct TableRef {
    db: Option<String>,
    schema: Option<String>,
    name: String,
}

struct Parsed {
    use_db: Option<String>,
    refs: Vec<TableRef>,
    is_write: bool,
}

fn parse(sql: &str) -> Parsed {
    let t = tokenize(&strip(sql));
    let mut use_db = None;
    let mut refs = Vec::new();
    let mut ctes: Vec<String> = Vec::new();
    let mut is_write = false;
    let mut stmt_start = true;
    let mut i = 0;
    while i < t.len() {
        if matches!(t[i], Tok::Punct(';')) {
            stmt_start = true;
            i += 1;
            continue;
        }
        if stmt_start {
            if let Tok::Word(w, false) = &t[i] {
                if WRITE_WORDS.iter().any(|k| w.eq_ignore_ascii_case(k)) {
                    is_write = true;
                }
                if w.eq_ignore_ascii_case("use") {
                    if let Some(Tok::Word(db, _)) = t.get(i + 1) {
                        if use_db.is_none() {
                            use_db = Some(db.clone());
                        }
                    }
                }
            }
            if !kw(&t[i], "go") {
                stmt_start = false;
            }
        }
        // CTE: WITH nama AS ( … ), nama2 AS ( … )
        if (kw(&t[i], "with") || matches!(t[i], Tok::Punct(','))) && t.get(i + 2).is_some_and(|x| kw(x, "as")) {
            if let Some(Tok::Word(w, _)) = t.get(i + 1) {
                ctes.push(w.to_lowercase());
            }
        }
        // INSERT/UPDATE/DELETE/MERGE di tengah batch juga menulis
        if ["insert", "update", "delete", "merge", "truncate", "drop", "alter", "exec", "execute"].iter().any(|k| kw(&t[i], k)) {
            is_write = true;
        }
        let takes_table = ["from", "join", "update", "into", "table"].iter().any(|k| kw(&t[i], k))
            || (kw(&t[i], "delete") && !t.get(i + 1).is_some_and(|x| kw(x, "from")));
        if takes_table {
            let (parts, next) = dotted(&t, i + 1);
            if let Some(name) = parts.last().filter(|n| !n.is_empty()) {
                let temp = name.starts_with('#') || name.starts_with('@');
                let keyword = parts.len() == 1 && ["select", "set", "only", "lateral", "unnest"].iter().any(|k| name.eq_ignore_ascii_case(k));
                if !temp && !keyword && !ctes.contains(&name.to_lowercase()) {
                    let opt = |s: &String| (!s.is_empty()).then(|| s.clone());
                    let r = match parts.len() {
                        1 => TableRef { db: None, schema: None, name: name.clone() },
                        2 => TableRef { db: None, schema: opt(&parts[0]), name: name.clone() },
                        n => TableRef { db: opt(&parts[n - 3]), schema: opt(&parts[n - 2]), name: name.clone() },
                    };
                    refs.push(r);
                }
            }
            i = next.max(i + 1);
            continue;
        }
        i += 1;
    }
    Parsed { use_db, refs, is_write }
}

fn find_db<'a>(catalog: &'a HashMap<String, Vec<DbTable>>, db: &str) -> Option<&'a String> {
    catalog.keys().find(|k| k.eq_ignore_ascii_case(db))
}

fn has_table(tables: &[DbTable], r: &TableRef) -> bool {
    tables.iter().any(|t| {
        t.name.eq_ignore_ascii_case(&r.name) && r.schema.as_deref().is_none_or(|s| t.schema.eq_ignore_ascii_case(s))
    })
}

/// Saran target database untuk `sql`.
pub(crate) fn advise(sql: &str, current: Option<&str>, manual: bool, catalog: &HashMap<String, Vec<DbTable>>) -> SqlTargetAdvice {
    let p = parse(sql);
    let keep = |table: Option<String>| SqlTargetAdvice {
        action: SqlTargetAction::Keep,
        database: current.map(str::to_string),
        table,
        candidates: vec![],
        is_write: p.is_write,
    };
    let explicit = |db: String, table: Option<String>| SqlTargetAdvice {
        action: SqlTargetAction::Explicit,
        database: Some(find_db(catalog, &db).cloned().unwrap_or(db)),
        table,
        candidates: vec![],
        is_write: p.is_write,
    };

    // 1. Query menyebut database sendiri
    if let Some(db) = &p.use_db {
        return explicit(db.clone(), None);
    }
    for r in &p.refs {
        if let Some(db) = &r.db {
            return explicit(db.clone(), Some(r.name.clone()));
        }
        // MySQL/ClickHouse: `db.tabel` (schema = database). Hanya bila bagian pertama memang nama
        // database yang dikenal dan bukan schema di database target.
        if let Some(s) = &r.schema {
            let is_schema_here = current
                .and_then(|c| find_db(catalog, c))
                .and_then(|c| catalog.get(c))
                .is_some_and(|ts| ts.iter().any(|t| t.schema.eq_ignore_ascii_case(s)));
            if !is_schema_here {
                if let Some(db) = find_db(catalog, s) {
                    let local = TableRef { db: None, schema: None, name: r.name.clone() };
                    if catalog.get(db).is_some_and(|ts| has_table(ts, &local)) {
                        return explicit(db.clone(), Some(r.name.clone()));
                    }
                }
            }
        }
    }

    // 2. Tabel pertama yang dikenal di katalog
    for r in &p.refs {
        let mut found: Vec<String> = catalog.iter().filter(|(_, ts)| has_table(ts, r)).map(|(db, _)| db.clone()).collect();
        if found.is_empty() {
            continue;
        }
        found.sort_by_key(|d| d.to_lowercase());
        if current.is_some_and(|c| found.iter().any(|d| d.eq_ignore_ascii_case(c))) {
            return keep(Some(r.name.clone()));
        }
        let table = Some(r.name.clone());
        if found.len() == 1 {
            let action = if manual || p.is_write { SqlTargetAction::Suggest } else { SqlTargetAction::AutoSwitch };
            return SqlTargetAdvice { action, database: Some(found[0].clone()), table, candidates: found, is_write: p.is_write };
        }
        return SqlTargetAdvice { action: SqlTargetAction::Choose, database: None, table, candidates: found, is_write: p.is_write };
    }
    keep(p.refs.first().map(|r| r.name.clone()))
}

/// Tabel yang namanya cocok dengan `word` di semua database di katalog. Database target dulu,
/// lalu yang namanya diawali `word`, lalu yang mengandungnya. Tabel bernama sama di beberapa
/// database muncul sekali per database dengan `duplicated = true`.
pub(crate) fn search(catalog: &HashMap<String, Vec<DbTable>>, word: &str, current: Option<&str>, limit: usize) -> Vec<CatalogHit> {
    let w = word.to_lowercase();
    if w.is_empty() {
        return vec![];
    }
    let mut count: HashMap<String, usize> = HashMap::new();
    for ts in catalog.values() {
        let mut seen: Vec<String> = Vec::new();
        for t in ts {
            let n = t.name.to_lowercase();
            if n.contains(&w) && !seen.contains(&n) {
                *count.entry(n.clone()).or_default() += 1;
                seen.push(n);
            }
        }
    }
    let mut hits: Vec<(u8, CatalogHit)> = Vec::new();
    for (db, ts) in catalog {
        let here = current.is_some_and(|c| c.eq_ignore_ascii_case(db));
        for t in ts {
            let n = t.name.to_lowercase();
            let Some(pos) = n.find(&w) else { continue };
            let rank = (if here { 0 } else { 2 }) + u8::from(pos != 0);
            hits.push((
                rank,
                CatalogHit {
                    database: db.clone(),
                    schema: t.schema.clone(),
                    name: t.name.clone(),
                    is_view: t.is_view,
                    rows: t.rows,
                    duplicated: count.get(&n).copied().unwrap_or(0) > 1,
                },
            ));
        }
    }
    hits.sort_by(|(ra, a), (rb, b)| {
        ra.cmp(rb)
            .then(a.name.len().cmp(&b.name.len()))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then(a.database.to_lowercase().cmp(&b.database.to_lowercase()))
    });
    hits.into_iter().take(limit).map(|(_, h)| h).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(schema: &str, name: &str) -> DbTable {
        DbTable { schema: schema.into(), name: name.into(), is_view: false, rows: Some(1), size_bytes: None }
    }

    fn cat() -> HashMap<String, Vec<DbTable>> {
        HashMap::from([
            ("NayagaOMS_BB".to_string(), vec![t("dbo", "d_account"), t("dbo", "d_acc_trans")]),
            ("NayagaOMS_Dev".to_string(), vec![t("dbo", "d_account"), t("dbo", "d_cif")]),
            ("Marketinfo".to_string(), vec![t("dbo", "quotes")]),
            ("BASE ACC DUMMY".to_string(), vec![t("dbo", "ledger")]),
        ])
    }

    #[test]
    fn keeps_when_table_in_target() {
        let a = advise("select * from d_account", Some("NayagaOMS_BB"), false, &cat());
        assert_eq!(a.action, SqlTargetAction::Keep);
        assert_eq!(a.database.as_deref(), Some("NayagaOMS_BB"));
    }

    #[test]
    fn auto_switches_to_only_database() {
        let a = advise("SELECT TOP 100 * FROM dbo.quotes q JOIN #tmp x ON 1=1", Some("NayagaOMS_BB"), false, &cat());
        assert_eq!(a.action, SqlTargetAction::AutoSwitch);
        assert_eq!(a.database.as_deref(), Some("Marketinfo"));
        assert_eq!(a.table.as_deref(), Some("quotes"));
    }

    #[test]
    fn writes_and_manual_only_suggest() {
        let a = advise("delete from quotes where id = 1", Some("NayagaOMS_BB"), false, &cat());
        assert_eq!(a.action, SqlTargetAction::Suggest);
        assert!(a.is_write);
        let a = advise("select * from quotes", Some("NayagaOMS_BB"), true, &cat());
        assert_eq!(a.action, SqlTargetAction::Suggest);
        assert!(!a.is_write);
    }

    #[test]
    fn chooses_between_duplicates() {
        let a = advise("select * from d_account", Some("Marketinfo"), false, &cat());
        assert_eq!(a.action, SqlTargetAction::Choose);
        assert_eq!(a.candidates, vec!["NayagaOMS_BB", "NayagaOMS_Dev"]);
    }

    #[test]
    fn follows_explicit_database() {
        let a = advise("USE [BASE ACC DUMMY]; select * from ledger", Some("Marketinfo"), false, &cat());
        assert_eq!((a.action, a.database.as_deref()), (SqlTargetAction::Explicit, Some("BASE ACC DUMMY")));
        let a = advise("select * from [nayagaoms_dev].[dbo].[d_cif]", None, false, &cat());
        assert_eq!((a.action, a.database.as_deref()), (SqlTargetAction::Explicit, Some("NayagaOMS_Dev")));
        let a = advise("select * from NayagaOMS_Dev..d_cif", None, false, &cat());
        assert_eq!(a.database.as_deref(), Some("NayagaOMS_Dev"));
    }

    #[test]
    fn ignores_comments_strings_and_ctes() {
        let a = advise("-- from quotes\nwith d_cif as (select 1 x) select 'from quotes' from d_cif", Some("NayagaOMS_BB"), false, &cat());
        assert_eq!(a.action, SqlTargetAction::Keep);
        assert!(!a.is_write);
    }

    #[test]
    fn search_lists_duplicates_per_database() {
        let h = search(&cat(), "d_acc", Some("NayagaOMS_BB"), 20);
        let names: Vec<_> = h.iter().map(|x| (x.database.as_str(), x.name.as_str(), x.duplicated)).collect();
        assert_eq!(
            names,
            vec![("NayagaOMS_BB", "d_account", true), ("NayagaOMS_BB", "d_acc_trans", false), ("NayagaOMS_Dev", "d_account", true)]
        );
    }
}
