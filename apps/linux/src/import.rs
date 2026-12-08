//! Impor host dari PuTTY, WinSCP, MobaXterm, `~/.ssh/config`, atau CSV (Termius) sekaligus.
//! Tiga langkah dalam satu dialog: pilih sumber → pratinjau & pilih host → hasil.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use djie_core::{ImportFormat, ImportReport, ImportScan, ImportedHost};
use gtk::{gio, glib};

use crate::ctx::Ctx;
use crate::rt;

fn icon(f: ImportFormat) -> &'static str {
    match f {
        ImportFormat::OpenSsh => "utilities-terminal-symbolic",
        ImportFormat::Csv => "x-office-spreadsheet-symbolic",
        _ => "network-server-symbolic",
    }
}

pub fn open(ctx: &Ctx) {
    if ctx.vault().is_none() {
        return;
    }
    let dialog = adw::Dialog::builder().title(tr!("Impor host")).content_width(580).content_height(620).build();
    let nav = adw::NavigationView::new();
    nav.push(&chooser(ctx, &dialog, &nav));
    dialog.set_child(Some(&nav));
    dialog.present(Some(&ctx.window));
}

fn page(title: &str, content: &impl IsA<gtk::Widget>, bottom: Option<&gtk::Widget>) -> adw::NavigationPage {
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(content).build();
    view.set_content(Some(&scroll));
    if let Some(b) = bottom {
        view.add_bottom_bar(b);
    }
    adw::NavigationPage::new(&view, title)
}

fn padded() -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 14);
    b.set_margin_top(6);
    b.set_margin_bottom(18);
    b.set_margin_start(18);
    b.set_margin_end(18);
    b
}

// ---- Langkah 1: pilih sumber ----

fn chooser(ctx: &Ctx, dialog: &adw::Dialog, nav: &adw::NavigationView) -> adw::NavigationPage {
    let body = padded();
    let intro = gtk::Label::builder()
        .label(tr!("Pindahkan sesi dari aplikasi SSH lain sekaligus, tanpa mengisi satu per satu."))
        .wrap(true)
        .xalign(0.0)
        .build();
    intro.add_css_class("djie-muted");
    body.append(&intro);

    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    let searching = adw::ActionRow::builder().title(tr!("Mencari sesi di komputer ini…")).build();
    searching.add_prefix(&gtk::Spinner::builder().spinning(true).build());
    list.append(&searching);

    // Pilih file
    let file_row = adw::ActionRow::builder()
        .title(tr!("Pilih file…"))
        .subtitle(tr!("PuTTY/WinSCP .reg, WinSCP.ini, MobaXterm.ini/.mxtsessions, ssh config, CSV"))
        .activatable(true)
        .build();
    file_row.add_prefix(&gtk::Image::from_icon_name("document-open-symbolic"));
    file_row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    {
        let (ctx, dialog, nav) = (ctx.clone(), dialog.clone(), nav.clone());
        file_row.connect_activated(move |_| pick_file(&ctx, &dialog, &nav));
    }
    list.append(&file_row);
    body.append(&list);

    let hint_title = gtk::Label::builder().label(tr!("Dari Windows")).xalign(0.0).build();
    hint_title.add_css_class("heading");
    hint_title.set_margin_top(6);
    body.append(&hint_title);
    let hint = gtk::Label::builder().wrap(true).xalign(0.0).build();
    hint.set_markup(&crate::about::md_to_pango(&tr!(
        "PuTTY: `regedit` → ekspor `HKEY_CURRENT_USER\\Software\\SimonTatham\\PuTTY\\Sessions`. WinSCP: Tools → Export/Backup Configuration. MobaXterm: klik kanan folder sesi → Export, atau salin `MobaXterm.ini`."
    )));
    hint.add_css_class("djie-hint");
    body.append(&hint);

    // Cari sumber di komputer ini (mis. ~/.ssh/config) di latar belakang
    {
        let (ctx, dialog, nav, list, searching) = (ctx.clone(), dialog.clone(), nav.clone(), list.clone(), searching.clone());
        glib::spawn_future_local(async move {
            let found = rt::blocking(djie_core::import_detect).await;
            list.remove(&searching);
            for (i, s) in found.into_iter().enumerate() {
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&s.title))
                    .subtitle(glib::markup_escape_text(&format!("{} · {}", tr!("{} host", s.hosts.len()), s.location)))
                    .activatable(true)
                    .build();
                row.add_prefix(&gtk::Image::from_icon_name(icon(s.format)));
                row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
                let (ctx, dialog, nav) = (ctx.clone(), dialog.clone(), nav.clone());
                row.connect_activated(move |_| preview(&ctx, &dialog, &nav, s.clone()));
                list.insert(&row, i as i32);
            }
        });
    }
    page(&tr!("Impor host"), &body, None)
}

