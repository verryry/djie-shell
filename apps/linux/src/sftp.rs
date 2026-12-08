//! SFTP dua panel: komputer ini ↔ server, transfer dengan progress & batal, dan aksi file
//! (folder baru, ganti nama, chmod, hapus, salin path, edit teks di Djie Shell). Satu tab per host.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use adw::prelude::*;
use djie_core::{Host, RemoteEntry, SftpClient, TransferProgress};
use gtk::{gdk, gio, glib};

use crate::ctx::{self, Ctx};
use crate::{config, rt, widgets};

/// Satu baris file (lokal atau server).
#[derive(Clone)]
struct Entry {
    name: String,
    path: String,
    is_dir: bool,
    size: u64,
    modified: i64,
    permissions: u32,
}

impl From<RemoteEntry> for Entry {
    fn from(e: RemoteEntry) -> Self {
        Entry { name: e.name, path: e.path, is_dir: e.is_dir, size: e.size, modified: e.modified, permissions: e.permissions }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Local,
    Remote,
}

/// Panel daftar file.
struct Pane {
    side: Side,
    cwd: RefCell<String>,
    entries: RefCell<Vec<Entry>>,
    list: gtk::ListBox,
    path: gtk::Entry,
    status: gtk::Label,
    hidden: Cell<bool>,
}

impl Pane {
    fn selected(&self) -> Vec<Entry> {
        let e = self.entries.borrow();
        self.list.selected_rows().iter().filter_map(|r| e.get(r.index() as usize).cloned()).collect()
    }
}

pub struct Sftp {
    ctx: std::rc::Weak<crate::ctx::App>,
    host: Host,
    client: RefCell<Option<Arc<SftpClient>>>,
    local: Rc<Pane>,
    remote: Rc<Pane>,
    transfers: gtk::ListBox,
    transfers_box: gtk::Box,
    stack: gtk::Stack,
    failed: adw::StatusPage,
    alive: Cell<bool>,
}

pub fn open(ctx: &Ctx, host: &Host) {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).vexpand(true).build();

    let loading = gtk::Box::new(gtk::Orientation::Vertical, 12);
    loading.set_valign(gtk::Align::Center);
    loading.append(&gtk::Spinner::builder().spinning(true).width_request(24).height_request(24).build());
    loading.append(&widgets::hint(&tr!("Menghubungkan…")));
    stack.add_named(&loading, Some("loading"));

    let failed = adw::StatusPage::builder().icon_name("dialog-warning-symbolic").title(tr!("Tidak bisa membuka SFTP")).build();
    let retry = gtk::Button::with_label(&tr!("Coba lagi"));
    retry.add_css_class("pill");
    retry.set_halign(gtk::Align::Center);
    failed.set_child(Some(&retry));
    stack.add_named(&failed, Some("failed"));

    let local = new_pane(Side::Local);
    let remote = new_pane(Side::Remote);
    let transfers = gtk::ListBox::new();
    transfers.add_css_class("boxed-list");
    transfers.set_selection_mode(gtk::SelectionMode::None);
    let transfers_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    transfers_box.set_margin_start(12);
    transfers_box.set_margin_end(12);
    transfers_box.set_margin_bottom(10);
    transfers_box.set_visible(false);

    let me = Rc::new(Sftp {
        ctx: Rc::downgrade(ctx),
        host: host.clone(),
        client: RefCell::new(None),
        local,
        remote,
        transfers,
        transfers_box: transfers_box.clone(),
        stack: stack.clone(),
        failed,
        alive: Cell::new(true),
    });

    // ---- Tata letak panel ----
    let panes = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    panes.set_homogeneous(true);
    panes.append(&pane_widget(&me, &me.local, &tr!("Komputer ini"), "computer-symbolic"));
    panes.append(&pane_widget(&me, &me.remote, &ctx::host_title(host), "folder-remote-symbolic"));

