//! Kelola Server: proses, service systemd, crontab, dan log — tanpa hafal perintah (ServerAdmin dari core).
//! Satu tab per host, dengan empat sub-halaman.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use djie_core::{AdminSystem, CronJob, CronLine, Host, ServerAdmin, ServerProcess, ServiceUnit};
use gtk::glib;

use crate::ctx::{self, Ctx};
use crate::{rt, theme, widgets};

struct Admin {
    ctx: std::rc::Weak<crate::ctx::App>,
    host: Host,
    admin: RefCell<Option<Arc<ServerAdmin>>>,
    system: RefCell<Option<AdminSystem>>,
    alive: Cell<bool>,
    stack: adw::ViewStack,
    note: gtk::Label,
    // Proses
    procs: RefCell<Vec<ServerProcess>>,
    proc_list: gtk::ListBox,
    proc_search: gtk::SearchEntry,
    proc_sort_mem: Cell<bool>,
    proc_status: gtk::Label,
    // Service
    services: RefCell<Vec<ServiceUnit>>,
    svc_list: gtk::ListBox,
    svc_search: gtk::SearchEntry,
    svc_box: gtk::Box,
    // Cron
    cron: RefCell<Vec<CronLine>>,
    cron_list: gtk::ListBox,
    cron_box: gtk::Box,
    // Log
    log_source: adw::ComboRow,
    log_sources: RefCell<Vec<String>>,
    log_lines: adw::SpinRow,
    log_follow: gtk::ToggleButton,
    log_filter: gtk::SearchEntry,
    log_view: gtk::TextView,
    log_text: RefCell<String>,
    log_cursor: RefCell<String>,
    log_status: gtk::Label,
}

fn err_text(e: impl std::fmt::Display) -> String {
    crate::i18n::msg(&e.to_string())
}

fn list() -> gtk::ListBox {
    let l = gtk::ListBox::new();
    l.add_css_class("boxed-list");
    l.set_selection_mode(gtk::SelectionMode::None);
    l
}

fn padded(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.set_margin_start(24);
    b.set_margin_end(24);
    b.set_margin_bottom(24);
    b.set_margin_top(8);
    b.append(child);
    gtk::ScrolledWindow::builder().vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).child(&b).build()
}

