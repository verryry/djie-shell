//! Docker: kelola container, image, proyek Compose, volume, dan network — di komputer ini atau di
//! server lewat SSH (tanpa expose port Docker). Semua lewat DockerClient dari core.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use djie_core::{ComposeProject, DockerClient, DockerContainer, DockerImage, DockerInfo, DockerNetwork, DockerStat, DockerVolume, Host};
use gtk::glib;

use crate::ctx::{self, Ctx};
use crate::{page, rt, terminal, widgets};

struct Dock {
    ctx: std::rc::Weak<crate::ctx::App>,
    /// None = komputer ini.
    host: RefCell<Option<Host>>,
    client: RefCell<Option<Arc<DockerClient>>>,
    generation: Cell<u32>,
    info: RefCell<Option<DockerInfo>>,
    containers: RefCell<Vec<DockerContainer>>,
    stats: RefCell<HashMap<String, DockerStat>>,
    projects: RefCell<Vec<ComposeProject>>,
    images: RefCell<Vec<DockerImage>>,
    volumes: RefCell<Vec<DockerVolume>>,
    networks: RefCell<Vec<DockerNetwork>>,
    status: gtk::Label,
    stack: gtk::Stack,
    failed: adw::StatusPage,
    views: adw::ViewStack,
    c_box: gtk::Box,
    i_box: gtk::Box,
    v_box: gtk::Box,
    n_box: gtk::Box,
    search: gtk::SearchEntry,
    target: gtk::DropDown,
    target_hosts: Rc<RefCell<Vec<Host>>>,
}

fn err_text(e: impl std::fmt::Display) -> String {
    crate::i18n::msg(&e.to_string())
}

fn boxed() -> gtk::ListBox {
    let l = gtk::ListBox::new();
    l.add_css_class("boxed-list");
    l.set_selection_mode(gtk::SelectionMode::None);
    l
}

fn tab_page(b: &gtk::Box) -> gtk::ScrolledWindow {
    b.set_margin_start(24);
    b.set_margin_end(24);
    b.set_margin_bottom(24);
    b.set_margin_top(6);
    gtk::ScrolledWindow::builder().vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).child(b).build()
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    header.set_margin_top(20);
    header.set_margin_start(24);
    header.set_margin_end(24);
    header.set_margin_bottom(8);
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 2);
    titles.set_hexpand(true);
    let t = gtk::Label::builder().label("Docker").xalign(0.0).build();
    t.add_css_class("djie-title");
    let status = widgets::hint(&tr!("Pilih Docker di komputer ini atau di server"));
    titles.append(&t);
    titles.append(&status);
    header.append(&titles);
    let search = gtk::SearchEntry::builder().placeholder_text(tr!("Cari")).width_chars(14).valign(gtk::Align::Center).build();
    header.append(&search);
    let target = gtk::DropDown::builder().valign(gtk::Align::Center).build();
    header.append(&target);
    let reload = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr!("Muat ulang")).valign(gtk::Align::Center).build();
    header.append(&reload);
    root.append(&header);

    let views = adw::ViewStack::new();
    let switcher = adw::ViewSwitcher::builder().stack(&views).policy(adw::ViewSwitcherPolicy::Wide).halign(gtk::Align::Start).build();
    switcher.set_margin_start(24);
    root.append(&switcher);

    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).vexpand(true).build();
    let loading = gtk::Box::new(gtk::Orientation::Vertical, 12);
    loading.set_valign(gtk::Align::Center);
    loading.append(&gtk::Spinner::builder().spinning(true).width_request(24).height_request(24).build());
    loading.append(&widgets::hint(&tr!("Menghubungkan ke Docker…")));
    stack.add_named(&loading, Some("loading"));
    let failed = adw::StatusPage::builder().icon_name("dialog-warning-symbolic").title("Docker").build();
    let retry = gtk::Button::with_label(&tr!("Coba lagi"));
    retry.add_css_class("pill");
    retry.set_halign(gtk::Align::Center);
    failed.set_child(Some(&retry));
    stack.add_named(&failed, Some("failed"));
    stack.add_named(&views, Some("ready"));
    root.append(&stack);

    let me = Rc::new(Dock {
        ctx: Rc::downgrade(ctx),
        host: RefCell::new(None),
        client: RefCell::new(None),
        generation: Cell::new(0),
        info: RefCell::new(None),
        containers: RefCell::new(Vec::new()),
        stats: RefCell::new(HashMap::new()),
        projects: RefCell::new(Vec::new()),
        images: RefCell::new(Vec::new()),
        volumes: RefCell::new(Vec::new()),
        networks: RefCell::new(Vec::new()),
        status,
        stack,
        failed,
        views: views.clone(),
        c_box: gtk::Box::new(gtk::Orientation::Vertical, 10),
        i_box: gtk::Box::new(gtk::Orientation::Vertical, 10),
        v_box: gtk::Box::new(gtk::Orientation::Vertical, 10),
        n_box: gtk::Box::new(gtk::Orientation::Vertical, 10),
        search: search.clone(),
        target: target.clone(),
        target_hosts: Rc::new(RefCell::new(Vec::new())),
    });
    views.add_titled(&tab_page(&me.c_box), Some("containers"), &tr!("Container")).set_icon_name(Some("package-x-generic-symbolic"));
    views.add_titled(&tab_page(&me.i_box), Some("images"), &tr!("Image")).set_icon_name(Some("drive-optical-symbolic"));
    views.add_titled(&tab_page(&me.v_box), Some("volumes"), &tr!("Volume")).set_icon_name(Some("drive-harddisk-symbolic"));
    views.add_titled(&tab_page(&me.n_box), Some("networks"), &tr!("Network")).set_icon_name(Some("network-wired-symbolic"));

    // Pilihan target: komputer ini + semua host
    let hosts = me.target_hosts.clone();
    let fill_targets = {
        let (c, target, hosts) = (ctx.clone(), target.clone(), hosts.clone());
        move || {
            let list = c.hosts();
            let same = {
                let old = hosts.borrow();
                old.len() == list.len() && old.iter().zip(list.iter()).all(|(a, b)| a.id == b.id && a.label == b.label)
            };
            if same && target.model().is_some() {
                return;
            }
            let mut names = vec![tr!("Komputer ini")];
            names.extend(list.iter().map(ctx::host_title));
            let refs: Vec<&str> = names.iter().map(String::as_str).collect();
            let prev = target.selected();
            target.set_model(Some(&gtk::StringList::new(&refs)));
            target.set_selected(if (prev as usize) < names.len() { prev } else { 0 });
            *hosts.borrow_mut() = list;
        }
    };
    fill_targets();
    {
        let f = fill_targets.clone();
        ctx.on_change(f);
    }
    {
        let (me, hosts) = (me.clone(), hosts.clone());
        target.connect_selected_notify(move |d| {
            let h = (d.selected() as usize).checked_sub(1).and_then(|i| hosts.borrow().get(i).cloned());
            me.select(h);
        });
    }
    {
        let m = me.clone();
        retry.connect_clicked(move |_| m.connect());
    }
    {
        let m = me.clone();
        reload.connect_clicked(move |_| m.refresh());
    }
    {
        let m = me.clone();
        search.connect_search_changed(move |_| m.render());
    }
    // Hubungkan saat halaman Docker pertama kali dibuka; stats tiap 5 detik selama terlihat
    {
        let m = me.clone();
        let started = Cell::new(false);
        ctx.pages.connect_visible_child_name_notify(move |s| {
            if s.visible_child_name().as_deref() == Some("docker") && !started.replace(true) {
                m.connect();
                m.poll();
            }
        });
    }
    {
        // Kunci vault: putuskan koneksi server
        let m = me.clone();
        ctx.on_change(move || {
            if m.ctx.upgrade().is_some_and(|c| c.vault().is_none())
                && let Some(c) = m.client.borrow_mut().take() {
                    rt::runtime().spawn(async move { c.close().await });
                }
        });
    }
    REF.with(|r| *r.borrow_mut() = Some(me));
    root.upcast()
}

