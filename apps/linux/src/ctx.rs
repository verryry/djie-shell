//! Status app bersama: vault yang terbuka, jendela, toast, dan sesi terminal.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use djie_core::{AuthMethod, Host, SshKey, SshTarget, Snippet, Vault};

use crate::terminal::Session;

pub type Ctx = Rc<App>;
type Closer = Box<dyn Fn()>;
type Veto = Rc<dyn Fn() -> bool>;

pub struct App {
    pub window: adw::ApplicationWindow,
    pub toasts: adw::ToastOverlay,
    /// "welcome" / "create" / "lock" / "main"
    pub root: gtk::Stack,
    pub vault: RefCell<Option<Arc<Vault>>>,
    /// Tab: halaman "Beranda" (disematkan) + satu tab per sesi terminal.
    pub tabs: adw::TabView,
    pub home: RefCell<Option<adw::TabPage>>,
    /// Halaman sidebar (hosts / keychain / snippets) di dalam tab Beranda.
    pub pages: gtk::Stack,
    pub sessions: RefCell<Vec<Rc<Session>>>,
    refreshers: RefCell<Vec<Box<dyn Fn()>>>,
    /// Tab non-terminal (Info server, SFTP, …) dan fungsi yang dipanggil saat tab ditutup.
    closers: RefCell<Vec<(adw::TabPage, Closer)>>,
    /// Tab yang boleh menolak ditutup (mis. editor dengan perubahan belum disimpan): kembalikan `false` untuk menahan.
    vetoes: RefCell<Vec<(adw::TabPage, Veto)>>,
    /// Sembunyikan alamat host (privasi saat berbagi layar).
    pub hide_addresses: Cell<bool>,
    /// Email Google dari login di layar awal (dipasang ke vault yang dibuat / dipulihkan).
    pub pending_email: RefCell<Option<String>>,
}

impl App {
    pub fn new(window: adw::ApplicationWindow) -> Ctx {
        let toasts = adw::ToastOverlay::new();
        let root = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
        toasts.set_child(Some(&root));
        window.set_content(Some(&toasts));
        Rc::new(App {
            window,
            toasts,
            root,
            vault: RefCell::new(None),
            tabs: adw::TabView::new(),
            home: RefCell::new(None),
            pages: gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build(),
            sessions: RefCell::new(Vec::new()),
            refreshers: RefCell::new(Vec::new()),
            closers: RefCell::new(Vec::new()),
            vetoes: RefCell::new(Vec::new()),
            hide_addresses: Cell::new(false),
            pending_email: RefCell::new(None),
        })
    }

    pub fn vault(&self) -> Option<Arc<Vault>> {
        self.vault.borrow().clone()
    }

    /// Dialog konfirmasi sebelum menghapus. Batal jadi pilihan bawaan (Enter/Esc), tombol hapus berwarna merah.
    pub fn confirm_delete(&self, title: &str, body: &str, ok: &str, f: impl Fn() + 'static) {
        let d = adw::AlertDialog::new(Some(title), Some(body));
        d.add_responses(&[("cancel", &tr!("Batal")), ("delete", ok)]);
        d.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        d.set_default_response(Some("cancel"));
        d.set_close_response("cancel");
        d.connect_response(None, move |_, r| {
            if r == "delete" {
                f();
            }
        });
        d.present(Some(&self.window));
    }

    pub fn toast(&self, text: &str) {
        let t = adw::Toast::new(text);
        t.set_timeout(3);
        self.toasts.add_toast(t);
    }

    /// Buka tab baru berisi `child`; `on_close` dipanggil saat tab ditutup (hentikan koneksi, dll.).
    pub fn add_tab(&self, child: &impl IsA<gtk::Widget>, title: &str, icon: &str, on_close: impl Fn() + 'static) -> adw::TabPage {
        let page = self.tabs.append(child);
        page.set_title(title);
        page.set_icon(Some(&gtk::gio::ThemedIcon::new(icon)));
        self.closers.borrow_mut().push((page.clone(), Box::new(on_close)));
        self.tabs.set_selected_page(&page);
        page
    }

    pub fn set_close_veto(&self, page: &adw::TabPage, f: impl Fn() -> bool + 'static) {
        self.vetoes.borrow_mut().push((page.clone(), Rc::new(f)));
    }

    /// `false` = tab menahan penutupan (sudah menampilkan dialog sendiri).
    pub fn may_close(&self, page: &adw::TabPage) -> bool {
        let f = self.vetoes.borrow().iter().find(|(p, _)| p == page).map(|(_, f)| f.clone());
        f.is_none_or(|f| f())
    }

    /// Tutup tab tanpa bertanya lagi.
    pub fn force_close(&self, page: &adw::TabPage) {
        self.vetoes.borrow_mut().retain(|(p, _)| p != page);
        self.tabs.close_page(page);
    }

    /// Dipanggil dari handler close-page untuk tab non-terminal.
    pub fn tab_closed(&self, page: &adw::TabPage) {
        self.vetoes.borrow_mut().retain(|(p, _)| p != page);
        let mut list = self.closers.borrow_mut();
        if let Some(i) = list.iter().position(|(p, _)| p == page) {
            let (_, f) = list.remove(i);
            drop(list);
            f();
        }
    }