pub fn open(ctx: &Ctx, host: &Host) {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.set_margin_top(16);
    header.set_margin_start(24);
    header.set_margin_end(24);
    header.set_margin_bottom(6);
    header.append(&theme::color_tile(&host.color, "applications-system-symbolic", 40));
    let names = gtk::Box::new(gtk::Orientation::Vertical, 2);
    names.set_hexpand(true);
    names.set_valign(gtk::Align::Center);
    let t = gtk::Label::builder().label(ctx::host_title(host)).xalign(0.0).build();
    t.add_css_class("djie-title");
    let note = widgets::hint(&tr!("Proses, service, cron, dan log server — tanpa hafal perintah"));
    note.set_wrap(true);
    names.append(&t);
    names.append(&note);
    header.append(&names);
    let stack = adw::ViewStack::new();
    let switcher = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).valign(gtk::Align::Center).build();
    header.append(&switcher);
    root.append(&header);

    let outer = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).vexpand(true).build();
    let loading = gtk::Box::new(gtk::Orientation::Vertical, 12);
    loading.set_valign(gtk::Align::Center);
    loading.append(&gtk::Spinner::builder().spinning(true).width_request(24).height_request(24).build());
    loading.append(&widgets::hint(&tr!("Menghubungkan…")));
    outer.add_named(&loading, Some("loading"));
    let failed = adw::StatusPage::builder().icon_name("dialog-warning-symbolic").title(tr!("Tidak bisa dihubungi")).build();
    let retry = gtk::Button::with_label(&tr!("Coba lagi"));
    retry.add_css_class("pill");
    retry.set_halign(gtk::Align::Center);
    failed.set_child(Some(&retry));
    outer.add_named(&failed, Some("failed"));
    outer.add_named(&stack, Some("ready"));
    root.append(&outer);

    let log_view = gtk::TextView::builder().monospace(true).editable(false).wrap_mode(gtk::WrapMode::WordChar).top_margin(8).bottom_margin(8).left_margin(10).right_margin(10).build();
    let me = Rc::new(Admin {
        ctx: Rc::downgrade(ctx),
        host: host.clone(),
        admin: RefCell::new(None),
        system: RefCell::new(None),
        alive: Cell::new(true),
        stack: stack.clone(),
        note: note.clone(),
        procs: RefCell::new(Vec::new()),
        proc_list: list(),
        proc_search: gtk::SearchEntry::builder().placeholder_text(tr!("Cari PID, user, perintah…")).hexpand(true).build(),
        proc_sort_mem: Cell::new(false),
        proc_status: widgets::hint(""),
        services: RefCell::new(Vec::new()),
        svc_list: list(),
        svc_search: gtk::SearchEntry::builder().placeholder_text(tr!("Cari service")).hexpand(true).build(),
        svc_box: gtk::Box::new(gtk::Orientation::Vertical, 10),
        cron: RefCell::new(Vec::new()),
        cron_list: list(),
        cron_box: gtk::Box::new(gtk::Orientation::Vertical, 10),
        log_source: adw::ComboRow::builder().title(tr!("Sumber")).build(),
        log_sources: RefCell::new(Vec::new()),
        log_lines: adw::SpinRow::with_range(50.0, 5000.0, 50.0),
        log_follow: gtk::ToggleButton::with_label(&tr!("Ikuti")),
        log_filter: gtk::SearchEntry::builder().placeholder_text(tr!("Saring baris…")).hexpand(true).build(),
        log_view,
        log_text: RefCell::new(String::new()),
        log_cursor: RefCell::new(String::new()),
        log_status: widgets::hint(""),
    });

    build_processes(&me);
    build_services(&me);
    build_cron(&me);
    build_logs(&me);

    let connect = {
        let (me, outer, failed) = (me.clone(), outer.clone(), failed.clone());
        move || {
            let Some(ctx) = me.ctx.upgrade() else { return };
            outer.set_visible_child_name("loading");
            let (jump, target) = ctx.targets(&me.host);
            let (me, outer, failed) = (me.clone(), outer.clone(), failed.clone());
            glib::spawn_future_local(async move {
                let res = rt::run(async move {
                    let a = ServerAdmin::connect_via(jump, target).await?;
                    let sys = a.system().await?;
                    Ok::<_, djie_core::CoreError>((a, sys))
                })
                .await;
                if !me.alive.get() {
                    if let Ok((a, _)) = res {
                        rt::runtime().spawn(async move { a.close().await });
                    }
                    return;
                }
                match res {
                    Ok((a, sys)) => {
                        if !sys.is_root && !sys.sudo {
                            me.note.set_label(&tr!("User {} tanpa sudo: bisa melihat, tapi aksi yang butuh root (service, proses user lain, log sistem) akan ditolak.", sys.user));
                        } else if !sys.os.is_empty() {
                            me.note.set_label(&format!("{} · {}", sys.os, sys.user));
                        }
                        *me.admin.borrow_mut() = Some(a);
                        *me.system.borrow_mut() = Some(sys);
                        outer.set_visible_child_name("ready");
                        me.load_processes();
                        me.load_services();
                        me.load_cron();
                        me.load_log_sources();
                        me.poll();
                    }
                    Err(e) => {
                        failed.set_description(Some(&glib::markup_escape_text(&err_text(e))));
                        outer.set_visible_child_name("failed");
                    }
                }
            });
        }
    };
    let c2 = connect.clone();
    retry.connect_clicked(move |_| c2());

    let m = me.clone();
    ctx.add_tab(&root, &tr!("Kelola Server · {}", ctx::host_title(host)), "applications-system-symbolic", move || {
        m.alive.set(false);
        if let Some(a) = m.admin.borrow_mut().take() {
            rt::runtime().spawn(async move { a.close().await });
        }
    });
    connect();
}

impl Admin {
    fn toast(&self, t: &str) {
        if let Some(c) = self.ctx.upgrade() {
            c.toast(t);
        }
    }

    fn admin(&self) -> Option<Arc<ServerAdmin>> {
        self.admin.borrow().clone()
    }

    fn window(&self) -> Option<adw::ApplicationWindow> {
        self.ctx.upgrade().map(|c| c.window.clone())
    }

    /// Proses tiap 4 detik, log baru tiap 2 detik bila "Ikuti" aktif — hanya saat sub-halaman terlihat.
    fn poll(self: &Rc<Self>) {
        let me = self.clone();
        glib::spawn_future_local(async move {
            let mut tick = 0u32;
            while me.alive.get() {
                glib::timeout_future(Duration::from_secs(2)).await;
                tick += 1;
                let page = me.stack.visible_child_name().map(|s| s.to_string()).unwrap_or_default();
                if page == "proc" && tick.is_multiple_of(2) {
                    me.load_processes();
                }
                if page == "log" && me.log_follow.is_active() {
                    me.read_log(true);
                }
            }
        });
    }