thread_local! {
    static REF: RefCell<Option<Rc<Dock>>> = const { RefCell::new(None) };
}

/// Buka halaman Docker untuk host tertentu (dari menu host / Dashboard).
pub fn open_for(ctx: &Ctx, host: &Host) {
    ctx.show_page("docker");
    if let Some(me) = REF.with(|r| r.borrow().clone()) {
        // Pilih di dropdown (memicu koneksi lewat notify)
        let idx = me.target_hosts.borrow().iter().position(|h| h.id == host.id);
        match idx {
            Some(i) if me.target.selected() != i as u32 + 1 => me.target.set_selected(i as u32 + 1),
            _ => me.select(Some(host.clone())),
        }
    }
}

impl Dock {
    fn toast(&self, t: &str) {
        if let Some(c) = self.ctx.upgrade() {
            c.toast(t);
        }
    }

    fn client(&self) -> Option<Arc<DockerClient>> {
        self.client.borrow().clone()
    }

    fn select(self: &Rc<Self>, host: Option<Host>) {
        if self.host.borrow().as_ref().map(|h| &h.id) == host.as_ref().map(|h| &h.id) && self.client().is_some() {
            return;
        }
        *self.host.borrow_mut() = host;
        self.connect();
    }

    fn connect(self: &Rc<Self>) {
        let Some(ctx) = self.ctx.upgrade() else { return };
        if let Some(c) = self.client.borrow_mut().take() {
            rt::runtime().spawn(async move { c.close().await });
        }
        let g = self.generation.get() + 1;
        self.generation.set(g);
        self.stack.set_visible_child_name("loading");
        let host = self.host.borrow().clone();
        let targets = host.as_ref().map(|h| ctx.targets(h));
        let me = self.clone();
        glib::spawn_future_local(async move {
            let res = rt::run(async move {
                let c = match targets {
                    None => DockerClient::local()?,
                    Some((jump, target)) => DockerClient::connect_via(jump, target).await?,
                };
                let info = c.info().await?;
                Ok::<_, djie_core::CoreError>((c, info))
            })
            .await;
            if me.generation.get() != g {
                return;
            }
            match res {
                Ok((c, info)) => {
                    *me.client.borrow_mut() = Some(c);
                    *me.info.borrow_mut() = Some(info);
                    me.stack.set_visible_child_name("ready");
                    me.refresh();
                }
                Err(e) => {
                    me.failed.set_description(Some(&glib::markup_escape_text(&err_text(e))));
                    me.stack.set_visible_child_name("failed");
                    me.status.set_label(&tr!("Pilih Docker di komputer ini atau di server"));
                }
            }
        });
    }

