//! Saran perintah saat mengetik (riwayat host, snippet, perintah umum) dan tawaran mengisi password
//! sudo dari host tersimpan — sama dengan Autocomplete di versi Mac.
//!
//! Riwayat hanya tersimpan di komputer ini (`<data>/command-history.json`, izin 0600) dan hanya untuk
//! baris yang benar-benar tampil di layar (prompt password tidak meng-echo, jadi tidak ikut tersimpan).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use vte::prelude::*;

use crate::config;

// ---- Pengaturan & riwayat ----

fn off_path() -> std::path::PathBuf {
    config::data_dir().join("autocomplete-off")
}

pub fn enabled() -> bool {
    !off_path().exists()
}

pub fn set_enabled(on: bool) {
    if on {
        let _ = std::fs::remove_file(off_path());
    } else {
        let _ = std::fs::write(off_path(), "");
    }
}

thread_local! {
    static HISTORY: RefCell<Option<HashMap<String, Vec<String>>>> = const { RefCell::new(None) };
    /// Sedang mengirim rahasia (password sudo): jangan dicatat & jangan di-broadcast.
    pub static SENDING_SECRET: Cell<bool> = const { Cell::new(false) };
}

fn history_path() -> std::path::PathBuf {
    config::data_dir().join("command-history.json")
}

