//! Info server: spesifikasi + grafik live CPU, RAM, jaringan, dan storage (ServerMonitor dari core).
//! Dibuka sebagai tab sendiri; koneksi ditutup saat tab ditutup.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use djie_core::{Host, ServerInfo, ServerMonitor, ServerSample};
use gtk::glib;

use crate::ctx::{self, Ctx};
use crate::widgets::{self, Chart, Meter};
use crate::{rt, theme};

const INTERVAL: Duration = Duration::from_secs(3);
/// 3 menit riwayat.
const WINDOW: usize = 60;

pub fn open(ctx: &Ctx, host: &Host) {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    // ---- Header ----
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.set_margin_top(18);
    header.set_margin_start(24);
    header.set_margin_end(24);
    header.set_margin_bottom(8);
    header.append(&theme::color_tile(&host.color, "preferences-system-details-symbolic", 40));
    let names = gtk::Box::new(gtk::Orientation::Vertical, 2);
    names.set_valign(gtk::Align::Center);
    names.set_hexpand(true);
    let title = gtk::Label::builder().label(ctx::host_title(host)).xalign(0.0).build();
    title.add_css_class("djie-title");
    let status = widgets::hint(&tr!("Membaca info server…"));
    names.append(&title);
    names.append(&status);
    header.append(&names);
    let term = gtk::Button::builder().valign(gtk::Align::Center).build();
    term.set_child(Some(&adw::ButtonContent::builder().icon_name("utilities-terminal-symbolic").label(tr!("Buka terminal")).build()));
    {
        let (c, h) = (ctx.clone(), host.clone());
        term.connect_clicked(move |_| crate::terminal::open_host(&c, &h, None));
    }
    header.append(&term);
    root.append(&header);

    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).vexpand(true).build();
    let loading = gtk::Box::new(gtk::Orientation::Vertical, 12);
    loading.set_valign(gtk::Align::Center);
    loading.append(&gtk::Spinner::builder().spinning(true).width_request(24).height_request(24).build());
    loading.append(&widgets::hint(&tr!("Membaca info server…")));
    stack.add_named(&loading, Some("loading"));

    let failed = adw::StatusPage::builder().icon_name("dialog-warning-symbolic").title(tr!("Tidak bisa dihubungi")).build();
    let retry = gtk::Button::with_label(&tr!("Coba lagi"));
    retry.add_css_class("pill");
    retry.set_halign(gtk::Align::Center);
    failed.set_child(Some(&retry));
    stack.add_named(&failed, Some("failed"));

    let view = View::new();
    let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&view.root).build();
    stack.add_named(&scroll, Some("ready"));
    root.append(&stack);

    let alive = Rc::new(Cell::new(true));
    let monitor: Rc<RefCell<Option<Arc<ServerMonitor>>>> = Rc::new(RefCell::new(None));
    let generation = Rc::new(Cell::new(0u32));

    let start = {
        let (ctx, host, stack, status, failed, view, alive, monitor, generation) =
            (ctx.clone(), host.clone(), stack.clone(), status.clone(), failed.clone(), view.clone(), alive.clone(), monitor.clone(), generation.clone());
        move || {
            let gen_now = generation.get() + 1;
            generation.set(gen_now);
            stack.set_visible_child_name("loading");
            status.set_label(&tr!("Membaca info server…"));
            view.reset();
            let (jump, target) = ctx.targets(&host);
            let (stack, status, failed, view, alive, monitor, generation) =
                (stack.clone(), status.clone(), failed.clone(), view.clone(), alive.clone(), monitor.clone(), generation.clone());
            glib::spawn_future_local(async move {
                let res = rt::run(async move {
                    let m = ServerMonitor::connect_via(jump, target).await?;
                    let info = m.info().await?;
                    Ok::<_, djie_core::CoreError>((m, info))
                })
                .await;
                if !alive.get() || generation.get() != gen_now {
                    return;
                }
                let (m, info) = match res {
                    Ok(v) => v,
                    Err(e) => {
                        failed.set_description(Some(&glib::markup_escape_text(&crate::i18n::msg(&e.to_string()))));
                        stack.set_visible_child_name("failed");
                        status.set_label(&tr!("Info server"));
                        return;
                    }
                };
                view.set_info(&info);
                if !info.hostname.is_empty() {
                    status.set_label(&format!("{} · {}", info.hostname, tr!("Live · tiap 3 detik")));
                } else {
                    status.set_label(&tr!("Live · tiap 3 detik"));
                }
                stack.set_visible_child_name("ready");
                *monitor.borrow_mut() = Some(m.clone());
                while alive.get() && generation.get() == gen_now {
                    let mm = m.clone();
                    match rt::run(async move { mm.sample().await }).await {
                        Ok(s) => view.add(&s),
                        Err(e) => {
                            failed.set_description(Some(&glib::markup_escape_text(&crate::i18n::msg(&e.to_string()))));
                            stack.set_visible_child_name("failed");
                            return;
                        }
                    }
                    glib::timeout_future(INTERVAL).await;
                }
            });
        }
    };
    let s = start.clone();
    retry.connect_clicked(move |_| s());

    let close = {
        let (alive, monitor) = (alive.clone(), monitor.clone());
        move || {
            alive.set(false);
            if let Some(m) = monitor.borrow_mut().take() {
                rt::runtime().spawn(async move { m.close().await });
            }
        }
    };
    ctx.add_tab(&root, &format!("{} · {}", tr!("Info server"), ctx::host_title(host)), "preferences-system-details-symbolic", close);
    start();
}

