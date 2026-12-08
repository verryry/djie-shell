//! Database ala phpMyAdmin: koneksi tersimpan (PostgreSQL, MySQL/MariaDB, SQL Server, SQLite, Redis,
//! MongoDB, ClickHouse & turunannya), langsung atau lewat tunnel SSH; daftar tabel, data per halaman
//! dengan pencarian, editor SQL, ekspor CSV, serta backup & restore (.gz). Semua lewat DbSession core.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use adw::prelude::*;
use djie_core::{CatalogHit, DbConnection, DbEngine, DbFilter, DbSession, DbTable, QueryResult, SqlTargetAction, SqlTargetAdvice, TransferProgress};
use gtk::{gdk, gio, glib};

use crate::ctx::{self, Ctx};
use crate::sftp::Progress;
use crate::{config, page, rt, theme, widgets};

pub struct Preset {
    pub name: &'static str,
    pub engine: DbEngine,
    pub port: u16,
    pub tls: bool,
    pub color: &'static str,
    pub abbr: &'static str,
}

const PRESETS: [Preset; 23] = [
    Preset { name: "PostgreSQL", engine: DbEngine::Postgres, port: 5432, tls: false, color: "#336791", abbr: "PG" },
    Preset { name: "MySQL", engine: DbEngine::Mysql, port: 3306, tls: false, color: "#00758F", abbr: "My" },
    Preset { name: "MariaDB", engine: DbEngine::Mariadb, port: 3306, tls: false, color: "#C0765A", abbr: "Ma" },
    Preset { name: "SQL Server", engine: DbEngine::Sqlserver, port: 1433, tls: false, color: "#CC2927", abbr: "MS" },
    Preset { name: "SQLite", engine: DbEngine::Sqlite, port: 0, tls: false, color: "#0F80CC", abbr: "SL" },
    Preset { name: "Redis", engine: DbEngine::Redis, port: 6379, tls: false, color: "#DC382D", abbr: "Rd" },
    Preset { name: "MongoDB", engine: DbEngine::Mongodb, port: 27017, tls: false, color: "#47A248", abbr: "Mg" },
    Preset { name: "ClickHouse", engine: DbEngine::Clickhouse, port: 8123, tls: false, color: "#E8B500", abbr: "CH" },
    Preset { name: "CockroachDB", engine: DbEngine::Postgres, port: 26257, tls: true, color: "#6933FF", abbr: "Cr" },
    Preset { name: "TimescaleDB", engine: DbEngine::Postgres, port: 5432, tls: false, color: "#FDB515", abbr: "Ts" },
    Preset { name: "YugabyteDB", engine: DbEngine::Postgres, port: 5433, tls: false, color: "#FF6E42", abbr: "Yb" },
    Preset { name: "Supabase", engine: DbEngine::Postgres, port: 5432, tls: true, color: "#3ECF8E", abbr: "Sb" },
    Preset { name: "Neon", engine: DbEngine::Postgres, port: 5432, tls: true, color: "#00E599", abbr: "Ne" },
    Preset { name: "Amazon RDS PostgreSQL", engine: DbEngine::Postgres, port: 5432, tls: true, color: "#FF9900", abbr: "RP" },
    Preset { name: "Amazon Aurora MySQL", engine: DbEngine::Mysql, port: 3306, tls: true, color: "#FF9900", abbr: "RM" },
    Preset { name: "TiDB", engine: DbEngine::Mysql, port: 4000, tls: false, color: "#E30C34", abbr: "Ti" },
    Preset { name: "PlanetScale", engine: DbEngine::Mysql, port: 3306, tls: true, color: "#111111", abbr: "PS" },
    Preset { name: "Percona Server", engine: DbEngine::Mysql, port: 3306, tls: false, color: "#E4512B", abbr: "Pc" },
    Preset { name: "Azure SQL", engine: DbEngine::Sqlserver, port: 1433, tls: true, color: "#0078D4", abbr: "Az" },
    Preset { name: "Valkey", engine: DbEngine::Redis, port: 6379, tls: false, color: "#6983FF", abbr: "Vk" },
    Preset { name: "Dragonfly", engine: DbEngine::Redis, port: 6379, tls: false, color: "#8B5CF6", abbr: "Df" },
    Preset { name: "Upstash Redis", engine: DbEngine::Redis, port: 6379, tls: true, color: "#00E9A3", abbr: "Up" },
    Preset { name: "MongoDB Atlas", engine: DbEngine::Mongodb, port: 27017, tls: true, color: "#00684A", abbr: "At" },
];

fn preset_for(c: &DbConnection) -> &'static Preset {
    PRESETS
        .iter()
        .find(|p| p.color.eq_ignore_ascii_case(&c.color) && p.engine == c.engine)
        .or_else(|| PRESETS.iter().find(|p| p.engine == c.engine))
        .unwrap_or(&PRESETS[0])
}

fn is_sql(e: DbEngine) -> bool {
    !matches!(e, DbEngine::Redis | DbEngine::Mongodb)
}

fn placeholder_query(e: DbEngine) -> &'static str {
    match e {
        DbEngine::Redis => "GET key\nHGETALL user:1",
        DbEngine::Mongodb => "db.users.find({\"aktif\": true})",
        DbEngine::Sqlserver => "SELECT TOP 100 * FROM dbo.users",
        _ => "SELECT * FROM users LIMIT 100;",
    }
}

/// Engine yang tab SQL-nya punya pilihan database target (query dijalankan lewat `run_in`).
fn uses_target(e: DbEngine) -> bool {
    matches!(e, DbEngine::Sqlserver | DbEngine::Mysql | DbEngine::Mariadb)
}

/// Database bawaan sistem (tidak dijadikan target otomatis).
fn system_databases(e: DbEngine) -> &'static [&'static str] {
    match e {
        DbEngine::Mysql | DbEngine::Mariadb => &["information_schema", "mysql", "performance_schema", "sys"],
        DbEngine::Sqlserver => &["master", "tempdb", "model", "msdb"],
        _ => &[],
    }
}

/// Database target terakhir per koneksi (`dbLastTarget.json` di folder data app).
fn last_target_path() -> std::path::PathBuf {
    config::data_dir().join("dbLastTarget.json")
}

fn last_target(conn_id: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(last_target_path()).ok()?).ok()?;
    v.get(conn_id)?.as_str().map(str::to_string).filter(|s| !s.is_empty())
}

fn save_last_target(conn_id: &str, db: &str) {
    let mut v: serde_json::Map<String, serde_json::Value> =
        std::fs::read_to_string(last_target_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    if v.get(conn_id).and_then(|x| x.as_str()) == Some(db) {
        return;
    }
    v.insert(conn_id.to_string(), serde_json::Value::String(db.to_string()));
    let _ = std::fs::write(last_target_path(), serde_json::Value::Object(v).to_string());
}

/// Kata sebelum posisi kursor menandakan tempat nama tabel (setelah FROM, JOIN, UPDATE, INTO, …)?
/// Supaya autocomplete tabel tidak muncul (dan Enter tidak dibajak) saat mengetik kata kunci/kolom.
fn table_context(before: &str) -> bool {
    const YES: &[&str] = &["from", "join", "update", "into", "table", "truncate", "merge", "using", "describe"];
    const NO: &[&str] = &[
        "select", "where", "on", "and", "or", "set", "values", "group", "order", "by", "having", "limit", "top", "case", "when", "then",
        "else", "end", "not", "in", "is", "null", "like", "between", "union", "offset", "output", "returning", "with", "use", "exec",
        "execute", "declare", "if", "begin", "distinct", "count", "sum", "max", "min", "avg", "go",
    ];
    let mut word = String::new();
    let mut words_seen = 0;
    // Telusuri mundur: koma, titik & identifier (nama tabel sebelumnya, alias) dilewati
    for c in before.chars().rev().chain(std::iter::once(' ')) {
        if c.is_alphanumeric() || matches!(c, '_' | '[' | ']' | '`' | '"' | '#' | '@' | '$') {
            word.insert(0, c);
            continue;
        }
        if !word.is_empty() {
            let w = word.trim_matches(|ch| matches!(ch, '[' | ']' | '`' | '"')).to_lowercase();
            let quoted = word.starts_with(['[', '`', '"']);
            if !quoted && YES.contains(&w.as_str()) {
                return true;
            }
            if !quoted && NO.contains(&w.as_str()) {
                return false;
            }
            words_seen += 1;
            if words_seen > 6 {
                return false;
            }
            word.clear();
        }
        if !(c.is_whitespace() || c == ',' || c == '.') {
            return false;
        }
    }
    false
}

fn title(c: &DbConnection) -> String {
    if !c.label.trim().is_empty() {
        c.label.clone()
    } else if c.engine == DbEngine::Sqlite {
        std::path::Path::new(&c.file_path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    } else {
        c.host.clone()
    }
}

fn err_text(e: impl std::fmt::Display) -> String {
    crate::i18n::msg(&e.to_string())
}

fn ssh_targets(ctx: &Ctx, c: &DbConnection) -> (Option<djie_core::SshTarget>, Option<djie_core::SshTarget>) {
    match c.ssh_host_id.as_ref().and_then(|id| ctx.host(id)) {
        Some(h) => {
            let (j, t) = ctx.targets(&h);
            (j, Some(t))
        }
        None => (None, None),
    }
}

// ---- Halaman daftar koneksi ----

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let add = gtk::Button::builder().build();
    add.set_child(Some(&adw::ButtonContent::builder().icon_name("list-add-symbolic").label(tr!("Koneksi Baru")).build()));
    add.add_css_class("suggested-action");
    let c = ctx.clone();
    add.connect_clicked(move |_| editor(&c, None));
    let (root, body) = page::scaffold("Database", &tr!("PostgreSQL, MySQL, MariaDB, SQL Server, SQLite, Redis, MongoDB, ClickHouse & lainnya"), &[add.upcast()]);
    let c = ctx.clone();
    ctx.on_change(move || render_list(&c, &body));
    root
}

fn render_list(ctx: &Ctx, body: &gtk::Box) {
    page::clear(body);
    let conns = ctx.vault().map(|v| v.databases()).unwrap_or_default();
    if conns.is_empty() {
        body.append(
            &adw::StatusPage::builder()
                .icon_name("drive-multidisk-symbolic")
                .title(tr!("Belum ada koneksi database"))
                .description(tr!("Sambungkan langsung, atau lewat tunnel SSH ke database yang hanya bisa diakses dari dalam server."))
                .vexpand(true)
                .build(),
        );
        return;
    }
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    for c in conns {
        let p = preset_for(&c);
        let addr = if c.engine == DbEngine::Sqlite {
            c.file_path.clone()
        } else {
            let mut a = format!("{}{}:{}", if c.username.is_empty() { String::new() } else { format!("{}@", c.username) }, c.host, c.port);
            if !c.database.is_empty() {
                a.push_str(&format!("/{}", c.database));
            }
            a
        };
        let mut sub = format!("{} · {}", p.name, if ctx.hide_addresses.get() { "••••••••".into() } else { addr });
        if let Some(h) = c.ssh_host_id.as_ref().and_then(|id| ctx.host(id)) {
            sub.push_str(&format!(" · {}", tr!("Lewat {}", ctx::host_title(&h))));
        }
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&title(&c))).subtitle(glib::markup_escape_text(&sub)).activatable(true).build();
        row.add_prefix(&abbr_tile(p));
        {
            let (ctx, c) = (ctx.clone(), c.clone());
            row.connect_activated(move |_| open(&ctx, &c));
        }
        let menu = gtk::MenuButton::builder().icon_name("view-more-symbolic").valign(gtk::Align::Center).build();
        menu.add_css_class("flat");
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let pop = gtk::Popover::builder().child(&pop_box).build();
        menu.set_popover(Some(&pop));
        let mut items: Vec<(&str, String)> = vec![("open", tr!("Buka")), ("edit", tr!("Edit"))];
        if djie_core::backup_supported(c.engine) {
            items.push(("backup", tr!("Backup sekarang")));
            items.push(("restore", tr!("Pulihkan")));
        }
        items.push(("delete", tr!("Hapus")));
        for (act, label) in items {
            let b = gtk::Button::with_label(&label);
            b.add_css_class("flat");
            if act == "delete" {
                b.add_css_class("error");
            }
            let (ctx, c, pop) = (ctx.clone(), c.clone(), pop.clone());
            b.connect_clicked(move |_| {
                pop.popdown();
                match act {
                    "open" => open(&ctx, &c),
                    "edit" => editor(&ctx, Some(c.clone())),
                    "backup" => backup(&ctx, &c),
                    "restore" => restore(&ctx, &c),
                    _ => {
                        let (ctx2, id) = (ctx.clone(), c.id.clone());
                        ctx.confirm_delete(
                            &tr!("Hapus koneksi “{}”?", title(&c)),
                            &tr!("Koneksi ini dihapus dari Djie Shell. Database di server dan file backup tidak ikut terhapus."),
                            &tr!("Hapus"),
                            move || {
                                if let Some(v) = ctx2.vault() {
                                    match v.delete_database(id.clone()) {
                                        Ok(()) => ctx2.changed(),
                                        Err(e) => ctx2.error(e),
                                    }
                                }
                            },
                        );
                    }
                }
            });
            pop_box.append(&b);
        }
        row.add_suffix(&menu);
        list.append(&row);
    }
    body.append(&list);
}

