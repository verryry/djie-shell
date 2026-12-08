//! Server Lokal: web server (Apache / Nginx + PHP) dan database lokal (MySQL, PostgreSQL, MongoDB),
//! dikelola oleh core (`LocalStack`) — sama dengan macOS & Windows. Program diunduh sekali ke
//! folder data app; Apache memakai paket distro (apache2 / httpd) bila terpasang.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};

use adw::prelude::*;
use djie_core::{DbConnection, DbEngine, LocalStack, StackComponent, StackService, StackSettings, StackState};
use gtk::glib;

use crate::ctx::Ctx;
use crate::sftp::Progress;
use crate::{theme, widgets};

const GREEN: &str = "#4ADE80";

fn stack() -> Option<&'static Arc<LocalStack>> {
    static S: OnceLock<Option<Arc<LocalStack>>> = OnceLock::new();
    S.get_or_init(|| {
        let root = std::env::var("DJIE_STACK_ROOT").unwrap_or_else(|_| crate::config::data_dir().join("stack").to_string_lossy().into_owned());
        LocalStack::new(root).ok()
    })
    .as_ref()
}

/// Matikan semua layanan saat app ditutup agar tidak ada proses yang tertinggal.
pub fn stop_all() {
    if let Some(s) = stack() {
        s.stop_all();
    }
}

struct DbKind {
    id: &'static str,
    name: &'static str,
    color: &'static str,
    icon: &'static str,
    engine: DbEngine,
    user: &'static str,
}

const DB_KINDS: [DbKind; 3] = [
    DbKind { id: "mysql", name: "MySQL", color: "#00758F", icon: "drive-multidisk-symbolic", engine: DbEngine::Mysql, user: "root" },
    DbKind { id: "postgres", name: "PostgreSQL", color: "#336791", icon: "drive-harddisk-symbolic", engine: DbEngine::Postgres, user: "postgres" },
    DbKind { id: "mongodb", name: "MongoDB", color: "#13AA52", icon: "emoji-nature-symbolic", engine: DbEngine::Mongodb, user: "" },
];

fn db_note(id: &str) -> String {
    match id {
        "mysql" => tr!("User root, tanpa password"),
        "postgres" => tr!("User postgres, tanpa password"),
        _ => tr!("Tanpa autentikasi"),
    }
}

/// Baris komponen yang perlu diunduh: status / progress / tombol Unduh atau Batal.
struct CompRow {
    root: gtk::Box,
    icon: gtk::Image,
    title: gtk::Label,
    status: gtk::Label,
    bar: gtk::ProgressBar,
    download: gtk::Button,
    cancel: gtk::Button,
}

/// Tombol Start / Stop + dot status.
struct Power {
    button: gtk::Button,
    label: gtk::Label,
    icon: gtk::Image,
    spinner: gtk::Spinner,
    dot: gtk::Box,
    dot_label: gtk::Label,
}

struct DbCard {
    kind: &'static DbKind,
    card: gtk::Box,
    version: gtk::Label,
    comp: CompRow,
    controls: gtk::Box,
    port: gtk::SpinButton,
    addr: gtk::Label,
    open_db: gtk::Button,
    power: Power,
    remove: gtk::Button,
    error: gtk::Label,
}

struct Page {
    ctx: Ctx,
    error: gtk::Label,
    all_btn: gtk::Button,
    web_card: gtk::Box,
    web_sub: gtk::Label,
    web_power: Power,
    web_browser: gtk::Button,
    web_server: gtk::DropDown,
    web_port: gtk::SpinButton,
    doc_root: gtk::Label,
    doc_pick: gtk::Button,
    web_comp: CompRow,
    php_comp: CompRow,
    web_error: gtk::Label,
    dbs: Vec<DbCard>,
    components: RefCell<Vec<StackComponent>>,
    services: RefCell<Vec<StackService>>,
    settings: RefCell<StackSettings>,
    downloads: RefCell<HashMap<String, Arc<Progress>>>,
    /// Layanan yang sedang dinyalakan (false) / dihentikan (true).
    busy: RefCell<HashMap<String, bool>>,
    /// Sedang mengisi widget dari data (abaikan sinyal perubahan).
    filling: Cell<bool>,
}