/// Isi halaman: spesifikasi, grafik, storage.
#[derive(Clone)]
struct View {
    root: gtk::Box,
    specs: gtk::ListBox,
    cpu: Chart,
    cpu_v: gtk::Label,
    mem: Chart,
    mem_v: gtk::Label,
    net: Chart,
    net_v: gtk::Label,
    usage: gtk::Box,
    ram_meter: Rc<RefCell<Option<(Meter, gtk::Label)>>>,
    prev: Rc<RefCell<Option<(ServerSample, Instant)>>>,
}

impl View {
    fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        root.set_margin_start(24);
        root.set_margin_end(24);
        root.set_margin_bottom(24);

        let specs = gtk::ListBox::new();
        specs.add_css_class("boxed-list");
        specs.set_selection_mode(gtk::SelectionMode::None);
        root.append(&specs);

        let grid = gtk::Grid::builder().column_spacing(12).row_spacing(12).column_homogeneous(true).build();
        let (c1, cpu_v) = widgets::titled_card("CPU", "#3FD0B4");
        let cpu = Chart::new(&["#3FD0B4"], WINDOW, 90, Some(100.0), true);
        c1.append(&cpu.area);
        let (c2, mem_v) = widgets::titled_card("RAM", "#9D7CF2");
        let mem = Chart::new(&["#9D7CF2"], WINDOW, 90, Some(100.0), true);
        c2.append(&mem.area);
        let (c3, net_v) = widgets::titled_card(&tr!("Jaringan"), "#5B9CF5");
        let net = Chart::new(&["#5B9CF5", "#F2A65A"], WINDOW, 90, None, false);
        c3.append(&net.area);
        grid.attach(&c1, 0, 0, 1, 1);
        grid.attach(&c2, 1, 0, 1, 1);
        grid.attach(&c3, 0, 1, 2, 1);
        root.append(&grid);

        let usage = gtk::Box::new(gtk::Orientation::Vertical, 12);
        usage.add_css_class("djie-card");
        root.append(&usage);

