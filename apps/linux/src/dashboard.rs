//! Dashboard: semua server dalam satu layar — CPU, RAM, disk, uptime, jaringan; tiap 5 detik.
//! Satu ServerMonitor per host. Server offline dicoba ulang tiap 20 detik. Notifikasi desktop (opsional)
//! saat server mati / pulih dan saat CPU, RAM, atau disk melewati 90%.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use djie_core::{Host, ServerMonitor, ServerSample};
use gtk::{gio, glib};

use crate::ctx::{self, Ctx};
use crate::widgets::{self, Chart, Meter};
use crate::{rt, theme};

const INTERVAL: Duration = Duration::from_secs(5);
const RETRY: Duration = Duration::from_secs(20);
const SPARK: usize = 30;

#[derive(Clone, PartialEq)]
enum State {
    Connecting,
    Online,
    Offline(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Attention,
    Offline,
}

/// Satu server di Dashboard.
struct Tile {
    host: Host,
    state: RefCell<State>,
    os: RefCell<String>,
    sample: RefCell<Option<ServerSample>>,
    cpu: RefCell<Vec<f64>>,
    net: Cell<(f64, f64)>,
    prev: RefCell<Option<(ServerSample, Instant)>>,
    was_online: Cell<bool>,
    alerting: RefCell<HashSet<String>>,
    /// Flag loop pemantau yang sedang jalan (diganti tiap loop baru).
    alive: RefCell<Rc<Cell<bool>>>,
    monitor: RefCell<Option<Arc<ServerMonitor>>>,
    // Widget
    card: gtk::Box,
    /// Pembungkus di FlowBox (membatasi lebar kartu).
    outer: adw::Clamp,
    status: gtk::Label,
    sub: gtk::Label,
    cpu_v: gtk::Label,
    spark: Chart,
    ram_v: gtk::Label,
    ram_m: Meter,
    disk_v: gtk::Label,
    disk_m: Meter,
    foot: gtk::Label,
    body: gtk::Box,
    offline_msg: gtk::Label,
}

impl Tile {
    fn cpu_now(&self) -> f64 {
        let c = self.cpu.borrow();
        let tail: Vec<f64> = c.iter().rev().take(3).cloned().collect();
        if tail.is_empty() { 0.0 } else { tail.iter().sum::<f64>() / tail.len() as f64 }
    }

    fn mem_f(&self) -> f64 {
        self.sample.borrow().as_ref().map(|s| widgets::fraction(s.mem_used_bytes, s.mem_total_bytes)).unwrap_or(0.0)
    }

    fn disk_f(&self) -> f64 {
        self.sample.borrow().as_ref().map(|s| widgets::fraction(s.disk_used_bytes, s.disk_total_bytes)).unwrap_or(0.0)
    }

    fn online(&self) -> bool {
        *self.state.borrow() == State::Online
    }

    fn offline(&self) -> bool {
        matches!(*self.state.borrow(), State::Offline(_))
    }

    fn critical(&self) -> bool {
        self.online() && (self.cpu_now() >= 90.0 || self.mem_f() >= 0.9 || self.disk_f() >= 0.9)
    }

    fn needs_attention(&self) -> bool {
        self.offline() || self.critical()
    }

    fn issues(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.online() {
            return out;
        }
        if self.cpu_now() >= 90.0 {
            out.push(tr!("CPU {}%", self.cpu_now().round() as u32));
        }
        if self.mem_f() >= 0.9 {
            out.push(tr!("RAM {}%", (self.mem_f() * 100.0).round() as u32));
        }
        if self.disk_f() >= 0.9 {
            out.push(tr!("Disk {}%", (self.disk_f() * 100.0).round() as u32));
        }
        out
    }