fn power() -> Power {
    let button = gtk::Button::new();
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let icon = gtk::Image::from_icon_name("system-shutdown-symbolic");
    let spinner = gtk::Spinner::new();
    spinner.set_visible(false);
    let label = gtk::Label::new(Some(&tr!("Start")));
    b.append(&icon);
    b.append(&spinner);
    b.append(&label);
    b.set_halign(gtk::Align::Center);
    button.set_child(Some(&b));
    button.set_width_request(110);
    button.set_valign(gtk::Align::Center);
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    dot.set_valign(gtk::Align::Center);
    let dot_label = gtk::Label::new(None);
    dot_label.add_css_class("caption");
    Power { button, label, icon, spinner, dot, dot_label }
}

/// `busy`: Some(true) = sedang dihentikan, Some(false) = sedang dinyalakan.
fn set_power(p: &Power, running: bool, busy: Option<bool>, enabled: bool) {
    let stopping = busy.unwrap_or(running);
    let busy = busy.is_some();
    p.button.set_sensitive(enabled && !busy);
    p.spinner.set_visible(busy);
    p.spinner.set_spinning(busy);
    p.icon.set_visible(!busy);
    p.icon.set_icon_name(Some(if running { "media-playback-stop-symbolic" } else { "system-shutdown-symbolic" }));
    p.label.set_label(&if busy {
        if stopping { tr!("Menghentikan…") } else { tr!("Menyalakan…") }
    } else if running {
        tr!("Stop")
    } else {
        tr!("Start")
    });
    if running {
        p.button.remove_css_class("suggested-action");
    } else {
        p.button.add_css_class("suggested-action");
    }
    while let Some(c) = p.dot.first_child() {
        p.dot.remove(&c);
    }
    p.dot.append(&theme::dot(if running { GREEN } else { "#8A8F98" }, 7));
    p.dot_label.set_label(&if running { tr!("Berjalan") } else { tr!("Berhenti") });
    p.dot.append(&p.dot_label);
}

fn comp_row() -> CompRow {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    root.add_css_class("djie-comp");
    let icon = gtk::Image::from_icon_name("folder-download-symbolic");
    let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
    col.set_hexpand(true);
    let title = gtk::Label::builder().xalign(0.0).build();
    title.add_css_class("heading");
    let status = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(30).build();
    status.add_css_class("djie-hint");
    let bar = gtk::ProgressBar::new();
    bar.set_visible(false);
    col.append(&title);
    col.append(&bar);
    col.append(&status);
    let download = gtk::Button::builder().label(tr!("Unduh")).valign(gtk::Align::Center).build();
    let cancel = gtk::Button::builder().label(tr!("Batal")).valign(gtk::Align::Center).build();
    root.append(&icon);
    root.append(&col);
    root.append(&download);
    root.append(&cancel);
    CompRow { root, icon, title, status, bar, download, cancel }
}

fn fill_comp(r: &CompRow, c: Option<&StackComponent>, dl: Option<&Arc<Progress>>) {
    let Some(c) = c else {
        r.root.set_visible(false);
        return;
    };
    r.root.set_visible(true);
    let missing = c.state == StackState::NotInstalled || c.state == StackState::Installing;
    r.icon.set_icon_name(Some(if missing { "folder-download-symbolic" } else { "emblem-ok-symbolic" }));
    r.title.set_label(format!("{} {}", c.name, c.version).trim());
    r.bar.set_visible(dl.is_some());
    r.cancel.set_visible(dl.is_some());
    r.download.set_visible(dl.is_none() && missing);
    r.download.set_sensitive(c.available);
    if let Some(p) = dl {
        let (done, total, label) = p.state.lock().map(|s| s.clone()).unwrap_or_default();
        r.bar.set_fraction(if total > 0 { done as f64 / total as f64 } else { 0.0 });
        r.status.set_label(&if total > 1 {
            format!("{} · {} / {}", crate::i18n::msg(&label), widgets::bytes(done), widgets::bytes(total))
        } else if label.is_empty() {
            tr!("Menyiapkan unduhan…")
        } else {
            crate::i18n::msg(&label)
        });
    } else if c.system {
        r.status.set_label(&tr!("Bawaan sistem"));
    } else if !c.available {
        r.status.set_label(&if c.id == "apache" {
            tr!("Pasang paket apache2 (Debian/Ubuntu) atau httpd (Fedora/Arch) dari distro, atau pakai Nginx")
        } else {
            tr!("Belum tersedia untuk sistem ini")
        });
        r.status.set_tooltip_text(Some(&r.status.label()));
    } else if missing {
        r.status.set_label(&tr!("Belum diunduh · ±{} MB", c.size_mb));
    } else {
        r.status.set_label(&tr!("Terpasang"));
    }
}