    let ready = gtk::Box::new(gtk::Orientation::Vertical, 0);
    panes.set_vexpand(true);
    ready.append(&panes);
    let th = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let tt = gtk::Label::builder().label(tr!("Transfer")).xalign(0.0).hexpand(true).build();
    tt.add_css_class("heading");
    let clear = gtk::Button::with_label(&tr!("Bersihkan selesai"));
    clear.add_css_class("flat");
    th.append(&tt);
    th.append(&clear);
    transfers_box.append(&th);
    transfers_box.append(&gtk::ScrolledWindow::builder().child(&me.transfers).max_content_height(160).propagate_natural_height(true).build());
    ready.append(&transfers_box);
    stack.add_named(&ready, Some("ready"));
    root.append(&stack);

    {
        let m = me.clone();
        clear.connect_clicked(move |_| {
            let mut i = 0;
            while let Some(row) = m.transfers.row_at_index(i) {
                if row.widget_name() == "done" {
                    m.transfers.remove(&row);
                } else {
                    i += 1;
                }
            }
            m.transfers_box.set_visible(m.transfers.row_at_index(0).is_some());
        });
    }
    {
        let m = me.clone();
        retry.connect_clicked(move |_| m.connect());
    }

    let m = me.clone();
    ctx.add_tab(&root, &tr!("SFTP · {}", ctx::host_title(host)), "folder-remote-symbolic", move || {
        m.alive.set(false);
        if let Some(c) = m.client.borrow_mut().take() {
            rt::runtime().spawn(async move { c.close().await });
        }
    });
    me.load_local(config::home().to_string_lossy().into_owned());
    me.connect();
}

fn new_pane(side: Side) -> Rc<Pane> {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Multiple);
    list.add_css_class("djie-files");
    Rc::new(Pane {
        side,
        cwd: RefCell::new(String::new()),
        entries: RefCell::new(Vec::new()),
        list,
        path: gtk::Entry::builder().hexpand(true).build(),
        status: widgets::hint(""),
        hidden: Cell::new(false),
    })
}

fn icon_button(icon: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::builder().icon_name(icon).tooltip_text(tip).build();
    b.add_css_class("flat");
    b
}

