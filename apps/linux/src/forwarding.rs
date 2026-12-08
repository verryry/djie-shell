//! Port forwarding: aturan local (-L), remote (-R), dan SOCKS (-D) tersimpan di vault, dijalankan
//! sebagai proses `ssh -N` di latar belakang (sama dengan TunnelManager di Mac).

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use djie_core::{ForwardKind, PortForward};
use gtk::glib;

use crate::ctx::{self, Ctx};
use crate::{page, terminal};

#[derive(Clone, PartialEq)]
enum State {
    Starting,
    Running,
    Failed(String),
}

struct Tunnel {
    child: Child,
    temp: Vec<PathBuf>,
    started: Instant,
}

thread_local! {
    static TUNNELS: RefCell<HashMap<String, Tunnel>> = RefCell::new(HashMap::new());
    static STATES: RefCell<HashMap<String, State>> = RefCell::new(HashMap::new());
}

fn state(id: &str) -> Option<State> {
    STATES.with(|s| s.borrow().get(id).cloned())
}

fn set_state(id: &str, st: Option<State>) {
    STATES.with(|s| match st {
        Some(v) => {
            s.borrow_mut().insert(id.to_string(), v);
        }
        None => {
            s.borrow_mut().remove(id);
        }
    });
}

fn spec(f: &PortForward) -> Vec<String> {
    let bind = if f.bind_address.trim().is_empty() { "127.0.0.1".to_string() } else { f.bind_address.trim().to_string() };
    match f.kind {
        ForwardKind::Local => vec!["-L".into(), format!("{bind}:{}:{}:{}", f.bind_port, f.dest_host, f.dest_port)],
        ForwardKind::Remote => vec!["-R".into(), format!("{bind}:{}:{}:{}", f.bind_port, f.dest_host, f.dest_port)],
        ForwardKind::Dynamic => vec!["-D".into(), format!("{bind}:{}", f.bind_port)],
    }
}