    fn poll(self: &Rc<Self>) {
        let me = self.clone();
        glib::spawn_future_local(async move {
            loop {
                glib::timeout_future(Duration::from_secs(5)).await;
                let visible = me.ctx.upgrade().is_some_and(|c| c.pages.visible_child_name().as_deref() == Some("docker"));
                if !visible || me.views.visible_child_name().as_deref() != Some("containers") {
                    continue;
                }
                let Some(c) = me.client() else { continue };
                let c2 = c.clone();
                if let Ok((list, stats)) = rt::run(async move { Ok::<_, djie_core::CoreError>((c2.containers().await?, c2.stats().await.unwrap_or_default())) }).await {
                    *me.containers.borrow_mut() = list;
                    *me.stats.borrow_mut() = stats.into_iter().map(|s| (s.id.clone(), s)).collect();
                    me.render_containers();
                }
            }
        });
    }

    fn refresh(self: &Rc<Self>) {
        let Some(c) = self.client() else { return self.connect() };
        let me = self.clone();
        glib::spawn_future_local(async move {
            let res = rt::run(async move {
                let info = c.info().await?;
                let containers = c.containers().await?;
                let stats = c.stats().await.unwrap_or_default();
                let projects = c.compose_projects().await.unwrap_or_default();
                let images = c.images().await.unwrap_or_default();
                let volumes = c.volumes().await.unwrap_or_default();
                let networks = c.networks().await.unwrap_or_default();
                Ok::<_, djie_core::CoreError>((info, containers, stats, projects, images, volumes, networks))
            })
            .await;
            match res {
                Ok((info, containers, stats, projects, images, volumes, networks)) => {
                    *me.info.borrow_mut() = Some(info);
                    *me.containers.borrow_mut() = containers;
                    *me.stats.borrow_mut() = stats.into_iter().map(|s| (s.id.clone(), s)).collect();
                    *me.projects.borrow_mut() = projects;
                    *me.images.borrow_mut() = images;
                    *me.volumes.borrow_mut() = volumes;
                    *me.networks.borrow_mut() = networks;
                    me.render();
                }
                Err(e) => me.toast(&err_text(e)),
            }
        });
    }

    fn render(self: &Rc<Self>) {
        if let Some(i) = self.info.borrow().as_ref() {
            let where_ = self.host.borrow().as_ref().map(ctx::host_title).unwrap_or_else(|| tr!("Komputer ini"));
            let mut s = format!("{where_} · {} · {}", tr!("Docker {}", i.version), tr!("{} dari {} container berjalan", i.running, i.containers));
            if i.uses_sudo {
                s.push_str(&tr!(" · sudo"));
            }
            self.status.set_label(&s);
        }
        self.render_containers();
        self.render_images();
        self.render_volumes();
        self.render_networks();
    }

    fn q(&self) -> String {
        self.search.text().to_lowercase()
    }

    // ---- Container ----

    fn render_containers(self: &Rc<Self>) {
        page::clear(&self.c_box);
        let q = self.q();
        let all: Vec<DockerContainer> = self
            .containers
            .borrow()
            .iter()
            .filter(|c| q.is_empty() || c.name.to_lowercase().contains(&q) || c.image.to_lowercase().contains(&q) || c.project.to_lowercase().contains(&q))
            .cloned()
            .collect();
        if all.is_empty() {
            self.c_box.append(
                &adw::StatusPage::builder()
                    .icon_name("package-x-generic-symbolic")
                    .title(tr!("Belum ada container"))
                    .description(tr!("Container dari docker run atau docker compose akan muncul di sini."))
                    .build(),
            );
            return;
        }
        // Kelompokkan per proyek Compose; tanpa proyek di akhir
        let mut groups: BTreeMap<(u8, String), Vec<DockerContainer>> = BTreeMap::new();
        for c in all {
            let key = if c.project.is_empty() { (1, String::new()) } else { (0, c.project.clone()) };
            groups.entry(key).or_default().push(c);
        }
        self.c_box.append(&column_header());
        let lb = boxed();
        lb.add_css_class("djie-docker-list");
        for ((_, project), list) in groups {
            if !project.is_empty() {
                lb.append(&self.project_row(&project, &list));
            }
            for c in &list {
                lb.append(&self.container_row(c, !project.is_empty()));
            }
        }
        self.c_box.append(&lb);
    }