        View { root, specs, cpu, cpu_v, mem, mem_v, net, net_v, usage, ram_meter: Rc::new(RefCell::new(None)), prev: Rc::new(RefCell::new(None)) }
    }

    fn reset(&self) {
        self.cpu.clear();
        self.mem.clear();
        self.net.clear();
        *self.prev.borrow_mut() = None;
    }

    fn set_info(&self, i: &ServerInfo) {
        self.specs.remove_all();
        let cpu_model = if i.cpu_model.trim().is_empty() || i.cpu_model.trim() == "-" { i.arch.clone() } else { format!("{} · {}", i.cpu_model, i.arch) };
        let cpu = if i.cpu_cores > 0 { tr!("{} · {} core", cpu_model, i.cpu_cores) } else { cpu_model };
        let mut rows = vec![
            ("computer-symbolic", "OS".to_string(), if i.os.is_empty() { "—".into() } else { i.os.clone() }),
            ("emblem-system-symbolic", "Kernel".to_string(), i.kernel.clone()),
            ("preferences-system-details-symbolic", "CPU".to_string(), cpu),
            ("document-open-recent-symbolic", "Uptime".to_string(), i.uptime_secs.map(widgets::uptime).unwrap_or_else(|| "—".into())),
        ];
        if !i.load.is_empty() {
            rows.push(("power-profile-performance-symbolic", "Load".to_string(), i.load.clone()));
        }
        for (icon, k, v) in rows {
            let row = adw::ActionRow::builder().title(k).build();
            row.add_prefix(&gtk::Image::from_icon_name(icon));
            let l = gtk::Label::builder().label(v).selectable(true).wrap(true).max_width_chars(60).xalign(1.0).justify(gtk::Justification::Right).build();
            l.add_css_class("djie-muted");
            row.add_suffix(&l);
            self.specs.append(&row);
        }

        crate::page::clear(&self.usage);
        let add = |label: String, used: u64, total: u64, color: &str| -> (Meter, gtk::Label) {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 5);
            let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let l = gtk::Label::builder().label(label).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
            let v = gtk::Label::new(Some(&format!("{} / {}", widgets::bytes(used), widgets::bytes(total))));
            v.add_css_class("djie-card-addr");
            head.append(&l);
            head.append(&v);
            let m = Meter::new(color);
            m.set(widgets::fraction(used, total));
            b.append(&head);
            b.append(&m.area);
            self.usage.append(&b);
            (m, v)
        };
        let ram = add("RAM".into(), i.mem_used_bytes, i.mem_total_bytes, "#9D7CF2");
        *self.ram_meter.borrow_mut() = Some(ram);
        if i.swap_total_bytes > 0 {
            add("Swap".into(), i.swap_used_bytes, i.swap_total_bytes, "#94A3B8");
        }
        for d in &i.disks {
            let name = if d.mount == "/" { tr!("Storage (/)") } else { d.mount.clone() };
            add(name, d.used_bytes, d.total_bytes, "#F2A65A");
        }
    }

    fn add(&self, s: &ServerSample) {
        let now = Instant::now();
        let (mut rx, mut tx) = (0.0, 0.0);
        if let Some((p, t)) = self.prev.borrow().as_ref() {
            let dt = now.duration_since(*t).as_secs_f64().max(0.5);
            if s.net_rx_bytes >= p.net_rx_bytes && s.net_tx_bytes >= p.net_tx_bytes {
                rx = (s.net_rx_bytes - p.net_rx_bytes) as f64 / dt;
                tx = (s.net_tx_bytes - p.net_tx_bytes) as f64 / dt;
            }
        }
        *self.prev.borrow_mut() = Some((s.clone(), now));
        let mem = widgets::fraction(s.mem_used_bytes, s.mem_total_bytes);
        self.cpu.push(&[s.cpu_percent as f64], WINDOW);
        self.mem.push(&[mem * 100.0], WINDOW);
        self.net.push(&[rx, tx], WINDOW);
        self.cpu_v.set_label(&format!("{:.0}%", s.cpu_percent));
        self.mem_v.set_label(&format!("{} / {}", widgets::bytes(s.mem_used_bytes), widgets::bytes(s.mem_total_bytes)));
        self.net_v.set_label(&format!("↓ {}  ↑ {}", widgets::rate(rx), widgets::rate(tx)));
        if let Some((m, v)) = self.ram_meter.borrow().as_ref() {
            m.set(mem);
            v.set_label(&format!("{} / {}", widgets::bytes(s.mem_used_bytes), widgets::bytes(s.mem_total_bytes)));
        }
    }
}
