//! Halaman Akun — sama dengan macOS & Windows: akun Google, status sync Drive, isi vault,
//! tautan ke Pengaturan, serta keluar (opsional menghapus data dari komputer ini).

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::ctx::Ctx;
use crate::{sync, theme, widgets};

fn kv_row(list: &gtk::ListBox, title: &str) -> gtk::Label {
    let row = adw::ActionRow::builder().title(title).build();
    let v = gtk::Label::new(None);
    v.add_css_class("djie-muted");
    v.set_selectable(true);
    row.add_suffix(&v);
    list.append(&row);
    v
}

fn boxed() -> gtk::ListBox {
    let l = gtk::ListBox::new();
    l.add_css_class("boxed-list");
    l.set_selection_mode(gtk::SelectionMode::None);
    l
}

fn group(text: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(text.to_uppercase()).xalign(0.0).margin_top(6).build();
    l.add_css_class("djie-group");
    l
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let (root, body) = crate::page::scaffold(&tr!("Akun"), &tr!("Akun Google, sync, dan data vault"), &[]);
    body.set_spacing(12);

    // ---- Identitas ----
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    head.add_css_class("djie-card");
    let avatar = adw::Avatar::new(56, None, true);
    head.append(&avatar);
    let names = gtk::Box::new(gtk::Orientation::Vertical, 3);
    names.set_hexpand(true);
    names.set_valign(gtk::Align::Center);
    let who = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
    who.add_css_class("title-3");
    let note = gtk::Label::builder().xalign(0.0).wrap(true).build();
    note.add_css_class("djie-hint");
    names.append(&who);
    names.append(&note);
    head.append(&names);
    let connect = gtk::Button::with_label(&tr!("Masuk dengan Google"));
    connect.add_css_class("suggested-action");
    let relogin = gtk::Button::with_label(&tr!("Masuk ulang Google"));
    relogin.add_css_class("suggested-action");
    let sync_now = gtk::Button::with_label(&tr!("Sinkronkan sekarang"));
    for b in [&connect, &relogin, &sync_now] {
        b.set_valign(gtk::Align::Center);
        head.append(b);
    }
    body.append(&head);

    // ---- Sync Drive ----
    body.append(&group(&tr!("Sync Drive")));
    let sync_list = boxed();
    let status_row = adw::ActionRow::builder().title(tr!("Sinkronisasi")).build();
    let status_icon = gtk::Image::new();
    let status_val = gtk::Label::new(None);
    status_val.add_css_class("djie-muted");
    status_row.add_suffix(&status_icon);
    status_row.add_suffix(&status_val);
    sync_list.append(&status_row);
    let place = kv_row(&sync_list, &tr!("Lokasi"));
    let enc = kv_row(&sync_list, &tr!("Enkripsi"));
    enc.set_label("Argon2id + XChaCha20-Poly1305");
    body.append(&sync_list);
    let sync_hint = widgets::hint("");
    sync_hint.set_wrap(true);
    body.append(&sync_hint);

    // ---- Data di vault ----
    body.append(&group(&tr!("Data di vault")));
    let data = boxed();
    let n_hosts = kv_row(&data, &tr!("Host"));
    let n_keys = kv_row(&data, &tr!("SSH key"));
    let n_snips = kv_row(&data, &tr!("Snippet"));
    let n_fwd = kv_row(&data, &tr!("Forwarding"));
    let n_db = kv_row(&data, &tr!("Database"));
    let n_logs = kv_row(&data, &tr!("Riwayat sesi"));
    body.append(&data);

    // ---- Keamanan → Pengaturan ----
    body.append(&group(&tr!("Keamanan")));
    let sec = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    sec.add_css_class("djie-card");
    sec.append(&theme::color_tile("#64748B", "emblem-system-symbolic", 32));
    let sl = gtk::Label::builder().label(tr!("Kunci otomatis, tema, dan terminal kini ada di Pengaturan.")).xalign(0.0).wrap(true).hexpand(true).build();
    sec.append(&sl);
    let open_settings = gtk::Button::with_label(&tr!("Buka Pengaturan  Ctrl+,"));
    open_settings.set_valign(gtk::Align::Center);
    sec.append(&open_settings);
    body.append(&sec);

    // ---- Keluar ----
    let out = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    out.set_margin_top(8);
    let sign_out = gtk::Button::with_label(&tr!("Keluar"));
    let wipe = gtk::Button::with_label(&tr!("Keluar & hapus data dari komputer ini"));
    wipe.add_css_class("error");
    out.append(&sign_out);
    out.append(&wipe);
    body.append(&out);

    let render: Rc<dyn Fn()> = {
        let c = ctx.clone();
        let (who, note, avatar, connect, relogin, sync_now) = (who.clone(), note.clone(), avatar.clone(), connect.clone(), relogin.clone(), sync_now.clone());
        let (status_icon, status_val, place, sync_hint) = (status_icon.clone(), status_val.clone(), place.clone(), sync_hint.clone());
        let (n_hosts, n_keys, n_snips, n_fwd, n_db, n_logs) = (n_hosts.clone(), n_keys.clone(), n_snips.clone(), n_fwd.clone(), n_db.clone(), n_logs.clone());
        let sign_out = sign_out.clone();
        Rc::new(move || {
            let Some(v) = c.vault() else { return };
            let email = v.account_email();
            let (st, icon, needs_login, err) = sync::status();
            who.set_label(&email.clone().unwrap_or_else(|| tr!("Tanpa akun")));
            avatar.set_text(Some(email.as_deref().unwrap_or("Djie")));
            note.set_label(&if email.is_some() {
                tr!("Vault terenkripsi tersinkron lewat Google Drive milikmu (folder app tersembunyi).")
            } else {
                tr!("Data hanya tersimpan di komputer ini. Hubungkan Google untuk sync antar perangkat.")
            });
            connect.set_visible(email.is_none());
            relogin.set_visible(email.is_some() && needs_login);
            sync_now.set_visible(email.is_some() && !needs_login);
            sign_out.set_visible(email.is_some());
            status_icon.set_icon_name(Some(icon));
            status_val.set_label(&if email.is_none() { tr!("Sync mati") } else if needs_login { tr!("Perlu login ulang") } else { st });
            place.set_label(&if email.is_some() { tr!("Google Drive · folder app tersembunyi") } else { tr!("Komputer ini") });
            sync_hint.set_label(&if email.is_none() {
                tr!("Hubungkan akun Google untuk menyimpan vault di Drive.")
            } else if needs_login {
                tr!("Token Google sudah tidak berlaku.")
            } else if let Some(e) = err {
                e
            } else {
                tr!("Perubahan disinkronkan otomatis.")
            });
            n_hosts.set_label(&v.hosts().len().to_string());
            n_keys.set_label(&v.keys().len().to_string());
            n_snips.set_label(&v.snippets().len().to_string());
            n_fwd.set_label(&v.forwards().len().to_string());
            n_db.set_label(&v.databases().len().to_string());
            n_logs.set_label(&tr!("{} catatan", v.logs().len()));
        })
    };
    {
        let r = render.clone();
        ctx.on_change(move || r());
        let r = render.clone();
        sync::on_status(move || r());
        let r = render.clone();
        root.connect_map(move |_| r());
    }
    {
        let c = ctx.clone();
        connect.connect_clicked(move |_| sync::connect_account(&c));
        let c = ctx.clone();
        relogin.connect_clicked(move |_| sync::connect_account(&c));
        let c = ctx.clone();
        sync_now.connect_clicked(move |_| sync::sync_now(&c));
        let c = ctx.clone();
        open_settings.connect_clicked(move |_| c.show_page("settings"));
        let c = ctx.clone();
        sign_out.connect_clicked(move |_| {
            let d = adw::AlertDialog::new(
                Some(&tr!("Keluar dari akun?")),
                Some(&tr!("Login Google diputus dan vault dikunci. Data tetap terenkripsi di komputer ini; buka lagi dengan master password.")),
            );
            d.add_responses(&[("cancel", &tr!("Batal")), ("out", &tr!("Keluar"))]);
            d.set_response_appearance("out", adw::ResponseAppearance::Destructive);
            let c2 = c.clone();
            d.connect_response(None, move |_, r| {
                if r == "out" {
                    if let Some(v) = c2.vault() {
                        let _ = v.set_account_email(None);
                    }
                    glib::spawn_future_local(crate::google::forget());
                    crate::onboarding::lock(&c2);
                }
            });
            d.present(Some(&c.window));
        });
        let c = ctx.clone();
        wipe.connect_clicked(move |_| {
            let d = adw::AlertDialog::new(
                Some(&tr!("Keluar & hapus data dari komputer ini?")),
                Some(&tr!("Vault, kunci tersimpan, dan login Google dihapus dari komputer ini. Salinan terenkripsi di Google Drive tetap ada — login lagi dan masukkan master password untuk memulihkannya. Pastikan status sync sudah \"Tersinkron\".")),
            );
            d.add_responses(&[("cancel", &tr!("Batal")), ("wipe", &tr!("Keluar & hapus"))]);
            d.set_response_appearance("wipe", adw::ResponseAppearance::Destructive);
            d.set_close_response("cancel");
            let c2 = c.clone();
            d.connect_response(None, move |_, r| {
                if r != "wipe" {
                    return;
                }
                crate::onboarding::lock(&c2);
                let c3 = c2.clone();
                glib::spawn_future_local(async move {
                    crate::google::forget().await;
                    crate::autolock::forget().await;
                    let _ = std::fs::remove_file(crate::config::vault_path());
                    crate::onboarding::show_welcome(&c3);
                });
            });
            d.present(Some(&c.window));
        });
    }
    root
}