fn abbr_tile(p: &Preset) -> gtk::Overlay {
    let o = theme::color_tile(p.color, "", 36);
    let l = gtk::Label::new(Some(p.abbr));
    l.add_css_class("djie-abbr");
    o.add_overlay(&l);
    o
}

// ---- Editor koneksi ----

fn editor(ctx: &Ctx, existing: Option<DbConnection>) {
    let is_new = existing.is_none();
    let c = existing.unwrap_or(DbConnection {
        id: String::new(),
        label: String::new(),
        engine: DbEngine::Postgres,
        host: "127.0.0.1".into(),
        port: 5432,
        username: String::new(),
        password: None,
        database: String::new(),
        file_path: String::new(),
        tls: false,
        ssh_host_id: None,
        color: PRESETS[0].color.into(),
        updated_at: 0,
        deleted: false,
    });
    let dialog = adw::Dialog::builder().title(if is_new { tr!("Koneksi Baru") } else { tr!("Edit koneksi") }).content_width(560).content_height(680).build();
    let pg = adw::PreferencesPage::new();
    let g = adw::PreferencesGroup::new();
    let names: Vec<&str> = PRESETS.iter().map(|p| p.name).collect();
    let kind = adw::ComboRow::builder().title(tr!("Jenis")).model(&gtk::StringList::new(&names)).build();
    kind.set_selected(PRESETS.iter().position(|p| std::ptr::eq(p, preset_for(&c))).unwrap_or(0) as u32);
    let label = adw::EntryRow::builder().title(tr!("Nama (mis. DB produksi)")).text(&c.label).build();
    let host = adw::EntryRow::builder().title(tr!("Host")).text(&c.host).build();
    let port = adw::SpinRow::with_range(0.0, 65535.0, 1.0);
    port.set_title(&tr!("Port"));
    port.set_value(c.port as f64);
    let user = adw::EntryRow::builder().title(tr!("Username")).text(&c.username).build();
    let pass = adw::PasswordEntryRow::builder().title(tr!("Password")).text(c.password.as_deref().unwrap_or("")).build();
    let db = adw::EntryRow::builder().title(tr!("Database (opsional)")).text(&c.database).build();
    let file = adw::EntryRow::builder().title(tr!("Path file .sqlite / .db")).text(&c.file_path).build();
    let pick = gtk::Button::builder().icon_name("document-open-symbolic").tooltip_text(tr!("Pilih…")).valign(gtk::Align::Center).build();
    pick.add_css_class("flat");
    file.add_suffix(&pick);
    let tls = adw::SwitchRow::builder().title(tr!("Pakai SSL/TLS")).active(c.tls).build();
    for w in [kind.clone().upcast::<gtk::Widget>(), label.clone().upcast(), host.clone().upcast(), port.clone().upcast(), user.clone().upcast(), pass.clone().upcast(), db.clone().upcast(), file.clone().upcast(), tls.clone().upcast()] {
        g.add(&w);
    }
    pg.add(&g);

    let g2 = adw::PreferencesGroup::builder().title(tr!("Tunnel SSH")).build();
    let hosts = ctx.hosts();
    let mut hn = vec![tr!("Tanpa tunnel — koneksi langsung")];
    hn.extend(hosts.iter().map(ctx::host_title));
    let hr: Vec<&str> = hn.iter().map(String::as_str).collect();
    let ssh = adw::ComboRow::builder().title(tr!("Server")).model(&gtk::StringList::new(&hr)).build();
    ssh.set_selected(c.ssh_host_id.as_ref().and_then(|id| hosts.iter().position(|h| &h.id == id)).map(|i| i as u32 + 1).unwrap_or(0));
    g2.add(&ssh);
    pg.add(&g2);

    let test_label = widgets::hint("");
    test_label.set_wrap(true);
    let g3 = adw::PreferencesGroup::new();
    let test = gtk::Button::with_label(&tr!("Tes koneksi"));
    test.add_css_class("pill");
    test.set_halign(gtk::Align::Center);
    g3.add(&test);
    g3.add(&test_label);
    pg.add(&g3);

    let sync = {
        let (kind, host, port, user, pass, db, file, tls, g2, ssh) = (kind.clone(), host.clone(), port.clone(), user.clone(), pass.clone(), db.clone(), file.clone(), tls.clone(), g2.clone(), ssh.clone());
        move |changed: bool| {
            let p = &PRESETS[kind.selected() as usize];
            let lite = p.engine == DbEngine::Sqlite;
            for w in [host.clone().upcast::<gtk::Widget>(), port.clone().upcast(), user.clone().upcast(), pass.clone().upcast(), db.clone().upcast(), tls.clone().upcast(), g2.clone().upcast()] {
                w.set_visible(!lite);
            }
            file.set_visible(lite);
            db.set_title(&if p.engine == DbEngine::Redis { tr!("Nomor database (0–15)") } else { tr!("Database (opsional)") });
            host.set_title(&if p.engine == DbEngine::Mongodb { tr!("Host atau URI mongodb+srv://…") } else { tr!("Host") });
            if changed {
                port.set_value(p.port as f64);
                tls.set_active(p.tls);
            }
            g2.set_description(Some(&if ssh.selected() > 0 { tr!("Host & port di atas dilihat dari sisi server SSH, biasanya 127.0.0.1.") } else { String::new() }));
        }
    };
    sync(false);
    {
        let s = sync.clone();
        kind.connect_selected_notify(move |_| s(true));
        let s = sync.clone();
        ssh.connect_selected_notify(move |_| s(false));
    }
    {
        let (ctx, file) = (ctx.clone(), file.clone());
        pick.connect_clicked(move |_| {
            let fd = gtk::FileDialog::builder().modal(true).build();
            let f = file.clone();
            fd.open(Some(&ctx.window), gio::Cancellable::NONE, move |r| {
                if let Some(p) = r.ok().and_then(|f| f.path()) {
                    f.set_text(&p.to_string_lossy());
                }
            });
        });
    }
    let collect = {
        let base = c.clone();
        let hosts = hosts.clone();
        move || -> DbConnection {
            let p = &PRESETS[kind.selected() as usize];
            let mut c = base.clone();
            c.engine = p.engine;
            c.color = p.color.into();
            c.label = label.text().trim().to_string();
            c.host = host.text().trim().to_string();
            c.port = port.value() as u16;
            c.username = user.text().trim().to_string();
            c.password = Some(pass.text().to_string()).filter(|s| !s.is_empty());
            c.database = db.text().trim().to_string();
            c.file_path = file.text().trim().to_string();
            c.tls = tls.is_active();
            c.ssh_host_id = (ssh.selected() as usize).checked_sub(1).and_then(|i| hosts.get(i)).map(|h| h.id.clone());
            c
        }
    };
    let collect = Rc::new(collect);
    {
        let (ctx, collect, tl) = (ctx.clone(), collect.clone(), test_label.clone());
        test.connect_clicked(move |b| {
            let conn = collect();
            let (jump, ssh) = ssh_targets(&ctx, &conn);
            tl.set_label(&tr!("Menyambung ke {}…", title(&conn)));
            b.set_sensitive(false);
            let (tl, b) = (tl.clone(), b.clone());
            glib::spawn_future_local(async move {
                let res = rt::run(async move {
                    let s = DbSession::connect_via(conn, jump, ssh).await?;
                    s.tables().await.map(|t| t.len())
                })
                .await;
                b.set_sensitive(true);
                tl.set_label(&match res {
                    Ok(n) => tr!("Berhasil tersambung — {} tabel/koleksi/key ditemukan", n),
                    Err(e) => format!("{} — {}", tr!("Gagal tersambung"), err_text(e)),
                });
            });
        });
    }

    let header = adw::HeaderBar::new();
    let save = gtk::Button::with_label(&tr!("Simpan"));
    let save_open = gtk::Button::with_label(&tr!("Simpan & Buka"));
    save_open.add_css_class("suggested-action");
    header.pack_start(&save);
    header.pack_end(&save_open);
    for (b, open_after) in [(save, false), (save_open, true)] {
        let (ctx, collect, dialog) = (ctx.clone(), collect.clone(), dialog.clone());
        b.connect_clicked(move |_| {
            let Some(v) = ctx.vault() else { return };
            match v.upsert_database(collect()) {
                Ok(saved) => {
                    dialog.close();
                    ctx.changed();
                    if open_after {
                        open(&ctx, &saved);
                    }
                }
                Err(e) => ctx.error(e),
            }
        });
    }
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&pg));
    dialog.set_child(Some(&view));
    dialog.present(Some(&ctx.window));
}

