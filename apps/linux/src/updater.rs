//! Cek pembaruan di GitHub Releases (sama dengan Mac/Windows). Bila app berjalan sebagai AppImage
//! dan foldernya bisa ditulis, AppImage sesuai arsitektur diunduh lalu menggantikan file yang sedang
//! berjalan; selain itu (Flatpak, build sendiri) cukup buka halaman unduhan.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use adw::prelude::*;
use gtk::glib;

use crate::ctx::Ctx;
use crate::sftp::Progress;

const API: &str = "https://api.github.com/repos/masadjie/djie-shell/releases/latest";
const PAGE: &str = "https://github.com/masadjie/djie-shell/releases/latest";

#[derive(Clone, Debug)]
pub struct Update {
    pub version: String,
    pub notes: String,
    pub page: String,
    /// AppImage untuk arsitektur ini.
    pub download: Option<String>,
}

thread_local! {
    static AVAILABLE: RefCell<Option<Update>> = const { RefCell::new(None) };
    static LISTENERS: RefCell<Vec<Box<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
    static NOTIFIED: Cell<bool> = const { Cell::new(false) };
}

pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn available() -> Option<Update> {
    AVAILABLE.with(|a| a.borrow().clone())
}

/// Dipanggil saat status pembaruan berubah (mis. tombol di Pengaturan / Akun).
pub fn on_change(f: impl Fn() + 'static) {
    LISTENERS.with(|l| l.borrow_mut().push(Box::new(f)));
}

fn set_available(u: Option<Update>) {
    AVAILABLE.with(|a| *a.borrow_mut() = u);
    LISTENERS.with(|l| l.borrow().iter().for_each(|f| f()));
}

/// "0.1.10" > "0.1.9"; awalan "v" diabaikan.
pub fn is_newer(remote: &str, local: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.trim_start_matches(['v', 'V']).split('.').map(|p| p.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)).collect()
    };
    let (a, b) = (parts(remote), parts(local));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

fn arch() -> &'static str {
    if cfg!(target_arch = "aarch64") { "aarch64" } else { "x86_64" }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("DjieShell-Linux/{}", current()))
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())
}

async fn fetch() -> Result<Option<Update>, String> {
    let url = std::env::var("DJIE_UPDATE_API").unwrap_or_else(|_| API.into());
    let resp = client()?.get(url).header("Accept", "application/vnd.github+json").send().await.map_err(|e| e.to_string())?;
    if resp.status().as_u16() == 404 {
        return Ok(None); // belum ada rilis
    }
    if !resp.status().is_success() {
        return Err(format!("GitHub HTTP {}", resp.status().as_u16()));
    }
    let body = resp.bytes().await.map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().unwrap_or_default();
    if tag.is_empty() || !is_newer(tag, current()) {
        return Ok(None);
    }
    let suffix = format!("Linux-{}.AppImage", arch());
    let download = v["assets"].as_array().and_then(|a| {
        a.iter().find(|x| x["name"].as_str().is_some_and(|n| n.ends_with(&suffix))).and_then(|x| x["browser_download_url"].as_str().map(str::to_string))
    });
    Ok(Some(Update {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        notes: v["body"].as_str().unwrap_or_default().to_string(),
        page: v["html_url"].as_str().unwrap_or(PAGE).to_string(),
        download,
    }))
}

/// Periksa sekarang. `Ok(None)` = sudah versi terbaru.
pub async fn check() -> Result<Option<Update>, String> {
    let r = crate::rt::run(fetch()).await;
    if let Ok(u) = &r {
        set_available(u.clone());
    }
    r
}

/// Cek sekali saat app dibuka; beri tahu bila ada versi baru.
pub fn check_on_launch(ctx: &Ctx) {
    if std::env::var_os("DJIE_NO_UPDATE_CHECK").is_some() {
        return;
    }
    let c = ctx.clone();
    glib::timeout_add_local_once(std::time::Duration::from_secs(6), move || {
        glib::spawn_future_local(async move {
            if let Ok(Some(u)) = check().await {
                notify(&c, &u);
            }
        });
    });
}