    fn render(&self) {
        let st = self.state.borrow().clone();
        for c in ["online", "offline", "warn"] {
            self.status.remove_css_class(c);
        }
        match &st {
            State::Connecting => self.status.set_label(&tr!("Menghubungkan…")),
            State::Online => {
                let issues = self.issues();
                if issues.is_empty() {
                    self.status.set_label(&tr!("Online"));
                    self.status.add_css_class("online");
                } else {
                    self.status.set_label(&issues.join(" · "));
                    self.status.add_css_class("warn");
                }
            }
            State::Offline(_) => {
                self.status.set_label(&tr!("Offline"));
                self.status.add_css_class("offline");
            }
        }
        let os = self.os.borrow().clone();
        let addr = ctx::host_address(&self.host, false);
        self.sub.set_label(&if os.is_empty() { addr } else { format!("{os} · {addr}") });
        self.body.set_visible(!matches!(st, State::Offline(_)));
        self.offline_msg.set_visible(matches!(st, State::Offline(_)));
        if let State::Offline(m) = &st {
            self.offline_msg.set_label(&format!("{}\n{}", tr!("Tidak bisa dihubungi"), m));
        }
        if self.critical() || self.offline() { self.card.add_css_class("djie-card-alert") } else { self.card.remove_css_class("djie-card-alert") }

        if let Some(s) = self.sample.borrow().as_ref() {
            self.cpu_v.set_label(&format!("{:.0}%", self.cpu_now()));
            let mf = self.mem_f();
            self.ram_v.set_label(&format!("{:.0}% · {}", mf * 100.0, widgets::bytes(s.mem_used_bytes)));
            self.ram_m.set(mf);
            let df = self.disk_f();
            self.disk_v.set_label(&format!("{:.0}% · {}", df * 100.0, widgets::bytes(s.disk_total_bytes)));
            self.disk_m.set(df);
            let (rx, tx) = self.net.get();
            self.foot.set_label(&format!("{} · load {:.2}\n↓ {}  ↑ {}", widgets::uptime_short(s.uptime_secs), s.load1, widgets::rate(rx), widgets::rate(tx)));
        }
    }
}

struct Dash {
    ctx: std::rc::Weak<crate::ctx::App>,
    tiles: RefCell<Vec<Rc<Tile>>>,
    flow: gtk::FlowBox,
    empty: adw::StatusPage,
    no_match: adw::StatusPage,
    stats: [gtk::Label; 4],
    filter: Cell<Filter>,
    query: RefCell<String>,
    started: Cell<bool>,
    notify: Cell<bool>,
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    // ---- Header ----
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    header.set_margin_top(20);
    header.set_margin_start(24);
    header.set_margin_end(24);
    header.set_margin_bottom(12);
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 2);
    titles.set_hexpand(true);
    let t = gtk::Label::builder().label("Dashboard").xalign(0.0).build();
    t.add_css_class("djie-title");
    let s = gtk::Label::builder().label(tr!("Semua server dalam satu layar — CPU, RAM, disk & uptime, diperbarui tiap 5 detik")).xalign(0.0).wrap(true).build();
    s.add_css_class("djie-muted");
    titles.append(&t);
    titles.append(&s);
    header.append(&titles);
    let search = gtk::SearchEntry::builder().placeholder_text(tr!("Cari server, OS, grup…")).width_chars(18).valign(gtk::Align::Center).build();
    header.append(&search);
    let notify = gtk::ToggleButton::builder()
        .valign(gtk::Align::Center)
        .tooltip_text(tr!("Nyalakan notifikasi: pantau terus di latar belakang, beri tahu saat server mati atau CPU/RAM/disk di atas 90%"))
        .build();
    notify.set_child(Some(&adw::ButtonContent::builder().icon_name("preferences-system-notifications-symbolic").label(tr!("Notifikasi")).build()));
    let run = gtk::Button::builder().valign(gtk::Align::Center).tooltip_text(tr!("Jalankan satu perintah di banyak server sekaligus, hasilnya per server")).build();
    run.set_child(Some(&adw::ButtonContent::builder().icon_name("utilities-terminal-symbolic").label(tr!("Jalankan perintah")).build()));
    {
        let c = ctx.clone();
        run.connect_clicked(move |_| crate::run_many::open(&c, None));
    }
    header.append(&run);
    let split = gtk::Button::builder().valign(gtk::Align::Center).icon_name("view-grid-symbolic").tooltip_text(tr!("Split & broadcast")).build();
    {
        let c = ctx.clone();
        split.connect_clicked(move |_| crate::hosts::split_dialog(&c));
    }
    header.append(&split);
    header.append(&notify);
    let retry = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr!("Coba lagi semua server yang offline")).valign(gtk::Align::Center).build();
    header.append(&retry);
    root.append(&header);

    // ---- Ringkasan ----
    let summary = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    summary.set_homogeneous(true);
    summary.set_margin_start(24);
    summary.set_margin_end(24);
    let mk = |title: String, color: &str| {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
        b.add_css_class("djie-card");
        let v = gtk::Label::builder().label("—").xalign(0.0).build();
        v.add_css_class("djie-stat");
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        head.append(&theme::dot(color, 7));
        head.append(&widgets::hint(&title));
        b.append(&head);
        b.append(&v);
        summary.append(&b);
        v
    };
    let stats = [
        mk(tr!("Online"), "#4ADE80"),
        mk(tr!("Perlu perhatian"), "#F0616D"),
        mk(tr!("CPU rata-rata"), "#3FD0B4"),
        mk(tr!("RAM terpakai"), "#9D7CF2"),
    ];
    root.append(&summary);

    // ---- Filter ----
    let filters = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    filters.add_css_class("linked");
    filters.set_margin_start(24);
    filters.set_margin_top(14);
    filters.set_halign(gtk::Align::Start);
    let f_all = gtk::ToggleButton::with_label(&tr!("Semua"));
    let f_att = gtk::ToggleButton::with_label(&tr!("Perlu perhatian"));
    let f_off = gtk::ToggleButton::with_label(&tr!("Offline"));
    f_att.set_group(Some(&f_all));
    f_off.set_group(Some(&f_all));
    f_all.set_active(true);
    filters.append(&f_all);
    filters.append(&f_att);
    filters.append(&f_off);
    root.append(&filters);

    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(false)
        .min_children_per_line(1)
        .max_children_per_line(5)
        .row_spacing(12)
        .column_spacing(12)
        .valign(gtk::Align::Start)
        .build();
    let empty = adw::StatusPage::builder()
        .icon_name("preferences-system-details-symbolic")
        .title(tr!("Belum ada server"))
        .description(tr!("Tambahkan host di menu Hosts — semua server langsung tampil di sini lengkap dengan pemakaian CPU, RAM, dan disk."))
        .vexpand(true)
        .visible(false)
        .build();
    let no_match = adw::StatusPage::builder().icon_name("system-search-symbolic").title(tr!("Tidak ada server yang cocok.")).visible(false).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_margin_start(24);
    body.set_margin_end(24);
    body.set_margin_top(12);
    body.set_margin_bottom(24);
    body.append(&flow);
    body.append(&empty);
    body.append(&no_match);
    root.append(&gtk::ScrolledWindow::builder().vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).child(&body).build());

    let dash = Rc::new(Dash {
        ctx: Rc::downgrade(ctx),
        tiles: RefCell::new(Vec::new()),
        flow: flow.clone(),
        empty,
        no_match,
        stats,
        filter: Cell::new(Filter::All),
        query: RefCell::new(String::new()),
        started: Cell::new(false),
        notify: Cell::new(false),
    });

    for (b, f) in [(f_all, Filter::All), (f_att, Filter::Attention), (f_off, Filter::Offline)] {
        let d = dash.clone();
        b.connect_toggled(move |b| {
            if b.is_active() {
                d.filter.set(f);
                d.apply_filter();
            }
        });
    }
    {
        let d = dash.clone();
        search.connect_search_changed(move |s| {
            *d.query.borrow_mut() = s.text().to_lowercase();
            d.apply_filter();
        });
    }
    {
        let d = dash.clone();
        notify.connect_toggled(move |b| {
            d.notify.set(b.is_active());
            b.set_tooltip_text(Some(&if b.is_active() {
                tr!("Dashboard terus memantau di latar belakang dan memberi notifikasi saat server mati atau CPU/RAM/disk di atas 90%. Klik untuk mematikan.")
            } else {
                tr!("Nyalakan notifikasi: pantau terus di latar belakang, beri tahu saat server mati atau CPU/RAM/disk di atas 90%")
            }));
            if b.is_active() {
                d.start();
            }
        });
    }
    {
        let d = dash.clone();
        retry.connect_clicked(move |_| d.retry_offline());
    }
    // Mulai memantau saat halaman Dashboard pertama kali dibuka
    {
        let d = dash.clone();
        ctx.pages.connect_visible_child_name_notify(move |s| {
            if s.visible_child_name().as_deref() == Some("dashboard") {
                d.start();
            }
        });
    }
    {
        let d = dash.clone();
        ctx.on_change(move || d.reconcile());
    }
    root.upcast()
}