    fn stat_for(&self, c: &DockerContainer) -> Option<DockerStat> {
        let stats = self.stats.borrow();
        stats.get(&c.id).or_else(|| stats.values().find(|s| c.id.starts_with(&s.id) || s.id.starts_with(&c.id))).cloned()
    }

    /// Baris proyek Compose: status ringkas, total CPU, aksi proyek.
    fn project_row(self: &Rc<Self>, project: &str, list: &[DockerContainer]) -> gtk::Widget {
        let running = list.iter().filter(|c| c.state == "running").count();
        let name = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        name.append(&crate::theme::color_tile(if running > 0 { "#2496ED" } else { "#94A3B8" }, "view-dual-symbolic", 28));
        let t = gtk::Box::new(gtk::Orientation::Vertical, 1);
        t.set_valign(gtk::Align::Center);
        let n = gtk::Label::builder().label(project).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
        n.add_css_class("heading");
        t.append(&n);
        t.append(&widgets::hint(&tr!("Compose · {} container", list.len())));
        name.append(&t);
        let color = if running == list.len() { "#4ADE80" } else if running > 0 { "#F2A65A" } else { "#94A3B8" };
        let status = status_text(&if running > 0 { tr!("{}/{} berjalan", running, list.len()) } else { tr!("Berhenti") }, color);
        let cpus: Vec<f64> = list.iter().filter(|c| c.state == "running").filter_map(|c| self.stat_for(c)).map(|s| s.cpu_percent).collect();
        let cpu = if running > 0 && !cpus.is_empty() { format!("{:.1}%", cpus.iter().sum::<f64>()) } else { "—".into() };
        let cfg = self.projects.borrow().iter().find(|p| p.name == project).map(|p| p.config_files.clone()).unwrap_or_default();
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let (act, icon, tip) = if running > 0 { ("stop", "media-playback-stop-symbolic", tr!("Stop proyek")) } else { ("up", "media-playback-start-symbolic", tr!("Jalankan proyek (up)")) };
        let primary = icon_btn(icon, &tip);
        {
            let (me, p, cfg) = (self.clone(), project.to_string(), cfg.clone());
            primary.connect_clicked(move |_| me.compose(&p, &cfg, act));
        }
        let restart = icon_btn("view-refresh-symbolic", &tr!("Restart proyek"));
        {
            let (me, p, cfg) = (self.clone(), project.to_string(), cfg.clone());
            restart.connect_clicked(move |_| me.compose(&p, &cfg, "restart"));
        }
        let down = icon_btn("user-trash-symbolic", &tr!("Down (hapus container proyek)"));
        {
            let (me, p, cfg) = (self.clone(), project.to_string(), cfg.clone());
            down.connect_clicked(move |_| {
                let (me2, p2, cfg2) = (me.clone(), p.clone(), cfg.clone());
                me.confirm(&tr!("Down proyek {}?", p), &tr!("Semua container proyek ini dihentikan dan dihapus (docker compose down). Volume tetap aman."), &tr!("Down"), move || me2.compose(&p2, &cfg2, "down"));
            });
        }
        actions.append(&primary);
        actions.append(&restart);
        actions.append(&down);
        columns_row(name.upcast(), status, gtk::Box::new(gtk::Orientation::Horizontal, 0).upcast(), &cpu, "", actions)
    }

    fn compose(self: &Rc<Self>, project: &str, cfg: &str, action: &'static str) {
        let Some(c) = self.client() else { return };
        let (me, p, f) = (self.clone(), project.to_string(), cfg.to_string());
        self.toast(&format!("{p}: compose {action}…"));
        glib::spawn_future_local(async move {
            match rt::run(async move { c.compose_action(p, f, action.to_string()).await }).await {
                Ok(_) => me.refresh(),
                Err(e) => me.toast(&err_text(e)),
            }
        });
    }