fn notify(ctx: &Ctx, u: &Update) {
    if NOTIFIED.with(|n| n.replace(true)) {
        return;
    }
    let toast = adw::Toast::builder().title(tr!("Versi baru tersedia: {}", u.version)).button_label(tr!("Lihat")).timeout(10).build();
    let (c, u2) = (ctx.clone(), u.clone());
    toast.connect_button_clicked(move |_| prompt(&c, &u2));
    ctx.toasts.add_toast(toast);
    if let Some(app) = ctx.window.application() {
        let n = gtk::gio::Notification::new(&tr!("Versi baru tersedia: {}", u.version));
        n.set_body(Some(&tr!("Buka Pengaturan → Pembaruan untuk memasang.")));
        app.send_notification(Some("djie-update"), &n);
    }
}

/// AppImage yang sedang berjalan dan boleh ditimpa.
fn appimage() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("APPIMAGE")?);
    let dir = p.parent()?;
    let ok = std::fs::metadata(&p).is_ok() && tempfile_writable(dir);
    ok.then_some(p)
}

fn tempfile_writable(dir: &std::path::Path) -> bool {
    let t = dir.join(format!(".djie-write-test-{}", std::process::id()));
    let ok = std::fs::write(&t, b"").is_ok();
    let _ = std::fs::remove_file(&t);
    ok
}

/// Dialog "Versi baru tersedia": pasang (AppImage) atau buka halaman unduhan.
pub fn prompt(ctx: &Ctx, u: &Update) {
    // Catatan rilis GitHub berformat Markdown → teks polos.
    let plain: String = u
        .notes
        .lines()
        .map(|l| l.trim_start_matches('#').trim().replace("**", "").replace('`', ""))
        .collect::<Vec<_>>()
        .join("\n");
    let mut notes: String = plain.chars().take(600).collect();
    if plain.chars().count() > 600 {
        notes.push('…');
    }
    let d = adw::AlertDialog::new(Some(&tr!("Versi baru tersedia: {}", u.version)), Some(&format!("{}\n\n{}", tr!("Versi saat ini: {}", current()), notes.trim())));
    d.add_response("later", &tr!("Nanti"));
    d.add_response("page", &tr!("Buka halaman unduhan"));
    let can_install = u.download.is_some() && appimage().is_some();
    if can_install {
        d.add_response("install", &tr!("Unduh & pasang"));
        d.set_response_appearance("install", adw::ResponseAppearance::Suggested);
        d.set_default_response(Some("install"));
    } else {
        d.set_response_appearance("page", adw::ResponseAppearance::Suggested);
    }
    let (c, u) = (ctx.clone(), u.clone());
    d.connect_response(None, move |_, r| match r {
        "page" => c.open_url(&u.page),
        "install" => install(&c, &u),
        _ => {}
    });
    d.present(Some(&ctx.window));
}