impl Dash {
    fn ctx(&self) -> Option<Ctx> {
        self.ctx.upgrade()
    }

    fn start(self: &Rc<Self>) {
        if !self.started.replace(true) {
            self.reconcile();
        }
    }

    /// Samakan kartu dengan daftar host (tambah / hapus / mulai ulang yang diedit).
    fn reconcile(self: &Rc<Self>) {
        let Some(ctx) = self.ctx() else { return };
        let hosts = ctx.hosts();
        let locked = ctx.vault().is_none();
        let mut tiles = self.tiles.borrow_mut();
        tiles.retain(|t| {
            let keep = !locked && hosts.iter().any(|h| h.id == t.host.id && h.updated_at == t.host.updated_at);
            if !keep {
                stop(t);
                if let Some(p) = t.outer.parent() {
                    self.flow.remove(&p);
                }
            }
            keep
        });
        if self.started.get() && !locked {
            for h in &hosts {
                if tiles.iter().any(|t| t.host.id == h.id) {
                    continue;
                }
                let t = new_tile(&ctx, h);
                self.flow.append(&t.outer);
                start_tile(self, &t);
                tiles.push(t);
            }
        }
        if locked {
            self.started.set(false);
        }
        drop(tiles);
        self.empty.set_visible(hosts.is_empty());
        self.apply_filter();
        self.update_summary();
    }