fn icon_tile(icon: &str, color: &str, size: i32) -> gtk::Widget {
    theme::color_tile(color, icon, size).upcast()
}

fn error_label() -> gtk::Label {
    let l = gtk::Label::builder().xalign(0.0).wrap(true).max_width_chars(40).visible(false).build();
    l.add_css_class("warning");
    l.add_css_class("caption");
    l
}

fn port_spin() -> gtk::SpinButton {
    let s = gtk::SpinButton::with_range(1.0, 65535.0, 1.0);
    s.set_numeric(true);
    s.set_width_chars(6);
    s.set_valign(gtk::Align::Center);
    s
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let folder = gtk::Button::builder().icon_name("folder-open-symbolic").tooltip_text(tr!("Buka folder data & log")).build();
    let all_btn = gtk::Button::new();
    let (root, body) = crate::page::scaffold(&tr!("Server Lokal"), &tr!("Web server & database di komputermu — seperti MAMP, tanpa install manual"), &[folder.clone().upcast(), all_btn.clone().upcast()]);
    let Some(st) = stack() else {
        body.append(&adw::StatusPage::builder().icon_name("dialog-warning-symbolic").title(tr!("Server Lokal tidak bisa disiapkan")).build());
        return root;
    };
    {
        let c = ctx.clone();
        let path = st.root_path();
        folder.connect_clicked(move |_| c.open_url(&glib::filename_to_uri(&path, None).map(|u| u.to_string()).unwrap_or_default()));
    }
    let error = error_label();
    error.add_css_class("djie-card");
    body.append(&error);

    // ---- Kartu web ----
    let web_card = gtk::Box::new(gtk::Orientation::Vertical, 14);
    web_card.add_css_class("djie-card");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    head.append(&icon_tile("web-browser-symbolic", "#3FD0B4", 44));
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 2);
    titles.set_hexpand(true);
    titles.set_valign(gtk::Align::Center);
    let tline = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let t = gtk::Label::builder().label(tr!("Web server")).xalign(0.0).build();
    t.add_css_class("title-3");
    let web_power = power();
    tline.append(&t);
    tline.append(&web_power.dot);
    let web_sub = gtk::Label::builder().xalign(0.0).wrap(true).build();
    web_sub.add_css_class("djie-hint");
    titles.append(&tline);
    titles.append(&web_sub);
    head.append(&titles);
    let web_browser = gtk::Button::builder().label(tr!("Buka di browser")).valign(gtk::Align::Center).build();
    head.append(&web_browser);
    let menu_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let log_btn = gtk::Button::with_label(&tr!("Lihat log"));
    let proj_btn = gtk::Button::with_label(&tr!("Buka folder proyek"));
    for b in [&log_btn, &proj_btn] {
        b.add_css_class("flat");
        menu_box.append(b);
    }
    let pop = gtk::Popover::builder().child(&menu_box).build();
    let menu = gtk::MenuButton::builder().icon_name("view-more-symbolic").popover(&pop).valign(gtk::Align::Center).build();
    menu.add_css_class("flat");
    head.append(&menu);
    head.append(&web_power.button);
    web_card.append(&head);

    let cols = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    cols.set_homogeneous(true);
    let form = gtk::Grid::builder().row_spacing(10).column_spacing(12).build();
    let field = |row: i32, label: String, w: &gtk::Widget| {
        let l = gtk::Label::builder().label(label).xalign(1.0).build();
        l.add_css_class("djie-hint");
        form.attach(&l, 0, row, 1, 1);
        form.attach(w, 1, row, 1, 1);
    };
    let web_server = gtk::DropDown::from_strings(&["Apache", "Nginx"]);
    web_server.set_halign(gtk::Align::Start);
    let web_port = port_spin();
    web_port.set_halign(gtk::Align::Start);
    let root_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let doc_root = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).max_width_chars(28).hexpand(true).build();
    doc_root.add_css_class("monospace");
    let doc_pick = gtk::Button::with_label(&tr!("Pilih…"));
    root_box.append(&doc_root);
    root_box.append(&doc_pick);
    field(0, tr!("Web server"), web_server.upcast_ref());
    field(1, tr!("Port"), web_port.upcast_ref());
    field(2, tr!("Folder proyek"), root_box.upcast_ref());
    cols.append(&form);
    let comps = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let kh = gtk::Label::builder().label(tr!("KOMPONEN")).xalign(0.0).build();
    kh.add_css_class("djie-group");
    let web_comp = comp_row();
    let php_comp = comp_row();
    comps.append(&kh);
    comps.append(&web_comp.root);
    comps.append(&php_comp.root);
    cols.append(&comps);
    web_card.append(&cols);
    let web_error = error_label();
    web_card.append(&web_error);
    body.append(&web_card);

    // ---- Database ----
    let dh = gtk::Label::builder().label("DATABASE").xalign(0.0).margin_top(8).build();
    dh.add_css_class("djie-group");
    body.append(&dh);
    let flow = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).homogeneous(true).min_children_per_line(1).max_children_per_line(3).row_spacing(12).column_spacing(12).build();
    body.append(&flow);
    let mut dbs = Vec::new();
    for kind in DB_KINDS.iter() {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 12);
        card.add_css_class("djie-card");
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        head.append(&icon_tile(kind.icon, kind.color, 38));
        let tb = gtk::Box::new(gtk::Orientation::Vertical, 2);
        tb.set_hexpand(true);
        tb.set_valign(gtk::Align::Center);
        let name = gtk::Label::builder().label(kind.name).xalign(0.0).build();
        name.add_css_class("heading");
        let version = gtk::Label::builder().xalign(0.0).build();
        version.add_css_class("djie-hint");
        tb.append(&name);
        tb.append(&version);
        head.append(&tb);
        let power = power();
        head.append(&power.dot);
        let mb = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let log = gtk::Button::with_label(&tr!("Lihat log"));
        let remove = gtk::Button::with_label(&tr!("Hapus program…"));
        remove.add_css_class("error");
        for b in [&log, &remove] {
            b.add_css_class("flat");
            mb.append(b);
        }
        let pop = gtk::Popover::builder().child(&mb).build();
        let menu = gtk::MenuButton::builder().icon_name("view-more-symbolic").popover(&pop).valign(gtk::Align::Center).build();
        menu.add_css_class("flat");
        head.append(&menu);
        card.append(&head);
        let comp = comp_row();
        card.append(&comp.root);
        let controls = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let pr = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let pl = gtk::Label::new(Some(&tr!("Port")));
        pl.add_css_class("djie-hint");
        let port = port_spin();
        port.set_hexpand(true);
        port.set_halign(gtk::Align::Start);
        pr.append(&pl);
        pr.append(&port);
        pr.append(&power.button);
        controls.append(&pr);
        let addr = gtk::Label::builder().xalign(0.0).wrap(true).build();
        addr.add_css_class("djie-hint");
        controls.append(&addr);
        let open_db = gtk::Button::with_label(&tr!("Buka di Database"));
        controls.append(&open_db);
        card.append(&controls);
        let error = error_label();
        card.append(&error);
        flow.append(&card);
        {
            let (c, id, p) = (ctx.clone(), kind.id, pop.clone());
            log.connect_clicked(move |_| {
                p.popdown();
                show_log(&c, id);
            });
        }
        dbs.push(DbCard { kind, card, version, comp, controls, port, addr, open_db, power, remove, error });
        // `remove`, `open_db`, … dihubungkan setelah Page dibuat.
        let _ = &pop;
    }

    let page = Rc::new(Page {
        ctx: ctx.clone(),
        error,
        all_btn,
        web_card,
        web_sub,
        web_power,
        web_browser,
        web_server,
        web_port,
        doc_root,
        doc_pick,
        web_comp,
        php_comp,
        web_error,
        dbs,
        components: RefCell::new(Vec::new()),
        services: RefCell::new(Vec::new()),
        settings: RefCell::new(st.settings()),
        downloads: RefCell::new(HashMap::new()),
        busy: RefCell::new(HashMap::new()),
        filling: Cell::new(false),
    });

    // ---- Sinyal ----
    {
        let p = Rc::downgrade(&page);
        page.all_btn.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.toggle_all();
            }
        });
        let p = Rc::downgrade(&page);
        page.web_power.button.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.toggle("web");
            }
        });
        let p = Rc::downgrade(&page);
        page.web_browser.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.ctx.open_url(&format!("http://localhost:{}/", p.settings.borrow().web_port));
            }
        });
        let (c, pp) = (ctx.clone(), pop.clone());
        log_btn.connect_clicked(move |_| {
            pp.popdown();
            show_log(&c, "web");
        });
        let (p, pp) = (Rc::downgrade(&page), pop);
        proj_btn.connect_clicked(move |_| {
            pp.popdown();
            if let Some(p) = p.upgrade() {
                let dir = p.settings.borrow().doc_root.clone();
                let _ = std::fs::create_dir_all(&dir);
                p.ctx.open_url(&glib::filename_to_uri(&dir, None).map(|u| u.to_string()).unwrap_or_default());
            }
        });
        let p = Rc::downgrade(&page);
        page.web_server.connect_selected_notify(move |d| {
            if let Some(p) = p.upgrade().filter(|p| !p.filling.get()) {
                p.settings.borrow_mut().web_server = if d.selected() == 1 { "nginx".into() } else { "apache".into() };
                p.save();
            }
        });
        let p = Rc::downgrade(&page);
        page.web_port.connect_value_changed(move |s| {
            if let Some(p) = p.upgrade().filter(|p| !p.filling.get()) {
                p.settings.borrow_mut().web_port = s.value() as u16;
                p.save();
            }
        });
        let p = Rc::downgrade(&page);
        page.doc_pick.connect_clicked(move |_| {
            let Some(p) = p.upgrade() else { return };
            let d = gtk::FileDialog::builder().title(tr!("Folder proyek")).accept_label(tr!("Pilih")).build();
            d.set_initial_folder(Some(&gtk::gio::File::for_path(&p.settings.borrow().doc_root)));
            let p2 = p.clone();
            d.select_folder(Some(&p.ctx.window), gtk::gio::Cancellable::NONE, move |r| {
                if let Some(path) = r.ok().and_then(|f| f.path()) {
                    p2.settings.borrow_mut().doc_root = path.to_string_lossy().into_owned();
                    p2.save();
                }
            });
        });
        for (row, id) in [(&page.web_comp, None), (&page.php_comp, Some("php"))] {
            let p = Rc::downgrade(&page);
            row.download.connect_clicked(move |_| {
                if let Some(p) = p.upgrade() {
                    let id = id.map(str::to_string).unwrap_or_else(|| p.settings.borrow().web_server.clone());
                    p.install(&id);
                }
            });
            let p = Rc::downgrade(&page);
            row.cancel.connect_clicked(move |_| {
                if let Some(p) = p.upgrade() {
                    let id = id.map(str::to_string).unwrap_or_else(|| p.settings.borrow().web_server.clone());
                    if let Some(d) = p.downloads.borrow().get(&id) {
                        d.cancel.store(true, Ordering::Relaxed);
                    }
                }
            });
        }
        for (i, card) in page.dbs.iter().enumerate() {
            let id = card.kind.id;
            let p = Rc::downgrade(&page);
            card.comp.download.connect_clicked(move |_| {
                if let Some(p) = p.upgrade() {
                    p.install(id);
                }
            });
            let p = Rc::downgrade(&page);
            card.comp.cancel.connect_clicked(move |_| {
                if let Some(p) = p.upgrade()
                    && let Some(d) = p.downloads.borrow().get(id) {
                        d.cancel.store(true, Ordering::Relaxed);
                    }
            });
            let p = Rc::downgrade(&page);
            card.power.button.connect_clicked(move |_| {
                if let Some(p) = p.upgrade() {
                    p.toggle(id);
                }
            });
            let p = Rc::downgrade(&page);
            card.port.connect_value_changed(move |s| {
                if let Some(p) = p.upgrade().filter(|p| !p.filling.get()) {
                    let v = s.value() as u16;
                    {
                        let mut st = p.settings.borrow_mut();
                        match id {
                            "mysql" => st.mysql_port = v,
                            "postgres" => st.postgres_port = v,
                            _ => st.mongodb_port = v,
                        }
                    }
                    p.save();
                }
            });
            let p = Rc::downgrade(&page);
            card.open_db.connect_clicked(move |_| {
                if let Some(p) = p.upgrade() {
                    p.open_in_database(i);
                }
            });
            let p = Rc::downgrade(&page);
            card.remove.connect_clicked(move |b| {
                if let Some(pop) = b.ancestor(gtk::Popover::static_type()).and_downcast::<gtk::Popover>() {
                    pop.popdown();
                }
                if let Some(p) = p.upgrade() {
                    p.confirm_remove(i);
                }
            });
        }
    }

    // Perbarui berkala selama halaman tampil (layanan bisa berhenti sendiri; progress unduhan).
    let ticks = Rc::new(Cell::new(0u32));
    {
        // Timer memegang Page (halaman hidup selama jendela ada); sinyal lain cukup referensi lemah.
        let p = page.clone();
        let r = root.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(400), move || {
            if !r.is_mapped() {
                return glib::ControlFlow::Continue;
            }
            ticks.set(ticks.get() + 1);
            if ticks.get().is_multiple_of(5) || !p.downloads.borrow().is_empty() {
                p.refresh();
            }
            glib::ControlFlow::Continue
        });
        let p = Rc::downgrade(&page);
        root.connect_map(move |_| {
            if let Some(p) = p.upgrade() {
                p.refresh();
            }
        });
    }
    page.refresh();
    root
}