fn pick_file(ctx: &Ctx, dialog: &adw::Dialog, nav: &adw::NavigationView) {
    let fd = gtk::FileDialog::builder().title(tr!("Pilih file ekspor PuTTY, WinSCP, MobaXterm, ssh config, atau CSV")).modal(true).build();
    let win = ctx.window.clone();
    let (ctx, dialog, nav) = (ctx.clone(), dialog.clone(), nav.clone());
    fd.open(Some(&win), gio::Cancellable::NONE, move |res| {
        let Ok(file) = res else { return };
        let Some(path) = file.path() else { return };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| djie_core::import_parse(b, name).map_err(|e| crate::i18n::msg(&e.to_string()))) {
            Ok(scan) => preview(&ctx, &dialog, &nav, scan),
            Err(e) => ctx.toast(&e),
        }
    });
}

// ---- Langkah 2: pratinjau ----

fn preview(ctx: &Ctx, dialog: &adw::Dialog, nav: &adw::NavigationView, scan: ImportScan) {
    let Some(v) = ctx.vault() else { return };
    let hosts: Rc<Vec<ImportedHost>> = Rc::new(v.import_check(scan.hosts.clone()));
    let body = padded();

    let summary = if scan.skipped > 0 {
        tr!("{} host SSH ditemukan · {} sesi non-SSH (RDP, FTP, Telnet, …) dilewati", hosts.len(), scan.skipped)
    } else {
        tr!("{} host SSH ditemukan", hosts.len())
    };
    let sl = gtk::Label::builder().label(summary).xalign(0.0).wrap(true).build();
    sl.add_css_class("djie-muted");
    body.append(&sl);

    if hosts.is_empty() {
        body.append(&adw::StatusPage::builder().icon_name("edit-find-symbolic").title(tr!("Tidak ada sesi SSH di sumber ini")).build());
        nav.push(&page(&tr!("Impor dari {}", scan.title), &body, None));
        return;
    }

    let picked: Rc<RefCell<Vec<bool>>> = Rc::new(RefCell::new(hosts.iter().map(|h| !h.exists).collect()));
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    let mut checks = Vec::new();
    for h in hosts.iter() {
        let mut sub = format!("{}@{}{}", h.username, h.hostname, if h.port == 22 { String::new() } else { format!(":{}", h.port) });
        if let Some(g) = &h.group {
            sub.push_str(&format!("  ·  {g}"));
        }
        let mut notes = Vec::new();
        if h.key_path.is_some() {
            notes.push(tr!("Private key ikut diimpor ke Keychain"));
        }
        if h.password.is_some() {
            notes.push(tr!("Password tersimpan ikut diimpor"));
        }
        if let Some(j) = &h.jump {
            notes.push(tr!("Lewat jump host {}", j));
        }
        if !notes.is_empty() {
            sub.push('\n');
            sub.push_str(&notes.join(" · "));
        }
        let check = gtk::CheckButton::builder().active(!h.exists).sensitive(!h.exists).build();
        let title = if h.label.trim().is_empty() { h.hostname.clone() } else { h.label.clone() };
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&title))
            .subtitle(glib::markup_escape_text(&sub))
            .activatable_widget(&check)
            .build();
        row.set_subtitle_lines(3);
        row.add_prefix(&check);
        if h.exists {
            let l = gtk::Label::new(Some(&tr!("sudah ada")));
            l.add_css_class("djie-chip");
            l.set_valign(gtk::Align::Center);
            row.add_suffix(&l);
        }
        list.append(&row);
        checks.push(check);
    }
    body.append(&list);

    // Bar bawah: pilih semua + impor
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bar.set_margin_top(8);
    bar.set_margin_bottom(8);
    bar.set_margin_start(12);
    bar.set_margin_end(12);
    let all = gtk::Button::with_label(&tr!("Pilih semua"));
    all.add_css_class("flat");
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    let go = gtk::Button::new();
    go.add_css_class("suggested-action");
    go.add_css_class("pill");
    bar.append(&all);
    bar.append(&spacer);
    bar.append(&go);

    let checks = Rc::new(checks);
    let refresh = {
        let (picked, go, all, hosts) = (picked.clone(), go.clone(), all.clone(), hosts.clone());
        move || {
            let p = picked.borrow();
            let n = p.iter().filter(|x| **x).count();
            let selectable = hosts.iter().filter(|h| !h.exists).count();
            go.set_label(&tr!("Impor {} host", n));
            go.set_sensitive(n > 0);
            all.set_label(&if n == selectable && n > 0 { tr!("Batal pilih") } else { tr!("Pilih semua") });
        }
    };
    refresh();
    for (i, c) in checks.iter().enumerate() {
        let (picked, r) = (picked.clone(), refresh.clone());
        c.connect_toggled(move |c| {
            picked.borrow_mut()[i] = c.is_active();
            r();
        });
    }
    {
        let (checks, hosts) = (checks.clone(), hosts.clone());
        all.connect_clicked(move |_| {
            let on = !checks.iter().zip(hosts.iter()).filter(|(_, h)| !h.exists).all(|(c, _)| c.is_active());
            for (c, h) in checks.iter().zip(hosts.iter()) {
                if !h.exists {
                    c.set_active(on);
                }
            }
        });
    }
    {
        let (ctx, dialog, nav, picked, hosts) = (ctx.clone(), dialog.clone(), nav.clone(), picked.clone(), hosts.clone());
        go.connect_clicked(move |b| {
            let chosen: Vec<ImportedHost> = hosts.iter().zip(picked.borrow().iter()).filter(|(_, p)| **p).map(|(h, _)| h.clone()).collect();
            let Some(v) = ctx.vault() else { return };
            b.set_sensitive(false);
            b.set_label(&tr!("Mengimpor…"));
            match v.import_hosts(chosen) {
                Ok(r) => {
                    ctx.changed();
                    nav.push(&done(&dialog, &r));
                }
                Err(e) => {
                    ctx.error(crate::i18n::msg(&e.to_string()));
                    b.set_sensitive(true);
                }
            }
        });
    }
    let bar_w: gtk::Widget = bar.upcast();
    nav.push(&page(&tr!("Impor dari {}", scan.title), &body, Some(&bar_w)));
}