// ---- Backup & restore ----

fn run_with_progress<F, Fut>(ctx: &Ctx, title_text: String, work: F, done: impl Fn(Result<String, String>) + 'static)
where
    F: FnOnce(Arc<dyn TransferProgress>) -> Fut + 'static,
    Fut: std::future::Future<Output = Result<String, djie_core::CoreError>> + Send + 'static,
{
    let progress = Arc::new(Progress::default());
    let dialog = adw::AlertDialog::new(Some(&title_text), None);
    let bar = gtk::ProgressBar::builder().show_text(true).build();
    let label = widgets::hint("");
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.append(&bar);
    b.append(&label);
    dialog.set_extra_child(Some(&b));
    dialog.add_response("cancel", &tr!("Batalkan"));
    {
        let p = progress.clone();
        dialog.connect_response(None, move |_, r| {
            if r == "cancel" {
                p.cancel.store(true, Ordering::Relaxed);
            }
        });
    }
    dialog.set_can_close(false);
    dialog.present(Some(&ctx.window));
    {
        let (p, bar, label) = (progress.clone(), bar.clone(), label.clone());
        glib::timeout_add_local(Duration::from_millis(250), move || {
            if p.finished.load(Ordering::Relaxed) {
                return glib::ControlFlow::Break;
            }
            let (done, total, file) = p.state.lock().map(|s| s.clone()).unwrap_or_default();
            if total > 0 {
                bar.set_fraction((done as f64 / total as f64).clamp(0.0, 1.0));
                bar.set_text(Some(&format!("{} / {}", widgets::bytes(done), widgets::bytes(total))));
            } else {
                bar.pulse();
                bar.set_text(Some(&widgets::bytes(done)));
            }
            label.set_label(&file);
            glib::ControlFlow::Continue
        });
    }
    let p: Arc<dyn TransferProgress> = progress.clone();
    let fut = work(p);
    glib::spawn_future_local(async move {
        let res = rt::run(fut).await;
        progress.finished.store(true, Ordering::Relaxed);
        dialog.set_can_close(true);
        dialog.close();
        done(res.map_err(err_text));
    });
}

fn backup(ctx: &Ctx, c: &DbConnection) {
    let ext = djie_core::backup_extension(c.engine);
    let stamp = glib::DateTime::now_local().ok().and_then(|d| d.format("%Y%m%d-%H%M").ok()).map(|s| s.to_string()).unwrap_or_default();
    let safe: String = title(c).chars().map(|ch| if ch.is_alphanumeric() || ch == '-' { ch } else { '_' }).collect();
    let fd = gtk::FileDialog::builder().title(tr!("Backup · {}", title(c))).modal(true).initial_name(format!("{safe}-{stamp}{ext}")).build();
    fd.set_initial_folder(Some(&gio::File::for_path(config::home())));
    let (ctx2, c) = (ctx.clone(), c.clone());
    fd.save(Some(&ctx.window), gio::Cancellable::NONE, move |r| {
        let Some(path) = r.ok().and_then(|f| f.path()) else { return };
        let dest = path.to_string_lossy().into_owned();
        let (jump, ssh) = ssh_targets(&ctx2, &c);
        let _ = jump; // dump dijalankan di server SSH; jump host belum didukung untuk backup
        let (conn, name) = (c.clone(), title(&c));
        let c3 = ctx2.clone();
        run_with_progress(
            &ctx2,
            tr!("Membuat backup…"),
            move |p| async move {
                let r = djie_core::backup_database(conn, ssh, dest, vec![], p).await?;
                Ok(tr!("Backup {} selesai · {}", name, widgets::bytes(r.bytes)) + &format!(" · {}", r.path))
            },
            move |res| match res {
                Ok(m) => c3.toast(&m),
                Err(e) => c3.toast(&tr!("Backup {} gagal: {}", title(&c), e)),
            },
        );
    });
}

fn restore(ctx: &Ctx, c: &DbConnection) {
    let fd = gtk::FileDialog::builder().modal(true).build();
    fd.set_initial_folder(Some(&gio::File::for_path(config::home())));
    let (ctx2, c) = (ctx.clone(), c.clone());
    fd.open(Some(&ctx.window), gio::Cancellable::NONE, move |r| {
        let Some(path) = r.ok().and_then(|f| f.path()) else { return };
        let src = path.to_string_lossy().into_owned();
        let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let d = adw::AlertDialog::new(
            Some(&tr!("Pulihkan {} dari backup ini?", title(&c))),
            Some(&tr!("{}\n\nTabel di database akan dihapus & dibuat ulang sesuai isi backup. Data yang belum ada di backup akan hilang. Sebaiknya buat backup baru dulu.", file_name)),
        );
        d.add_responses(&[("cancel", &tr!("Batal")), ("restore", &tr!("Pulihkan (timpa data)"))]);
        d.set_response_appearance("restore", adw::ResponseAppearance::Destructive);
        let (ctx3, c2) = (ctx2.clone(), c.clone());
        d.connect_response(None, move |_, r| {
            if r != "restore" {
                return;
            }
            let (_, ssh) = ssh_targets(&ctx3, &c2);
            let (conn, src, name, file) = (c2.clone(), src.clone(), title(&c2), file_name.clone());
            let c4 = ctx3.clone();
            run_with_progress(
                &ctx3,
                tr!("Memulihkan {}…", name.clone()),
                move |p| async move {
                    djie_core::restore_database(conn, ssh, src, vec![], p).await?;
                    Ok(tr!("{} dipulihkan dari {}", name, file))
                },
                move |res| match res {
                    Ok(m) => c4.toast(&m),
                    Err(e) => c4.toast(&tr!("Restore gagal: {}", e)),
                },
            );
        });
        d.present(Some(&ctx2.window));
    });
}

// ---- Workspace (tab) ----

const PAGE: u32 = 100;

struct Work {
    ctx: std::rc::Weak<crate::ctx::App>,
    conn: DbConnection,
    session: RefCell<Option<Arc<DbSession>>>,
    tables: RefCell<Vec<DbTable>>,
    table_list: gtk::ListBox,
    table_filter: gtk::SearchEntry,
    db_select: gtk::DropDown,
    databases: RefCell<Vec<String>>,
    current: RefCell<Option<DbTable>>,
    /// Kolom tabel yang sedang dibuka (untuk pencarian semua kolom).
    columns: RefCell<Vec<String>>,
    offset: Cell<u64>,
    total: Cell<Option<u64>>,
    data_grid: ResultGrid,
    data_status: gtk::Label,
    data_search: gtk::SearchEntry,
    sql: gtk::TextView,
    sql_grid: ResultGrid,
    sql_status: gtk::Label,
    views: adw::ViewStack,
    // ---- Target database tab SQL (SQL Server / MySQL / MariaDB) ----
    target: RefCell<Option<String>>,
    /// Target dipilih sendiri oleh user: deteksi dari query hanya memberi saran.
    target_manual: Cell<bool>,
    /// Database online yang bisa diakses (isi dropdown target).
    target_dbs: RefCell<Vec<String>>,
    catalog_loading: Cell<bool>,
    advice: RefCell<Option<SqlTargetAdvice>>,
    /// Info setelah target dipindah otomatis.
    notice: RefCell<Option<String>>,
    advice_timer: RefCell<Option<glib::SourceId>>,
    target_label: gtk::Label,
    target_mode: gtk::Label,
    target_auto: gtk::Button,
    target_spin: gtk::Spinner,
    notes: gtk::Box,
    run_btn: gtk::Button,
    /// Riwayat query beserta database tempat dijalankan.
    history: RefCell<Vec<(String, Option<String>)>>,
    history_list: gtk::ListBox,
    history_btn: gtk::MenuButton,
    /// Dropdown database di sidebar sedang diisi program (bukan diklik user).
    syncing_sidebar: Cell<bool>,
    // ---- Autocomplete tabel lintas database ----
    ac_pop: gtk::Popover,
    ac_list: gtk::ListBox,
    ac_hits: RefCell<Vec<CatalogHit>>,
    /// Offset awal kata yang sedang dilengkapi.
    ac_start: Cell<i32>,
    /// Perubahan teks oleh program (sisip hasil autocomplete, riwayat): jangan buka autocomplete.
    ac_quiet: Cell<bool>,
}

pub fn open(ctx: &Ctx, conn: &DbConnection) {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).vexpand(true).build();
    let loading = gtk::Box::new(gtk::Orientation::Vertical, 12);
    loading.set_valign(gtk::Align::Center);
    loading.append(&gtk::Spinner::builder().spinning(true).width_request(24).height_request(24).build());
    loading.append(&widgets::hint(&tr!("Menyambung ke {}…", title(conn))));
    stack.add_named(&loading, Some("loading"));
    let failed = adw::StatusPage::builder().icon_name("dialog-warning-symbolic").title(tr!("Gagal tersambung")).build();
    let retry = gtk::Button::with_label(&tr!("Coba lagi"));
    retry.add_css_class("pill");
    retry.set_halign(gtk::Align::Center);
    failed.set_child(Some(&retry));
    stack.add_named(&failed, Some("failed"));

    let views = adw::ViewStack::new();
    let me = Rc::new(Work {
        ctx: Rc::downgrade(ctx),
        conn: conn.clone(),
        session: RefCell::new(None),
        tables: RefCell::new(Vec::new()),
        table_list: gtk::ListBox::new(),
        table_filter: gtk::SearchEntry::builder().placeholder_text(tr!("Cari tabel…")).build(),
        db_select: gtk::DropDown::from_strings(&[]),
        databases: RefCell::new(Vec::new()),
        current: RefCell::new(None),
        columns: RefCell::new(Vec::new()),
        offset: Cell::new(0),
        total: Cell::new(None),
        data_grid: ResultGrid::new(),
        data_status: widgets::hint(""),
        data_search: gtk::SearchEntry::builder().placeholder_text(tr!("Cari di tabel ini (semua kolom)")).hexpand(true).build(),
        sql: gtk::TextView::builder().monospace(true).top_margin(8).bottom_margin(8).left_margin(10).right_margin(10).wrap_mode(gtk::WrapMode::WordChar).build(),
        sql_grid: ResultGrid::new(),
        sql_status: widgets::hint(&tr!("Tulis query lalu tekan Jalankan")),
        views: views.clone(),
        target: RefCell::new(None),
        target_manual: Cell::new(false),
        target_dbs: RefCell::new(Vec::new()),
        catalog_loading: Cell::new(false),
        advice: RefCell::new(None),
        notice: RefCell::new(None),
        advice_timer: RefCell::new(None),
        target_label: gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).width_chars(22).max_width_chars(36).build(),
        target_mode: widgets::hint(""),
        target_auto: gtk::Button::with_label(&tr!("Kembali ke otomatis")),
        target_spin: gtk::Spinner::builder().tooltip_text(tr!("Memuat daftar tabel semua database…")).build(),
        notes: gtk::Box::new(gtk::Orientation::Vertical, 6),
        run_btn: gtk::Button::builder().tooltip_text(tr!("Ctrl+Enter untuk menjalankan")).build(),
        history: RefCell::new(Vec::new()),
        history_list: gtk::ListBox::new(),
        history_btn: gtk::MenuButton::builder().icon_name("document-open-recent-symbolic").tooltip_text(tr!("Riwayat")).build(),
        syncing_sidebar: Cell::new(false),
        ac_pop: gtk::Popover::builder().autohide(false).has_arrow(false).position(gtk::PositionType::Bottom).can_focus(false).build(),
        ac_list: gtk::ListBox::new(),
        ac_hits: RefCell::new(Vec::new()),
        ac_start: Cell::new(0),
        ac_quiet: Cell::new(false),
    });

    // ---- Panel kiri: database + tabel ----
    let left = gtk::Box::new(gtk::Orientation::Vertical, 8);
    left.set_width_request(240);
    // Anak dengan hexpand ikut melebarkan panel; panel tabel tetap sempit
    left.set_hexpand(false);
    left.set_margin_top(12);
    left.set_margin_start(12);
    left.set_margin_bottom(12);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    head.append(&abbr_tile(preset_for(conn)));
    let n = gtk::Label::builder().label(title(conn)).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build();
    n.add_css_class("heading");
    head.append(&n);
    let refresh = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr!("Muat ulang daftar database & tabel")).valign(gtk::Align::Center).build();
    refresh.add_css_class("flat");
    head.append(&refresh);
    left.append(&head);
    me.db_select.set_visible(false);
    left.append(&me.db_select);
    left.append(&me.table_filter);
    me.table_list.add_css_class("navigation-sidebar");
    left.append(&gtk::ScrolledWindow::builder().vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).child(&me.table_list).build());

    // ---- Data ----
    let data = gtk::Box::new(gtk::Orientation::Vertical, 8);
    data.set_margin_top(8);
    data.set_margin_start(12);
    data.set_margin_end(12);
    data.set_margin_bottom(10);
    let dbar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    dbar.append(&me.data_search);
    let prev = gtk::Button::builder().icon_name("go-previous-symbolic").tooltip_text(tr!("Sebelumnya")).build();
    let next = gtk::Button::builder().icon_name("go-next-symbolic").tooltip_text(tr!("Berikutnya")).build();
    let reload = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr!("Muat ulang")).build();
    let csv = gtk::Button::builder().icon_name("document-save-symbolic").tooltip_text(tr!("Ekspor CSV")).build();
    for b in [&prev, &next, &reload, &csv] {
        dbar.append(b);
    }
    data.append(&dbar);
    data.append(&me.data_grid.root);
    data.append(&me.data_status);
    views.add_titled(&data, Some("data"), &tr!("Data")).set_icon_name(Some("view-grid-symbolic"));

    // ---- SQL ----
    let sqlv = gtk::Box::new(gtk::Orientation::Vertical, 8);
    sqlv.set_margin_top(8);
    sqlv.set_margin_start(12);
    sqlv.set_margin_end(12);
    sqlv.set_margin_bottom(10);
    if uses_target(conn.engine) {
        sqlv.append(&me.target_bar());
        me.notes.set_visible(false);
        sqlv.append(&me.notes);
    }
    let frame = gtk::Frame::new(None);
    frame.set_child(Some(&gtk::ScrolledWindow::builder().child(&me.sql).min_content_height(110).max_content_height(220).propagate_natural_height(true).build()));
    me.sql.buffer().set_text(placeholder_query(conn.engine));
    sqlv.append(&frame);
    let sbar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    me.history_btn.set_visible(false);
    me.history_btn.add_css_class("flat");
    me.history_list.set_selection_mode(gtk::SelectionMode::None);
    me.history_list.add_css_class("navigation-sidebar");
    me.history_list.set_width_request(440);
    me.history_btn.set_popover(Some(&gtk::Popover::builder()
        .child(&gtk::ScrolledWindow::builder().child(&me.history_list).hscrollbar_policy(gtk::PolicyType::Never).max_content_height(360).propagate_natural_height(true).build())
        .build()));
    sbar.append(&me.history_btn);
    me.sql_status.set_hexpand(true);
    me.sql_status.set_ellipsize(gtk::pango::EllipsizeMode::End);
    me.sql_status.set_xalign(0.0);
    sbar.append(&me.sql_status);
    let sql_csv = gtk::Button::builder().icon_name("document-save-symbolic").tooltip_text(tr!("Ekspor hasil ke CSV")).build();
    sql_csv.add_css_class("flat");
    sbar.append(&sql_csv);
    let run = me.run_btn.clone();
    run.set_child(Some(&adw::ButtonContent::builder().icon_name("media-playback-start-symbolic").label(tr!("Jalankan")).build()));
    run.add_css_class("suggested-action");
    sbar.append(&run);
    sqlv.append(&sbar);
    sqlv.append(&me.sql_grid.root);
    views.add_titled(&sqlv, Some("sql"), if is_sql(conn.engine) { "SQL" } else { "Query" }).set_icon_name(Some("utilities-terminal-symbolic"));

    let right = gtk::Box::new(gtk::Orientation::Vertical, 0);
    right.set_hexpand(true);
    let sw = adw::ViewSwitcher::builder().stack(&views).policy(adw::ViewSwitcherPolicy::Wide).halign(gtk::Align::Start).build();
    sw.set_margin_top(10);
    sw.set_margin_start(12);
    right.append(&sw);
    views.set_vexpand(true);
    right.append(&views);
    let split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    split.append(&left);
    split.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    split.append(&right);
    stack.add_named(&split, Some("ready"));
    root.append(&stack);

    // ---- Sinyal ----
    {
        let m = me.clone();
        me.table_filter.connect_search_changed(move |_| m.render_tables());
    }
    {
        let m = me.clone();
        me.table_list.connect_row_activated(move |_, row| {
            let t = m.filtered_tables().get(row.index() as usize).cloned();
            if let Some(t) = t {
                if let Some(db) = m.sidebar_db() {
                    m.follow_sidebar(&db);
                }
                *m.current.borrow_mut() = Some(t);
                m.offset.set(0);
                m.total.set(None);
                m.columns.borrow_mut().clear();
                m.data_search.set_text("");
                m.views.set_visible_child_name("data");
                m.load_page();
            }
        });
    }
    {
        let m = me.clone();
        me.db_select.connect_selected_notify(move |d| {
            if m.syncing_sidebar.get() {
                return;
            }
            let name = m.databases.borrow().get(d.selected() as usize).cloned();
            if let Some(name) = name {
                m.follow_sidebar(&name);
                m.use_database(name);
            }
        });
    }
    {
        let m = me.clone();
        prev.connect_clicked(move |_| {
            m.offset.set(m.offset.get().saturating_sub(PAGE as u64));
            m.load_page();
        });
        let m = me.clone();
        next.connect_clicked(move |_| {
            let next = m.offset.get() + PAGE as u64;
            if m.total.get().is_none_or(|t| next < t) {
                m.offset.set(next);
                m.load_page();
            }
        });
        let m = me.clone();
        reload.connect_clicked(move |_| m.load_page());
        let m = me.clone();
        me.data_search.connect_activate(move |_| {
            m.offset.set(0);
            m.total.set(None);
            m.load_page();
        });
        let m = me.clone();
        csv.connect_clicked(move |_| {
            let name = m.current.borrow().as_ref().map(|t| t.name.clone()).unwrap_or_else(|| "data".into());
            let r = m.data_grid.result.borrow().clone();
            m.export_csv(r, name);
        });
        let m = me.clone();
        sql_csv.connect_clicked(move |_| {
            let r = m.sql_grid.result.borrow().clone();
            m.export_csv(r, "query".into());
        });
        let m = me.clone();
        refresh.connect_clicked(move |_| m.refresh());
        let m = me.clone();
        me.history_list.connect_row_activated(move |_, row| m.pick_history(row.index() as usize));
    }
    {
        let m = me.clone();
        run.connect_clicked(move |_| m.run_sql());
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let m = me.clone();
        keys.connect_key_pressed(move |_, key, _, mods| {
            if mods.contains(gdk::ModifierType::CONTROL_MASK) && (key == gdk::Key::Return || key == gdk::Key::KP_Enter) {
                m.ac_hide();
                m.run_sql();
                return glib::Propagation::Stop;
            }
            if mods.contains(gdk::ModifierType::CONTROL_MASK) && key == gdk::Key::space && uses_target(m.conn.engine) {
                m.ac_update(true);
                return glib::Propagation::Stop;
            }
            if m.ac_key(key, mods) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        me.sql.add_controller(keys);
        if uses_target(conn.engine) {
            me.setup_completion();
            let m = me.clone();
            me.sql.buffer().connect_changed(move |_| {
                m.schedule_advice();
                m.ac_update(false);
            });
        }
    }
    let connect = {
        let (me, stack, failed) = (me.clone(), stack.clone(), failed.clone());
        move || {
            let Some(ctx) = me.ctx.upgrade() else { return };
            stack.set_visible_child_name("loading");
            let (jump, ssh) = ssh_targets(&ctx, &me.conn);
            let conn = me.conn.clone();
            let (me, stack, failed) = (me.clone(), stack.clone(), failed.clone());
            glib::spawn_future_local(async move {
                let res = rt::run(async move {
                    let s = DbSession::connect_via(conn, jump, ssh).await?;
                    let dbs = s.databases().await.unwrap_or_default();
                    let tables = s.tables().await?;
                    Ok::<_, djie_core::CoreError>((s, dbs, tables))
                })
                .await;
                match res {
                    Ok((s, dbs, tables)) => {
                        *me.session.borrow_mut() = Some(s);
                        *me.tables.borrow_mut() = tables;
                        me.set_databases(dbs);
                        me.render_tables();
                        stack.set_visible_child_name("ready");
                        if uses_target(me.conn.engine) {
                            let t = me.default_target();
                            *me.target.borrow_mut() = t;
                            me.render_target();
                            me.load_catalog(false);
                        }
                    }
                    Err(e) => {
                        failed.set_description(Some(&glib::markup_escape_text(&err_text(e))));
                        stack.set_visible_child_name("failed");
                    }
                }
            });
        }
    };
    let c2 = connect.clone();
    retry.connect_clicked(move |_| c2());
    let m = me.clone();
    ctx.add_tab(&root, &title(conn), "drive-multidisk-symbolic", move || {
        m.ac_pop.popdown();
        if let Some(id) = m.advice_timer.borrow_mut().take() {
            id.remove();
        }
        m.session.borrow_mut().take();
    });
    connect();
}

impl Work {
    fn session(&self) -> Option<Arc<DbSession>> {
        self.session.borrow().clone()
    }

    fn toast(&self, t: &str) {
        if let Some(c) = self.ctx.upgrade() {
            c.toast(t);
        }
    }

    fn set_databases(&self, dbs: Vec<String>) {
        let current = self.sidebar_db().unwrap_or_else(|| self.conn.database.clone());
        let refs: Vec<&str> = dbs.iter().map(String::as_str).collect();
        self.syncing_sidebar.set(true);
        self.db_select.set_model(Some(&gtk::StringList::new(&refs)));
        if let Some(i) = dbs.iter().position(|d| *d == current) {
            self.db_select.set_selected(i as u32);
        } else {
            self.db_select.set_selected(gtk::INVALID_LIST_POSITION);
        }
        self.syncing_sidebar.set(false);
        self.db_select.set_visible(dbs.len() > 1);
        *self.databases.borrow_mut() = dbs;
    }

    fn use_database(self: &Rc<Self>, name: String) {
        let Some(s) = self.session() else { return };
        let me = self.clone();
        glib::spawn_future_local(async move {
            let res = rt::run(async move {
                s.use_database(name).await?;
                s.tables().await
            })
            .await;
            match res {
                Ok(t) => {
                    *me.tables.borrow_mut() = t;
                    *me.current.borrow_mut() = None;
                    me.render_tables();
                }
                Err(e) => me.toast(&err_text(e)),
            }
        });
    }

    fn filtered_tables(&self) -> Vec<DbTable> {
        let q = self.table_filter.text().to_lowercase();
        self.tables.borrow().iter().filter(|t| q.is_empty() || t.name.to_lowercase().contains(&q)).cloned().collect()
    }

    fn render_tables(&self) {
        self.table_list.remove_all();
        let list = self.filtered_tables();
        if list.is_empty() {
            let l = widgets::hint(&tr!("Tidak ada tabel"));
            l.set_margin_top(8);
            l.set_margin_start(8);
            self.table_list.append(&l);
            return;
        }
        let current_db = self.databases.borrow().get(self.db_select.selected() as usize).cloned().unwrap_or_else(|| self.conn.database.clone());
        for t in list {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            b.append(&gtk::Image::from_icon_name(if t.is_view { "view-reveal-symbolic" } else { "view-grid-symbolic" }));
            let plain = t.schema.is_empty() || matches!(t.schema.as_str(), "public" | "dbo" | "main") || t.schema == current_db;
            let name = if plain { t.name.clone() } else { format!("{}.{}", t.schema, t.name) };
            let l = gtk::Label::builder().label(name).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
            b.append(&l);
            if let Some(r) = t.rows {
                let c = widgets::hint(&r.to_string());
                b.append(&c);
            }
            self.table_list.append(&b);
        }
    }

    fn filters(&self) -> Vec<DbFilter> {
        let q = self.data_search.text().trim().to_string();
        if q.is_empty() {
            return vec![];
        }
        // Cari di semua kolom (sama dengan Mac): satu syarat LIKE %…% per kolom, digabung OR
        let cols = self.columns.borrow().clone();
        cols.into_iter().map(|c| DbFilter { column: c, op: "LIKE %...%".into(), value: q.clone() }).collect()
    }

    fn load_page(self: &Rc<Self>) {
        let (Some(s), Some(t)) = (self.session(), self.current.borrow().clone()) else { return };
        let (off, filters) = (self.offset.get(), self.filters());
        let need_total = self.total.get().is_none();
        let me = self.clone();
        self.data_status.set_label(&tr!("Memuat…"));
        glib::spawn_future_local(async move {
            let res = rt::run(async move {
                let r = if filters.is_empty() {
                    s.page(t.schema.clone(), t.name.clone(), PAGE, off).await?
                } else {
                    s.search(t.schema.clone(), t.name.clone(), filters.clone(), true, PAGE, off).await?
                };
                let total = if need_total {
                    if filters.is_empty() { s.count_rows(t.schema.clone(), t.name.clone()).await.ok() } else { s.count_search(t.schema, t.name, filters, true).await.ok() }
                } else {
                    None
                };
                Ok::<_, djie_core::CoreError>((r, total))
            })
            .await;
            match res {
                Ok((r, total)) => {
                    if total.is_some() {
                        me.total.set(total);
                    }
                    let n = r.rows.len() as u64;
                    if me.data_search.text().is_empty() && !r.columns.is_empty() {
                        *me.columns.borrow_mut() = r.columns.clone();
                    }
                    me.data_grid.set(&r);
                    let range = if n == 0 { tr!("Tabel kosong") } else { tr!("Baris {}–{}", off + 1, off + n) };
                    let of = me.total.get().map(|t| tr!(" dari {}{}", t, "")).unwrap_or_default();
                    me.data_status.set_label(&format!("{range}{of} · {} ms", r.elapsed_ms));
                }
                Err(e) => me.data_status.set_label(&err_text(e)),
            }
        });
    }

    fn sql_text(&self) -> String {
        let b = self.sql.buffer();
        b.text(&b.start_iter(), &b.end_iter(), false).to_string()
    }

    /// Jalankan query tab SQL. Engine dengan target: deteksi target terbaru, lalu konfirmasi
    /// untuk query yang mengubah data.
    fn run_sql(self: &Rc<Self>) {
        let sql = self.sql_text().trim().to_string();
        if sql.is_empty() || self.session().is_none() {
            return;
        }
        if !uses_target(self.conn.engine) {
            return self.execute(sql, None);
        }
        if let Some(id) = self.advice_timer.borrow_mut().take() {
            id.remove();
        }
        self.update_advice(true);
        let Some(db) = self.target.borrow().clone() else {
            self.sql_status.set_label(&tr!("Pilih database target dulu"));
            return;
        };
        let advice = self.advice.borrow().clone();
        if let Some(a) = advice.filter(|a| a.is_write) {
            let shown = match (&a.action, &a.database) {
                (SqlTargetAction::Explicit, Some(q)) if !q.eq_ignore_ascii_case(&db) => tr!("{} (ditulis di query)", q),
                _ => db.clone(),
            };
            let Some(ctx) = self.ctx.upgrade() else { return };
            let d = adw::AlertDialog::new(
                Some(&tr!("Jalankan query yang mengubah data?")),
                Some(&tr!("Koneksi: {}\nDatabase: {}\n\nQuery ini bisa mengubah atau menghapus data. Pastikan targetnya benar.", title(&self.conn), shown)),
            );
            d.add_responses(&[("cancel", &tr!("Batal")), ("run", &tr!("Jalankan"))]);
            d.set_response_appearance("run", adw::ResponseAppearance::Destructive);
            d.set_default_response(Some("cancel"));
            d.set_close_response("cancel");
            let me = self.clone();
            d.connect_response(None, move |_, r| {
                if r == "run" {
                    me.execute(sql.clone(), Some(db.clone()));
                }
            });
            d.present(Some(&ctx.window));
            return;
        }
        self.execute(sql, Some(db));
    }

    /// Jalankan SQL (di `target` bila ada) lalu tampilkan hasilnya & catat di riwayat.
    fn execute(self: &Rc<Self>, sql: String, target: Option<String>) {
        let Some(s) = self.session() else { return };
        let me = self.clone();
        self.sql_status.set_label(&tr!("Memuat…"));
        self.run_btn.set_sensitive(false);
        let (q, t) = (sql.clone(), target.clone());
        glib::spawn_future_local(async move {
            let res = rt::run(async move { if t.is_some() { s.run_in(t, q).await } else { s.run(q).await } }).await;
            me.update_run_button();
            match res {
                Ok(r) => {
                    me.sql_grid.set(&r);
                    let msg = if r.columns.is_empty() {
                        tr!("✓ {} baris terpengaruh", r.affected.unwrap_or(0))
                    } else {
                        format!("{} {}{}", r.rows.len(), tr!("Baris"), if r.truncated { format!(" {}", tr!("(dipotong)")) } else { String::new() })
                    };
                    let place = target.as_ref().map(|d| format!(" · {d}")).unwrap_or_default();
                    me.sql_status.set_label(&format!("{msg} {}{place}", tr!("· {} ms", r.elapsed_ms)));
                    if let Some(db) = &target {
                        save_last_target(&me.conn.id, db);
                    }
                    me.add_history(sql.clone(), target.clone());
                    me.after_run(&sql, target);
                }
                Err(e) => me.sql_status.set_label(&err_text(e)),
            }
        });
    }

    /// `USE db` → jadi target; perubahan struktur → muat ulang daftar tabel database itu.
    fn after_run(self: &Rc<Self>, sql: &str, target: Option<String>) {
        if !uses_target(self.conn.engine) {
            return;
        }
        let lower = sql.trim_start().to_lowercase();
        if let Some(rest) = lower.strip_prefix("use").filter(|r| r.starts_with(char::is_whitespace)) {
            // Ambil nama asli (huruf besar/kecil) dari teks query
            let off = sql.len() - sql.trim_start().len() + 3 + (rest.len() - rest.trim_start().len());
            let raw = sql[off..].trim().trim_end_matches(';').trim();
            let db = if let Some(inner) = raw.strip_prefix('[') {
                inner.strip_suffix(']').unwrap_or(inner).replace("]]", "]")
            } else {
                raw.trim_matches(['`', '"']).split_whitespace().next().unwrap_or("").to_string()
            };
            if !db.is_empty() {
                save_last_target(&self.conn.id, &db);
                self.set_target(Some(db), self.target_manual.get());
            }
            return;
        }
        let ddl = ["create", "drop", "alter", "rename", "truncate"].iter().any(|k| lower.starts_with(k));
        if let (true, Some(db), Some(s)) = (ddl, target, self.session()) {
            let me = self.clone();
            glib::spawn_future_local(async move {
                let _ = rt::run(async move { s.tables_in(db).await }).await;
                me.ac_update(false);
            });
        }
    }

    fn add_history(self: &Rc<Self>, sql: String, db: Option<String>) {
        {
            let mut h = self.history.borrow_mut();
            if h.first().is_some_and(|(q, d)| *q == sql && *d == db) {
                return;
            }
            h.retain(|(q, d)| !(*q == sql && *d == db));
            h.insert(0, (sql, db));
            h.truncate(30);
        }
        self.history_list.remove_all();
        for (q, d) in self.history.borrow().iter() {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.set_margin_top(2);
            row.set_margin_bottom(2);
            let one: String = q.split_whitespace().collect::<Vec<_>>().join(" ");
            let l = gtk::Label::builder().label(one).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(60).build();
            l.add_css_class("djie-mono");
            row.append(&l);
            if let Some(d) = d {
                let p = gtk::Label::new(Some(d));
                p.add_css_class("djie-db-pill");
                row.append(&p);
            }
            self.history_list.append(&row);
        }
        self.history_btn.set_visible(true);
    }

    fn pick_history(self: &Rc<Self>, i: usize) {
        let Some((q, d)) = self.history.borrow().get(i).cloned() else { return };
        if let Some(p) = self.history_btn.popover() {
            p.popdown();
        }
        self.ac_quiet.set(true);
        self.sql.buffer().set_text(&q);
        self.ac_quiet.set(false);
        self.ac_hide();
        if let Some(d) = d.filter(|_| uses_target(self.conn.engine)) {
            self.set_target(Some(d), true);
        }
    }

    fn export_csv(self: &Rc<Self>, r: Option<QueryResult>, name: String) {
        let Some(ctx) = self.ctx.upgrade() else { return };
        let Some(r) = r else {
            return self.toast(&tr!("Belum ada hasil untuk diekspor"));
        };
        let fd = gtk::FileDialog::builder().modal(true).initial_name(format!("{name}.csv")).build();
        let me = self.clone();
        fd.save(Some(&ctx.window), gio::Cancellable::NONE, move |res| {
            let Some(path) = res.ok().and_then(|f| f.path()) else { return };
            let esc = |v: &str| if v.contains([',', '"', '\n']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v.to_string() };
            let mut out = r.columns.iter().map(|c| esc(c)).collect::<Vec<_>>().join(",");
            out.push('\n');
            for row in &r.rows {
                out.push_str(&row.iter().map(|v| esc(v.as_deref().unwrap_or(""))).collect::<Vec<_>>().join(","));
                out.push('\n');
            }
            match std::fs::write(&path, out) {
                Ok(()) => me.toast(&tr!("{} data", r.rows.len())),
                Err(e) => me.toast(&err_text(e)),
            }
        });
    }

    /// Muat ulang daftar database, tabel di sidebar, dan cache tabel semua database (target SQL).
    fn refresh(self: &Rc<Self>) {
        let Some(s) = self.session() else { return };
        let me = self.clone();
        glib::spawn_future_local(async move {
            let res = rt::run(async move {
                let dbs = s.databases().await.unwrap_or_default();
                let tables = s.tables().await?;
                Ok::<_, djie_core::CoreError>((dbs, tables))
            })
            .await;
            match res {
                Ok((dbs, tables)) => {
                    me.set_databases(dbs);
                    *me.tables.borrow_mut() = tables;
                    me.render_tables();
                }
                Err(e) => me.toast(&err_text(e)),
            }
            if uses_target(me.conn.engine) {
                me.load_catalog(true);
            }
        });
    }

    // ---- Target database tab SQL ----

    /// Database yang sedang dipilih di sidebar (dropdown di atas daftar tabel).
    fn sidebar_db(&self) -> Option<String> {
        if !self.db_select.is_visible() {
            return None;
        }
        self.databases.borrow().get(self.db_select.selected() as usize).cloned()
    }

    /// Target awal: database terakhir di koneksi ini, lalu database default koneksi (bukan database sistem).
    fn default_target(&self) -> Option<String> {
        let known = |db: &str| self.databases.borrow().iter().find(|d| d.eq_ignore_ascii_case(db)).cloned();
        if let Some(last) = last_target(&self.conn.id).and_then(|l| known(&l)) {
            return Some(last);
        }
        let def = self.conn.database.trim();
        let system = system_databases(self.conn.engine).iter().any(|s| s.eq_ignore_ascii_case(def));
        if !def.is_empty() && !system {
            return Some(known(def).unwrap_or_else(|| def.to_string()));
        }
        None
    }

    /// Database yang diklik di sidebar jadi target (prioritas tertinggi).
    fn follow_sidebar(self: &Rc<Self>, db: &str) {
        if !uses_target(self.conn.engine) || (self.target.borrow().as_deref() == Some(db) && !self.target_manual.get()) {
            return;
        }
        *self.target.borrow_mut() = Some(db.to_string());
        self.target_manual.set(false);
        *self.notice.borrow_mut() = None;
        *self.advice.borrow_mut() = None;
        self.ensure_target_tables(db.to_string());
        self.render_target();
        self.render_notes();
    }

    /// Pilih target. `manual` = dipilih user (dropdown/saran/autocomplete): tidak ditimpa deteksi otomatis.
    fn set_target(self: &Rc<Self>, db: Option<String>, manual: bool) {
        let db = db.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
        self.target_manual.set(manual && db.is_some());
        *self.target.borrow_mut() = db.clone();
        *self.notice.borrow_mut() = None;
        if let Some(d) = db {
            self.ensure_target_tables(d);
        }
        self.render_target();
        self.update_advice(false);
    }

    /// Muat database yang bisa diakses + tabel semuanya (async; UI tetap responsif).
    fn load_catalog(self: &Rc<Self>, force: bool) {
        let Some(s) = self.session() else { return };
        if self.catalog_loading.replace(true) {
            return;
        }
        self.target_spin.set_visible(true);
        self.target_spin.set_spinning(true);
        let target = self.target.borrow().clone();
        let me = self.clone();
        glib::spawn_future_local(async move {
            let dbs = rt::run(async move {
                let dbs = s.accessible_databases().await.ok();
                // Target dulu, supaya autocomplete & deteksi untuk database terpilih cepat siap
                if let Some(t) = target
                    && (force || s.catalog_tables(t.clone()).is_empty())
                {
                    let _ = s.tables_in(t).await;
                }
                let _ = s.load_catalog(force).await;
                dbs
            })
            .await;
            *me.target_dbs.borrow_mut() = dbs.unwrap_or_else(|| me.databases.borrow().clone());
            me.catalog_loading.set(false);
            me.target_spin.set_spinning(false);
            me.target_spin.set_visible(false);
            me.update_advice(true);
        });
    }

    fn ensure_target_tables(self: &Rc<Self>, db: String) {
        let Some(s) = self.session() else { return };
        if !s.catalog_tables(db.clone()).is_empty() {
            return;
        }
        glib::spawn_future_local(async move {
            let _ = rt::run(async move { s.tables_in(db).await }).await;
        });
    }

    /// Deteksi target setelah user berhenti mengetik sebentar.
    fn schedule_advice(self: &Rc<Self>) {
        if let Some(id) = self.advice_timer.borrow_mut().take() {
            id.remove();
        }
        let w = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(Duration::from_millis(450), move || {
            if let Some(m) = w.upgrade() {
                m.advice_timer.borrow_mut().take();
                m.update_advice(true);
            }
        });
        *self.advice_timer.borrow_mut() = Some(id);
    }

    /// Baca isi query lalu terapkan aturan target. `apply` = boleh memindah target otomatis.
    fn update_advice(self: &Rc<Self>, apply: bool) {
        let Some(s) = self.session() else { return };
        let sql = self.sql_text();
        if sql.trim().is_empty() {
            *self.advice.borrow_mut() = None;
            *self.notice.borrow_mut() = None;
            self.render_notes();
            return;
        }
        let manual = self.target_manual.get();
        let mut a = s.sql_target(sql.clone(), self.target.borrow().clone(), manual);
        if apply && let Some(db) = a.database.clone() {
            let current = self.target.borrow().clone();
            if a.action == SqlTargetAction::AutoSwitch && !a.is_write && !manual && current.as_deref() != Some(db.as_str()) {
                *self.target.borrow_mut() = Some(db.clone());
                *self.notice.borrow_mut() = Some(tr!("Target diubah ke {} karena tabel {} ada di sana", db, a.table.clone().unwrap_or_default()));
                self.ensure_target_tables(db);
                a = s.sql_target(sql, self.target.borrow().clone(), manual);
                self.render_target();
            } else if a.action == SqlTargetAction::Explicit && current.is_none() {
                // Query menyebut database sendiri dan belum ada target: ikuti query
                *self.target.borrow_mut() = Some(db.clone());
                self.ensure_target_tables(db);
                self.render_target();
            }
        }
        *self.advice.borrow_mut() = Some(a);
        self.render_notes();
    }

    fn update_run_button(&self) {
        let ok = !uses_target(self.conn.engine) || self.target.borrow().is_some();
        self.run_btn.set_sensitive(ok);
        self.run_btn.set_tooltip_text(Some(&if ok { tr!("Ctrl+Enter untuk menjalankan") } else { tr!("Pilih database target dulu") }));
    }

    /// Tampilan dropdown target, status otomatis/manual, dan tombol Jalankan.
    fn render_target(&self) {
        let t = self.target.borrow().clone();
        match &t {
            Some(db) => {
                self.target_label.set_label(db);
                self.target_label.remove_css_class("dim-label");
            }
            None => {
                self.target_label.set_label(&tr!("Pilih database target…"));
                self.target_label.add_css_class("dim-label");
            }
        }
        self.target_mode.set_visible(t.is_some());
        self.target_mode.set_label(&if self.target_manual.get() { tr!("dipilih manual") } else { tr!("otomatis") });
        self.target_auto.set_visible(self.target_manual.get());
        self.update_run_button();
    }

    /// Info pindah otomatis, saran database lain, daftar kandidat, peringatan belum ada target.
    fn render_notes(self: &Rc<Self>) {
        while let Some(c) = self.notes.first_child() {
            self.notes.remove(&c);
        }
        let line = |icon: &str, text: &str, class: &str| {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let i = gtk::Image::from_icon_name(icon);
            i.add_css_class(class);
            i.set_valign(gtk::Align::Start);
            b.append(&i);
            let l = gtk::Label::builder().label(text).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build();
            l.add_css_class("djie-target-note");
            b.append(&l);
            b
        };
        let target = self.target.borrow().clone();
        if let Some(n) = self.notice.borrow().as_ref() {
            self.notes.append(&line("dialog-information-symbolic", n, "accent"));
        }
        if let Some(a) = self.advice.borrow().clone() {
            let table = a.table.clone().unwrap_or_default();
            match a.action {
                SqlTargetAction::Suggest => {
                    if let Some(db) = a.database.clone() {
                        let text = if a.is_write {
                            tr!("Tabel {} ada di database {}. Query ini mengubah data, jadi target tidak dipindah otomatis.", table, db)
                        } else {
                            tr!("Tabel {} tidak ada di {}, tapi ada di {}.", table, target.clone().unwrap_or_else(|| "—".into()), db)
                        };
                        let b = line("dialog-warning-symbolic", &text, "warning");
                        let use_it = gtk::Button::with_label(&tr!("Pakai {}", db));
                        use_it.add_css_class("small");
                        use_it.set_valign(gtk::Align::Center);
                        let me = self.clone();
                        use_it.connect_clicked(move |_| me.set_target(Some(db.clone()), true));
                        b.append(&use_it);
                        self.notes.append(&b);
                    }
                }
                SqlTargetAction::Choose => {
                    let b = gtk::Box::new(gtk::Orientation::Vertical, 4);
                    b.append(&line("view-list-symbolic", &tr!("Tabel {} ada di beberapa database. Pilih target:", table), if a.is_write { "warning" } else { "accent" }));
                    let flow = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(6).row_spacing(6).max_children_per_line(8).margin_start(24).build();
                    for c in a.candidates.iter().take(8) {
                        let btn = gtk::Button::with_label(c);
                        btn.add_css_class("small");
                        if target.as_deref() == Some(c.as_str()) {
                            btn.add_css_class("suggested-action");
                        }
                        let (me, c) = (self.clone(), c.clone());
                        btn.connect_clicked(move |_| me.set_target(Some(c.clone()), true));
                        flow.append(&btn);
                    }
                    b.append(&flow);
                    if a.candidates.len() > 8 {
                        let more = widgets::hint(&tr!("+{} lainnya — pilih lewat dropdown", a.candidates.len() - 8));
                        more.set_margin_start(24);
                        b.append(&more);
                    }
                    self.notes.append(&b);
                }
                SqlTargetAction::Explicit => {
                    if let Some(db) = a.database.as_ref().filter(|d| !target.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(d))) {
                        let l = line("dialog-information-symbolic", &tr!("Query menyebut database {} sendiri, jadi yang tertulis di query yang diikuti.", db), "dim-label");
                        self.notes.append(&l);
                    }
                }
                SqlTargetAction::Keep | SqlTargetAction::AutoSwitch => {}
            }
        }
        if target.is_none() {
            self.notes.append(&line("dialog-warning-symbolic", &tr!("Pilih database target sebelum menjalankan query."), "warning"));
        }
        self.notes.set_visible(self.notes.first_child().is_some());
    }

    /// Baris "Database [dropdown yang bisa dicari] otomatis/manual".
    fn target_bar(self: &Rc<Self>) -> gtk::Box {
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        bar.add_css_class("djie-target-bar");
        let icon = gtk::Image::from_icon_name("drive-multidisk-symbolic");
        icon.add_css_class("djie-target-icon");
        bar.append(&icon);
        let l = gtk::Label::new(Some(&tr!("Database")));
        l.add_css_class("heading");
        bar.append(&l);

        // Dropdown: tombol + popover berisi pencarian & daftar database
        let btn_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        btn_box.append(&self.target_label);
        btn_box.append(&gtk::Image::from_icon_name("pan-down-symbolic"));
        let search = gtk::SearchEntry::builder().placeholder_text(tr!("Cari database…")).build();
        let list = gtk::ListBox::new();
        list.add_css_class("navigation-sidebar");
        let empty = widgets::hint(&tr!("Tidak ada database"));
        empty.set_margin_top(10);
        list.set_placeholder(Some(&empty));
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.append(&search);
        list.set_width_request(300);
        pop_box.append(&gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).min_content_height(280).build());
        let pop = gtk::Popover::builder().child(&pop_box).build();
        let btn = gtk::MenuButton::builder().child(&btn_box).popover(&pop).tooltip_text(tr!("Database tempat query dijalankan")).build();
        bar.append(&btn);
        bar.append(&self.target_spin);
        self.target_spin.set_visible(false);
        bar.append(&self.target_mode);
        self.target_auto.add_css_class("flat");
        self.target_auto.add_css_class("small");
        self.target_auto.set_tooltip_text(Some(&tr!("Target boleh dipindah lagi berdasarkan tabel di query")));
        bar.append(&self.target_auto);

        let shown: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let fill = {
            let (me, list, search, shown) = (Rc::downgrade(self), list.clone(), search.clone(), shown.clone());
            move || {
                let Some(me) = me.upgrade() else { return };
                list.remove_all();
                let q = search.text().trim().to_lowercase();
                let all = if me.target_dbs.borrow().is_empty() { me.databases.borrow().clone() } else { me.target_dbs.borrow().clone() };
                let names: Vec<String> = all.into_iter().filter(|d| q.is_empty() || d.to_lowercase().contains(&q)).collect();
                let target = me.target.borrow().clone();
                for d in &names {
                    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                    row.append(&gtk::Label::builder().label(d).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build());
                    if target.as_deref() == Some(d.as_str()) {
                        row.append(&gtk::Image::from_icon_name("object-select-symbolic"));
                    }
                    list.append(&row);
                }
                *shown.borrow_mut() = names;
            }
        };
        let pick = {
            let (me, pop, shown) = (Rc::downgrade(self), pop.clone(), shown.clone());
            move |i: usize| {
                let Some(me) = me.upgrade() else { return };
                let Some(db) = shown.borrow().get(i).cloned() else { return };
                pop.popdown();
                me.set_target(Some(db), true);
            }
        };
        {
            let (fill, search) = (fill.clone(), search.clone());
            pop.connect_show(move |_| {
                search.set_text("");
                fill();
                search.grab_focus();
            });
        }
        {
            let fill = fill.clone();
            search.connect_search_changed(move |_| fill());
        }
        {
            let p = pick.clone();
            search.connect_activate(move |_| p(0));
        }
        {
            let list2 = list.clone();
            let keys = gtk::EventControllerKey::new();
            keys.connect_key_pressed(move |_, key, _, _| {
                if key == gdk::Key::Down
                    && let Some(r) = list2.row_at_index(0)
                {
                    r.grab_focus();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
            search.add_controller(keys);
        }
        list.connect_row_activated(move |_, row| pick(row.index() as usize));
        {
            let me = Rc::downgrade(self);
            self.target_auto.connect_clicked(move |_| {
                if let Some(m) = me.upgrade() {
                    m.target_manual.set(false);
                    m.render_target();
                    m.update_advice(true);
                }
            });
        }
        self.render_target();
        self.render_notes();
        bar
    }

    // ---- Autocomplete tabel (lintas database) ----

    fn setup_completion(self: &Rc<Self>) {
        self.ac_list.set_selection_mode(gtk::SelectionMode::Single);
        self.ac_list.add_css_class("djie-ac-list");
        self.ac_list.set_width_request(460);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&self.ac_list)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .max_content_height(280)
            .propagate_natural_height(true)
            .build();
        self.ac_pop.set_child(Some(&scroll));
        self.ac_pop.add_css_class("djie-ac");
        self.ac_pop.set_parent(&self.sql);
        {
            let pop = self.ac_pop.clone();
            self.sql.connect_destroy(move |_| pop.unparent());
        }
        {
            let me = Rc::downgrade(self);
            self.ac_list.connect_row_activated(move |_, row| {
                if let Some(m) = me.upgrade() {
                    m.ac_accept(row.index() as usize);
                }
            });
        }
        {
            let pop = self.ac_pop.clone();
            self.sql.connect_has_focus_notify(move |t| {
                if !t.has_focus() {
                    pop.popdown();
                }
            });
        }
        {
            // Kursor pindah (klik, panah kiri/kanan) → tutup
            let me = Rc::downgrade(self);
            self.sql.buffer().connect_cursor_position_notify(move |b| {
                if let Some(m) = me.upgrade()
                    && m.ac_pop.is_visible()
                {
                    let cur = b.cursor_position();
                    if cur < m.ac_start.get() || b.iter_at_offset(cur).ends_line() && b.iter_at_offset(cur).line() != b.iter_at_offset(m.ac_start.get()).line() {
                        m.ac_hide();
                    }
                }
            });
        }
    }

    fn ac_hide(&self) {
        if self.ac_pop.is_visible() {
            self.ac_pop.popdown();
        }
    }

    /// Kata nama tabel yang sedang diketik (sebelum kursor) dan teks sebelumnya di baris itu… sampai awal query.
    fn ac_word(&self) -> Option<(String, String, i32)> {
        let b = self.sql.buffer();
        let cursor = b.iter_at_mark(&b.get_insert());
        let before = b.text(&b.start_iter(), &cursor, false).to_string();
        let word: String = before.chars().rev().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<Vec<_>>().into_iter().rev().collect();
        let n = word.chars().count() as i32;
        let prefix: String = before.chars().take(before.chars().count() - n as usize).collect();
        Some((word, prefix, cursor.offset() - n))
    }

    /// Tampilkan daftar tabel yang cocok dengan kata di kursor. `force` (Ctrl+Spasi) = tanpa cek konteks.
    fn ac_update(self: &Rc<Self>, force: bool) {
        if self.ac_quiet.get() || !uses_target(self.conn.engine) {
            return;
        }
        let (Some(s), Some((word, prefix, start))) = (self.session(), self.ac_word()) else { return self.ac_hide() };
        let after_dot = prefix.ends_with('.');
        let context = force || after_dot || table_context(&prefix);
        if word.chars().count() < if force { 1 } else { 2 } || !context {
            return self.ac_hide();
        }
        let target = self.target.borrow().clone();
        let hits = s.catalog_search(word.clone(), target.clone(), 30);
        let exact_only = hits.len() == 1
            && hits[0].name.eq_ignore_ascii_case(&word)
            && target.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(&hits[0].database));
        if hits.is_empty() || exact_only {
            return self.ac_hide();
        }
        self.ac_start.set(start);
        self.ac_list.remove_all();
        for h in &hits {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.set_margin_start(2);
            row.set_margin_end(2);
            row.append(&gtk::Image::from_icon_name(if h.is_view { "view-reveal-symbolic" } else { "view-grid-symbolic" }));
            let plain = h.schema.is_empty() || matches!(h.schema.as_str(), "dbo" | "public") || h.schema.eq_ignore_ascii_case(&h.database);
            let name = if plain { h.name.clone() } else { format!("{}.{}", h.schema, h.name) };
            let l = gtk::Label::builder().label(name).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).max_width_chars(40).build();
            l.add_css_class("djie-mono");
            row.append(&l);
            let elsewhere = !target.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(&h.database));
            if elsewhere || h.duplicated {
                let p = gtk::Label::builder().label(&h.database).ellipsize(gtk::pango::EllipsizeMode::Middle).max_width_chars(20).build();
                p.add_css_class("djie-db-pill");
                if !elsewhere {
                    p.add_css_class("here");
                }
                p.set_valign(gtk::Align::Center);
                row.append(&p);
            }
            let rows = gtk::Label::new(Some(&h.rows.map(|r| r.to_string()).unwrap_or_default()));
            rows.add_css_class("djie-hint");
            rows.set_width_chars(7);
            rows.set_xalign(1.0);
            row.append(&rows);
            self.ac_list.append(&row);
        }
        *self.ac_hits.borrow_mut() = hits;
        self.ac_list.select_row(self.ac_list.row_at_index(0).as_ref());
        // Taruh di bawah awal kata
        let b = self.sql.buffer();
        let rect = self.sql.iter_location(&b.iter_at_offset(start));
        let (x, y) = self.sql.buffer_to_window_coords(gtk::TextWindowType::Widget, rect.x(), rect.y());
        self.ac_pop.set_pointing_to(Some(&gdk::Rectangle::new(x, y, 1, rect.height())));
        if !self.ac_pop.is_visible() {
            self.ac_pop.popup();
        }
    }

    /// Tab/Enter pilih, ↑↓ pindah, Esc tutup. `true` = tombol dipakai autocomplete.
    fn ac_key(self: &Rc<Self>, key: gdk::Key, mods: gdk::ModifierType) -> bool {
        if !self.ac_pop.is_visible() || mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK) {
            return false;
        }
        let n = self.ac_hits.borrow().len() as i32;
        let cur = self.ac_list.selected_row().map(|r| r.index()).unwrap_or(0);
        let select = |i: i32| {
            if let Some(r) = self.ac_list.row_at_index(i) {
                self.ac_list.select_row(Some(&r));
                // Gulir supaya baris terpilih terlihat
                if let Some(adj) = self.ac_list.adjustment()
                    && let Some(bounds) = r.compute_bounds(&self.ac_list)
                {
                    let (top, h) = (bounds.y() as f64, bounds.height() as f64);
                    if top < adj.value() {
                        adj.set_value(top);
                    } else if top + h > adj.value() + adj.page_size() {
                        adj.set_value(top + h - adj.page_size());
                    }
                }
            }
        };
        match key {
            gdk::Key::Down => select((cur + 1).min(n - 1)),
            gdk::Key::Up => select((cur - 1).max(0)),
            gdk::Key::Tab | gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Left_Tab => self.ac_accept(cur as usize),
            gdk::Key::Escape => self.ac_hide(),
            _ => return false,
        }
        true
    }

    /// Sisipkan nama tabel; bila tabelnya di database lain, target ikut pindah ke sana (manual).
    fn ac_accept(self: &Rc<Self>, i: usize) {
        let Some(h) = self.ac_hits.borrow().get(i).cloned() else { return };
        self.ac_hide();
        let b = self.sql.buffer();
        let start = self.ac_start.get();
        let mut s_it = b.iter_at_offset(start);
        let mut e_it = b.iter_at_mark(&b.get_insert());
        let after_dot = start > 0 && b.iter_at_offset(start - 1).char() == '.';
        let plain = h.schema.is_empty() || matches!(h.schema.as_str(), "dbo" | "public") || h.schema.eq_ignore_ascii_case(&h.database);
        let text = if after_dot || plain { h.name.clone() } else { format!("{}.{}", h.schema, h.name) };
        self.ac_quiet.set(true);
        b.begin_user_action();
        b.delete(&mut s_it, &mut e_it);
        b.insert(&mut s_it, &text);
        b.end_user_action();
        self.ac_quiet.set(false);
        let target = self.target.borrow().clone();
        if !target.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(&h.database)) {
            self.set_target(Some(h.database.clone()), true);
            *self.notice.borrow_mut() = Some(tr!("Target diubah ke {} karena tabel {} ada di sana", h.database, h.name));
            self.render_notes();
        }
    }
}