fn start(ctx: &Ctx, f: &PortForward) {
    let Some(host) = ctx.host(&f.host_id) else {
        set_state(&f.id, Some(State::Failed(tr!("host terhapus"))));
        return;
    };
    let key = host.key_id.as_ref().and_then(|id| ctx.key(id));
    let jump = host.jump_host_id.as_ref().and_then(|id| ctx.host(id));
    let mut extra = vec!["-N".to_string(), "-o".into(), "ExitOnForwardFailure=yes".into(), "-o".into(), "BatchMode=no".into()];
    extra.extend(spec(f));
    let cmd = terminal::SshCommand::build_with(&host, key.as_ref(), jump.as_ref(), &extra);
    let (argv, env) = terminal::wrap_for_sandbox(cmd.args, cmd.env);
    let mut c = Command::new(&argv[0]);
    c.args(&argv[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    for e in &env {
        if let Some((k, v)) = e.split_once('=') {
            c.env(k, v);
        }
    }
    // Tanpa terminal: askpass dipakai untuk password/passphrase
    c.env_remove("SSH_TTY");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    match c.spawn() {
        Ok(child) => {
            TUNNELS.with(|t| t.borrow_mut().insert(f.id.clone(), Tunnel { child, temp: cmd.temp_files, started: Instant::now() }));
            set_state(&f.id, Some(State::Starting));
        }
        Err(e) => {
            for p in cmd.temp_files {
                let _ = std::fs::remove_file(p);
            }
            set_state(&f.id, Some(State::Failed(e.to_string())));
        }
    }
}

fn stop(id: &str) {
    if let Some(mut t) = TUNNELS.with(|t| t.borrow_mut().remove(id)) {
        let _ = t.child.kill();
        let _ = t.child.wait();
        for p in t.temp {
            let _ = std::fs::remove_file(p);
        }
    }
    set_state(id, None);
}

/// Hentikan semua tunnel (vault dikunci / app ditutup).
pub fn stop_all() {
    let ids: Vec<String> = TUNNELS.with(|t| t.borrow().keys().cloned().collect());
    for id in ids {
        stop(&id);
    }
}

/// Periksa proses: keluar → gagal; hidup > 2,5 detik → aktif. Kembalikan `true` bila ada perubahan.
fn poll() -> bool {
    let mut changed = false;
    let ids: Vec<String> = TUNNELS.with(|t| t.borrow().keys().cloned().collect());
    for id in ids {
        let exited = TUNNELS.with(|t| {
            let mut t = t.borrow_mut();
            let tun = t.get_mut(&id)?;
            match tun.child.try_wait() {
                Ok(Some(status)) => {
                    let mut err = String::new();
                    if let Some(mut s) = tun.child.stderr.take() {
                        let _ = s.read_to_string(&mut err);
                    }
                    let msg = err.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("").to_string();
                    let tun = t.remove(&id)?;
                    for p in tun.temp {
                        let _ = std::fs::remove_file(p);
                    }
                    Some(if msg.is_empty() { tr!("ssh keluar dengan kode {}", status.code().unwrap_or(-1)) } else { crate::i18n::msg(&msg) })
                }
                Ok(None) => {
                    if tun.started.elapsed() > Duration::from_millis(2500) && state(&id) == Some(State::Starting) {
                        set_state(&id, Some(State::Running));
                        changed = true;
                    }
                    None
                }
                Err(_) => None,
            }
        });
        if let Some(msg) = exited {
            set_state(&id, Some(State::Failed(msg)));
            changed = true;
        }
    }
    changed
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let add = gtk::Button::builder().build();
    add.set_child(Some(&adw::ButtonContent::builder().icon_name("list-add-symbolic").label(tr!("Aturan Baru")).build()));
    add.add_css_class("suggested-action");
    let c = ctx.clone();
    add.connect_clicked(move |_| editor(&c, None));
    let (root, body) = page::scaffold("Port Forwarding", &tr!("Teruskan port lewat SSH: local, remote, atau proxy SOCKS"), &[add.upcast()]);

    let refresh: Rc<dyn Fn()> = {
        let (c, b) = (ctx.clone(), body.clone());
        Rc::new(move || render(&c, &b))
    };
    {
        let r = refresh.clone();
        ctx.on_change(move || r());
    }
    // Pantau proses tunnel
    {
        let r = refresh.clone();
        glib::timeout_add_local(Duration::from_millis(500), move || {
            if poll() {
                r();
            }
            glib::ControlFlow::Continue
        });
    }
    REFRESH.with(|f| *f.borrow_mut() = Some(refresh));
    root
}

thread_local! {
    static REFRESH: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

fn refresh() {
    if let Some(f) = REFRESH.with(|f| f.borrow().clone()) {
        f();
    }
}

fn describe(ctx: &Ctx, f: &PortForward) -> String {
    let via = ctx.host(&f.host_id).map(|h| ctx::host_title(&h)).unwrap_or_else(|| tr!("host terhapus"));
    let bind = if f.bind_address.trim().is_empty() { "127.0.0.1" } else { f.bind_address.trim() };
    match f.kind {
        ForwardKind::Dynamic => tr!("SOCKS {}:{}  via {}", bind, f.bind_port, via),
        _ => tr!("{}:{} → {}:{}  via {}", bind, f.bind_port, f.dest_host, f.dest_port, via),
    }
}

fn render(ctx: &Ctx, body: &gtk::Box) {
    page::clear(body);
    if ctx.vault().is_none() {
        stop_all();
        return;
    }
    let rules = ctx.vault().map(|v| v.forwards()).unwrap_or_default();
    if rules.is_empty() {
        let has_hosts = !ctx.hosts().is_empty();
        body.append(
            &adw::StatusPage::builder()
                .icon_name("network-transmit-receive-symbolic")
                .title(tr!("Belum ada aturan"))
                .description(if has_hosts {
                    tr!("Contoh: buka database server di localhost:5433 lewat tunnel SSH.")
                } else {
                    tr!("Tambahkan host dulu, lalu buat aturan port forwarding.")
                })
                .vexpand(true)
                .build(),
        );
        return;
    }
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    for f in rules {
        let kind = match f.kind {
            ForwardKind::Local => "Local (-L)",
            ForwardKind::Remote => "Remote (-R)",
            ForwardKind::Dynamic => "SOCKS (-D)",
        };
        let title = if f.label.trim().is_empty() { tr!("Tanpa nama") } else { f.label.clone() };
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&title))
            .subtitle(glib::markup_escape_text(&format!("{kind} · {}", describe(ctx, &f))))
            .build();
        row.set_subtitle_lines(2);
        let st = state(&f.id);
        let chip = gtk::Label::new(Some(&match &st {
            None => tr!("Mati"),
            Some(State::Starting) => tr!("Menghubungkan"),
            Some(State::Running) => tr!("Aktif"),
            Some(State::Failed(_)) => tr!("Gagal"),
        }));
        chip.add_css_class("djie-chip");
        match &st {
            Some(State::Running) => chip.add_css_class("online"),
            Some(State::Failed(m)) => {
                chip.add_css_class("offline");
                chip.set_tooltip_text(Some(m));
                row.set_subtitle(&glib::markup_escape_text(&format!("{kind} · {}\n{m}", describe(ctx, &f))));
            }
            _ => {}
        }
        chip.set_valign(gtk::Align::Center);
        row.add_suffix(&chip);

        let sw = gtk::Switch::builder().valign(gtk::Align::Center).active(matches!(st, Some(State::Starting) | Some(State::Running))).build();
        {
            let (c, f) = (ctx.clone(), f.clone());
            sw.connect_state_set(move |_, on| {
                if on { start(&c, &f) } else { stop(&f.id) }
                glib::idle_add_local_once(refresh);
                glib::Propagation::Proceed
            });
        }
        row.add_prefix(&sw);

        let edit = gtk::Button::builder().icon_name("document-edit-symbolic").tooltip_text(tr!("Edit")).valign(gtk::Align::Center).build();
        edit.add_css_class("flat");
        let (c, ff) = (ctx.clone(), f.clone());
        edit.connect_clicked(move |_| editor(&c, Some(ff.clone())));
        row.add_suffix(&edit);
        let del = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text(tr!("Hapus")).valign(gtk::Align::Center).build();
        del.add_css_class("flat");
        let (c, id, name) = (ctx.clone(), f.id.clone(), f.label.clone());
        del.connect_clicked(move |_| {
            let (c2, id) = (c.clone(), id.clone());
            c.confirm_delete(
                &tr!("Hapus port forwarding “{}”?", name),
                &tr!("Tunnel yang sedang jalan akan dihentikan, lalu aturannya dihapus. Tidak bisa dibatalkan."),
                &tr!("Hapus"),
                move || {
                    stop(&id);
                    if let Some(v) = c2.vault() {
                        match v.delete_forward(id.clone()) {
                            Ok(()) => c2.changed(),
                            Err(e) => c2.error(e),
                        }
                    }
                },
            );
        });
        row.add_suffix(&del);
        list.append(&row);
    }
    body.append(&list);
}

fn editor(ctx: &Ctx, existing: Option<PortForward>) {
    let hosts = ctx.hosts();
    if hosts.is_empty() {
        return ctx.toast(&tr!("Tambahkan host dulu, lalu buat aturan port forwarding."));
    }
    let is_new = existing.is_none();
    let f = existing.unwrap_or(PortForward {
        id: String::new(),
        label: String::new(),
        host_id: hosts[0].id.clone(),
        kind: ForwardKind::Local,
        bind_address: "127.0.0.1".into(),
        bind_port: 5433,
        dest_host: "localhost".into(),
        dest_port: 5432,
        updated_at: 0,
        deleted: false,
    });
    let dialog = adw::Dialog::builder().title(if is_new { tr!("Aturan Baru") } else { tr!("Edit Aturan") }).content_width(520).build();
    let pg = adw::PreferencesPage::new();
    let g = adw::PreferencesGroup::new();
    let name = adw::EntryRow::builder().title(tr!("Nama (mis. Postgres produksi)")).text(&f.label).build();
    let names: Vec<String> = hosts.iter().map(ctx::host_title).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let via = adw::ComboRow::builder().title(tr!("Lewat host")).model(&gtk::StringList::new(&refs)).build();
    via.set_selected(hosts.iter().position(|h| h.id == f.host_id).unwrap_or(0) as u32);
    let kind = adw::ComboRow::builder().title(tr!("Jenis")).model(&gtk::StringList::new(&["Local (-L)", "Remote (-R)", "SOCKS (-D)"])).build();
    kind.set_selected(match f.kind {
        ForwardKind::Local => 0,
        ForwardKind::Remote => 1,
        ForwardKind::Dynamic => 2,
    });
    g.add(&name);
    g.add(&via);
    g.add(&kind);
    pg.add(&g);

    let g2 = adw::PreferencesGroup::new();
    let bind = adw::EntryRow::builder().title(tr!("Alamat lokal")).text(&f.bind_address).build();
    let bport = adw::SpinRow::with_range(1.0, 65535.0, 1.0);
    bport.set_title(&tr!("Port"));
    bport.set_value(f.bind_port as f64);
    let dest = adw::EntryRow::builder().title(tr!("Host tujuan")).text(&f.dest_host).build();
    let dport = adw::SpinRow::with_range(1.0, 65535.0, 1.0);
    dport.set_title(&tr!("Port"));
    dport.set_value(f.dest_port as f64);
    g2.add(&bind);
    g2.add(&bport);
    g2.add(&dest);
    g2.add(&dport);
    pg.add(&g2);

    let sync = {
        let (kind, g2, bind, dest, dport) = (kind.clone(), g2.clone(), bind.clone(), dest.clone(), dport.clone());
        move || {
            let k = kind.selected();
            g2.set_description(Some(&match k {
                0 => tr!("Port di komputer ini diteruskan ke tujuan yang bisa dijangkau server. Contoh: 127.0.0.1:5433 → localhost:5432 (database di server)."),
                1 => tr!("Port di server diteruskan ke tujuan di sisi komputer ini. Contoh: membuka web lokal ke server."),
                _ => tr!("Proxy SOCKS di komputer ini; semua lalu lintas keluar lewat server. Atur browser ke proxy SOCKS tersebut."),
            }));
            bind.set_title(&if k == 1 { tr!("Alamat di server") } else { tr!("Alamat lokal") });
            dest.set_visible(k != 2);
            dport.set_visible(k != 2);
        }
    };
    sync();
    let s = sync.clone();
    kind.connect_selected_notify(move |_| s());

    let header = adw::HeaderBar::new();
    let save = gtk::Button::with_label(&tr!("Simpan"));
    save.add_css_class("suggested-action");
    header.pack_end(&save);
    {
        let (ctx, dialog) = (ctx.clone(), dialog.clone());
        save.connect_clicked(move |_| {
            let mut r = f.clone();
            r.label = name.text().trim().to_string();
            r.host_id = hosts.get(via.selected() as usize).map(|h| h.id.clone()).unwrap_or_default();
            r.kind = match kind.selected() {
                1 => ForwardKind::Remote,
                2 => ForwardKind::Dynamic,
                _ => ForwardKind::Local,
            };
            r.bind_address = bind.text().trim().to_string();
            r.bind_port = bport.value() as u16;
            r.dest_host = dest.text().trim().to_string();
            r.dest_port = dport.value() as u16;
            if r.kind != ForwardKind::Dynamic && r.dest_host.is_empty() {
                return ctx.toast(&tr!("Host tujuan"));
            }
            let Some(v) = ctx.vault() else { return };
            let was_running = matches!(state(&r.id), Some(State::Starting | State::Running));
            match v.upsert_forward(r) {
                Ok(saved) => {
                    dialog.close();
                    // Aturan yang sedang jalan dimulai ulang dengan pengaturan baru
                    if was_running && !is_new {
                        stop(&saved.id);
                        start(&ctx, &saved);
                    }
                    ctx.changed();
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