fn pane_widget(me: &Rc<Sftp>, pane: &Rc<Pane>, title: &str, icon: &str) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    b.set_margin_top(10);
    b.set_margin_start(12);
    b.set_margin_end(12);
    b.set_margin_bottom(8);
    b.set_width_request(300);

    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    head.append(&gtk::Image::from_icon_name(icon));
    let t = gtk::Label::builder().label(title).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build();
    t.add_css_class("heading");
    head.append(&t);
    let action = if pane.side == Side::Local {
        let up = gtk::Button::builder().tooltip_text(tr!("Upload ke server")).build();
        up.set_child(Some(&adw::ButtonContent::builder().icon_name("go-up-symbolic").label(tr!("Upload")).build()));
        up
    } else {
        let down = gtk::Button::builder().tooltip_text(tr!("Download ke komputer ini")).build();
        down.set_child(Some(&adw::ButtonContent::builder().icon_name("go-down-symbolic").label(tr!("Download")).build()));
        down
    };
    action.add_css_class("suggested-action");
    head.append(&action);
    b.append(&head);

    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    let parent = icon_button("go-up-symbolic", &tr!("Folder induk"));
    let home = icon_button("go-home-symbolic", &tr!("Home"));
    let reload = icon_button("view-refresh-symbolic", &tr!("Muat ulang"));
    let mkdir = icon_button("folder-new-symbolic", &tr!("Folder baru"));
    let hidden = gtk::ToggleButton::builder().icon_name("view-reveal-symbolic").tooltip_text(tr!("File tersembunyi")).build();
    hidden.add_css_class("flat");
    bar.append(&parent);
    bar.append(&home);
    bar.append(&pane.path);
    bar.append(&reload);
    bar.append(&mkdir);
    bar.append(&hidden);
    b.append(&bar);

    // Popover menu ditempel ke pembungkus, bukan ke ListBox (remove_all() ListBox ikut mencoba melepas popover)
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    holder.append(&pane.list);
    let scroll = gtk::ScrolledWindow::builder().vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).child(&holder).build();
    scroll.add_css_class("djie-card");
    scroll.add_css_class("djie-files-frame");
    b.append(&scroll);
    b.append(&pane.status);

    let side = pane.side;
    let go = {
        let me = Rc::downgrade(me);
        move |path: String| {
            if let Some(me) = me.upgrade() {
                if side == Side::Local { me.load_local(path) } else { me.load_remote(path) }
            }
        }
    };
    {
        let (p, go) = (pane.clone(), go.clone());
        parent.connect_clicked(move |_| {
            let cwd = p.cwd.borrow().clone();
            let up = Path::new(&cwd).parent().map(|x| x.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into());
            go(up);
        });
    }
    {
        let (go, me) = (go.clone(), Rc::downgrade(me));
        home.connect_clicked(move |_| {
            if side == Side::Local {
                go(config::home().to_string_lossy().into_owned());
            } else if let Some(me) = me.upgrade() {
                me.remote_home();
            }
        });
    }
    {
        let (p, go) = (pane.clone(), go.clone());
        reload.connect_clicked(move |_| go(p.cwd.borrow().clone()));
    }
    {
        let go = go.clone();
        pane.path.connect_activate(move |e| go(e.text().to_string()));
    }
    {
        let (p, go) = (pane.clone(), go.clone());
        hidden.connect_toggled(move |b| {
            p.hidden.set(b.is_active());
            go(p.cwd.borrow().clone());
        });
    }
    {
        let (me, p) = (Rc::downgrade(me), pane.clone());
        mkdir.connect_clicked(move |_| {
            if let Some(me) = me.upgrade() {
                me.new_folder(&p);
            }
        });
    }
    {
        let me = Rc::downgrade(me);
        let p = pane.clone();
        action.connect_clicked(move |_| {
            if let Some(me) = me.upgrade() {
                if side == Side::Local { me.upload(p.selected()) } else { me.download(p.selected()) }
            }
        });
    }
    // Aktifkan baris: buka folder / edit file
    {
        let (me, p, go) = (Rc::downgrade(me), pane.clone(), go.clone());
        pane.list.connect_row_activated(move |_, row| {
            let Some(e) = p.entries.borrow().get(row.index() as usize).cloned() else { return };
            if e.is_dir {
                go(e.path.clone());
            } else if let Some(me) = me.upgrade() {
                if side == Side::Remote { me.edit(&e) } else { open_local_file(&me, &e.path) }
            }
        });
    }
    install_context_menu(me, pane, &holder);
    b.upcast()
}

fn open_local_file(me: &Sftp, path: &str) {
    if let Some(ctx) = me.ctx.upgrade() {
        let f = gio::File::for_path(path);
        gtk::FileLauncher::new(Some(&f)).launch(Some(&ctx.window), gio::Cancellable::NONE, |_| {});
    }
}

