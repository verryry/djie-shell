//! Logs (riwayat sesi SSH dari vault) dan Known Hosts (`~/.ssh/known_hosts`).

use adw::prelude::*;
use base64::Engine;
use djie_core::SessionLog;
use gtk::glib;
use sha2::Digest;

use crate::ctx::Ctx;
use crate::{config, page, terminal};

// ---- Logs ----

pub fn logs(ctx: &Ctx) -> gtk::Widget {
    let clear = gtk::Button::with_label(&tr!("Bersihkan"));
    let c = ctx.clone();
    clear.connect_clicked(move |_| {
        let d = adw::AlertDialog::new(Some(&tr!("Hapus semua riwayat sesi?")), None);
        d.add_responses(&[("cancel", &tr!("Batal")), ("clear", &tr!("Hapus semua"))]);
        d.set_response_appearance("clear", adw::ResponseAppearance::Destructive);
        let c2 = c.clone();
        d.connect_response(None, move |_, r| {
            if r == "clear"
                && let Some(v) = c2.vault() {
                    match v.clear_logs() {
                        Ok(()) => c2.changed(),
                        Err(e) => c2.error(e),
                    }
                }
        });
        d.present(Some(&c.window));
    });
    let (root, body) = page::scaffold("Logs", &tr!("Riwayat sesi SSH di semua perangkat yang tersinkron"), &[clear.upcast()]);
    let c = ctx.clone();
    ctx.on_change(move || render_logs(&c, &body));
    root
}

fn day_label(ts: i64) -> String {
    let Ok(d) = glib::DateTime::from_unix_local(ts / 1000) else { return String::new() };
    let now = glib::DateTime::now_local().ok();
    let same = |a: &glib::DateTime, b: &glib::DateTime| a.year() == b.year() && a.day_of_year() == b.day_of_year();
    if let Some(n) = &now {
        if same(&d, n) {
            return tr!("Hari ini");
        }
        if let Ok(y) = n.add_days(-1)
            && same(&d, &y) {
                return tr!("Kemarin");
            }
    }
    d.format("%d-%m-%Y").map(|s| s.to_string()).unwrap_or_default()
}

fn status(ctx: &Ctx, l: &SessionLog) -> (String, &'static str) {
    if l.ended_at.is_none() {
        let live = ctx.sessions.borrow().iter().any(|s| s.host.id == l.host_id && s.is_connected());
        return if live { (tr!("Berjalan"), "online") } else { (tr!("Terputus"), "") };
    }
    match l.exit_code {
        Some(0) => (tr!("Selesai"), "online"),
        Some(255) => (tr!("Gagal connect"), "warn"),
        Some(c) => (tr!("Keluar ({})", c), "warn"),
        None => (tr!("Ditutup"), ""),
    }
}

fn render_logs(ctx: &Ctx, body: &gtk::Box) {
    page::clear(body);
    let logs = ctx.vault().map(|v| v.logs()).unwrap_or_default();
    if logs.is_empty() {
        body.append(
            &adw::StatusPage::builder()
                .icon_name("document-open-recent-symbolic")
                .title(tr!("Belum ada riwayat"))
                .description(tr!("Setiap sesi SSH yang kamu buka akan tercatat di sini."))
                .vexpand(true)
                .build(),
        );
        return;
    }
    let mut current_day = String::new();
    let mut list = gtk::ListBox::new();
    for l in logs.iter().take(300) {
        let day = day_label(l.started_at);
        if day != current_day {
            current_day = day.clone();
            let h = gtk::Label::builder().label(day.to_uppercase()).xalign(0.0).build();
            h.add_css_class("djie-group");
            body.append(&h);
            list = gtk::ListBox::new();
            list.add_css_class("boxed-list");
            list.set_selection_mode(gtk::SelectionMode::None);
            body.append(&list);
        }
        let time = |ms: i64| glib::DateTime::from_unix_local(ms / 1000).ok().and_then(|d| d.format("%H:%M").ok()).map(|s| s.to_string()).unwrap_or_default();
        let span = match l.ended_at {
            Some(e) => {
                let mins = ((e - l.started_at) / 60_000).max(0);
                format!("{} – {} · {}", time(l.started_at), time(e), crate::widgets::uptime((mins * 60) as u64))
            }
            None => time(l.started_at),
        };
        let addr = if ctx.hide_addresses.get() { "••••••••".to_string() } else { l.address.clone() };
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&l.host_label))
            .subtitle(glib::markup_escape_text(&format!("{addr} · {span}")))
            .build();
        let (text, class) = status(ctx, l);
        let chip = gtk::Label::new(Some(&text));
        chip.add_css_class("djie-chip");
        if !class.is_empty() {
            chip.add_css_class(class);
        }
        chip.set_valign(gtk::Align::Center);
        row.add_suffix(&chip);
        if let Some(h) = ctx.host(&l.host_id) {
            let again = gtk::Button::builder().icon_name("media-playback-start-symbolic").tooltip_text(tr!("Connect lagi")).valign(gtk::Align::Center).build();
            again.add_css_class("flat");
            let c = ctx.clone();
            again.connect_clicked(move |_| terminal::open_host(&c, &h, None));
            row.add_suffix(&again);
        }
        list.append(&row);
    }
}