    fn container_row(self: &Rc<Self>, c: &DockerContainer, indent: bool) -> gtk::Widget {
        let running = c.state == "running";
        let name = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        if indent {
            name.set_margin_start(22);
        }
        let icon = crate::theme::color_tile(if running { "#2496ED" } else { "#94A3B8" }, "package-x-generic-symbolic", 26);
        name.append(&icon);
        let t = gtk::Box::new(gtk::Orientation::Vertical, 1);
        t.set_valign(gtk::Align::Center);
        let title = if c.service.is_empty() { c.name.clone() } else { c.service.clone() };
        let n = gtk::Label::builder().label(title).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
        let img = widgets::hint(&c.image);
        img.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        t.append(&n);
        t.append(&img);
        name.append(&t);
        let status = status_text(&short_status(c), state_color(&c.state));
        status.set_tooltip_text(Some(&c.status));
        // Port sebagai tombol (buka di browser)
        let port_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        match (first_port(&c.ports), running) {
            (Some(p), true) => {
                let b = gtk::Button::builder().label(format!(":{p} ↗")).tooltip_text(tr!("Buka di browser")).valign(gtk::Align::Center).build();
                b.add_css_class("djie-port");
                let (me, port) = (self.clone(), p);
                b.connect_clicked(move |_| {
                    if let Some(ctx) = me.ctx.upgrade() {
                        let host = me.host.borrow().as_ref().map(|h| h.hostname.clone()).unwrap_or_else(|| "localhost".into());
                        ctx.open_url(&format!("http://{host}:{port}"));
                    }
                });
                port_box.append(&b);
            }
            _ => {
                let l = widgets::hint("—");
                port_box.append(&l);
            }
        }
        let st = if running { self.stat_for(c) } else { None };
        let cpu = st.as_ref().map(|s| format!("{:.1}%", s.cpu_percent)).unwrap_or_else(|| "—".into());
        let mem = st.as_ref().map(|s| mem_short(&s.mem_usage)).unwrap_or_else(|| "—".into());

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let primary = icon_btn(if running { "media-playback-stop-symbolic" } else { "media-playback-start-symbolic" }, &if running { tr!("Stop") } else { tr!("Start") });
        {
            let (me, id) = (self.clone(), c.id.clone());
            primary.connect_clicked(move |_| me.action(&id, if running { "stop" } else { "start" }));
        }
        let restart = icon_btn("view-refresh-symbolic", &tr!("Restart"));
        {
            let (me, id) = (self.clone(), c.id.clone());
            restart.connect_clicked(move |_| me.action(&id, "restart"));
        }
        actions.append(&primary);
        actions.append(&restart);
        let menu = gtk::MenuButton::builder().icon_name("view-more-symbolic").valign(gtk::Align::Center).build();
        menu.add_css_class("flat");
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let pop = gtk::Popover::builder().child(&pop_box).build();
        menu.set_popover(Some(&pop));
        let mut items: Vec<(&'static str, String)> = vec![("info", tr!("Info")), ("logs", tr!("Log"))];
        if running {
            items.push(("terminal", tr!("Terminal")));
            items.push(("pause", "Pause".into()));
        }
        if c.state == "paused" {
            items.push(("unpause", "Unpause".into()));
        }
        if let Some(url) = web_url(c) {
            let (me, u) = (self.clone(), url);
            let b = gtk::Button::with_label(&tr!("Buka di browser"));
            b.add_css_class("flat");
            let pop2 = pop.clone();
            b.connect_clicked(move |_| {
                pop2.popdown();
                if let Some(ctx) = me.ctx.upgrade() {
                    ctx.open_url(&u);
                }
            });
            pop_box.append(&b);
        }
        items.push(("rm", tr!("Hapus container")));
        for (act, label) in items {
            let b = gtk::Button::with_label(&label);
            b.add_css_class("flat");
            if act == "rm" {
                b.add_css_class("error");
            }
            let (me, cc, pop2) = (self.clone(), c.clone(), pop.clone());
            b.connect_clicked(move |_| {
                pop2.popdown();
                match act {
                    "info" => me.show_info(&cc),
                    "logs" => me.show_logs(&cc),
                    "terminal" => me.open_terminal(&cc),
                    "rm" => {
                        let (me2, id) = (me.clone(), cc.id.clone());
                        me.confirm(&tr!("Hapus container {}?", cc.name), &tr!("Container dihentikan dan dihapus. Volume dan image tidak ikut terhapus."), &tr!("Hapus"), move || me2.action(&id, "rm"));
                    }
                    a => me.action(&cc.id, a),
                }
            });
            pop_box.append(&b);
        }
        actions.append(&menu);
        columns_row(name.upcast(), status, port_box.upcast(), &cpu, &mem, actions)
    }

    fn confirm(&self, title: &str, body: &str, ok: &str, f: impl Fn() + 'static) {
        let Some(ctx) = self.ctx.upgrade() else { return };
        let d = adw::AlertDialog::new(Some(title), Some(body));
        d.add_responses(&[("cancel", &tr!("Batal")), ("ok", ok)]);
        d.set_response_appearance("ok", adw::ResponseAppearance::Destructive);
        d.connect_response(None, move |_, r| {
            if r == "ok" {
                f();
            }
        });
        d.present(Some(&ctx.window));
    }

    fn action(self: &Rc<Self>, id: &str, action: &str) {
        let Some(c) = self.client() else { return };
        let (me, id, action) = (self.clone(), id.to_string(), action.to_string());
        glib::spawn_future_local(async move {
            match rt::run(async move { c.container_action(id, action).await }).await {
                Ok(()) => me.refresh(),
                Err(e) => me.toast(&err_text(e)),
            }
        });
    }

    fn open_terminal(self: &Rc<Self>, c: &DockerContainer) {
        let (Some(ctx), Some(client)) = (self.ctx.upgrade(), self.client()) else { return };
        match client.exec_command(c.id.clone()) {
            // Salin dulu: membuka terminal memicu ctx.changed() → dropdown → select()
            Ok(cmd) => match self.host.borrow().clone() {
                Some(h) => terminal::open_host(&ctx, &h, Some(cmd)),
                None => terminal::open_local_run(&ctx, cmd),
            },
            Err(e) => self.toast(&err_text(e)),
        }
    }

    fn show_info(self: &Rc<Self>, c: &DockerContainer) {
        let Some(client) = self.client() else { return };
        let (me, id, name) = (self.clone(), c.id.clone(), c.name.clone());
        glib::spawn_future_local(async move {
            let d = match rt::run(async move { client.inspect(id).await }).await {
                Ok(d) => d,
                Err(e) => return me.toast(&err_text(e)),
            };
            let Some(ctx) = me.ctx.upgrade() else { return };
            let pg = adw::PreferencesPage::new();
            let g = adw::PreferencesGroup::builder().title(tr!("Umum")).build();
            for (k, v) in [
                (tr!("Image"), d.image.clone()),
                (tr!("Perintah"), d.command.clone()),
                (tr!("Dibuat"), d.created.clone()),
                ("Restart".to_string(), d.restart_policy.clone()),
                (tr!("Health"), d.health.clone()),
                ("IP".to_string(), d.ip_address.clone()),
                (tr!("Network"), d.networks.join(", ")),
            ] {
                if v.trim().is_empty() {
                    continue;
                }
                let row = adw::ActionRow::builder().title(k).subtitle(glib::markup_escape_text(&v)).subtitle_selectable(true).build();
                g.add(&row);
            }
            pg.add(&g);
            for (title, lines) in [
                (tr!("Port"), d.ports.iter().map(|p| format!("{}:{} → {}", if p.host_ip.is_empty() { "0.0.0.0" } else { &p.host_ip }, p.host_port, p.container_port)).collect::<Vec<_>>()),
                (tr!("Mount"), d.mounts.clone()),
                (tr!("Environment"), d.env.clone()),
            ] {
                if lines.is_empty() {
                    continue;
                }
                let g = adw::PreferencesGroup::builder().title(title).build();
                for l in lines {
                    let row = adw::ActionRow::builder().title(glib::markup_escape_text(&l)).title_selectable(true).build();
                    row.add_css_class("property");
                    g.add(&row);
                }
                pg.add(&g);
            }
            let dialog = adw::Dialog::builder().title(&name).content_width(620).content_height(620).build();
            let view = adw::ToolbarView::new();
            view.add_top_bar(&adw::HeaderBar::new());
            view.set_content(Some(&pg));
            dialog.set_child(Some(&view));
            dialog.present(Some(&ctx.window));
        });
    }

    fn show_logs(self: &Rc<Self>, c: &DockerContainer) {
        let Some(ctx) = self.ctx.upgrade() else { return };
        let dialog = adw::Dialog::builder().title(&c.name).content_width(900).content_height(620).build();
        let text = gtk::TextView::builder().monospace(true).editable(false).wrap_mode(gtk::WrapMode::WordChar).top_margin(8).left_margin(10).right_margin(10).bottom_margin(8).build();
        let header = adw::HeaderBar::new();
        let follow = gtk::ToggleButton::builder().label(tr!("Ikuti log baru")).active(true).build();
        let copy = gtk::Button::builder().icon_name("edit-copy-symbolic").tooltip_text(tr!("Salin log")).build();
        let tail = gtk::DropDown::from_strings(&["300", "1000", "5000"]);
        header.pack_start(&tail);
        header.pack_end(&copy);
        header.pack_end(&follow);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&gtk::ScrolledWindow::builder().child(&text).vexpand(true).build()));
        dialog.set_child(Some(&view));
        {
            let (c2, t) = (ctx.clone(), text.clone());
            copy.connect_clicked(move |_| {
                let b = t.buffer();
                ctx::copy_text(&b.text(&b.start_iter(), &b.end_iter(), false));
                c2.toast(&tr!("Log disalin"));
            });
        }
        let open = Rc::new(Cell::new(true));
        {
            let o = open.clone();
            dialog.connect_closed(move |_| o.set(false));
        }
        let load = {
            let (me, id, text, tail) = (self.clone(), c.id.clone(), text.clone(), tail.clone());
            Rc::new(move || {
                let Some(client) = me.client() else { return };
                let n: u32 = [300, 1000, 5000][tail.selected().min(2) as usize];
                let (id, text) = (id.clone(), text.clone());
                glib::spawn_future_local(async move {
                    let out = rt::run(async move { client.logs(id, n).await }).await.unwrap_or_else(|e| e.to_string());
                    text.buffer().set_text(&out);
                    let t = text.clone();
                    glib::idle_add_local_once(move || {
                        let b = t.buffer();
                        let m = b.create_mark(None, &b.end_iter(), false);
                        t.scroll_mark_onscreen(&m);
                        b.delete_mark(&m);
                    });
                });
            })
        };
        text.buffer().set_text(&tr!("Memuat log…"));
        load();
        {
            let l = load.clone();
            tail.connect_selected_notify(move |_| l());
        }
        {
            let (l, follow, open) = (load.clone(), follow.clone(), open.clone());
            glib::spawn_future_local(async move {
                while open.get() {
                    glib::timeout_future(Duration::from_secs(3)).await;
                    if open.get() && follow.is_active() {
                        l();
                    }
                }
            });
        }
        dialog.present(Some(&ctx.window));
    }

    // ---- Image / Volume / Network ----

    fn render_images(self: &Rc<Self>) {
        page::clear(&self.i_box);
        let q = self.q();
        let lb = boxed();
        for i in self.images.borrow().iter().filter(|i| q.is_empty() || i.repository.to_lowercase().contains(&q) || i.tag.to_lowercase().contains(&q)) {
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&format!("{}:{}", i.repository, i.tag)))
                .subtitle(glib::markup_escape_text(&format!("{} · {} · {}", i.size, i.created, i.id.chars().take(12).collect::<String>())))
                .build();
            let del = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text(tr!("Hapus image")).valign(gtk::Align::Center).build();
            del.add_css_class("flat");
            let (me, ii) = (self.clone(), i.clone());
            del.connect_clicked(move |_| {
                let (me2, id) = (me.clone(), ii.id.clone());
                me.confirm(&tr!("Hapus image {}:{}?", ii.repository, ii.tag), &tr!("Image yang masih dipakai container tidak bisa dihapus."), &tr!("Hapus"), move || {
                    let Some(c) = me2.client() else { return };
                    let (me3, id) = (me2.clone(), id.clone());
                    glib::spawn_future_local(async move {
                        match rt::run(async move { c.remove_image(id).await }).await {
                            Ok(()) => me3.refresh(),
                            Err(e) => me3.toast(&err_text(e)),
                        }
                    });
                });
            });
            row.add_suffix(&del);
            lb.append(&row);
        }
        self.i_box.append(&lb);
    }

    fn render_volumes(self: &Rc<Self>) {
        page::clear(&self.v_box);
        let q = self.q();
        let lb = boxed();
        for v in self.volumes.borrow().iter().filter(|v| q.is_empty() || v.name.to_lowercase().contains(&q) || v.project.to_lowercase().contains(&q)) {
            let title = if v.anonymous { tr!("anonim · {}", v.name.chars().take(12).collect::<String>()) } else { v.name.clone() };
            let mut sub = vec![v.driver.clone()];
            if !v.project.is_empty() {
                sub.push(v.project.clone());
            }
            sub.push(v.mountpoint.clone());
            let row = adw::ActionRow::builder().title(glib::markup_escape_text(&title)).subtitle(glib::markup_escape_text(&sub.join(" · "))).build();
            let del = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text(tr!("Hapus volume")).valign(gtk::Align::Center).build();
            del.add_css_class("flat");
            let (me, name) = (self.clone(), v.name.clone());
            del.connect_clicked(move |_| {
                let (me2, n) = (me.clone(), name.clone());
                me.confirm(&tr!("Hapus volume {}?", name), &tr!("Data di volume ini hilang permanen. Volume yang masih dipakai container tidak bisa dihapus."), &tr!("Hapus"), move || {
                    let Some(c) = me2.client() else { return };
                    let (me3, n) = (me2.clone(), n.clone());
                    glib::spawn_future_local(async move {
                        match rt::run(async move { c.remove_volume(n).await }).await {
                            Ok(()) => me3.refresh(),
                            Err(e) => me3.toast(&err_text(e)),
                        }
                    });
                });
            });
            row.add_suffix(&del);
            lb.append(&row);
        }
        self.v_box.append(&lb);
    }

    fn render_networks(self: &Rc<Self>) {
        page::clear(&self.n_box);
        let q = self.q();
        let lb = boxed();
        for n in self.networks.borrow().iter().filter(|n| q.is_empty() || n.name.to_lowercase().contains(&q)) {
            let mut sub = vec![n.driver.clone()];
            if n.builtin {
                sub.push(tr!("bawaan"));
            }
            if !n.project.is_empty() {
                sub.push(n.project.clone());
            }
            let row = adw::ActionRow::builder().title(glib::markup_escape_text(&n.name)).subtitle(glib::markup_escape_text(&sub.join(" · "))).build();
            lb.append(&row);
        }
        self.n_box.append(&lb);
    }
}

