//! Sync vault lewat Google Drive milik pengguna (appDataFolder), sama dengan Mac/Windows:
//! unduh salinan di Drive → `merge_remote` (per record, terbaru menang) → unggah bila Drive tertinggal.
//! Isi vault tetap terenkripsi end-to-end; Google hanya menyimpan blob.

use std::cell::{Cell, RefCell};
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::glib;

use crate::ctx::Ctx;
use crate::google::{self, GError};

#[derive(Clone, PartialEq)]
enum State {
    Off,
    Idle,
    Syncing,
    Synced(Instant),
    Failed(String),
    NeedsLogin,
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State::Off) };
    static LAST_HASH: Cell<u64> = const { Cell::new(0) };
    static GENERATION: Cell<u32> = const { Cell::new(0) };
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    static LABEL: RefCell<Option<(gtk::Label, gtk::Image)>> = const { RefCell::new(None) };
    static LISTENERS: RefCell<Vec<Box<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

/// Dipanggil setiap status sync berubah (halaman Akun).
pub fn on_status(f: impl Fn() + 'static) {
    LISTENERS.with(|l| l.borrow_mut().push(Box::new(f)));
}

/// Status sync saat ini: (teks, ikon, butuh login ulang, pesan error).
pub fn status() -> (String, &'static str, bool, Option<String>) {
    let (t, i) = status_text();
    match STATE.with(|s| s.borrow().clone()) {
        State::NeedsLogin => (t, i, true, None),
        State::Failed(e) => (t, i, false, Some(e)),
        _ => (t, i, false, None),
    }
}

fn set_state(s: State) {
    STATE.with(|st| *st.borrow_mut() = s);
    render();
}

fn blob_hash(ctx: &Ctx) -> u64 {
    let Some(v) = ctx.vault() else { return 0 };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.encrypted_blob().unwrap_or_default().hash(&mut h);
    h.finish()
}

fn status_text() -> (String, &'static str) {
    match STATE.with(|s| s.borrow().clone()) {
        State::Off => (tr!("Lokal saja"), "computer-symbolic"),
        State::Idle => (tr!("Siap sync"), "emblem-synchronizing-symbolic"),
        State::Syncing => (tr!("Menyinkronkan…"), "emblem-synchronizing-symbolic"),
        State::Synced(t) => (if t.elapsed() < Duration::from_secs(60) { tr!("Tersinkron") } else { tr!("Sinkron {}", ago(t)) }, "emblem-ok-symbolic"),
        State::Failed(_) => (tr!("Sync gagal — klik untuk ulang"), "dialog-warning-symbolic"),
        State::NeedsLogin => (tr!("Masuk ulang Google"), "dialog-warning-symbolic"),
    }
}

fn ago(t: Instant) -> String {
    let m = t.elapsed().as_secs() / 60;
    if m < 60 { tr!("{} mnt lalu", m) } else { tr!("{} jam lalu", m / 60) }
}

fn render() {
    LISTENERS.with(|l| l.borrow().iter().for_each(|f| f()));
    LABEL.with(|l| {
        if let Some((label, icon)) = l.borrow().as_ref() {
            let (t, i) = status_text();
            label.set_label(&t);
            icon.set_icon_name(Some(i));
            if let State::Failed(e) = STATE.with(|s| s.borrow().clone()) {
                label.set_tooltip_text(Some(&e));
            } else {
                label.set_tooltip_text(None);
            }
        }
    });
}

/// Dipanggil saat vault dibuka / dikunci / berubah.
pub fn on_change(ctx: &Ctx) {
    let Some(v) = ctx.vault() else {
        GENERATION.with(|g| g.set(g.get() + 1));
        set_state(State::Off);
        LAST_HASH.with(|h| h.set(0));
        return;
    };
    if v.account_email().is_none() {
        if STATE.with(|s| *s.borrow() != State::Off) {
            set_state(State::Off);
        }
        return;
    }
    let h = blob_hash(ctx);
    let first = LAST_HASH.with(|x| x.get()) == 0;
    if first {
        // Baru dibuka: sync langsung
        LAST_HASH.with(|x| x.set(h));
        set_state(State::Idle);
        sync_now(ctx);
    } else if LAST_HASH.with(|x| x.get()) != h {
        LAST_HASH.with(|x| x.set(h));
        schedule(ctx);
    }
}

/// Tunggu 2,5 detik setelah perubahan terakhir, lalu sync.
fn schedule(ctx: &Ctx) {
    let g = GENERATION.with(|g| {
        g.set(g.get() + 1);
        g.get()
    });
    let c = ctx.clone();
    glib::timeout_add_local_once(Duration::from_millis(2500), move || {
        if GENERATION.with(|x| x.get()) == g {
            sync_now(&c);
        }
    });
}