impl Page {
    fn st(&self) -> &'static Arc<LocalStack> {
        stack().expect("stack")
    }

    fn component(&self, id: &str) -> Option<StackComponent> {
        self.components.borrow().iter().find(|c| c.id == id).cloned()
    }

    fn service(&self, id: &str) -> Option<StackService> {
        self.services.borrow().iter().find(|s| s.id == id).cloned()
    }

    fn set_error(&self, e: Option<String>) {
        self.error.set_visible(e.is_some());
        self.error.set_label(&e.unwrap_or_default());
    }

    fn save(self: &Rc<Self>) {
        let s = self.settings.borrow().clone();
        match self.st().set_settings(s) {
            Ok(()) => self.set_error(None),
            Err(e) => {
                self.set_error(Some(crate::i18n::msg(&e.to_string())));
                *self.settings.borrow_mut() = self.st().settings();
            }
        }
        self.refresh();
    }

    fn refresh(self: &Rc<Self>) {
        let st = self.st();
        *self.components.borrow_mut() = st.components();
        *self.services.borrow_mut() = st.services();
        self.filling.set(true);
        let s = self.settings.borrow().clone();
        let dls = self.downloads.borrow().clone();
        let busy = self.busy.borrow().clone();

        let any_running = self.services.borrow().iter().any(|s| s.running);
        let any_ready = self.services.borrow().iter().any(|s| s.missing.is_empty());
        self.all_btn.set_label(&if any_running { tr!("Stop semua") } else { tr!("Start semua") });
        if any_running {
            self.all_btn.remove_css_class("suggested-action");
        } else {
            self.all_btn.add_css_class("suggested-action");
        }
        self.all_btn.set_sensitive(busy.is_empty() && (any_running || any_ready));

        // Web
        let web = self.service("web");
        let running = web.as_ref().is_some_and(|w| w.running);
        let server = if s.web_server == "nginx" { "Nginx" } else { "Apache" };
        self.web_sub.set_label(&if running {
            tr!("{} + PHP di localhost:{}", server, s.web_port)
        } else {
            tr!("Apache atau Nginx dengan PHP — untuk Laravel, WordPress, dan proyek PHP lain")
        });
        set_power(&self.web_power, running, busy.get("web").copied(), web.as_ref().is_some_and(|w| w.missing.is_empty()));
        self.web_browser.set_visible(running);
        self.web_server.set_selected(if s.web_server == "nginx" { 1 } else { 0 });
        self.web_server.set_sensitive(!running);
        if self.web_port.value() as u16 != s.web_port {
            self.web_port.set_value(s.web_port as f64);
        }
        self.web_port.set_sensitive(!running);
        let home = std::env::var("HOME").unwrap_or_default();
        let shown = if !home.is_empty() && s.doc_root.starts_with(&home) { format!("~{}", &s.doc_root[home.len()..]) } else { s.doc_root.clone() };
        self.doc_root.set_label(&shown);
        self.doc_root.set_tooltip_text(Some(&s.doc_root));
        self.doc_pick.set_sensitive(!running);
        fill_comp(&self.web_comp, self.component(&s.web_server).as_ref(), dls.get(&s.web_server));
        fill_comp(&self.php_comp, self.component("php").as_ref(), dls.get("php"));
        let werr = web.as_ref().and_then(|w| w.error.clone()).filter(|_| !running);
        self.web_error.set_visible(werr.is_some());
        self.web_error.set_label(&werr.map(|e| crate::i18n::msg(&e)).unwrap_or_default());
        if running {
            self.web_card.add_css_class("djie-running");
        } else {
            self.web_card.remove_css_class("djie-running");
        }

        // Database
        for card in &self.dbs {
            let id = card.kind.id;
            let svc = self.service(id);
            let comp = self.component(id);
            let running = svc.as_ref().is_some_and(|s| s.running);
            let installed = comp.as_ref().is_some_and(|c| c.state != StackState::NotInstalled && c.state != StackState::Installing);
            card.version.set_label(&comp.as_ref().map(|c| tr!("versi {}", c.version)).unwrap_or_default());
            card.power.dot.set_visible(installed);
            card.comp.root.set_visible(!installed);
            if !installed {
                fill_comp(&card.comp, comp.as_ref(), dls.get(id));
            }
            card.controls.set_visible(installed);
            set_power(&card.power, running, busy.get(id).copied(), true);
            let port = match id {
                "mysql" => s.mysql_port,
                "postgres" => s.postgres_port,
                _ => s.mongodb_port,
            };
            if card.port.value() as u16 != port {
                card.port.set_value(port as f64);
            }
            card.port.set_sensitive(!running);
            card.addr.set_label(&format!("127.0.0.1:{port} · {}", db_note(id)));
            card.open_db.set_visible(running);
            card.remove.set_visible(installed);
            card.remove.set_sensitive(!running);
            let e = svc.and_then(|s| s.error).filter(|_| !running);
            card.error.set_visible(e.is_some());
            card.error.set_label(&e.map(|e| crate::i18n::msg(&e)).unwrap_or_default());
            if running {
                card.card.add_css_class("djie-running");
            } else {
                card.card.remove_css_class("djie-running");
            }
        }
        self.filling.set(false);
    }

    fn install(self: &Rc<Self>, id: &str) {
        if self.downloads.borrow().contains_key(id) {
            return;
        }
        let prog = Arc::new(Progress::default());
        self.downloads.borrow_mut().insert(id.to_string(), prog.clone());
        self.refresh();
        let (p, id) = (self.clone(), id.to_string());
        glib::spawn_future_local(async move {
            let st = p.st().clone();
            let id2 = id.clone();
            let res = crate::rt::run(async move { st.install(id2, prog).await }).await;
            p.downloads.borrow_mut().remove(&id);
            match res {
                Ok(()) => p.set_error(None),
                Err(djie_core::CoreError::Cancelled) => {}
                Err(e) => p.set_error(Some(crate::i18n::msg(&e.to_string()))),
            }
            p.refresh();
        });
    }

    fn toggle(self: &Rc<Self>, service: &str) {
        if self.busy.borrow().contains_key(service) {
            return;
        }
        let running = self.service(service).is_some_and(|s| s.running);
        self.busy.borrow_mut().insert(service.to_string(), running);
        self.refresh();
        let (p, service) = (self.clone(), service.to_string());
        glib::spawn_future_local(async move {
            let st = p.st().clone();
            let s2 = service.clone();
            // Error menyala/berhenti tampil di kartu layanannya (StackService.error).
            let _ = crate::rt::run(async move { if running { st.stop(s2).await } else { st.start(s2).await } }).await;
            p.busy.borrow_mut().remove(&service);
            p.refresh();
        });
    }

    fn toggle_all(self: &Rc<Self>) {
        let services = self.services.borrow().clone();
        let any_running = services.iter().any(|s| s.running);
        let ids: Vec<String> = services.iter().filter(|s| if any_running { s.running } else { s.missing.is_empty() }).map(|s| s.id.clone()).collect();
        let p = self.clone();
        glib::spawn_future_local(async move {
            for id in ids {
                p.busy.borrow_mut().insert(id.clone(), any_running);
                p.refresh();
                let st = p.st().clone();
                let s2 = id.clone();
                let _ = crate::rt::run(async move { if any_running { st.stop(s2).await } else { st.start(s2).await } }).await;
                p.busy.borrow_mut().remove(&id);
                p.refresh();
            }
        });
    }

    fn confirm_remove(self: &Rc<Self>, i: usize) {
        let kind = self.dbs[i].kind;
        let d = adw::AlertDialog::new(Some(&tr!("Hapus program {}?", kind.name)), Some(&tr!("Program dihapus dari komputermu. Data database tetap disimpan dan dipakai lagi saat diunduh ulang.")));
        d.add_responses(&[("cancel", &tr!("Batal")), ("remove", &tr!("Hapus program"))]);
        d.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        let p = self.clone();
        d.connect_response(None, move |_, r| {
            if r == "remove" {
                match p.st().uninstall(kind.id.to_string()) {
                    Ok(()) => p.set_error(None),
                    Err(e) => p.set_error(Some(crate::i18n::msg(&e.to_string()))),
                }
                p.refresh();
            }
        });
        d.present(Some(&self.ctx.window));
    }

    /// Simpan koneksi "Lokal · <DB>" (sekali) lalu buka di tab Database.
    fn open_in_database(self: &Rc<Self>, i: usize) {
        let kind = self.dbs[i].kind;
        let Some(v) = self.ctx.vault() else { return };
        let Some(port) = self.service(kind.id).map(|s| s.port) else { return };
        let label = tr!("Lokal · {}", kind.name);
        let find = |v: &djie_core::Vault| v.databases().into_iter().find(|d| d.label == label && d.host == "127.0.0.1");
        let mut conn = find(&v).unwrap_or(DbConnection {
            id: String::new(),
            label: label.clone(),
            engine: kind.engine,
            host: "127.0.0.1".into(),
            port,
            username: kind.user.into(),
            password: None,
            database: String::new(),
            file_path: String::new(),
            tls: false,
            ssh_host_id: None,
            color: kind.color.into(),
            updated_at: 0,
            deleted: false,
        });
        if conn.port != port || conn.id.is_empty() {
            conn.port = port;
            if let Err(e) = v.upsert_database(conn.clone()) {
                self.ctx.error(crate::i18n::msg(&e.to_string()));
                return;
            }
            conn = find(&v).unwrap_or(conn);
            self.ctx.changed();
        }
        crate::database::open(&self.ctx, &conn);
    }
}

