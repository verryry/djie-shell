//! Tim: bagikan host ke rekan kerja, terenkripsi end-to-end lewat Google Drive admin (core team_*).
//! Admin membuat tim, mengundang email, dan memilih host; anggota bergabung lewat halaman "Gabung tim"
//! (Google Picker di website) atau link / ID file, lalu host tim muncul di daftar Hosts (hanya-baca).

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use djie_core::{MemberStatus, TeamInfo, TeamInvite, TeamStatus, Vault};
use gtk::glib;

use crate::ctx::{self, Ctx};
use crate::{google, page, rt, widgets};

const JOIN_PAGE: &str = "https://masadjie.github.io/djie-shell/team.html";

thread_local! {
    static ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
    static INVITES: RefCell<Vec<TeamInvite>> = const { RefCell::new(Vec::new()) };
}

fn my_email(ctx: &Ctx) -> Option<String> {
    #[cfg(debug_assertions)]
    if let Ok(e) = std::env::var("DJIE_TEST_DRIVE_EMAIL") {
        return Some(e);
    }
    ctx.vault().and_then(|v| v.account_email())
}

fn err_text(e: impl std::fmt::Display) -> String {
    crate::i18n::msg(&e.to_string())
}

/// Jalankan aksi tim dengan access token Google; error tampil di halaman Tim.
async fn call<T, F, Fut>(ctx: &Ctx, quiet: bool, f: F) -> Option<T>
where
    F: FnOnce(std::sync::Arc<Vault>, String) -> Fut,
    Fut: std::future::Future<Output = Result<T, djie_core::CoreError>> + Send + 'static,
    T: Send + 'static,
{
    let v = ctx.vault()?;
    let token = match google::access_token().await {
        Ok(t) => t,
        Err(e) => {
            if !quiet {
                ERROR.with(|x| *x.borrow_mut() = Some(e.to_string()));
                ctx.changed();
            }
            return None;
        }
    };
    let res = rt::run(f(v, token)).await;
    match res {
        Ok(x) => {
            ERROR.with(|x| *x.borrow_mut() = None);
            ctx.changed();
            Some(x)
        }
        Err(e) => {
            let m = err_text(e);
            if !quiet {
                ctx.toast(&m);
            }
            ERROR.with(|x| *x.borrow_mut() = Some(m));
            ctx.changed();
            None
        }
    }
}