    // ---- Proses ----

    fn load_processes(self: &Rc<Self>) {
        let Some(a) = self.admin() else { return };
        let me = self.clone();
        glib::spawn_future_local(async move {
            match rt::run(async move { a.processes().await }).await {
                Ok(p) => {
                    *me.procs.borrow_mut() = p;
                    me.render_processes();
                }
                Err(e) => me.proc_status.set_label(&err_text(e)),
            }
        });
    }

    fn render_processes(self: &Rc<Self>) {
        let q = self.proc_search.text().to_lowercase();
        let mut procs: Vec<ServerProcess> = self
            .procs
            .borrow()
            .iter()
            .filter(|p| q.is_empty() || p.pid.to_string().contains(&q) || p.user.to_lowercase().contains(&q) || p.command.to_lowercase().contains(&q))
            .cloned()
            .collect();
        if self.proc_sort_mem.get() {
            procs.sort_by(|a, b| b.mem_percent.total_cmp(&a.mem_percent));
        } else {
            procs.sort_by(|a, b| b.cpu_percent.total_cmp(&a.cpu_percent));
        }
        let total = self.procs.borrow().len();
        self.proc_status.set_label(&tr!("{} proses · diperbarui tiap 4 detik", total));
        self.proc_list.remove_all();
        for p in procs.into_iter().take(200) {
            let cmd = if p.command.chars().count() > 160 { format!("{}…", p.command.chars().take(160).collect::<String>()) } else { p.command.clone() };
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&cmd))
                .subtitle(glib::markup_escape_text(&format!("PID {} · {} · {} · {}", p.pid, p.user, widgets::bytes(p.rss_bytes), p.elapsed)))
                .build();
            row.set_title_lines(1);
            let stats = gtk::Label::new(Some(&format!("CPU {:.1}%  ·  {} {:.1}%", p.cpu_percent, tr!("Memori"), p.mem_percent)));
            stats.add_css_class("djie-card-addr");
            if p.cpu_percent >= 50.0 {
                stats.add_css_class("warning");
            }
            row.add_suffix(&stats);
            let menu = gtk::MenuButton::builder().icon_name("view-more-symbolic").valign(gtk::Align::Center).build();
            menu.add_css_class("flat");
            let pop = gtk::Box::new(gtk::Orientation::Vertical, 2);
            let term = gtk::Button::with_label(&tr!("Hentikan (SIGTERM)"));
            term.add_css_class("flat");
            let kill = gtk::Button::with_label(&tr!("Hentikan paksa (kill -9)"));
            kill.add_css_class("flat");
            kill.add_css_class("error");
            pop.append(&term);
            pop.append(&kill);
            let popover = gtk::Popover::builder().child(&pop).build();
            menu.set_popover(Some(&popover));
            for (b, force) in [(term, false), (kill, true)] {
                let (me, pp, popover) = (self.clone(), p.clone(), popover.clone());
                b.connect_clicked(move |_| {
                    popover.popdown();
                    me.confirm_kill(&pp, force);
                });
            }
            row.add_suffix(&menu);
            self.proc_list.append(&row);
        }
    }

    fn confirm_kill(self: &Rc<Self>, p: &ServerProcess, force: bool) {
        let Some(win) = self.window() else { return };
        let name = p.command.split_whitespace().next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
        let label = format!("{} ({name})", p.pid);
        let d = adw::AlertDialog::new(
            Some(&if force { tr!("Hentikan paksa proses {}?", label) } else { tr!("Hentikan proses {}?", label) }),
            Some(&if force { tr!("SIGKILL: proses langsung dimatikan tanpa sempat menyimpan data.") } else { tr!("SIGTERM: proses diminta berhenti dengan rapi.") }),
        );
        d.add_responses(&[("cancel", &tr!("Batal")), ("kill", &if force { tr!("Kill -9") } else { tr!("Hentikan") })]);
        d.set_response_appearance("kill", adw::ResponseAppearance::Destructive);
        let (me, pid) = (self.clone(), p.pid);
        d.connect_response(None, move |_, r| {
            if r != "kill" {
                return;
            }
            let Some(a) = me.admin() else { return };
            let me = me.clone();
            glib::spawn_future_local(async move {
                match rt::run(async move { a.kill(pid, force).await }).await {
                    Ok(()) => {
                        me.toast(&if force { tr!("Proses {} dihentikan paksa", pid) } else { tr!("Sinyal berhenti dikirim ke proses {}", pid) });
                        me.load_processes();
                    }
                    Err(e) => me.toast(&err_text(e)),
                }
            });
        });
        d.present(Some(&win));
    }

    // ---- Service ----

    fn load_services(self: &Rc<Self>) {
        let Some(a) = self.admin() else { return };
        let me = self.clone();
        glib::spawn_future_local(async move {
            match rt::run(async move { a.services().await }).await {
                Ok(s) => {
                    *me.services.borrow_mut() = s;
                    me.render_services();
                }
                Err(e) => {
                    me.svc_list.remove_all();
                    let row = adw::ActionRow::builder()
                        .title(tr!("Tanpa systemd"))
                        .subtitle(glib::markup_escape_text(&if e.to_string().contains("systemd") {
                            tr!("Server ini tidak memakai systemd, jadi daftar service tidak tersedia.")
                        } else {
                            err_text(e)
                        }))
                        .build();
                    me.svc_list.append(&row);
                }
            }
        });
    }

    fn render_services(self: &Rc<Self>) {
        let q = self.svc_search.text().to_lowercase();
        self.svc_list.remove_all();
        for s in self.services.borrow().iter().filter(|s| q.is_empty() || s.name.to_lowercase().contains(&q) || s.description.to_lowercase().contains(&q)) {
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&s.name))
                .subtitle(glib::markup_escape_text(
                    &[s.description.clone(), if s.enabled == "enabled" { tr!("Jalankan saat boot") } else { String::new() }]
                        .into_iter()
                        .filter(|x| !x.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · "),
                ))
                .build();
            let chip = gtk::Label::new(Some(&if s.active == "active" { tr!("Berjalan") } else if s.active == "failed" { tr!("Gagal") } else { s.sub.clone() }));
            chip.add_css_class("djie-chip");
            if s.active == "active" {
                chip.add_css_class("online");
            } else if s.active == "failed" {
                chip.add_css_class("offline");
            }
            chip.set_valign(gtk::Align::Center);
            row.add_suffix(&chip);

            let menu = gtk::MenuButton::builder().icon_name("view-more-symbolic").valign(gtk::Align::Center).build();
            menu.add_css_class("flat");
            let pop = gtk::Box::new(gtk::Orientation::Vertical, 2);
            let popover = gtk::Popover::builder().child(&pop).build();
            menu.set_popover(Some(&popover));
            let mut actions: Vec<(&str, String)> = if s.active == "active" {
                vec![("restart", tr!("Restart")), ("reload", tr!("Reload")), ("stop", tr!("Stop"))]
            } else {
                vec![("start", tr!("Start"))]
            };
            if s.enabled == "enabled" {
                actions.push(("disable", tr!("Jangan jalan saat boot")));
            } else if s.enabled == "disabled" {
                actions.push(("enable", tr!("Jalankan saat boot")));
            }
            actions.push(("status", tr!("Lihat log")));
            for (act, label) in actions {
                let b = gtk::Button::with_label(&label);
                b.add_css_class("flat");
                let (me, name, popover) = (self.clone(), s.name.clone(), popover.clone());
                b.connect_clicked(move |_| {
                    popover.popdown();
                    if act == "status" { me.service_status(&name) } else { me.service_action(&name, act) }
                });
                pop.append(&b);
            }
            row.add_suffix(&menu);
            self.svc_list.append(&row);
        }
    }

    fn service_action(self: &Rc<Self>, name: &str, action: &'static str) {
        let run = {
            let (me, name) = (self.clone(), name.to_string());
            move || {
                let Some(a) = me.admin() else { return };
                let (me, name) = (me.clone(), name.clone());
                glib::spawn_future_local(async move {
                    let n = name.clone();
                    match rt::run(async move { a.service_action(n, action.to_string()).await }).await {
                        Ok(()) => {
                            me.toast(&format!("{name}: {action}"));
                            me.load_services();
                        }
                        Err(e) => me.toast(&err_text(e)),
                    }
                });
            }
        };
        // Hentikan sshd bisa mengunci diri sendiri
        if action == "stop" {
            let Some(win) = self.window() else { return };
            let ssh = name == "ssh" || name == "sshd";
            let d = adw::AlertDialog::new(
                Some(&tr!("Hentikan {}?", name)),
                ssh.then(|| tr!("Ini service SSH. Bila dihentikan, kamu bisa tidak bisa login lagi ke server ini sampai dinyalakan dari konsol.")).as_deref(),
            );
            d.add_responses(&[("cancel", &tr!("Batal")), ("stop", &tr!("Stop"))]);
            d.set_response_appearance("stop", adw::ResponseAppearance::Destructive);
            d.connect_response(None, move |_, r| {
                if r == "stop" {
                    run();
                }
            });
            d.present(Some(&win));
        } else {
            run();
        }
    }

    fn service_status(self: &Rc<Self>, name: &str) {
        let Some(a) = self.admin() else { return };
        let (me, name) = (self.clone(), name.to_string());
        glib::spawn_future_local(async move {
            let n = name.clone();
            let text = match rt::run(async move { a.service_status(n).await }).await {
                Ok(t) => t,
                Err(e) => err_text(e),
            };
            let Some(win) = me.window() else { return };
            let d = adw::Dialog::builder().title(&name).content_width(760).content_height(520).build();
            let v = gtk::TextView::builder().monospace(true).editable(false).wrap_mode(gtk::WrapMode::WordChar).top_margin(10).left_margin(10).right_margin(10).build();
            v.buffer().set_text(&text);
            let view = adw::ToolbarView::new();
            view.add_top_bar(&adw::HeaderBar::new());
            view.set_content(Some(&gtk::ScrolledWindow::builder().child(&v).vexpand(true).build()));
            d.set_child(Some(&view));
            d.present(Some(&win));
        });
    }

    // ---- Cron ----

    fn load_cron(self: &Rc<Self>) {
        let Some(a) = self.admin() else { return };
        let me = self.clone();
        glib::spawn_future_local(async move {
            match rt::run(async move { a.cron_list().await }).await {
                Ok(c) => {
                    *me.cron.borrow_mut() = c;
                    me.render_cron(None);
                }
                Err(e) => me.render_cron(Some(err_text(e))),
            }
        });
    }

    fn render_cron(self: &Rc<Self>, error: Option<String>) {
        self.cron_list.remove_all();
        if let Some(e) = error {
            let row = adw::ActionRow::builder()
                .title(tr!("crontab tidak tersedia"))
                .subtitle(glib::markup_escape_text(&format!("{e}\n{}", tr!("Pasang paket cron di server ini (mis. apt install cron) untuk memakai jadwal."))))
                .build();
            self.cron_list.append(&row);
            return;
        }
        let lines = self.cron.borrow().clone();
        let jobs: Vec<(usize, CronJob)> = lines.iter().enumerate().filter_map(|(i, l)| l.job.clone().map(|j| (i, j))).collect();
        if jobs.is_empty() {
            let row = adw::ActionRow::builder().title(tr!("Belum ada jadwal")).subtitle(tr!("Tambahkan jadwal untuk menjalankan perintah otomatis, mis. backup tiap malam.")).build();
            self.cron_list.append(&row);
            return;
        }
        for (i, j) in jobs {
            let desc = crate::i18n::msg(&djie_core::cron_describe(j.schedule.clone()));
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&j.command))
                .subtitle(glib::markup_escape_text(&format!("{}  ·  {}", j.schedule, desc)))
                .build();
            row.set_title_lines(2);
            let sw = gtk::Switch::builder().active(j.enabled).valign(gtk::Align::Center).tooltip_text(tr!("Aktif")).build();
            {
                let me = self.clone();
                sw.connect_state_set(move |_, on| {
                    let mut lines = me.cron.borrow().clone();
                    if let Some(job) = lines.get_mut(i).and_then(|l| l.job.as_mut()) {
                        job.enabled = on;
                    }
                    me.save_cron(lines, tr!("Jadwal disimpan"));
                    glib::Propagation::Proceed
                });
            }
            row.add_prefix(&sw);
            let edit = gtk::Button::builder().icon_name("document-edit-symbolic").tooltip_text(tr!("Ubah")).valign(gtk::Align::Center).build();
            edit.add_css_class("flat");
            {
                let (me, j) = (self.clone(), j.clone());
                edit.connect_clicked(move |_| me.cron_editor(Some((i, j.clone()))));
            }
            let del = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text(tr!("Hapus")).valign(gtk::Align::Center).build();
            del.add_css_class("flat");
            {
                let me = self.clone();
                del.connect_clicked(move |_| {
                    let Some(win) = me.window() else { return };
                    let d = adw::AlertDialog::new(Some(&tr!("Hapus jadwal ini?")), None);
                    d.add_responses(&[("cancel", &tr!("Batal")), ("delete", &tr!("Hapus"))]);
                    d.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
                    let me = me.clone();
                    d.connect_response(None, move |_, r| {
                        if r == "delete" {
                            let mut lines = me.cron.borrow().clone();
                            if i < lines.len() {
                                lines.remove(i);
                            }
                            me.save_cron(lines, tr!("Jadwal dihapus"));
                        }
                    });
                    d.present(Some(&win));
                });
            }
            row.add_suffix(&edit);
            row.add_suffix(&del);
            self.cron_list.append(&row);
        }
    }

    fn save_cron(self: &Rc<Self>, lines: Vec<CronLine>, done: String) {
        let Some(a) = self.admin() else { return };
        let me = self.clone();
        glib::spawn_future_local(async move {
            let l = lines.clone();
            match rt::run(async move { a.cron_save(l).await }).await {
                Ok(()) => {
                    me.toast(&done);
                    me.load_cron();
                }
                Err(e) => {
                    me.toast(&err_text(e));
                    me.load_cron();
                }
            }
        });
    }

    fn cron_editor(self: &Rc<Self>, existing: Option<(usize, CronJob)>) {
        let Some(win) = self.window() else { return };
        let job = existing.as_ref().map(|(_, j)| j.clone()).unwrap_or(CronJob { schedule: "0 2 * * *".into(), command: String::new(), enabled: true });
        let d = adw::AlertDialog::new(Some(&if existing.is_some() { tr!("Ubah jadwal") } else { tr!("Tambah jadwal") }), None);
        let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let presets: [(String, &str); 9] = [
            (tr!("Tiap menit"), "* * * * *"),
            (tr!("Tiap 5 menit"), "*/5 * * * *"),
            (tr!("Tiap 15 menit"), "*/15 * * * *"),
            (tr!("Tiap jam"), "0 * * * *"),
            (tr!("Tiap hari 02.00"), "0 2 * * *"),
            (tr!("Senin–Jumat 08.00"), "0 8 * * 1-5"),
            (tr!("Tiap Minggu"), "0 0 * * 0"),
            (tr!("Tiap tanggal 1"), "0 0 1 * *"),
            (tr!("Saat server menyala"), "@reboot"),
        ];
        let sched = gtk::Entry::builder().text(&job.schedule).placeholder_text(tr!("menit jam tanggal bulan hari")).build();
        sched.add_css_class("djie-mono");
        let labels: Vec<String> = std::iter::once("—".to_string()).chain(presets.iter().map(|(l, _)| l.clone())).collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let flow = gtk::DropDown::from_strings(&refs);
        flow.set_selected(presets.iter().position(|(_, e)| *e == job.schedule).map(|i| i as u32 + 1).unwrap_or(0));
        {
            let s = sched.clone();
            flow.connect_selected_notify(move |d| {
                if let Some((_, expr)) = (d.selected() as usize).checked_sub(1).and_then(|i| presets.get(i)) {
                    s.set_text(expr);
                }
            });
        }
        let desc = widgets::hint("");
        desc.set_wrap(true);
        let upd = {
            let desc = desc.clone();
            move |s: &str| {
                desc.set_label(&if djie_core::cron_valid(s.to_string()) {
                    crate::i18n::msg(&djie_core::cron_describe(s.to_string()))
                } else {
                    tr!("Format: menit jam tanggal bulan hari — mis. 30 2 * * 1-5")
                })
            }
        };
        upd(&job.schedule);
        sched.connect_changed(move |e| upd(&e.text()));
        let cmd = gtk::Entry::builder().text(&job.command).placeholder_text(tr!("mis. /usr/local/bin/backup.sh >> /var/log/backup.log 2>&1")).build();
        cmd.add_css_class("djie-mono");
        b.append(&widgets::hint(&tr!("Kapan")));
        b.append(&flow);
        b.append(&sched);
        b.append(&desc);
        b.append(&widgets::hint(&tr!("Perintah")));
        b.append(&cmd);
        d.set_extra_child(Some(&b));
        d.add_responses(&[("cancel", &tr!("Batal")), ("ok", &tr!("Simpan"))]);
        d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
        let me = self.clone();
        d.connect_response(None, move |_, r| {
            if r != "ok" {
                return;
            }
            let j = CronJob { schedule: sched.text().trim().to_string(), command: cmd.text().trim().to_string(), enabled: job.enabled };
            let mut lines = me.cron.borrow().clone();
            let added = existing.is_none();
            match existing {
                Some((i, _)) => {
                    if let Some(l) = lines.get_mut(i) {
                        l.job = Some(j);
                    }
                }
                None => lines.push(CronLine { raw: String::new(), job: Some(j) }),
            }
            me.save_cron(lines, if added { tr!("Jadwal ditambahkan") } else { tr!("Jadwal disimpan") });
        });
        d.present(Some(&win));
    }

    // ---- Log ----

    fn load_log_sources(self: &Rc<Self>) {
        let Some(a) = self.admin() else { return };
        let me = self.clone();
        glib::spawn_future_local(async move {
            match rt::run(async move { a.log_sources().await }).await {
                Ok(src) => {
                    if src.is_empty() {
                        me.log_status.set_label(&tr!("Tidak ada journal atau file log umum yang bisa dibaca di server ini."));
                        return;
                    }
                    let titles: Vec<String> = src.iter().map(|s| if s.is_journal { tr!(&s.title) } else { format!("{} · {}", s.title, widgets::bytes(s.size_bytes)) }).collect();
                    let refs: Vec<&str> = titles.iter().map(String::as_str).collect();
                    *me.log_sources.borrow_mut() = src.iter().map(|s| s.id.clone()).collect();
                    me.log_source.set_model(Some(&gtk::StringList::new(&refs)));
                    me.log_source.set_selected(0);
                    me.read_log(false);
                }
                Err(e) => me.log_status.set_label(&err_text(e)),
            }
        });
    }

    /// `more` = ambil baris baru sejak cursor terakhir (mode ikuti).
    fn read_log(self: &Rc<Self>, more: bool) {
        let Some(a) = self.admin() else { return };
        let Some(source) = self.log_sources.borrow().get(self.log_source.selected() as usize).cloned() else { return };
        let lines = self.log_lines.value() as u32;
        let cursor = if more { self.log_cursor.borrow().clone() } else { String::new() };
        let me = self.clone();
        glib::spawn_future_local(async move {
            match rt::run(async move { a.read_log(source, lines, cursor, String::new(), String::new()).await }).await {
                Ok(chunk) => {
                    *me.log_cursor.borrow_mut() = chunk.cursor;
                    {
                        let mut t = me.log_text.borrow_mut();
                        if more {
                            if !chunk.text.is_empty() {
                                if !t.is_empty() && !t.ends_with('\n') {
                                    t.push('\n');
                                }
                                t.push_str(&chunk.text);
                            }
                        } else {
                            *t = chunk.text;
                        }
                    }
                    me.render_log();
                    if chunk.via_sudo {
                        me.log_status.set_label(&format!("{} · sudo", me.log_status.label()));
                    }
                }
                Err(e) => me.log_status.set_label(&err_text(e)),
            }
        });
    }

    fn render_log(&self) {
        let q = self.log_filter.text().to_lowercase();
        let text = self.log_text.borrow();
        let all: Vec<&str> = text.lines().collect();
        let shown: Vec<&str> = all.iter().filter(|l| q.is_empty() || l.to_lowercase().contains(&q)).cloned().collect();
        self.log_view.buffer().set_text(&shown.join("\n"));
        self.log_status.set_label(&if q.is_empty() { tr!("{} baris", all.len()) } else { tr!("{} dari {} baris", shown.len(), all.len()) });
        // Gulir ke bawah setelah tata letak teks selesai
        let view = self.log_view.clone();
        glib::idle_add_local_once(move || {
            let buf = view.buffer();
            let mark = buf.create_mark(None, &buf.end_iter(), false);
            view.scroll_mark_onscreen(&mark);
            buf.delete_mark(&mark);
        });
    }
}