/// URL web untuk container yang membuka port HTTP umum (lokal: localhost; server: hostname host).
fn web_url(c: &DockerContainer) -> Option<String> {
    // Format ports: "0.0.0.0:8080->80/tcp, :::8080->80/tcp"
    let port = c.ports.split(',').find_map(|p| {
        let (host, cont) = p.trim().split_once("->")?;
        let cport = cont.split('/').next()?;
        if !["80", "443", "3000", "5000", "8000", "8080", "8081", "8443", "9000"].contains(&cport) {
            return None;
        }
        host.rsplit(':').next()?.parse::<u16>().ok()
    })?;
    REF.with(|r| {
        let me = r.borrow().clone()?;
        let h = me.host.borrow().as_ref().map(|h| h.hostname.clone()).unwrap_or_else(|| "localhost".into());
        Some(format!("http://{h}:{port}"))
    })
}

// ---- Kolom daftar container (sama dengan macOS: judul & baris memakai lebar yang sama) ----

const COL_STATUS: i32 = 118;
const COL_PORT: i32 = 92;
const COL_CPU: i32 = 58;
const COL_MEM: i32 = 78;
const COL_ACTIONS: i32 = 108;

fn fixed(w: &impl IsA<gtk::Widget>, width: i32) {
    w.set_size_request(width, -1);
    w.set_hexpand(false);
}