    fn apply_filter(&self) {
        let q = self.query.borrow().clone();
        let mut shown = 0;
        for t in self.tiles.borrow().iter() {
            let hay = format!("{} {} {} {}", ctx::host_title(&t.host), t.host.hostname, t.os.borrow(), t.host.group.clone().unwrap_or_default()).to_lowercase();
            let ok = (q.is_empty() || hay.contains(&q))
                && match self.filter.get() {
                    Filter::All => true,
                    Filter::Attention => t.needs_attention(),
                    Filter::Offline => t.offline(),
                };
            if let Some(p) = t.outer.parent() {
                p.set_visible(ok);
            }
            if ok {
                shown += 1;
            }
        }
        let has = !self.tiles.borrow().is_empty();
        self.no_match.set_visible(has && shown == 0);
        if has && shown == 0 && self.filter.get() == Filter::Attention && q.is_empty() {
            self.no_match.set_title(&tr!("Semua server sehat 🎉"));
        } else {
            self.no_match.set_title(&tr!("Tidak ada server yang cocok."));
        }
    }

    fn update_summary(&self) {
        let tiles = self.tiles.borrow();
        let online: Vec<&Rc<Tile>> = tiles.iter().filter(|t| t.online()).collect();
        self.stats[0].set_label(&format!("{} / {}", online.len(), tiles.len()));
        self.stats[1].set_label(&tiles.iter().filter(|t| t.needs_attention()).count().to_string());
        if online.is_empty() {
            self.stats[2].set_label("—");
            self.stats[3].set_label("—");
        } else {
            let avg = online.iter().map(|t| t.cpu_now()).sum::<f64>() / online.len() as f64;
            self.stats[2].set_label(&format!("{avg:.0}%"));
            let (used, total) = online.iter().filter_map(|t| t.sample.borrow().as_ref().map(|s| (s.mem_used_bytes, s.mem_total_bytes))).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
            self.stats[3].set_label(&format!("{} / {}", widgets::bytes(used), widgets::bytes(total)));
        }
    }

    fn retry_offline(self: &Rc<Self>) {
        let offline: Vec<Rc<Tile>> = self.tiles.borrow().iter().filter(|t| t.offline()).cloned().collect();
        for t in offline {
            stop(&t);
            *t.state.borrow_mut() = State::Connecting;
            t.render();
            start_tile(self, &t);
        }
    }

    fn alert(&self, title: &str, body: &str, id: &str) {
        if !self.notify.get() {
            return;
        }
        let Some(ctx) = self.ctx() else { return };
        let Some(app) = ctx.window.application() else { return };
        let n = gio::Notification::new(title);
        n.set_body(Some(body));
        n.set_default_action("app.show-dashboard");
        app.send_notification(Some(id), &n);
    }
}

