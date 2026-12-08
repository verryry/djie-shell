//! Buka vault otomatis & kunci otomatis — sama dengan versi Mac (AutoLock.swift).
//!
//! Kunci vault (`Vault::export_key`) disimpan di keyring desktop setiap kali vault dibuka/dibuat,
//! lalu dipakai `Vault::unlock_with_key` saat app dimulai, kecuali pilihan "Setiap app dibuka".
//! Kunci otomatis: tidak pernah (default) · 15 menit tidak dipakai · saat komputer tidur / layar
//! dikunci (logind PrepareForSleep, ScreenSaver ActiveChanged) · setiap app dibuka.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::{Duration, Instant};

use djie_core::Vault;
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::ctx::Ctx;
use crate::{config, secrets};

const KEY_KIND: &str = "vault-key";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Never,
    Idle15,
    Sleep,
    Launch,
}

pub const MODES: [Mode; 4] = [Mode::Never, Mode::Idle15, Mode::Sleep, Mode::Launch];

impl Mode {
    fn id(self) -> &'static str {
        match self {
            Mode::Never => "never",
            Mode::Idle15 => "idle15",
            Mode::Sleep => "sleep",
            Mode::Launch => "launch",
        }
    }

    pub fn title(self) -> String {
        match self {
            Mode::Never => tr!("Tidak pernah (buka otomatis)"),
            Mode::Idle15 => tr!("Setelah 15 menit tidak dipakai"),
            Mode::Sleep => tr!("Saat komputer tidur atau layar dikunci"),
            Mode::Launch => tr!("Setiap app dibuka"),
        }
    }
}

fn mode_path() -> std::path::PathBuf {
    config::data_dir().join("vault.autoLock")
}

pub fn current() -> Mode {
    let s = std::fs::read_to_string(mode_path()).unwrap_or_default();
    MODES.into_iter().find(|m| m.id() == s.trim()).unwrap_or(Mode::Never)
}

pub fn set(ctx: &Ctx, m: Mode) {
    let _ = std::fs::write(mode_path(), m.id());
    start(ctx);
}

// ---- Kunci vault di keyring ----

/// Hapus kunci vault tersimpan (keluar & hapus data dari komputer ini).
pub async fn forget() {
    secrets::delete(KEY_KIND).await;
}

/// Simpan kunci vault yang baru dibuka (dipanggil setiap vault dibuat / dibuka / dipulihkan).
pub fn remember(vault: &Arc<Vault>) {
    let key = vault.export_key();
    glib::spawn_future_local(secrets::store(KEY_KIND, "Djie Shell — kunci vault", key));
}

/// Coba buka vault dengan kunci tersimpan. `None` = harus pakai master password.
pub async fn try_auto_unlock() -> Option<Arc<Vault>> {
    if current() == Mode::Launch {
        return None;
    }
    let key = secrets::load(KEY_KIND).await?;
    let path = config::vault_path();
    match gio::spawn_blocking(move || Vault::unlock_with_key(path, key)).await {
        Ok(Ok(v)) => Some(v),
        // Kunci basi (vault diganti / dipulihkan dengan password lain): lupakan
        _ => {
            secrets::delete(KEY_KIND).await;
            None
        }
    }
}

// ---- Pemantau ----

thread_local! {
    static GENERATION: Cell<u32> = const { Cell::new(0) };
    static LAST_ACTIVE: Cell<Option<Instant>> = const { Cell::new(None) };
    static SUBS: RefCell<Vec<(gio::DBusConnection, gio::SignalSubscriptionId)>> = const { RefCell::new(Vec::new()) };
}

fn lock_now(ctx: &Ctx) {
    if ctx.vault().is_some() {
        crate::onboarding::lock(ctx);
    }
}

/// Catat aktivitas (keyboard / mouse) untuk mode "15 menit tidak dipakai".
pub fn install_activity(window: &impl IsA<gtk::Widget>) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(|_, _, _, _| {
        LAST_ACTIVE.with(|l| l.set(Some(Instant::now())));
        glib::Propagation::Proceed
    });
    window.add_controller(keys);
    let motion = gtk::EventControllerMotion::new();
    motion.connect_motion(|_, _, _| LAST_ACTIVE.with(|l| l.set(Some(Instant::now()))));
    window.add_controller(motion);
    let click = gtk::GestureClick::new();
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(|_, _, _, _| LAST_ACTIVE.with(|l| l.set(Some(Instant::now()))));
    window.add_controller(click);
}

/// Pasang pemantau sesuai pilihan (dipanggil saat vault dibuka & saat pengaturan diubah).
pub fn start(ctx: &Ctx) {
    stop();
    if ctx.vault().is_none() {
        return;
    }
    let g = GENERATION.with(|x| x.get());
    match current() {
        Mode::Idle15 => {
            LAST_ACTIVE.with(|l| l.set(Some(Instant::now())));
            let c = ctx.clone();
            glib::timeout_add_seconds_local(30, move || {
                if GENERATION.with(|x| x.get()) != g {
                    return glib::ControlFlow::Break;
                }
                let idle = LAST_ACTIVE.with(|l| l.get()).map(|t| t.elapsed()).unwrap_or_default();
                if idle > Duration::from_secs(15 * 60) {
                    lock_now(&c);
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        }
        Mode::Sleep => {
            // Komputer akan tidur (systemd-logind, bus sistem)
            if let Ok(bus) = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) {
                let c = ctx.clone();
                #[allow(deprecated)]
                let id = bus.signal_subscribe(
                    Some("org.freedesktop.login1"),
                    Some("org.freedesktop.login1.Manager"),
                    Some("PrepareForSleep"),
                    Some("/org/freedesktop/login1"),
                    None,
                    gio::DBusSignalFlags::NONE,
                    move |_, _, _, _, _, params| {
                        if params.get::<(bool,)>().is_some_and(|(sleeping,)| sleeping) {
                            lock_now(&c);
                        }
                    },
                );
                SUBS.with(|s| s.borrow_mut().push((bus, id)));
            }
            // Layar dikunci (freedesktop ScreenSaver; GNOME mengirim lewat org.gnome.ScreenSaver)
            if let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
                for iface in ["org.freedesktop.ScreenSaver", "org.gnome.ScreenSaver"] {
                    let c = ctx.clone();
                    #[allow(deprecated)]
                    let id = bus.signal_subscribe(None, Some(iface), Some("ActiveChanged"), None, None, gio::DBusSignalFlags::NONE, move |_, _, _, _, _, params| {
                        if params.get::<(bool,)>().is_some_and(|(active,)| active) {
                            lock_now(&c);
                        }
                    });
                    SUBS.with(|s| s.borrow_mut().push((bus.clone(), id)));
                }
            }
        }
        Mode::Never | Mode::Launch => {}
    }
}

pub fn stop() {
    GENERATION.with(|x| x.set(x.get() + 1));
    SUBS.with(|s| {
        for (bus, id) in s.borrow_mut().drain(..) {
            #[allow(deprecated)]
            bus.signal_unsubscribe(id);
        }
    });
}