fn icon_btn(icon: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::builder().icon_name(icon).tooltip_text(tip).valign(gtk::Align::Center).build();
    b.add_css_class("flat");
    b
}

fn mono(text: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(text).xalign(1.0).build();
    l.add_css_class("djie-card-addr");
    l
}

fn column_header() -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    b.add_css_class("djie-col-head");
    let name = gtk::Label::builder().label(tr!("Nama").to_uppercase()).xalign(0.0).hexpand(true).build();
    name.set_margin_start(36);
    let mk = |t: String, w: i32, x: f32| {
        let l = gtk::Label::builder().label(t.to_uppercase()).xalign(x).build();
        fixed(&l, w);
        l
    };
    b.append(&name);
    b.append(&mk(tr!("Status"), COL_STATUS, 0.0));
    b.append(&mk(tr!("Port"), COL_PORT, 0.0));
    b.append(&mk("CPU".into(), COL_CPU, 1.0));
    b.append(&mk(tr!("Memori"), COL_MEM, 1.0));
    let sp = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    fixed(&sp, COL_ACTIONS);
    b.append(&sp);
    b.upcast()
}

fn columns_row(name: gtk::Widget, status: gtk::Widget, port: gtk::Widget, cpu: &str, mem: &str, actions: gtk::Box) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    b.add_css_class("djie-col-row");
    name.set_hexpand(true);
    b.append(&name);
    fixed(&status, COL_STATUS);
    status.set_valign(gtk::Align::Center);
    b.append(&status);
    fixed(&port, COL_PORT);
    port.set_valign(gtk::Align::Center);
    b.append(&port);
    let c = mono(cpu);
    fixed(&c, COL_CPU);
    b.append(&c);
    let m = mono(mem);
    fixed(&m, COL_MEM);
    b.append(&m);
    actions.set_halign(gtk::Align::End);
    fixed(&actions, COL_ACTIONS);
    b.append(&actions);
    gtk::ListBoxRow::builder().child(&b).activatable(false).build().upcast()
}