fn show_log(ctx: &Ctx, service: &str) {
    let Some(st) = stack() else { return };
    let title = tr!("Log {}", if service == "web" { "web server" } else { service });
    let dialog = adw::Dialog::builder().title(&title).content_width(680).content_height(480).build();
    let view = gtk::TextView::builder().editable(false).monospace(true).wrap_mode(gtk::WrapMode::WordChar).top_margin(10).bottom_margin(10).left_margin(10).right_margin(10).build();
    let fill = {
        let (view, service) = (view.clone(), service.to_string());
        move || {
            let t = st.log_tail(service.clone(), 200);
            let t = if t.trim().is_empty() { tr!("Belum ada log.") } else { t };
            view.buffer().set_text(&t);
            let mut end = view.buffer().end_iter();
            view.scroll_to_iter(&mut end, 0.0, false, 0.0, 1.0);
        }
    };
    fill();
    let tv = adw::ToolbarView::new();
    let hb = adw::HeaderBar::new();
    let reload = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr!("Muat ulang")).build();
    reload.connect_clicked(move |_| fill());
    hb.pack_start(&reload);
    tv.add_top_bar(&hb);
    tv.set_content(Some(&gtk::ScrolledWindow::builder().child(&view).vexpand(true).build()));
    dialog.set_child(Some(&tv));
    dialog.present(Some(&ctx.window));
}