/// Terima id file atau link Google Drive (…/d/<id>/… atau ?id=<id>).
fn file_id(text: &str) -> String {
    let t = text.trim();
    if let Some(i) = t.find("/d/") {
        return t[i + 3..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    }
    if let Some(i) = t.find("id=") {
        return t[i + 3..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    }
    t.to_string()
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let join = gtk::Button::builder().build();
    join.set_child(Some(&adw::ButtonContent::builder().icon_name("contact-new-symbolic").label(tr!("Gabung tim")).build()));
    let create = gtk::Button::builder().build();
    create.set_child(Some(&adw::ButtonContent::builder().icon_name("list-add-symbolic").label(tr!("Buat tim")).build()));
    create.add_css_class("suggested-action");
    {
        let c = ctx.clone();
        join.connect_clicked(move |_| join_dialog(&c));
        let c = ctx.clone();
        create.connect_clicked(move |_| create_dialog(&c));
    }
    let (root, body) = page::scaffold(&tr!("Tim"), &tr!("Bagikan host ke rekan kerja — terenkripsi end-to-end lewat Google Drive"), &[join.upcast(), create.upcast()]);
    {
        let (c, b) = (ctx.clone(), body.clone());
        ctx.on_change(move || render(&c, &b));
    }
    // Sinkron tim tiap 60 detik (debug: DJIE_TEAM_SYNC_SECS)
    {
        let c = ctx.clone();
        let every = std::env::var("DJIE_TEAM_SYNC_SECS").ok().and_then(|s| s.parse().ok()).filter(|_| cfg!(debug_assertions)).unwrap_or(60u64);
        glib::spawn_future_local(async move {
            loop {
                glib::timeout_future(Duration::from_secs(every)).await;
                if c.vault().is_some_and(|v| !v.teams().is_empty()) && my_email(&c).is_some() {
                    call(&c, true, |v, t| async move { v.team_sync(t).await }).await;
                }
            }
        });
    }
    root
}

fn render(ctx: &Ctx, body: &gtk::Box) {
    page::clear(body);
    let Some(v) = ctx.vault() else { return };
    if my_email(ctx).is_none() {
        let s = adw::StatusPage::builder()
            .icon_name("system-users-symbolic")
            .title(tr!("Masuk dengan Google untuk memakai Tim"))
            .description(tr!("Tim memakai Google Drive milik admin untuk menyimpan host yang dibagikan. Isinya terenkripsi — Google tidak bisa membacanya."))
            .vexpand(true)
            .build();
        let b = gtk::Button::with_label(&tr!("Masuk dengan Google"));
        b.add_css_class("suggested-action");
        b.add_css_class("pill");
        b.set_halign(gtk::Align::Center);
        let c = ctx.clone();
        b.connect_clicked(move |_| crate::sync::connect_account(&c));
        s.set_child(Some(&b));
        body.append(&s);
        return;
    }
    if let Some(e) = ERROR.with(|x| x.borrow().clone()) {
        let banner = adw::Banner::builder().title(glib::markup_escape_text(&e)).revealed(true).build();
        body.append(&banner);
    }
    let teams = v.teams();
    if teams.is_empty() {
        body.append(
            &adw::StatusPage::builder()
                .icon_name("system-users-symbolic")
                .title(tr!("Belum ada tim"))
                .description(tr!("Buat tim untuk membagikan host ke rekan kerja, atau gabung ke tim yang mengundangmu."))
                .vexpand(true)
                .build(),
        );
        return;
    }
    for t in teams {
        body.append(&team_card(ctx, &t));
    }
}

fn team_card(ctx: &Ctx, t: &TeamInfo) -> gtk::Widget {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("djie-card");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    head.append(&crate::theme::color_tile("#5B9CF5", "system-users-symbolic", 40));
    let names = gtk::Box::new(gtk::Orientation::Vertical, 2);
    names.set_hexpand(true);
    let n = gtk::Label::builder().label(&t.name).xalign(0.0).build();
    n.add_css_class("djie-card-title");
    let synced = if t.last_sync > 0 {
        glib::DateTime::from_unix_local(t.last_sync / 1000).ok().and_then(|d| d.format("%H:%M").ok()).map(|s| tr!("disinkron {}", s)).unwrap_or_default()
    } else {
        String::new()
    };
    let parts: Vec<String> = [
        if t.is_owner { tr!("Admin: {}", tr!("kamu")) } else { tr!("dari {}", t.owner_email.clone()) },
        tr!("{} anggota", t.members.len()),
        tr!("{} host dari tim", t.host_count),
        synced,
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect();
    let sub = widgets::hint(&parts.join(" · "));
    sub.set_wrap(true);
    names.append(&n);
    names.append(&sub);
    head.append(&names);
    let (label, class) = match t.status {
        TeamStatus::Active => (tr!("AKTIF"), "online"),
        TeamStatus::Waiting => (tr!("MENUNGGU ADMIN"), "warn"),
        TeamStatus::Revoked => (tr!("AKSES DICABUT"), "offline"),
    };
    let chip = gtk::Label::new(Some(&label));
    chip.add_css_class("djie-chip");
    chip.add_css_class(class);
    chip.set_valign(gtk::Align::Start);
    head.append(&chip);
    card.append(&head);

    if let Some(e) = &t.error {
        let l = widgets::hint(&err_text(e));
        l.add_css_class("error");
        l.set_wrap(true);
        card.append(&l);
    }
    match t.status {
        TeamStatus::Waiting => {
            let l = widgets::hint(&tr!("Menunggu {} membuka Djie Shell agar kunci tim terkirim. Host tim muncul otomatis setelah itu.", t.owner_email.clone()));
            l.set_wrap(true);
            card.append(&l);
        }
        TeamStatus::Revoked => {
            let l = widgets::hint(&tr!("Akses ke tim ini sudah dicabut atau timnya dihapus."));
            card.append(&l);
        }
        _ => {}
    }

    // Anggota
    let members = gtk::ListBox::new();
    members.add_css_class("boxed-list");
    members.set_selection_mode(gtk::SelectionMode::None);
    for m in &t.members {
        let status = if m.is_admin {
            tr!("Admin")
        } else if m.status == MemberStatus::Joined {
            tr!("Aktif")
        } else {
            tr!("Belum bergabung di Djie Shell")
        };
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&m.email)).subtitle(status).build();
        if t.is_owner && !m.is_admin {
            let rm = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text(tr!("Keluarkan dari tim")).valign(gtk::Align::Center).build();
            rm.add_css_class("flat");
            let (c, team, email) = (ctx.clone(), t.clone(), m.email.clone());
            rm.connect_clicked(move |_| {
                let d = adw::AlertDialog::new(
                    Some(&tr!("Keluarkan {}?", email)),
                    Some(&tr!("Akses Google Drive-nya dicabut dan kunci tim diganti, jadi perubahan host berikutnya tidak bisa dibaca lagi olehnya. Ganti juga password server yang sempat ia lihat.")),
                );
                d.add_responses(&[("cancel", &tr!("Batal")), ("remove", &tr!("Keluarkan"))]);
                d.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
                let (c2, id, em) = (c.clone(), team.id.clone(), email.clone());
                d.connect_response(None, move |_, r| {
                    if r != "remove" {
                        return;
                    }
                    let (c3, id, em) = (c2.clone(), id.clone(), em.clone());
                    glib::spawn_future_local(async move {
                        let e2 = em.clone();
                        if call(&c3, false, |v, t| async move { v.team_remove_member(t, id, em).await }).await.is_some() {
                            c3.toast(&tr!("{} dikeluarkan · kunci tim diganti", e2));
                        }
                    });
                });
                d.present(Some(&c.window));
            });
            row.add_suffix(&rm);
        }
        members.append(&row);
    }
    let mh = gtk::Label::builder().label(tr!("ANGGOTA")).xalign(0.0).build();
    mh.add_css_class("djie-group");
    card.append(&mh);
    card.append(&members);

    // Aksi
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    if t.is_owner {
        let email = gtk::Entry::builder().placeholder_text(tr!("email@rekan.com")).hexpand(true).build();
        let invite = gtk::Button::with_label(&tr!("Undang"));
        invite.add_css_class("suggested-action");
        {
            let (c, id, e) = (ctx.clone(), t.id.clone(), email.clone());
            let go = Rc::new(move || {
                let addr = e.text().trim().to_lowercase();
                if !addr.contains('@') {
                    return;
                }
                let (c2, id, e2) = (c.clone(), id.clone(), e.clone());
                glib::spawn_future_local(async move {
                    let a2 = addr.clone();
                    if call(&c2, false, |v, t| async move { v.team_invite(t, id, addr).await }).await.is_some() {
                        e2.set_text("");
                        c2.toast(&tr!("Undangan dikirim ke {}", a2));
                    }
                });
            });
            let g = go.clone();
            invite.connect_clicked(move |_| g());
            email.connect_activate(move |_| go());
        }
        actions.append(&email);
        actions.append(&invite);
        let pick = gtk::Button::with_label(&tr!("Pilih host"));
        let (c, team) = (ctx.clone(), t.clone());
        pick.connect_clicked(move |_| share_dialog(&c, &team));
        actions.append(&pick);
    } else {
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        actions.append(&spacer);
    }
    let sync = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr!("Sinkronkan sekarang")).build();
    {
        let c = ctx.clone();
        sync.connect_clicked(move |_| {
            let c2 = c.clone();
            glib::spawn_future_local(async move {
                call(&c2, false, |v, t| async move { v.team_sync(t).await }).await;
            });
        });
    }
    actions.append(&sync);
    let leave = gtk::Button::with_label(&if t.is_owner { tr!("Hapus tim…") } else { tr!("Keluar dari tim…") });
    leave.add_css_class("error");
    leave.add_css_class("flat");
    {
        let (c, team) = (ctx.clone(), t.clone());
        leave.connect_clicked(move |_| {
            let (title, body) = if team.is_owner {
                (tr!("Hapus tim {}?", team.name), tr!("File tim dipindah ke sampah Google Drive-mu dan semua anggota kehilangan akses ke host tim."))
            } else {
                (tr!("Keluar dari {}?", team.name), tr!("Host tim hilang dari Djie Shell-mu. Admin bisa mengundangmu lagi nanti."))
            };
            let d = adw::AlertDialog::new(Some(&title), Some(&body));
            d.add_responses(&[("cancel", &tr!("Batal")), ("ok", &if team.is_owner { tr!("Hapus tim") } else { tr!("Keluar") })]);
            d.set_response_appearance("ok", adw::ResponseAppearance::Destructive);
            let (c2, team2) = (c.clone(), team.clone());
            d.connect_response(None, move |_, r| {
                if r != "ok" {
                    return;
                }
                let (c3, id, name, owner) = (c2.clone(), team2.id.clone(), team2.name.clone(), team2.is_owner);
                glib::spawn_future_local(async move {
                    if call(&c3, false, |v, t| async move { v.team_leave(t, id).await }).await.is_some() {
                        c3.toast(&if owner { tr!("Tim {} dihapus", name) } else { tr!("Keluar dari {}", name) });
                    }
                });
            });
            d.present(Some(&c.window));
        });
    }
    actions.append(&leave);
    card.append(&actions);
    card.upcast()
}