// ---- Langkah 3: hasil ----

fn done(dialog: &adw::Dialog, r: &ImportReport) -> adw::NavigationPage {
    let body = padded();
    let status = adw::StatusPage::builder().icon_name("emblem-ok-symbolic").title(tr!("{} host diimpor", r.added)).build();
    let lines = gtk::Box::new(gtk::Orientation::Vertical, 6);
    if r.keys_added > 0 {
        lines.append(&gtk::Label::new(Some(&tr!("{} SSH key masuk Keychain", r.keys_added))));
    }
    if r.skipped > 0 {
        lines.append(&gtk::Label::new(Some(&tr!("{} host dilewati karena sudah ada", r.skipped))));
    }
    if !r.warnings.is_empty() {
        let t = gtk::Label::new(Some(&tr!("Perlu dicek")));
        t.add_css_class("heading");
        t.set_margin_top(8);
        lines.append(&t);
        for w in &r.warnings {
            let l = gtk::Label::builder().label(crate::i18n::msg(w)).wrap(true).build();
            l.add_css_class("djie-hint");
            lines.append(&l);
        }
    }
    let ok = gtk::Button::with_label(&tr!("Selesai"));
    ok.add_css_class("suggested-action");
    ok.add_css_class("pill");
    ok.set_halign(gtk::Align::Center);
    ok.set_margin_top(12);
    let d = dialog.clone();
    ok.connect_clicked(move |_| {
        d.close();
    });
    lines.append(&ok);
    status.set_child(Some(&lines));
    body.append(&status);
    let p = page(&tr!("Selesai"), &body, None);
    p.set_can_pop(false);
    p
}