fn build_processes(me: &Rc<Admin>) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bar.append(&me.proc_search);
    let sort = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    sort.add_css_class("linked");
    let by_cpu = gtk::ToggleButton::with_label("CPU");
    let by_mem = gtk::ToggleButton::with_label(&tr!("Memori"));
    by_mem.set_group(Some(&by_cpu));
    by_cpu.set_active(true);
    sort.append(&by_cpu);
    sort.append(&by_mem);
    bar.append(&sort);
    let reload = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr!("Muat ulang")).build();
    bar.append(&reload);
    b.append(&bar);
    b.append(&me.proc_status);
    b.append(&me.proc_list);
    {
        let m = me.clone();
        me.proc_search.connect_search_changed(move |_| m.render_processes());
    }
    {
        let m = me.clone();
        by_mem.connect_toggled(move |t| {
            m.proc_sort_mem.set(t.is_active());
            m.render_processes();
        });
    }
    {
        let m = me.clone();
        reload.connect_clicked(move |_| m.load_processes());
    }
    let p = me.stack.add_titled(&padded(&b), Some("proc"), &tr!("Proses"));
    p.set_icon_name(Some("system-run-symbolic"));
}

fn build_services(me: &Rc<Admin>) {
    let b = &me.svc_box;
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bar.append(&me.svc_search);
    let reload = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr!("Muat ulang")).build();
    bar.append(&reload);
    b.append(&bar);
    b.append(&me.svc_list);
    {
        let m = me.clone();
        me.svc_search.connect_search_changed(move |_| m.render_services());
    }
    {
        let m = me.clone();
        reload.connect_clicked(move |_| m.load_services());
    }
    let p = me.stack.add_titled(&padded(b), Some("svc"), &tr!("Service"));
    p.set_icon_name(Some("emblem-system-symbolic"));
}