fn create_dialog(ctx: &Ctx) {
    let Some(email) = my_email(ctx) else { return ctx.toast(&tr!("Masuk dengan Google dulu untuk memakai Tim")) };
    let d = adw::AlertDialog::new(Some(&tr!("Buat tim")), Some(&tr!("File tim dibuat di Google Drive-mu ({}). Kamu jadi admin: yang bisa mengundang dan memilih host.", email.clone())));
    let e = gtk::Entry::builder().placeholder_text(tr!("Nama tim (mis. Tim Ops)")).activates_default(true).build();
    d.set_extra_child(Some(&e));
    d.add_responses(&[("cancel", &tr!("Batal")), ("create", &tr!("Buat tim"))]);
    d.set_response_appearance("create", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("create"));
    let (c, e2) = (ctx.clone(), e.clone());
    d.connect_response(None, move |_, r| {
        let name = e2.text().trim().to_string();
        if r != "create" || name.is_empty() {
            return;
        }
        let (c2, email) = (c.clone(), email.clone());
        glib::spawn_future_local(async move {
            if let Some(info) = call(&c2, false, |v, t| async move { v.team_create(t, name, email).await }).await {
                share_dialog(&c2, &info);
            }
        });
    });
    d.present(Some(&ctx.window));
    e.grab_focus();
}