// ---- Tabel hasil ----

/// Grid hasil query: ColumnView dengan kolom dinamis, nilai NULL ditampilkan redup.
struct ResultGrid {
    root: gtk::ScrolledWindow,
    view: gtk::ColumnView,
    result: Rc<RefCell<Option<QueryResult>>>,
}

impl ResultGrid {
    fn new() -> Self {
        let view = gtk::ColumnView::builder().show_row_separators(true).show_column_separators(true).reorderable(false).build();
        view.add_css_class("data-table");
        let root = gtk::ScrolledWindow::builder().vexpand(true).child(&view).build();
        root.add_css_class("djie-card");
        root.add_css_class("djie-files-frame");
        ResultGrid { root, view, result: Rc::new(RefCell::new(None)) }
    }

    fn set(&self, r: &QueryResult) {
        while let Some(c) = self.view.columns().item(0).and_downcast::<gtk::ColumnViewColumn>() {
            self.view.remove_column(&c);
        }
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        for row in &r.rows {
            store.append(&glib::BoxedAnyObject::new(row.clone()));
        }
        for (i, name) in r.columns.iter().enumerate() {
            let f = gtk::SignalListItemFactory::new();
            f.connect_setup(|_, item| {
                let l = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(40).selectable(false).build();
                l.add_css_class("djie-mono");
                item.downcast_ref::<gtk::ListItem>().unwrap().set_child(Some(&l));
            });
            f.connect_bind(move |_, item| {
                let item = item.downcast_ref::<gtk::ListItem>().unwrap();
                let Some(obj) = item.item().and_downcast::<glib::BoxedAnyObject>() else { return };
                let row = obj.borrow::<Vec<Option<String>>>();
                let l = item.child().and_downcast::<gtk::Label>().unwrap();
                match row.get(i).cloned().flatten() {
                    Some(v) => {
                        l.set_label(&v.replace('\n', " ⏎ "));
                        l.remove_css_class("dim-label");
                        l.set_tooltip_text(if v.len() > 40 { Some(&v) } else { None });
                    }
                    None => {
                        l.set_label("NULL");
                        l.add_css_class("dim-label");
                        l.set_tooltip_text(None);
                    }
                }
            });
            let col = gtk::ColumnViewColumn::builder().title(name).factory(&f).resizable(true).build();
            self.view.append_column(&col);
        }
        self.view.set_model(Some(&gtk::NoSelection::new(Some(store))));
        *self.result.borrow_mut() = Some(r.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::table_context;

    #[test]
    fn completes_only_where_a_table_name_fits() {
        assert!(table_context("SELECT * FROM "));
        assert!(table_context("select a from x join "));
        assert!(table_context("UPDATE "));
        assert!(table_context("insert into "));
        assert!(table_context("SELECT * FROM a, "));
        assert!(!table_context("SELECT "));
        assert!(!table_context("SELECT * FROM t WHERE "));
        assert!(!table_context(""));
    }
}