/// Status pendek dengan titik warna.
fn status_text(text: &str, color: &str) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let d = crate::theme::dot(color, 7);
    d.set_valign(gtk::Align::Center);
    b.append(&d);
    let l = gtk::Label::builder().label(text).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
    l.add_css_class("djie-muted");
    b.append(&l);
    b.upcast()
}

fn state_color(state: &str) -> &'static str {
    match state {
        "running" => "#4ADE80",
        "paused" | "restarting" => "#F2A65A",
        "dead" => "#F0616D",
        _ => "#94A3B8",
    }
}

/// "Up 3 days" → "Aktif 3 hari"; "Exited (0) 2 hours ago" → "Berhenti (0)".
fn short_status(c: &DockerContainer) -> String {
    match c.state.as_str() {
        "running" => {
            let mut t = c.status.replace(" (healthy)", "").replace(" (unhealthy)", " ⚠").replace("Less than a second", "<1 second");
            if crate::i18n::english() {
                return t;
            }
            for (a, b) in [
                ("About an hour", "±1 jam"),
                ("About a minute", "±1 menit"),
                ("<1 second", "<1 detik"),
                ("an hour", "1 jam"),
                ("a minute", "1 menit"),
                (" seconds", " detik"),
                (" second", " detik"),
                (" minutes", " menit"),
                (" hours", " jam"),
                (" days", " hari"),
                (" weeks", " minggu"),
                (" months", " bulan"),
                (" years", " tahun"),
                ("Up ", "Aktif "),
            ] {
                t = t.replace(a, b);
            }
            t
        }
        "exited" => match (c.status.find('('), c.status.find(')')) {
            (Some(a), Some(b)) if b > a => tr!("Berhenti {}", &c.status[a..=b]),
            _ => tr!("Berhenti"),
        },
        "paused" => tr!("Dijeda"),
        "restarting" => tr!("Memulai ulang"),
        "created" => tr!("Dibuat"),
        other => other.to_string(),
    }
}

/// "23.2MiB / 7.8GiB" → "23.2 MiB".
fn mem_short(usage: &str) -> String {
    let used = usage.split(" / ").next().unwrap_or(usage).trim();
    let i = used.find(|ch: char| ch.is_ascii_alphabetic()).unwrap_or(used.len());
    if i == 0 || i == used.len() { used.to_string() } else { format!("{} {}", &used[..i], &used[i..]) }
}

/// Port host pertama dari `docker ps` ("0.0.0.0:8000->8000/tcp, …").
fn first_port(ports: &str) -> Option<u16> {
    ports.split(", ").find_map(|p| {
        let (host, _) = p.split_once("->")?;
        host.rsplit(':').next()?.parse().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(mem_short("23.2MiB / 7.8GiB"), "23.2 MiB");
        assert_eq!(first_port("0.0.0.0:8080->80/tcp, [::]:8080->80/tcp"), Some(8080));
        assert_eq!(first_port("6379/tcp"), None);
    }
}