/// Pilih host milik sendiri yang dibagikan ke tim.
fn share_dialog(ctx: &Ctx, team: &TeamInfo) {
    let Some(v) = ctx.vault() else { return };
    let own = v.hosts();
    let picked: Rc<RefCell<HashSet<String>>> = Rc::new(RefCell::new(team.shared_host_ids.iter().cloned().collect()));
    let d = adw::AlertDialog::new(Some(&tr!("Host untuk {}", team.name.clone())), Some(&tr!("Pilih host yang dibagikan — password & SSH key ikut, terenkripsi.")));
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    for h in &own {
        let c = gtk::CheckButton::builder().active(picked.borrow().contains(&h.id)).build();
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&ctx::host_title(h)))
            .subtitle(glib::markup_escape_text(&ctx::host_address(h, ctx.hide_addresses.get())))
            .activatable_widget(&c)
            .build();
        row.add_prefix(&c);
        let (p, id) = (picked.clone(), h.id.clone());
        c.connect_toggled(move |b| {
            if b.is_active() { p.borrow_mut().insert(id.clone()) } else { p.borrow_mut().remove(&id) };
        });
        list.append(&row);
    }
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    b.append(&gtk::ScrolledWindow::builder().child(&list).propagate_natural_height(true).max_content_height(360).min_content_width(360).build());
    let hint = widgets::hint(&tr!("Anggota bisa connect ke host ini (termasuk password & SSH key-nya), tapi tidak bisa mengubahnya."));
    hint.set_wrap(true);
    b.append(&hint);
    d.set_extra_child(Some(&b));
    d.add_responses(&[("cancel", &tr!("Batal")), ("save", &tr!("Simpan"))]);
    d.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    let (c, id) = (ctx.clone(), team.id.clone());
    d.connect_response(None, move |_, r| {
        if r != "save" {
            return;
        }
        let ids: Vec<String> = picked.borrow().iter().cloned().collect();
        let (c2, id) = (c.clone(), id.clone());
        glib::spawn_future_local(async move {
            if call(&c2, false, |v, t| async move { v.team_share_hosts(t, id, ids).await }).await.is_some() {
                c2.toast(&tr!("Host dibagikan"));
            }
        });
    });
    d.present(Some(&ctx.window));
}