fn build_cron(me: &Rc<Admin>) {
    let b = &me.cron_box;
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let user = widgets::hint("");
    user.set_hexpand(true);
    let add = gtk::Button::builder().build();
    add.set_child(Some(&adw::ButtonContent::builder().icon_name("list-add-symbolic").label(tr!("Tambah jadwal")).build()));
    add.add_css_class("suggested-action");
    bar.append(&user);
    bar.append(&add);
    b.append(&bar);
    b.append(&me.cron_list);
    {
        let m = me.clone();
        add.connect_clicked(move |_| m.cron_editor(None));
    }
    {
        let m = me.clone();
        me.stack.connect_visible_child_name_notify(move |_| {
            if let Some(s) = m.system.borrow().as_ref() {
                user.set_label(&tr!("Jadwal milik user {}", s.user));
            }
        });
    }
    let p = me.stack.add_titled(&padded(b), Some("cron"), "Cron");
    p.set_icon_name(Some("alarm-symbolic"));
}

fn build_logs(me: &Rc<Admin>) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_margin_start(24);
    b.set_margin_end(24);
    b.set_margin_top(8);
    b.set_margin_bottom(16);
    let opts = list();
    me.log_lines.set_title(&tr!("Baris"));
    me.log_lines.set_value(300.0);
    opts.append(&me.log_source);
    opts.append(&me.log_lines);
    b.append(&opts);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bar.append(&me.log_filter);
    me.log_follow.set_tooltip_text(Some(&tr!("Ambil baris baru tiap 2 detik")));
    bar.append(&me.log_follow);
    let reload = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr!("Muat ulang")).build();
    let copy = gtk::Button::builder().icon_name("edit-copy-symbolic").tooltip_text(tr!("Salin")).build();
    bar.append(&reload);
    bar.append(&copy);
    b.append(&bar);
    let scroll = gtk::ScrolledWindow::builder().vexpand(true).child(&me.log_view).build();
    scroll.add_css_class("djie-card");
    scroll.add_css_class("djie-files-frame");
    b.append(&scroll);
    b.append(&me.log_status);
    {
        let m = me.clone();
        me.log_source.connect_selected_notify(move |_| m.read_log(false));
    }
    {
        let m = me.clone();
        me.log_lines.connect_value_notify(move |_| m.read_log(false));
    }
    {
        let m = me.clone();
        me.log_filter.connect_search_changed(move |_| m.render_log());
    }
    {
        let m = me.clone();
        reload.connect_clicked(move |_| m.read_log(false));
    }
    {
        let m = me.clone();
        copy.connect_clicked(move |_| {
            let buf = m.log_view.buffer();
            let text = buf.text(&buf.start_iter(), &buf.end_iter(), false).to_string();
            ctx::copy_text(&text);
            m.toast(&tr!("{} baris log disalin", text.lines().count()));
        });
    }
    let p = me.stack.add_titled(&b, Some("log"), &tr!("Log"));
    p.set_icon_name(Some("text-x-generic-symbolic"));
}