fn new_tile(ctx: &Ctx, h: &Host) -> Rc<Tile> {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("djie-card");
    card.set_width_request(260);

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    top.append(&theme::color_tile(&h.color, "network-server-symbolic", 36));
    let names = gtk::Box::new(gtk::Orientation::Vertical, 2);
    names.set_hexpand(true);
    names.set_valign(gtk::Align::Center);
    let t = gtk::Label::builder().label(ctx::host_title(h)).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
    t.add_css_class("djie-card-title");
    let sub = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
    sub.add_css_class("djie-card-addr");
    names.append(&t);
    names.append(&sub);
    top.append(&names);
    let status = gtk::Label::new(Some(&tr!("Menghubungkan…")));
    status.add_css_class("djie-chip");
    status.set_valign(gtk::Align::Start);
    top.append(&status);
    card.append(&top);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let row = |label: &str| {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let l = gtk::Label::builder().label(label).xalign(0.0).hexpand(true).build();
        l.add_css_class("djie-hint");
        let v = gtk::Label::builder().label("—").xalign(1.0).build();
        v.add_css_class("djie-card-addr");
        b.append(&l);
        b.append(&v);
        (b, v)
    };
    let (cpu_row, cpu_v) = row("CPU");
    let spark = Chart::new(&["#3FD0B4"], SPARK, 34, Some(100.0), true);
    body.append(&cpu_row);
    body.append(&spark.area);
    let (ram_row, ram_v) = row("RAM");
    let ram_m = Meter::new("#9D7CF2");
    body.append(&ram_row);
    body.append(&ram_m.area);
    let (disk_row, disk_v) = row(&tr!("Disk"));
    let disk_m = Meter::new("#3FD0B4");
    body.append(&disk_row);
    body.append(&disk_m.area);
    let foot = widgets::hint("");
    foot.set_lines(2);
    foot.add_css_class("djie-mono");
    body.append(&foot);
    card.append(&body);

    let offline_msg = gtk::Label::builder().wrap(true).max_width_chars(30).xalign(0.0).visible(false).build();
    offline_msg.add_css_class("djie-hint");
    card.append(&offline_msg);

    // Aksi
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let term = gtk::Button::builder().icon_name("utilities-terminal-symbolic").tooltip_text(tr!("Buka terminal")).build();
    term.add_css_class("flat");
    let info = gtk::Button::builder().icon_name("preferences-system-details-symbolic").tooltip_text(tr!("Info server")).build();
    info.add_css_class("flat");
    let sftp = gtk::Button::builder().icon_name("folder-remote-symbolic").tooltip_text(tr!("Buka SFTP")).build();
    sftp.add_css_class("flat");
    let admin = gtk::Button::builder().icon_name("applications-system-symbolic").tooltip_text(tr!("Kelola Server")).build();
    admin.add_css_class("flat");
    let docker = gtk::Button::builder().icon_name("package-x-generic-symbolic").tooltip_text("Docker").build();
    docker.add_css_class("flat");
    for b in [&term, &info, &sftp, &admin, &docker] {
        actions.append(b);
    }
    card.append(&actions);
    {
        let (c, host) = (ctx.clone(), h.clone());
        term.connect_clicked(move |_| crate::terminal::open_host(&c, &host, None));
        let (c, host) = (ctx.clone(), h.clone());
        info.connect_clicked(move |_| crate::server_info::open(&c, &host));
        let (c, host) = (ctx.clone(), h.clone());
        sftp.connect_clicked(move |_| crate::sftp::open(&c, &host));
        let (c, host) = (ctx.clone(), h.clone());
        admin.connect_clicked(move |_| crate::admin::open(&c, &host));
        let (c, host) = (ctx.clone(), h.clone());
        docker.connect_clicked(move |_| crate::docker::open_for(&c, &host));
    }

    let outer = adw::Clamp::builder().maximum_size(290).child(&card).build();
    let tile = Rc::new(Tile {
        host: h.clone(),
        state: RefCell::new(State::Connecting),
        os: RefCell::new(String::new()),
        sample: RefCell::new(None),
        cpu: RefCell::new(Vec::new()),
        net: Cell::new((0.0, 0.0)),
        prev: RefCell::new(None),
        was_online: Cell::new(false),
        alerting: RefCell::new(HashSet::new()),
        alive: RefCell::new(Rc::new(Cell::new(false))),
        monitor: RefCell::new(None),
        card,
        outer,
        status,
        sub,
        cpu_v,
        spark,
        ram_v,
        ram_m,
        disk_v,
        disk_m,
        foot,
        body,
        offline_msg,
    });
    tile.render();
    tile
}

fn stop(t: &Tile) {
    t.alive.borrow().set(false);
    if let Some(m) = t.monitor.borrow_mut().take() {
        rt::runtime().spawn(async move { m.close().await });
    }
}