fn join_dialog(ctx: &Ctx) {
    let Some(email) = my_email(ctx) else { return ctx.toast(&tr!("Masuk dengan Google dulu untuk memakai Tim")) };
    let d = adw::AlertDialog::new(Some(&tr!("Gabung tim")), None);
    let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let step = widgets::hint(&tr!("Masuk dengan akun Google yang diundang ({}), lalu pilih file tim.", email));
    step.set_wrap(true);
    let open = gtk::Button::builder().halign(gtk::Align::Start).build();
    open.set_child(Some(&adw::ButtonContent::builder().icon_name("web-browser-symbolic").label(tr!("Buka halaman Gabung tim")).build()));
    {
        let c = ctx.clone();
        open.connect_clicked(move |_| c.open_url(JOIN_PAGE));
    }
    b.append(&step);
    b.append(&open);

    let inv_title = widgets::hint(&tr!("Undangan yang sudah kamu pilih muncul di bawah."));
    inv_title.set_wrap(true);
    b.append(&inv_title);
    let invites = gtk::ListBox::new();
    invites.add_css_class("boxed-list");
    invites.set_selection_mode(gtk::SelectionMode::None);
    b.append(&invites);
    let check = gtk::Button::with_label(&tr!("Cek undangan"));
    check.set_halign(gtk::Align::Start);
    b.append(&check);

    let paste = widgets::hint(&tr!("Atau tempel link / ID file tim dari halaman Gabung tim:"));
    paste.set_wrap(true);
    b.append(&paste);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let link = gtk::Entry::builder().placeholder_text(tr!("https://drive.google.com/file/d/…")).hexpand(true).build();
    let join = gtk::Button::with_label(&tr!("Gabung"));
    join.add_css_class("suggested-action");
    row.append(&link);
    row.append(&join);
    b.append(&row);
    d.set_extra_child(Some(&b));
    d.add_response("close", &tr!("Tutup"));

    let do_join = {
        let (c, d) = (ctx.clone(), d.clone());
        Rc::new(move |fid: String| {
            let (c2, d2, email) = (c.clone(), d.clone(), email.clone());
            glib::spawn_future_local(async move {
                let id = file_id(&fid);
                if let Some(info) = call(&c2, false, |v, t| async move { v.team_join(t, id, email).await }).await {
                    d2.close();
                    c2.toast(&if info.status == TeamStatus::Active { tr!("Bergabung ke {}", info.name) } else { tr!("Bergabung ke {} · menunggu admin", info.name) });
                }
            });
        })
    };
    let refresh = {
        let (c, invites, dj) = (ctx.clone(), invites.clone(), do_join.clone());
        Rc::new(move || {
            let (c2, invites, dj) = (c.clone(), invites.clone(), dj.clone());
            glib::spawn_future_local(async move {
                if let Some(list) = call(&c2, true, |v, t| async move { v.team_find_invites(t).await }).await {
                    INVITES.with(|x| *x.borrow_mut() = list.clone());
                    invites.remove_all();
                    for inv in list {
                        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&inv.name)).subtitle(glib::markup_escape_text(&tr!("dari {}", inv.owner_email.clone()))).build();
                        let j = gtk::Button::with_label(&tr!("Gabung"));
                        j.add_css_class("suggested-action");
                        j.set_valign(gtk::Align::Center);
                        let (dj2, fid) = (dj.clone(), inv.file_id.clone());
                        j.connect_clicked(move |_| dj2(fid.clone()));
                        row.add_suffix(&j);
                        invites.append(&row);
                    }
                }
            });
        })
    };
    {
        let r = refresh.clone();
        check.connect_clicked(move |_| r());
    }
    {
        let (dj, l) = (do_join.clone(), link.clone());
        join.connect_clicked(move |_| {
            if l.text().trim().len() >= 10 {
                dj(l.text().to_string());
            }
        });
    }
    refresh();
    d.present(Some(&ctx.window));
}

#[cfg(test)]
mod tests {
    use super::file_id;

    #[test]
    fn file_ids() {
        assert_eq!(file_id("https://drive.google.com/file/d/1AbC_d-9/view?usp=sharing"), "1AbC_d-9");
        assert_eq!(file_id("https://drive.google.com/open?id=XyZ123"), "XyZ123");
        assert_eq!(file_id("  plainId42 "), "plainId42");
    }
}