    /// Semua tab non-terminal (untuk ditutup saat vault dikunci).
    pub fn extra_tabs(&self) -> Vec<adw::TabPage> {
        self.closers.borrow().iter().map(|(p, _)| p.clone()).collect()
    }

    /// Buka URL di browser bawaan.
    pub fn open_url(&self, url: &str) {
        gtk::UriLauncher::new(url).launch(Some(&self.window), gtk::gio::Cancellable::NONE, |_| {});
    }

    pub fn error(&self, e: impl std::fmt::Display) {
        self.toast(&crate::i18n::msg(&e.to_string()));
    }

    /// Daftarkan fungsi yang dipanggil ulang setiap data vault berubah.
    pub fn on_change(&self, f: impl Fn() + 'static) {
        self.refreshers.borrow_mut().push(Box::new(f));
    }

    pub fn changed(&self) {
        for f in self.refreshers.borrow().iter() {
            f();
        }
    }

    // ---- Data vault (kosong jika terkunci) ----

    /// Host milik sendiri + host yang dibagikan tim (hanya-baca).
    pub fn hosts(&self) -> Vec<Host> {
        self.vault().map(|v| {
            let mut list = v.hosts();
            list.extend(v.team_hosts());
            list
        }).unwrap_or_default()
    }

    /// Host dari tim (tidak bisa diedit / dihapus di sini).
    pub fn is_team_host(&self, id: &str) -> bool {
        self.vault().is_some_and(|v| v.is_team_host(id.to_string()))
    }

    /// Cari key berdasarkan id, termasuk key yang ikut dibagikan tim.
    pub fn key(&self, id: &str) -> Option<SshKey> {
        let v = self.vault()?;
        v.keys().into_iter().chain(v.team_keys()).find(|k| k.id == id)
    }

    pub fn keys(&self) -> Vec<SshKey> {
        self.vault().map(|v| v.keys()).unwrap_or_default()
    }

    pub fn snippets(&self) -> Vec<Snippet> {
        self.vault().map(|v| v.snippets()).unwrap_or_default()
    }

    /// Target SSH untuk core (SFTP, info server, tunnel, …) — sama dengan `sshTarget` di Mac.
    pub fn ssh_target(&self, h: &Host) -> SshTarget {
        let key = h.key_id.as_ref().and_then(|id| self.key(id));
        SshTarget {
            hostname: h.hostname.clone(),
            port: h.port,
            username: h.username.clone(),
            password: if h.auth == AuthMethod::Password { h.password.clone() } else { None },
            private_key: if h.auth == AuthMethod::Key { key.as_ref().map(|k| k.private_key.clone()) } else { None },
            passphrase: if h.auth == AuthMethod::Key { key.and_then(|k| k.passphrase) } else { None },
            use_agent: true,
            proxy: h.proxy.clone(),
        }
    }

    /// (jump host, target) untuk `connect_via`.
    pub fn targets(&self, h: &Host) -> (Option<SshTarget>, SshTarget) {
        let jump = h.jump_host_id.as_ref().and_then(|id| self.host(id)).map(|j| self.ssh_target(&j));
        (jump, self.ssh_target(h))
    }

    pub fn host(&self, id: &str) -> Option<Host> {
        self.hosts().into_iter().find(|h| h.id == id)
    }

    /// Jumlah tab yang sedang tersambung ke host ini.
    pub fn connected_count(&self, host_id: &str) -> usize {
        self.sessions.borrow().iter().filter(|s| s.host.id == host_id && s.is_connected()).count()
    }

    /// Kembali ke tab Beranda dan buka halaman sidebar tertentu.
    pub fn show_page(&self, name: &str) {
        self.pages.set_visible_child_name(name);
        if let Some(home) = self.home.borrow().as_ref() {
            self.tabs.set_selected_page(home);
        }
    }
}

pub fn host_title(h: &Host) -> String {
    if h.label.trim().is_empty() { h.hostname.clone() } else { h.label.clone() }
}

pub fn host_address(h: &Host, hidden: bool) -> String {
    let host = if hidden { "••••••••".to_string() } else { h.hostname.clone() };
    let port = if h.port == 22 || hidden { String::new() } else { format!(":{}", h.port) };
    if h.username.is_empty() { format!("{host}{port}") } else { format!("{}@{host}{port}", h.username) }
}

pub fn blank_host() -> Host {
    Host {
        id: String::new(),
        hostname: String::new(),
        label: String::new(),
        group: None,
        tags: vec![],
        color: crate::theme::HOST_COLORS[0].into(),
        port: 22,
        username: "root".into(),
        auth: djie_core::AuthMethod::Password,
        password: None,
        key_id: None,
        agent_forwarding: false,
        startup_snippet: None,
        jump_host_id: None,
        proxy: None,
        env: vec![],
        charset: "UTF-8".into(),
        terminal_theme: None,
        updated_at: 0,
        deleted: false,
    }
}

/// Salin teks ke clipboard.
pub fn copy_text(text: &str) {
    if let Some(d) = gtk::gdk::Display::default() {
        d.clipboard().set_text(text);
    }
}