fn start_tile(dash: &Rc<Dash>, t: &Rc<Tile>) {
    let Some(ctx) = dash.ctx() else { return };
    let (jump, target) = ctx.targets(&t.host);
    let alive = Rc::new(Cell::new(true));
    // Ganti flag lama (loop sebelumnya berhenti sendiri)
    let tile = t.clone();
    tile.alive.replace(alive.clone()).set(false);
    let dash = Rc::downgrade(dash);
    glib::spawn_future_local(async move {
        while alive.get() {
            let (j, tg) = (jump.clone(), target.clone());
            let res = rt::run(async move {
                let m = ServerMonitor::connect_via(j, tg).await?;
                let info = m.info().await.ok();
                Ok::<_, djie_core::CoreError>((m, info))
            })
            .await;
            if !alive.get() {
                if let Ok((m, _)) = res {
                    rt::runtime().spawn(async move { m.close().await });
                }
                return;
            }
            let err = match res {
                Ok((m, info)) => {
                    if let Some(i) = info {
                        *tile.os.borrow_mut() = i.os;
                    }
                    *tile.monitor.borrow_mut() = Some(m.clone());
                    let mut err = None;
                    while alive.get() {
                        let mm = m.clone();
                        match rt::run(async move { mm.sample().await }).await {
                            Ok(s) => {
                                if !alive.get() {
                                    break;
                                }
                                let Some(d) = dash.upgrade() else { return };
                                add_sample(&d, &tile, s);
                            }
                            Err(e) => {
                                err = Some(e);
                                break;
                            }
                        }
                        glib::timeout_future(INTERVAL).await;
                    }
                    if let Some(m) = tile.monitor.borrow_mut().take() {
                        rt::runtime().spawn(async move { m.close().await });
                    }
                    match err {
                        Some(e) => e,
                        None => return,
                    }
                }
                Err(e) => e,
            };
            let Some(d) = dash.upgrade() else { return };
            let msg = crate::i18n::msg(&err.to_string());
            if tile.online() {
                d.alert(&tr!("{} tidak bisa dihubungi", ctx::host_title(&tile.host)), &msg, &format!("down:{}", tile.host.id));
            }
            tile.alerting.borrow_mut().clear();
            *tile.prev.borrow_mut() = None;
            *tile.state.borrow_mut() = State::Offline(msg);
            tile.render();
            d.apply_filter();
            d.update_summary();
            glib::timeout_future(RETRY).await;
        }
    });
}

fn add_sample(d: &Rc<Dash>, t: &Rc<Tile>, s: ServerSample) {
    let now = Instant::now();
    let (mut rx, mut tx) = (0.0, 0.0);
    if let Some((p, at)) = t.prev.borrow().as_ref()
        && s.net_rx_bytes >= p.net_rx_bytes && s.net_tx_bytes >= p.net_tx_bytes {
            let dt = now.duration_since(*at).as_secs_f64().max(0.5);
            rx = (s.net_rx_bytes - p.net_rx_bytes) as f64 / dt;
            tx = (s.net_tx_bytes - p.net_tx_bytes) as f64 / dt;
        }
    *t.prev.borrow_mut() = Some((s.clone(), now));
    let title = ctx::host_title(&t.host);
    if t.offline() && t.was_online.get() {
        d.alert(&tr!("{} kembali online", title), &tr!("Server bisa dihubungi lagi."), &format!("down:{}", t.host.id));
    }
    t.was_online.set(true);
    t.net.set((rx, tx));
    {
        let mut c = t.cpu.borrow_mut();
        c.push(s.cpu_percent as f64);
        if c.len() > SPARK {
            let extra = c.len() - SPARK;
            c.drain(..extra);
        }
    }
    t.spark.push(&[s.cpu_percent as f64], SPARK);
    *t.sample.borrow_mut() = Some(s.clone());
    *t.state.borrow_mut() = State::Online;

    // Notifikasi sekali saat melewati 90%; aktif lagi setelah turun di bawah 85%.
    let metrics = [
        ("CPU".to_string(), if t.cpu.borrow().len() >= 3 { t.cpu_now() / 100.0 } else { 0.0 }, tr!("rata-rata 15 detik terakhir")),
        ("RAM".to_string(), t.mem_f(), tr!("{} dari {} terpakai", widgets::bytes(s.mem_used_bytes), widgets::bytes(s.mem_total_bytes))),
        (tr!("Disk"), t.disk_f(), tr!("{} dari {} terpakai", widgets::bytes(s.disk_used_bytes), widgets::bytes(s.disk_total_bytes))),
    ];
    for (name, f, detail) in metrics {
        let mut al = t.alerting.borrow_mut();
        if f >= 0.9 && !al.contains(&name) {
            al.insert(name.clone());
            d.alert(&format!("{title}: {name} {}%", (f * 100.0).round() as u32), &detail, &format!("{name}:{}", t.host.id));
        } else if f < 0.85 {
            al.remove(&name);
        }
    }
    t.render();
    d.apply_filter();
    d.update_summary();
}