fn install(ctx: &Ctx, u: &Update) {
    let (Some(url), Some(target)) = (u.download.clone(), appimage()) else {
        ctx.open_url(&u.page);
        return;
    };
    let prog = Arc::new(Progress::default());
    let dialog = adw::Dialog::builder().title(tr!("Memasang pembaruan")).content_width(420).can_close(false).build();
    let b = gtk::Box::new(gtk::Orientation::Vertical, 12);
    b.set_margin_top(24);
    b.set_margin_bottom(24);
    b.set_margin_start(24);
    b.set_margin_end(24);
    let title = gtk::Label::builder().label(tr!("Mengunduh Djie Shell {}…", u.version)).xalign(0.0).build();
    title.add_css_class("heading");
    let bar = gtk::ProgressBar::new();
    let status = crate::widgets::hint("");
    let cancel = gtk::Button::builder().label(tr!("Batal")).halign(gtk::Align::End).build();
    b.append(&title);
    b.append(&bar);
    b.append(&status);
    b.append(&cancel);
    dialog.set_child(Some(&b));
    dialog.present(Some(&ctx.window));
    {
        let p = prog.clone();
        cancel.connect_clicked(move |_| p.cancel.store(true, Ordering::Relaxed));
    }
    {
        let (p, bar, status) = (prog.clone(), bar.clone(), status.clone());
        glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
            if p.finished.load(Ordering::Relaxed) {
                return glib::ControlFlow::Break;
            }
            let (done, total, _) = p.state.lock().map(|s| s.clone()).unwrap_or_default();
            if total > 0 {
                bar.set_fraction(done as f64 / total as f64);
                status.set_label(&format!("{} / {}", crate::widgets::bytes(done), crate::widgets::bytes(total)));
            } else {
                bar.pulse();
            }
            glib::ControlFlow::Continue
        });
    }
    let c = ctx.clone();
    let version = u.version.clone();
    let page = u.page.clone();
    glib::spawn_future_local(async move {
        let p2 = prog.clone();
        let t2 = target.clone();
        let res = crate::rt::run(async move { download_replace(&url, &t2, p2).await }).await;
        prog.finished.store(true, Ordering::Relaxed);
        dialog.set_can_close(true);
        dialog.close();
        match res {
            Ok(()) => {
                let d = adw::AlertDialog::new(Some(&tr!("Djie Shell {} terpasang", version)), Some(&tr!("Mulai ulang app untuk memakai versi baru.")));
                d.add_responses(&[("later", &tr!("Nanti")), ("restart", &tr!("Mulai ulang sekarang"))]);
                d.set_response_appearance("restart", adw::ResponseAppearance::Suggested);
                let c2 = c.clone();
                d.connect_response(None, move |_, r| {
                    if r == "restart" && std::process::Command::new(&target).spawn().is_ok()
                        && let Some(app) = c2.window.application() {
                            app.quit();
                        }
                });
                d.present(Some(&c.window));
            }
            Err(e) if e == "cancelled" => {}
            Err(e) => {
                let d = adw::AlertDialog::new(Some(&tr!("Pembaruan gagal")), Some(&e));
                d.add_responses(&[("close", &tr!("Tutup")), ("page", &tr!("Buka halaman unduhan"))]);
                let c2 = c.clone();
                d.connect_response(None, move |_, r| {
                    if r == "page" {
                        c2.open_url(&page);
                    }
                });
                d.present(Some(&c.window));
            }
        }
    });
}

/// Unduh ke `<AppImage>.new` di folder yang sama lalu ganti (rename atomik; file lama tetap
/// dipakai proses yang sedang berjalan sampai app ditutup).
async fn download_replace(url: &str, target: &std::path::Path, prog: Arc<Progress>) -> Result<(), String> {
    use std::io::Write;
    let mut resp = client()?.get(url).timeout(std::time::Duration::from_secs(3600)).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let total = resp.content_length().unwrap_or(0);
    let tmp = target.with_extension("new");
    let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut done = 0u64;
    let result = async {
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            if prog.cancel.load(Ordering::Relaxed) {
                return Err("cancelled".to_string());
            }
            f.write_all(&chunk).map_err(|e| e.to_string())?;
            done += chunk.len() as u64;
            if let Ok(mut s) = prog.state.lock() {
                *s = (done, total.max(done), String::new());
            }
        }
        f.flush().map_err(|e| e.to_string())?;
        if done < 1_000_000 {
            return Err(tr!("File unduhan tidak valid"));
        }
        // AppImage = ELF
        let head = std::fs::read(&tmp).map(|b| b.get(..4).map(|h| h.to_vec()).unwrap_or_default()).unwrap_or_default();
        if head != b"\x7fELF" {
            return Err(tr!("File unduhan tidak valid"));
        }
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, target).map_err(|e| e.to_string())
    }
    .await;
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn newer() {
        assert!(super::is_newer("v0.5.10", "0.5.9"));
        assert!(super::is_newer("1.0", "0.9.9"));
        assert!(!super::is_newer("0.5.4", "0.5.4"));
        assert!(!super::is_newer("v0.5.3", "0.5.4"));
    }
}