fn install_context_menu(me: &Rc<Sftp>, pane: &Rc<Pane>, holder: &gtk::Box) {
    let group = gio::SimpleActionGroup::new();
    let add = |name: &str, f: Box<dyn Fn()>| {
        let a = gio::SimpleAction::new(name, None);
        a.connect_activate(move |_, _| f());
        group.add_action(&a);
    };
    let menu = gio::Menu::new();
    let s1 = gio::Menu::new();
    let s2 = gio::Menu::new();
    let w = Rc::downgrade(me);
    let p = pane.clone();
    let with = move |f: fn(&Rc<Sftp>, &Rc<Pane>)| {
        let (w, p) = (w.clone(), p.clone());
        Box::new(move || {
            if let Some(me) = w.upgrade() {
                f(&me, &p)
            }
        }) as Box<dyn Fn()>
    };
    if pane.side == Side::Remote {
        add("edit", with(|me, p| if let Some(e) = p.selected().into_iter().find(|e| !e.is_dir) { me.edit(&e) }));
        add("download", with(|me, p| me.download(p.selected())));
        s1.append(Some(&tr!("Edit di Djie Shell")), Some("files.edit"));
        s1.append(Some(&tr!("Download")), Some("files.download"));
        add("chmod", with(|me, p| if let Some(e) = p.selected().into_iter().next() { me.chmod(&e) }));
        s2.append(Some(&tr!("Ubah izin (chmod)…")), Some("files.chmod"));
    } else {
        add("upload", with(|me, p| me.upload(p.selected())));
        add("open", with(|me, p| if let Some(e) = p.selected().into_iter().next() { open_local_file(me, &e.path) }));
        s1.append(Some(&tr!("Upload")), Some("files.upload"));
        s1.append(Some(&tr!("Buka")), Some("files.open"));
    }
    add("rename", with(|me, p| if let Some(e) = p.selected().into_iter().next() { me.rename(p, &e) }));
    add("copy-path", with(|me, p| {
        let paths: Vec<String> = p.selected().into_iter().map(|e| e.path).collect();
        if !paths.is_empty() {
            ctx::copy_text(&paths.join("\n"));
            if let Some(c) = me.ctx.upgrade() {
                c.toast(&tr!("Path disalin"));
            }
        }
    }));
    add("delete", with(|me, p| me.delete(p, p.selected())));
    s2.append(Some(&tr!("Ganti nama…")), Some("files.rename"));
    s2.append(Some(&tr!("Salin path")), Some("files.copy-path"));
    let s3 = gio::Menu::new();
    s3.append(Some(&tr!("Hapus")), Some("files.delete"));
    menu.append_section(None, &s1);
    menu.append_section(None, &s2);
    menu.append_section(None, &s3);
    pane.list.insert_action_group("files", Some(&group));

    let pop = gtk::PopoverMenu::from_model(Some(&menu));
    pop.set_parent(holder);
    pop.set_has_arrow(false);
    let click = gtk::GestureClick::new();
    click.set_button(3);
    let (list, pop2) = (pane.list.clone(), pop.clone());
    click.connect_pressed(move |_, _, x, y| {
        // Klik kanan memilih baris di bawah kursor bila belum terpilih
        if let Some(row) = list.row_at_y(y as i32)
            && !row.is_selected() {
                list.unselect_all();
                list.select_row(Some(&row));
            }
        pop2.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop2.popup();
    });
    holder.add_controller(click);
    // Delete
    let keys = gtk::EventControllerKey::new();
    let w = Rc::downgrade(me);
    let p = pane.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Delete {
            if let Some(me) = w.upgrade() {
                me.delete(&p, p.selected());
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    pane.list.add_controller(keys);
}

fn fmt_time(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    glib::DateTime::from_unix_local(ts).and_then(|d| d.format("%Y-%m-%d %H:%M")).map(|s| s.to_string()).unwrap_or_default()
}

fn mode_string(m: u32) -> String {
    let bits = [(0o400, 'r'), (0o200, 'w'), (0o100, 'x'), (0o040, 'r'), (0o020, 'w'), (0o010, 'x'), (0o004, 'r'), (0o002, 'w'), (0o001, 'x')];
    bits.iter().map(|(b, c)| if m & b != 0 { *c } else { '-' }).collect()
}

fn render(pane: &Pane) {
    pane.list.remove_all();
    let entries = pane.entries.borrow();
    for e in entries.iter() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.set_margin_top(4);
        row.set_margin_bottom(4);
        row.set_margin_start(6);
        row.set_margin_end(6);
        let icon = gtk::Image::from_icon_name(if e.is_dir { "folder-symbolic" } else { "text-x-generic-symbolic" });
        if e.is_dir {
            icon.add_css_class("accent");
        }
        row.append(&icon);
        let n = gtk::Label::builder().label(&e.name).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        row.append(&n);
        if pane.side == Side::Remote && e.permissions != 0 {
            let p = gtk::Label::new(Some(&mode_string(e.permissions)));
            p.add_css_class("djie-hint");
            p.add_css_class("djie-mono");
            row.append(&p);
        }
        let s = gtk::Label::builder().label(if e.is_dir { String::new() } else { widgets::bytes(e.size) }).width_chars(9).xalign(1.0).build();
        s.add_css_class("djie-hint");
        row.append(&s);
        let t = gtk::Label::builder().label(fmt_time(e.modified)).width_chars(16).xalign(1.0).build();
        t.add_css_class("djie-hint");
        row.append(&t);
        pane.list.append(&row);
    }
    pane.path.set_text(&pane.cwd.borrow());
    let n = entries.len();
    pane.status.set_label(&if n == 0 { tr!("Folder kosong") } else { tr!("{} item", n) });
}

fn list_local(dir: &str, hidden: bool) -> std::io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for item in std::fs::read_dir(dir)? {
        let Ok(item) = item else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        if !hidden && name.starts_with('.') {
            continue;
        }
        let path = item.path();
        let meta = std::fs::metadata(&path).or_else(|_| item.metadata());
        let (is_dir, size, modified, perm) = match meta {
            Ok(m) => {
                use std::os::unix::fs::{MetadataExt, PermissionsExt};
                (m.is_dir(), m.len(), m.mtime(), m.permissions().mode() & 0o7777)
            }
            Err(_) => (false, 0, 0, 0),
        };
        out.push(Entry { name, path: path.to_string_lossy().into_owned(), is_dir, size, modified, permissions: perm });
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

fn err_text(e: impl std::fmt::Display) -> String {
    crate::i18n::msg(&e.to_string())
}

impl Sftp {
    fn toast(&self, t: &str) {
        if let Some(c) = self.ctx.upgrade() {
            c.toast(t);
        }
    }

    fn client(&self) -> Option<Arc<SftpClient>> {
        self.client.borrow().clone()
    }

    fn connect(self: &Rc<Self>) {
        let Some(ctx) = self.ctx.upgrade() else { return };
        self.stack.set_visible_child_name("loading");
        let (jump, target) = ctx.targets(&self.host);
        let me = self.clone();
        glib::spawn_future_local(async move {
            let res = rt::run(async move {
                let c = SftpClient::connect_via(jump, target).await?;
                let home = c.home().await.unwrap_or_else(|_| "/".into());
                Ok::<_, djie_core::CoreError>((c, home))
            })
            .await;
            if !me.alive.get() {
                if let Ok((c, _)) = res {
                    rt::runtime().spawn(async move { c.close().await });
                }
                return;
            }
            match res {
                Ok((c, home)) => {
                    *me.client.borrow_mut() = Some(c);
                    me.stack.set_visible_child_name("ready");
                    me.load_remote(home);
                }
                Err(e) => {
                    me.failed.set_description(Some(&glib::markup_escape_text(&err_text(e))));
                    me.stack.set_visible_child_name("failed");
                }
            }
        });
    }

    fn remote_home(self: &Rc<Self>) {
        let Some(c) = self.client() else { return };
        let me = self.clone();
        glib::spawn_future_local(async move {
            let home = rt::run(async move { c.home().await }).await.unwrap_or_else(|_| "/".into());
            me.load_remote(home);
        });
    }

    fn load_local(self: &Rc<Self>, dir: String) {
        let hidden = self.local.hidden.get();
        let me = self.clone();
        glib::spawn_future_local(async move {
            let d = dir.clone();
            match rt::blocking(move || list_local(&d, hidden)).await {
                Ok(list) => {
                    *me.local.cwd.borrow_mut() = dir;
                    *me.local.entries.borrow_mut() = list;
                    render(&me.local);
                }
                Err(e) => me.toast(&err_text(e)),
            }
        });
    }

    fn load_remote(self: &Rc<Self>, dir: String) {
        let Some(c) = self.client() else { return };
        let hidden = self.remote.hidden.get();
        let me = self.clone();
        glib::spawn_future_local(async move {
            let d = dir.clone();
            match rt::run(async move { c.list(d).await }).await {
                Ok(list) => {
                    let list: Vec<Entry> = list.into_iter().filter(|e| hidden || !e.name.starts_with('.')).map(Entry::from).collect();
                    *me.remote.cwd.borrow_mut() = dir;
                    *me.remote.entries.borrow_mut() = list;
                    render(&me.remote);
                }
                Err(e) => me.toast(&err_text(e)),
            }
        });
    }

    fn reload(self: &Rc<Self>, side: Side) {
        if side == Side::Local {
            self.load_local(self.local.cwd.borrow().clone())
        } else {
            self.load_remote(self.remote.cwd.borrow().clone())
        }
    }

    fn pane(&self, side: Side) -> &Rc<Pane> {
        if side == Side::Local { &self.local } else { &self.remote }
    }

    // ---- Aksi file ----

    fn ask_name(self: &Rc<Self>, title: &str, initial: &str, ok: &str, done: impl Fn(String) + 'static) {
        let Some(ctx) = self.ctx.upgrade() else { return };
        let d = adw::AlertDialog::new(Some(title), None);
        let e = gtk::Entry::builder().text(initial).activates_default(true).build();
        d.set_extra_child(Some(&e));
        d.add_responses(&[("cancel", &tr!("Batal")), ("ok", ok)]);
        d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
        d.set_default_response(Some("ok"));
        let e2 = e.clone();
        d.connect_response(None, move |_, r| {
            let v = e2.text().trim().to_string();
            if r == "ok" && !v.is_empty() && !v.contains('/') {
                done(v);
            }
        });
        d.present(Some(&ctx.window));
        e.grab_focus();
    }

    fn new_folder(self: &Rc<Self>, pane: &Rc<Pane>) {
        let side = pane.side;
        let me = self.clone();
        self.ask_name(&tr!("Folder baru"), &tr!("folder-baru"), &tr!("Buat"), move |name| {
            let path = join(&me.pane(side).cwd.borrow(), &name);
            let me = me.clone();
            match side {
                Side::Local => match std::fs::create_dir(&path) {
                    Ok(()) => me.reload(side),
                    Err(e) => me.toast(&err_text(e)),
                },
                Side::Remote => {
                    let Some(c) = me.client() else { return };
                    glib::spawn_future_local(async move {
                        match rt::run(async move { c.mkdir(path).await }).await {
                            Ok(()) => me.reload(side),
                            Err(e) => me.toast(&err_text(e)),
                        }
                    });
                }
            }
        });
    }

    fn rename(self: &Rc<Self>, pane: &Rc<Pane>, e: &Entry) {
        let side = pane.side;
        let me = self.clone();
        let from = e.path.clone();
        self.ask_name(&tr!("Ganti nama"), &e.name.clone(), &tr!("Ganti nama"), move |name| {
            let parent = Path::new(&from).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into());
            let to = join(&parent, &name);
            let (me, from) = (me.clone(), from.clone());
            match side {
                Side::Local => match std::fs::rename(&from, &to) {
                    Ok(()) => me.reload(side),
                    Err(e) => me.toast(&err_text(e)),
                },
                Side::Remote => {
                    let Some(c) = me.client() else { return };
                    glib::spawn_future_local(async move {
                        match rt::run(async move { c.rename(from, to).await }).await {
                            Ok(()) => me.reload(side),
                            Err(e) => me.toast(&err_text(e)),
                        }
                    });
                }
            }
        });
    }

    fn chmod(self: &Rc<Self>, e: &Entry) {
        let me = self.clone();
        let path = e.path.clone();
        let current = format!("{:o}", e.permissions);
        self.ask_name(&tr!("Izin “{}”", e.name), &current, &tr!("Simpan"), move |v| {
            let Ok(mode) = u32::from_str_radix(v.trim(), 8) else {
                me.toast(&tr!("Izin harus angka oktal, mis. 644 atau 755"));
                return;
            };
            let Some(c) = me.client() else { return };
            let (me, path) = (me.clone(), path.clone());
            glib::spawn_future_local(async move {
                match rt::run(async move { c.chmod(path, mode).await }).await {
                    Ok(()) => me.reload(Side::Remote),
                    Err(e) => me.toast(&err_text(e)),
                }
            });
        });
    }

    fn delete(self: &Rc<Self>, pane: &Rc<Pane>, items: Vec<Entry>) {
        if items.is_empty() {
            return;
        }
        let Some(ctx) = self.ctx.upgrade() else { return };
        let side = pane.side;
        let title = if side == Side::Remote { tr!("Hapus {} item dari server?", items.len()) } else { tr!("Hapus {} item dari komputer ini?", items.len()) };
        let names: Vec<String> = items.iter().take(5).map(|e| e.name.clone()).collect();
        let body = format!("{}{}", names.join(", "), tr!(" — tidak bisa dibatalkan. Folder dihapus beserta isinya."));
        let d = adw::AlertDialog::new(Some(&title), Some(&body));
        d.add_responses(&[("cancel", &tr!("Batal")), ("delete", &tr!("Hapus"))]);
        d.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        d.set_default_response(Some("cancel"));
        let me = self.clone();
        d.connect_response(None, move |_, r| {
            if r != "delete" {
                return;
            }
            let me = me.clone();
            let items = items.clone();
            match side {
                Side::Local => {
                    for e in &items {
                        let res = if e.is_dir { std::fs::remove_dir_all(&e.path) } else { std::fs::remove_file(&e.path) };
                        if let Err(err) = res {
                            me.toast(&err_text(err));
                        }
                    }
                    me.reload(side);
                }
                Side::Remote => {
                    let Some(c) = me.client() else { return };
                    glib::spawn_future_local(async move {
                        for e in items {
                            let c = c.clone();
                            if let Err(err) = rt::run(async move { c.remove(e.path).await }).await {
                                me.toast(&err_text(err));
                            }
                        }
                        me.reload(side);
                    });
                }
            }
        });
        d.present(Some(&ctx.window));
    }

    fn edit(self: &Rc<Self>, e: &Entry) {
        let (Some(ctx), Some(c)) = (self.ctx.upgrade(), self.client()) else { return };
        let me = self.clone();
        crate::remote_edit::open(&ctx, &self.host, c, e.path.clone(), e.name.clone(), move || me.reload(Side::Remote));
    }

    // ---- Transfer ----

    fn upload(self: &Rc<Self>, items: Vec<Entry>) {
        let dir = self.remote.cwd.borrow().clone();
        for e in items {
            self.transfer(Side::Local, e, dir.clone());
        }
    }

    fn download(self: &Rc<Self>, items: Vec<Entry>) {
        let dir = self.local.cwd.borrow().clone();
        for e in items {
            self.transfer(Side::Remote, e, dir.clone());
        }
    }

    /// `from` = sisi asal; file/folder `e` disalin ke folder `dest_dir` di sisi lain.
    fn transfer(self: &Rc<Self>, from: Side, e: Entry, dest_dir: String) {
        let Some(c) = self.client() else { return };
        let progress = Arc::new(Progress::default());
        let (row, bar, label, cancel) = transfer_row(from, &e.name);
        self.transfers.append(&row);
        self.transfers_box.set_visible(true);
        {
            let p = progress.clone();
            cancel.connect_clicked(move |b| {
                p.cancel.store(true, Ordering::Relaxed);
                b.set_sensitive(false);
            });
        }
        // Perbarui progress dari thread GTK
        let started = Instant::now();
        {
            let (p, bar, label) = (progress.clone(), bar.clone(), label.clone());
            glib::timeout_add_local(Duration::from_millis(250), move || {
                if p.finished.load(Ordering::Relaxed) {
                    return glib::ControlFlow::Break;
                }
                let (done, total, file) = p.state.lock().map(|s| s.clone()).unwrap_or_default();
                if total > 0 {
                    bar.set_fraction((done as f64 / total as f64).clamp(0.0, 1.0));
                    let speed = done as f64 / started.elapsed().as_secs_f64().max(0.1);
                    label.set_label(&tr!("{} / {} · {}/s", widgets::bytes(done), widgets::bytes(total), widgets::bytes(speed as u64)));
                    if !file.is_empty() {
                        bar.set_tooltip_text(Some(&file));
                    }
                }
                glib::ControlFlow::Continue
            });
        }
        let me = self.clone();
        let src = e.path.clone();
        glib::spawn_future_local(async move {
            let p: Arc<dyn TransferProgress> = progress.clone();
            let res = rt::run(async move {
                match from {
                    Side::Local => c.upload(src, dest_dir, p).await,
                    Side::Remote => c.download(src, dest_dir, p).await,
                }
            })
            .await;
            progress.finished.store(true, Ordering::Relaxed);
            row.set_widget_name("done");
            cancel.set_visible(false);
            match res {
                Ok(()) => {
                    bar.set_fraction(1.0);
                    label.set_label(&tr!("Selesai · {}", widgets::bytes(progress.state.lock().map(|s| s.1).unwrap_or(0))));
                    me.reload(if from == Side::Local { Side::Remote } else { Side::Local });
                }
                Err(djie_core::CoreError::Cancelled) => label.set_label(&tr!("Dibatalkan")),
                Err(err) => {
                    label.set_label(&err_text(err));
                    label.add_css_class("error");
                }
            }
        });
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') { format!("{dir}{name}") } else { format!("{dir}/{name}") }
}

fn transfer_row(from: Side, name: &str) -> (gtk::ListBoxRow, gtk::ProgressBar, gtk::Label, gtk::Button) {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    b.set_margin_top(6);
    b.set_margin_bottom(6);
    b.set_margin_start(10);
    b.set_margin_end(10);
    b.append(&gtk::Image::from_icon_name(if from == Side::Local { "go-up-symbolic" } else { "go-down-symbolic" }));
    let col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    col.set_hexpand(true);
    let n = gtk::Label::builder().label(name).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
    let bar = gtk::ProgressBar::new();
    let label = widgets::hint("…");
    col.append(&n);
    col.append(&bar);
    col.append(&label);
    b.append(&col);
    let cancel = gtk::Button::builder().icon_name("process-stop-symbolic").tooltip_text(tr!("Batalkan")).valign(gtk::Align::Center).build();
    cancel.add_css_class("flat");
    b.append(&cancel);
    let row = gtk::ListBoxRow::builder().child(&b).activatable(false).build();
    (row, bar, label, cancel)
}

/// Progress transfer yang dibaca UI tiap 250 ms.
#[derive(Default)]
pub(crate) struct Progress {
    pub state: Mutex<(u64, u64, String)>,
    pub cancel: AtomicBool,
    pub finished: AtomicBool,
}

impl TransferProgress for Progress {
    fn on_progress(&self, done: u64, total: u64, current_file: String) {
        if let Ok(mut s) = self.state.lock() {
            *s = (done, total, current_file);
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Halaman sidebar SFTP: pilih server untuk membuka tab SFTP.
pub fn picker(ctx: &Ctx) -> gtk::Widget {
    crate::page::host_picker(ctx, "SFTP", &tr!("Transfer file komputer ini ↔ server"), "folder-remote-symbolic", open)
}