// ---- Known Hosts ----

struct KnownHost {
    line: usize,
    hosts: String,
    key_type: String,
    fingerprint: String,
}

fn known_hosts_path() -> std::path::PathBuf {
    config::home().join(".ssh/known_hosts")
}

fn read_known_hosts() -> Vec<KnownHost> {
    let Ok(text) = std::fs::read_to_string(known_hosts_path()) else { return vec![] };
    text.split('\n')
        .enumerate()
        .filter_map(|(i, raw)| {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let mut parts: Vec<&str> = line.split_whitespace().collect();
            if parts.first().is_some_and(|p| p.starts_with('@')) {
                parts.remove(0);
            }
            if parts.len() < 3 {
                return None;
            }
            let key = base64::engine::general_purpose::STANDARD.decode(parts[2]).ok()?;
            let digest = base64::engine::general_purpose::STANDARD_NO_PAD.encode(sha2::Sha256::digest(&key));
            Some(KnownHost { line: i, hosts: parts[0].into(), key_type: parts[1].into(), fingerprint: format!("SHA256:{digest}") })
        })
        .collect()
}

/// Hapus satu baris; salinan lama disimpan sebagai known_hosts.old (seperti `ssh-keygen -R`).
fn remove_known_host(index: usize) -> std::io::Result<()> {
    let path = known_hosts_path();
    let text = std::fs::read_to_string(&path)?;
    let mut lines: Vec<&str> = text.split('\n').collect();
    if index >= lines.len() {
        return Ok(());
    }
    std::fs::copy(&path, path.with_file_name("known_hosts.old"))?;
    lines.remove(index);
    std::fs::write(&path, lines.join("\n"))
}

pub fn known_hosts(ctx: &Ctx) -> gtk::Widget {
    let search = gtk::SearchEntry::builder().placeholder_text(tr!("Cari host…")).width_chars(16).build();
    let reload = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr!("Muat ulang")).build();
    let (root, body) = page::scaffold("Known Hosts", &tr!("Fingerprint server yang sudah dipercaya — ~/.ssh/known_hosts"), &[search.clone().upcast(), reload.clone().upcast()]);
    let refresh = {
        let (c, b, s) = (ctx.clone(), body.clone(), search.clone());
        std::rc::Rc::new(move || render_known(&c, &b, &s.text()))
    };
    let r = refresh.clone();
    reload.connect_clicked(move |_| r());
    let r = refresh.clone();
    search.connect_search_changed(move |_| r());
    // Baca ulang saat halaman dibuka (ssh menambah baris baru di luar app)
    let r = refresh.clone();
    ctx.pages.connect_visible_child_name_notify(move |s| {
        if s.visible_child_name().as_deref() == Some("known-hosts") {
            r();
        }
    });
    let r = refresh.clone();
    ctx.on_change(move || r());
    root
}

fn render_known(ctx: &Ctx, body: &gtk::Box, q: &str) {
    page::clear(body);
    let q = q.to_lowercase();
    let all = read_known_hosts();
    if all.is_empty() {
        body.append(
            &adw::StatusPage::builder()
                .icon_name("channel-secure-symbolic")
                .title(tr!("Belum ada known host"))
                .description(tr!("Fingerprint server otomatis tercatat di sini saat pertama kali kamu connect."))
                .vexpand(true)
                .build(),
        );
        return;
    }
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    for k in all.into_iter().filter(|k| q.is_empty() || k.hosts.to_lowercase().contains(&q) || k.fingerprint.to_lowercase().contains(&q)) {
        let hashed = k.hosts.starts_with("|1|");
        let title = if hashed {
            tr!("Host ter-hash")
        } else if ctx.hide_addresses.get() {
            k.hosts.split(',').map(|_| "••••••").collect::<Vec<_>>().join(", ")
        } else {
            k.hosts.clone()
        };
        let short = k.key_type.replace("ssh-", "").replace("ecdsa-sha2-", "").to_uppercase();
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&title))
            .subtitle(glib::markup_escape_text(&format!("{short} · {}", k.fingerprint)))
            .build();
        row.add_prefix(&gtk::Image::from_icon_name("channel-secure-symbolic"));
        let del = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text(tr!("Hapus dari known hosts")).valign(gtk::Align::Center).build();
        del.add_css_class("flat");
        let (c, b, line) = (ctx.clone(), body.clone(), k.line);
        del.connect_clicked(move |_| {
            let d = adw::AlertDialog::new(
                Some(&tr!("Hapus fingerprint ini?")),
                Some(&tr!("Saat connect berikutnya, fingerprint server akan dicatat ulang. Hapus hanya jika kamu yakin server memang berganti kunci.")),
            );
            d.add_responses(&[("cancel", &tr!("Batal")), ("delete", &tr!("Hapus"))]);
            d.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
            let (c2, b2) = (c.clone(), b.clone());
            d.connect_response(None, move |_, r| {
                if r == "delete" {
                    match remove_known_host(line) {
                        Ok(()) => c2.toast(&tr!("Fingerprint dihapus")),
                        Err(e) => c2.error(e),
                    }
                    render_known(&c2, &b2, "");
                }
            });
            d.present(Some(&c.window));
        });
        row.add_suffix(&del);
        list.append(&row);
    }
    body.append(&list);
}