pub fn sync_now(ctx: &Ctx) {
    let Some(vault) = ctx.vault() else { return };
    if vault.account_email().is_none() || RUNNING.with(Cell::get) {
        return;
    }
    RUNNING.with(|r| r.set(true));
    set_state(State::Syncing);
    let c = ctx.clone();
    glib::spawn_future_local(async move {
        let res: Result<bool, GError> = async {
            let remote = google::find_vault().await?;
            let mut changed = false;
            match remote {
                Some(id) => {
                    let blob = google::download(id.clone()).await?;
                    let v = vault.clone();
                    let outcome = v.merge_remote(blob).map_err(|e| GError::Other(crate::i18n::msg(&e.to_string())))?;
                    changed = outcome.local_changed;
                    if outcome.remote_outdated {
                        google::upload(vault.encrypted_blob().unwrap_or_default(), Some(id)).await?;
                    }
                }
                None => google::upload(vault.encrypted_blob().unwrap_or_default(), None).await?,
            }
            Ok(changed)
        }
        .await;
        RUNNING.with(|r| r.set(false));
        LAST_HASH.with(|x| x.set(blob_hash(&c)));
        match res {
            Ok(changed) => {
                set_state(State::Synced(Instant::now()));
                if changed {
                    c.changed();
                }
            }
            Err(GError::NotSignedIn) => set_state(State::NeedsLogin),
            Err(e) => set_state(State::Failed(e.to_string())),
        }
    });
}

/// Hubungkan akun Google ke vault yang sedang terbuka.
pub fn connect_account(ctx: &Ctx) {
    let c = ctx.clone();
    glib::spawn_future_local(async move {
        let win: gtk::Window = c.window.clone().upcast();
        match google::sign_in(&win).await {
            Ok(acc) => {
                if let Some(v) = c.vault() {
                    let _ = v.set_account_email(Some(acc.email.clone()));
                }
                c.window.present();
                c.toast(&tr!("Masuk sebagai {}", acc.email));
                LAST_HASH.with(|x| x.set(0));
                on_change(&c);
            }
            Err(GError::Cancelled) => {}
            Err(e) => c.toast(&e.to_string()),
        }
    });
}

/// Tombol status sync di kaki sidebar (dengan menu akun).
pub fn status_button(ctx: &Ctx) -> gtk::MenuButton {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let icon = gtk::Image::from_icon_name("computer-symbolic");
    let label = gtk::Label::builder().label(tr!("Lokal saja")).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
    label.add_css_class("djie-hint");
    b.append(&icon);
    b.append(&label);
    LABEL.with(|l| *l.borrow_mut() = Some((label, icon)));
    let menu = gtk::MenuButton::builder().child(&b).hexpand(true).build();
    menu.add_css_class("flat");

    let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    pop_box.set_margin_top(8);
    pop_box.set_margin_bottom(8);
    pop_box.set_margin_start(8);
    pop_box.set_margin_end(8);
    let who = gtk::Label::builder().xalign(0.0).wrap(true).max_width_chars(32).build();
    who.add_css_class("heading");
    let note = gtk::Label::builder().xalign(0.0).wrap(true).max_width_chars(32).build();
    note.add_css_class("djie-hint");
    let connect = gtk::Button::with_label(&tr!("Hubungkan Google Drive…"));
    let now = gtk::Button::with_label(&tr!("Sinkronkan sekarang"));
    let relogin = gtk::Button::with_label(&tr!("Masuk ulang Google…"));
    let disconnect = gtk::Button::with_label(&tr!("Putuskan akun Google"));
    for x in [&connect, &now, &relogin, &disconnect] {
        x.add_css_class("flat");
    }
    disconnect.add_css_class("error");
    for w in [who.clone().upcast::<gtk::Widget>(), note.clone().upcast(), connect.clone().upcast(), now.clone().upcast(), relogin.clone().upcast(), disconnect.clone().upcast()] {
        pop_box.append(&w);
    }
    let pop = gtk::Popover::builder().child(&pop_box).build();
    menu.set_popover(Some(&pop));
    {
        let c = ctx.clone();
        let (connect, now, relogin, disconnect) = (connect.clone(), now.clone(), relogin.clone(), disconnect.clone());
        pop.connect_show(move |_| {
            let email = c.vault().and_then(|v| v.account_email());
            who.set_label(&email.clone().unwrap_or_else(|| tr!("Tanpa akun")));
            note.set_label(&if email.is_some() {
                tr!("Vault terenkripsi tersinkron lewat Google Drive milikmu (folder app tersembunyi).")
            } else {
                tr!("Data host dienkripsi di perangkatmu. Login Google hanya untuk sync lewat Google Drive milikmu.")
            });
            if let State::Failed(e) = STATE.with(|s| s.borrow().clone()) {
                note.set_label(&e);
            }
            connect.set_visible(email.is_none());
            now.set_visible(email.is_some());
            relogin.set_visible(email.is_some() && STATE.with(|s| *s.borrow() == State::NeedsLogin));
            disconnect.set_visible(email.is_some());
        });
    }
    {
        let (c, p) = (ctx.clone(), pop.clone());
        connect.connect_clicked(move |_| {
            p.popdown();
            connect_account(&c);
        });
        let (c, p) = (ctx.clone(), pop.clone());
        relogin.connect_clicked(move |_| {
            p.popdown();
            connect_account(&c);
        });
        let (c, p) = (ctx.clone(), pop.clone());
        now.connect_clicked(move |_| {
            p.popdown();
            sync_now(&c);
        });
        let (c, p) = (ctx.clone(), pop.clone());
        disconnect.connect_clicked(move |_| {
            p.popdown();
            if let Some(v) = c.vault() {
                let _ = v.set_account_email(None);
            }
            glib::spawn_future_local(google::forget());
            set_state(State::Off);
            c.changed();
        });
    }
    // Perbarui "Sinkron x mnt lalu"
    glib::timeout_add_seconds_local(30, || {
        render();
        glib::ControlFlow::Continue
    });
    let c = ctx.clone();
    ctx.on_change(move || on_change(&c));
    menu
}