fn with_history<R>(f: impl FnOnce(&mut HashMap<String, Vec<String>>) -> R) -> R {
    HISTORY.with(|h| {
        let mut h = h.borrow_mut();
        let map = h.get_or_insert_with(|| std::fs::read_to_string(history_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default());
        f(map)
    })
}

fn history_add(host_id: &str, command: &str) {
    let cmd = command.trim().to_string();
    // Diawali spasi = jangan disimpan (konvensi HISTCONTROL=ignorespace)
    if cmd.chars().count() < 2 || command.starts_with(' ') {
        return;
    }
    let text = with_history(|m| {
        let list = m.entry(host_id.to_string()).or_default();
        list.retain(|c| c != &cmd);
        list.insert(0, cmd);
        list.truncate(500);
        serde_json::to_string(m).ok()
    });
    if let Some(t) = text {
        let p = history_path();
        if std::fs::write(&p, t).is_ok() {
            config::set_mode(&p, 0o600);
        }
    }
}

pub fn history_count() -> usize {
    with_history(|m| m.values().map(Vec::len).sum())
}

pub fn clear_history() {
    with_history(|m| m.clear());
    let _ = std::fs::remove_file(history_path());
}

const COMMON: &[&str] = &[
    "ls -la", "ls -lah", "cd ..", "cd ~", "pwd", "clear", "exit", "history", "cat /etc/os-release", "uname -a", "uptime", "whoami", "hostname -I",
    "df -h", "du -sh *", "du -sh .[!.]* * | sort -h", "free -h", "top", "htop", "ps aux | grep ", "kill -9 ", "lsof -i :", "ss -tulpn", "netstat -tulpn",
    "ip a", "ping -c 4 ", "curl -I ", "wget ", "tail -f /var/log/syslog", "tail -n 100 -f ", "journalctl -u ", "journalctl -xe", "dmesg | tail",
    "systemctl status ", "systemctl restart ", "systemctl start ", "systemctl stop ", "systemctl enable ", "systemctl list-units --type=service --state=running",
    "service nginx reload", "sudo apt update && sudo apt upgrade -y", "sudo apt install ", "sudo yum install ", "sudo dnf install ", "sudo -i", "sudo su -",
    "chmod +x ", "chmod -R 755 ", "chown -R www-data:www-data ", "tar -czvf arsip.tar.gz ", "tar -xzvf ", "unzip ", "zip -r arsip.zip ", "find . -name \"*.log\"",
    "grep -rn \"\" .", "nano ", "vim ", "less ", "mkdir -p ", "rm -rf ", "cp -r ", "mv ", "scp ", "rsync -avz ", "ssh-keygen -t ed25519", "crontab -e", "crontab -l",
    "docker ps", "docker ps -a", "docker images", "docker logs -f ", "docker exec -it  bash", "docker compose up -d", "docker compose down", "docker compose logs -f",
    "docker compose ps", "docker system prune -af", "docker stats", "git status", "git pull", "git log --oneline -10", "git diff", "git checkout ", "git branch -a",
    "nginx -t", "sudo nginx -t && sudo systemctl reload nginx", "certbot renew --dry-run", "pm2 list", "pm2 logs", "pm2 restart all", "php artisan migrate",
    "php artisan cache:clear", "composer install", "npm install", "npm run build", "npm run dev", "mysql -u root -p", "psql -U postgres", "redis-cli",
    "ufw status", "sudo ufw allow ", "kubectl get pods -A", "kubectl get svc", "kubectl logs -f ", "kubectl describe pod ",
];

// ---- Prompt sudo ----

/// User yang diminta password-nya oleh sudo, atau None jika baris ini bukan prompt sudo.
/// "[sudo] password for deploy:" / "[sudo] kata sandi untuk deploy:"; "Password:" polos hanya bila
/// perintah terakhir diawali `sudo`.
pub fn sudo_user(line: &str, last_command: &str, host_user: Option<&str>) -> Option<String> {
    let t = line.trim();
    let lower = t.to_lowercase();
    if let Some(rest) = lower.strip_prefix("[sudo] ") {
        for (kw, sep) in [("password for ", ":"), ("kata sandi untuk ", ":"), ("sandi untuk ", ":")] {
            if let Some(after) = rest.strip_prefix(kw) {
                let user = after.strip_suffix(sep).unwrap_or(after).trim();
                if !user.is_empty() && !user.contains(' ') && after.trim_end().ends_with(':') {
                    // Ambil dari teks asli (huruf besar-kecil nama user dipertahankan)
                    let start = t.len() - after.len();
                    return Some(t[start..].trim_end().trim_end_matches(':').trim().to_string());
                }
            }
        }
    }
    let plain = matches!(lower.trim_start_matches("[sudo] ").trim_end_matches(':').trim(), "password" | "kata sandi");
    let cmd = last_command.trim();
    if plain && t.ends_with(':') && (cmd == "sudo" || cmd.starts_with("sudo ")) {
        return host_user.map(str::to_string);
    }
    None
}

// ---- Per terminal ----

#[derive(Clone)]
struct Suggestion {
    text: String,
    label: Option<String>,
    kind: u8, // 0 riwayat, 1 snippet, 2 perintah umum
}

/// Mengembalikan (user, password) tersimpan untuk host.
pub type SecretFn = Box<dyn Fn() -> Option<(String, String)>>;

pub struct Autocomplete {
    host_id: String,
    term: vte::Terminal,
    buffer: RefCell<String>,
    tracking: Cell<bool>,
    dismissed: Cell<bool>,
    items: RefCell<Vec<Suggestion>>,
    index: Cell<usize>,
    last_command: RefCell<String>,
    sudo_user: RefCell<Option<String>>,
    sudo_dismissed: Cell<bool>,
    pending: Cell<u32>,
    popover: gtk::Popover,
    list: gtk::ListBox,
    sudo_box: gtk::Box,
    sudo_label: gtk::Label,
    /// (user, password) tersimpan untuk host ini; None = tidak ada.
    pub secret: RefCell<SecretFn>,
    pub snippets: RefCell<Box<dyn Fn() -> Vec<djie_core::Snippet>>>,
}

impl Autocomplete {
    pub fn attach(term: &vte::Terminal, host_id: &str) -> Rc<Self> {
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.add_css_class("djie-ac-list");
        let sudo_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        sudo_box.set_margin_start(6);
        sudo_box.set_margin_end(6);
        sudo_box.set_margin_top(4);
        sudo_box.set_margin_bottom(4);
        sudo_box.append(&gtk::Image::from_icon_name("dialog-password-symbolic"));
        let sudo_label = gtk::Label::builder().xalign(0.0).hexpand(true).build();
        sudo_box.append(&sudo_label);
        let fill = gtk::Button::with_label(&tr!("Isi (Tab)"));
        fill.add_css_class("suggested-action");
        fill.add_css_class("small");
        sudo_box.append(&fill);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&list);
        content.append(&sudo_box);
        let popover = gtk::Popover::builder().child(&content).autohide(false).has_arrow(false).position(gtk::PositionType::Bottom).can_focus(false).build();
        popover.add_css_class("djie-ac");
        popover.set_parent(term);

        let me = Rc::new(Autocomplete {
            host_id: host_id.to_string(),
            term: term.clone(),
            buffer: RefCell::new(String::new()),
            tracking: Cell::new(true),
            dismissed: Cell::new(false),
            items: RefCell::new(Vec::new()),
            index: Cell::new(0),
            last_command: RefCell::new(String::new()),
            sudo_user: RefCell::new(None),
            sudo_dismissed: Cell::new(false),
            pending: Cell::new(0),
            popover,
            list,
            sudo_box,
            sudo_label,
            secret: RefCell::new(Box::new(|| None)),
            snippets: RefCell::new(Box::new(Vec::new)),
        });
        {
            let w = Rc::downgrade(&me);
            fill.connect_clicked(move |_| {
                if let Some(m) = w.upgrade() {
                    m.fill_sudo();
                }
            });
        }
        {
            let w = Rc::downgrade(&me);
            me.list.connect_row_activated(move |_, row| {
                if let Some(m) = w.upgrade() {
                    m.accept(row.index() as usize);
                }
            });
        }
        {
            let w = Rc::downgrade(&me);
            term.connect_commit(move |_, text, _| {
                if let Some(m) = w.upgrade()
                    && !SENDING_SECRET.with(Cell::get) {
                        m.consume(text);
                    }
            });
        }
        {
            let w = Rc::downgrade(&me);
            term.connect_contents_changed(move |_| {
                if let Some(m) = w.upgrade() {
                    m.output_arrived();
                }
            });
        }
        // Tombol: Tab/→ terima, ↑↓ pilih, Esc tutup (sebelum terminal menerima tombolnya)
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        {
            let w: Weak<Self> = Rc::downgrade(&me);
            keys.connect_key_pressed(move |_, key, _, mods| {
                let Some(m) = w.upgrade() else { return glib::Propagation::Proceed };
                if m.handle_key(key, mods) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
            });
        }
        term.add_controller(keys);
        let w = Rc::downgrade(&me);
        term.connect_has_focus_notify(move |t| {
            if !t.has_focus()
                && let Some(m) = w.upgrade() {
                    m.popover.popdown();
                }
        });
        me
    }

    // ---- Input ----

    fn consume(self: &Rc<Self>, raw: &str) {
        // Mengetik sendiri di prompt password → tawaran ditutup
        if self.sudo_user.borrow().is_some() && !is_terminal_reply(raw) {
            self.sudo_dismissed.set(true);
            *self.sudo_user.borrow_mut() = None;
            self.update_popup();
        }
        let mut text = raw.to_string();
        if text.contains("\x1b[200~") || text.contains("\x1b[201~") {
            text = text.replace("\x1b[200~", "").replace("\x1b[201~", "");
        } else if text.starts_with('\x1b') {
            // Panah, Home/End…: isi baris tidak pasti lagi sampai Enter
            self.tracking.set(false);
            self.hide();
            return;
        }
        for ch in text.chars() {
            match ch as u32 {
                0x0D | 0x0A => self.commit(),
                0x7F | 0x08 => {
                    self.buffer.borrow_mut().pop();
                }
                0x03 | 0x15 | 0x04 => self.reset(),
                0x17 => {
                    let mut b = self.buffer.borrow_mut();
                    while b.ends_with(' ') {
                        b.pop();
                    }
                    while b.chars().last().is_some_and(|c| c != ' ') {
                        b.pop();
                    }
                }
                0x09 => self.tracking.set(false),
                c if c < 0x20 => self.tracking.set(false),
                _ => self.buffer.borrow_mut().push(ch),
            }
        }
        self.dismissed.set(false);
        self.schedule();
    }

    fn reset(&self) {
        self.buffer.borrow_mut().clear();
        self.tracking.set(true);
        self.dismissed.set(false);
        self.hide();
    }

    fn commit(&self) {
        let buf = self.buffer.borrow().clone();
        if self.tracking.get() && self.is_echoed(&buf) {
            history_add(&self.host_id, &buf);
        }
        *self.last_command.borrow_mut() = if self.tracking.get() { buf } else { String::new() };
        self.sudo_dismissed.set(false);
        self.reset();
    }

    /// Teks di baris kursor sebelum posisi kursor.
    fn line_before_cursor(&self) -> String {
        let (col, row) = self.term.cursor_position();
        if col <= 0 {
            return String::new();
        }
        // Kolom akhir eksklusif
        self.term.text_range_format(vte::Format::Text, row, 0, row, col).0.map(|s| s.to_string()).unwrap_or_default()
    }

    /// Ketikan benar-benar tampil di layar? (prompt password tidak meng-echo)
    fn is_echoed(&self, typed: &str) -> bool {
        if typed.is_empty() {
            return false;
        }
        let before = self.line_before_cursor();
        let (col, _) = self.term.cursor_position();
        let n = typed.chars().count().min(col.max(1) as usize).max(1);
        let tail: String = typed.chars().rev().take(n).collect::<Vec<_>>().into_iter().rev().collect();
        before.trim_end_matches('\n').ends_with(&tail)
    }

    /// Tunggu sebentar sampai shell meng-echo ketikan, baru hitung saran.
    fn schedule(self: &Rc<Self>) {
        let n = self.pending.get().wrapping_add(1);
        self.pending.set(n);
        let w = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(70), move || {
            if let Some(m) = w.upgrade()
                && m.pending.get() == n {
                    m.refresh();
                }
        });
    }

    fn refresh(&self) {
        let buf = self.buffer.borrow().clone();
        if !enabled() || !self.tracking.get() || self.dismissed.get() || buf.trim().is_empty() || !self.is_echoed(&buf) {
            return self.hide();
        }
        let next = self.suggestions(&buf);
        self.index.set(0);
        *self.items.borrow_mut() = next;
        self.update_popup();
    }

    fn suggestions(&self, typed: &str) -> Vec<Suggestion> {
        let history: Vec<Suggestion> = with_history(|m| m.get(&self.host_id).cloned().unwrap_or_default()).into_iter().map(|t| Suggestion { text: t, label: None, kind: 0 }).collect();
        let snips: Vec<Suggestion> = (self.snippets.borrow())().into_iter().map(|s| Suggestion { text: s.command, label: Some(s.label), kind: 1 }).collect();
        let common: Vec<Suggestion> = COMMON.iter().map(|c| Suggestion { text: c.to_string(), label: None, kind: 2 }).collect();
        let pool: Vec<&Suggestion> = history.iter().chain(snips.iter()).chain(common.iter()).collect();
        let mut out: Vec<Suggestion> = Vec::new();
        let mut take = |s: &Suggestion| {
            if out.len() < 6 && s.text != typed && !out.iter().any(|o| o.text == s.text) {
                out.push(s.clone());
            }
        };
        let lt = typed.to_lowercase();
        pool.iter().filter(|s| s.text.starts_with(typed)).for_each(|s| take(s));
        pool.iter().filter(|s| s.text.to_lowercase().starts_with(&lt)).for_each(|s| take(s));
        if typed.chars().count() >= 3 {
            pool.iter().filter(|s| s.text.to_lowercase().contains(&lt)).for_each(|s| take(s));
            snips.iter().filter(|s| s.label.as_deref().unwrap_or("").to_lowercase().contains(&lt)).for_each(&mut take);
        }
        out
    }

    fn hide(&self) {
        self.items.borrow_mut().clear();
        self.update_popup();
    }

    // ---- Sudo ----

    fn output_arrived(self: &Rc<Self>) {
        let w = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(60), move || {
            if let Some(m) = w.upgrade() {
                m.check_prompt();
            }
        });
    }

    fn check_prompt(&self) {
        let secret = (self.secret.borrow())();
        let line = self.line_before_cursor();
        let user = if enabled() { sudo_user(&line, &self.last_command.borrow(), secret.as_ref().map(|s| s.0.as_str())) } else { None };
        let offer = match user {
            None => {
                self.sudo_dismissed.set(false);
                None
            }
            Some(u) if !self.sudo_dismissed.get() && secret.as_ref().is_some_and(|s| s.0 == u) => Some(u),
            _ => None,
        };
        if *self.sudo_user.borrow() != offer {
            if offer.is_some() {
                self.items.borrow_mut().clear();
            }
            *self.sudo_user.borrow_mut() = offer;
            self.update_popup();
        }
    }

    fn fill_sudo(&self) {
        let Some((_, password)) = (self.secret.borrow())() else { return };
        self.sudo_dismissed.set(true);
        *self.sudo_user.borrow_mut() = None;
        self.update_popup();
        // Tidak ikut riwayat atau broadcast
        SENDING_SECRET.with(|s| s.set(true));
        self.term.feed_child(format!("{password}\r").as_bytes());
        SENDING_SECRET.with(|s| s.set(false));
        self.term.grab_focus();
    }

    // ---- Tampilan ----

    fn update_popup(&self) {
        let sudo = self.sudo_user.borrow().clone();
        let items = self.items.borrow().clone();
        if sudo.is_none() && items.is_empty() {
            self.popover.popdown();
            return;
        }
        self.list.remove_all();
        self.list.set_visible(sudo.is_none());
        self.sudo_box.set_visible(sudo.is_some());
        if let Some(u) = &sudo {
            self.sudo_label.set_label(&tr!("Isi password sudo untuk {}?", u));
        } else {
            for (i, s) in items.iter().enumerate() {
                let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                b.set_margin_start(4);
                b.set_margin_end(4);
                let icon = match s.kind {
                    0 => "document-open-recent-symbolic",
                    1 => "accessories-text-editor-symbolic",
                    _ => "utilities-terminal-symbolic",
                };
                b.append(&gtk::Image::from_icon_name(icon));
                let l = gtk::Label::builder().label(&s.text).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(60).build();
                l.add_css_class("djie-mono");
                b.append(&l);
                if let Some(label) = &s.label {
                    let h = gtk::Label::new(Some(label));
                    h.add_css_class("djie-hint");
                    b.append(&h);
                }
                self.list.append(&b);
                if i == self.index.get() {
                    self.list.select_row(self.list.row_at_index(i as i32).as_ref());
                }
            }
        }
        // Taruh di bawah posisi kursor
        let (col, row) = self.term.cursor_position();
        let top = self.term.vadjustment().map(|a| a.value()).unwrap_or(0.0);
        let (cw, ch) = (self.term.char_width() as f64, self.term.char_height() as f64);
        let pad = 6.0; // padding CSS vte-terminal
        let x = (col as f64 * cw + 10.0) as i32;
        let y = ((row as f64 - top + 1.0) * ch + pad) as i32;
        self.popover.set_pointing_to(Some(&gdk::Rectangle::new(x, y, cw as i32, ch as i32)));
        if !self.popover.is_visible() {
            self.popover.popup();
        }
    }

    fn handle_key(&self, key: gdk::Key, mods: gdk::ModifierType) -> bool {
        let plain = !mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::SUPER_MASK);
        if !plain {
            return false;
        }
        if self.sudo_user.borrow().is_some() {
            return match key {
                gdk::Key::Tab => {
                    self.fill_sudo();
                    true
                }
                gdk::Key::Escape => {
                    self.sudo_dismissed.set(true);
                    *self.sudo_user.borrow_mut() = None;
                    self.update_popup();
                    true
                }
                _ => false,
            };
        }
        let n = self.items.borrow().len();
        if n == 0 {
            return false;
        }
        match key {
            gdk::Key::Tab | gdk::Key::Right => {
                self.accept(self.index.get());
                true
            }
            gdk::Key::Down => {
                self.index.set((self.index.get() + 1) % n);
                self.update_popup();
                true
            }
            gdk::Key::Up => {
                self.index.set((self.index.get() + n - 1) % n);
                self.update_popup();
                true
            }
            gdk::Key::Escape => {
                self.dismissed.set(true);
                self.hide();
                true
            }
            _ => false,
        }
    }

    fn accept(&self, i: usize) {
        let Some(s) = self.items.borrow().get(i).map(|s| s.text.clone()) else { return };
        let buf = self.buffer.borrow().clone();
        self.hide();
        if let Some(rest) = s.strip_prefix(&buf) {
            self.term.feed_child(rest.as_bytes());
        } else {
            // Ctrl-U kosongkan baris, lalu ketik saran lengkap
            self.term.feed_child(format!("\x15{s}").as_bytes());
        }
        self.term.grab_focus();
    }
}

/// Balasan otomatis terminal (posisi kursor, fokus) — bukan ketikan pengguna.
fn is_terminal_reply(s: &str) -> bool {
    !s.is_empty() && s.split('\x1b').filter(|p| !p.is_empty()).all(|p| p.starts_with('[') && (p.ends_with('R') || p.ends_with('c') || p.ends_with('n') || p == "[I" || p == "[O")) && s.starts_with('\x1b')
}

#[cfg(test)]
mod tests {
    use super::sudo_user;

    #[test]
    fn sudo_prompts() {
        assert_eq!(sudo_user("[sudo] password for deploy: ", "", None).as_deref(), Some("deploy"));
        assert_eq!(sudo_user("[sudo] kata sandi untuk Adi:", "", None).as_deref(), Some("Adi"));
        assert_eq!(sudo_user("Password:", "sudo -i", Some("root")).as_deref(), Some("root"));
        assert_eq!(sudo_user("Password:", "ssh x", Some("root")), None);
        assert_eq!(sudo_user("deploy@web:~$ ", "", Some("deploy")), None);
    }
}
