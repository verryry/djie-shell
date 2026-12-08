//! Halaman Pengaturan (roda gigi di sidebar / Ctrl+,) — sama dengan macOS & Windows:
//! Tampilan (gaya tema, mode, bahasa), Terminal (tema bawaan, ukuran font, autocomplete, riwayat),
//! Keamanan (kunci otomatis, kunci sekarang), Pembaruan (versi, cek pembaruan, riwayat versi).
//! Perubahan langsung diterapkan ke tab terminal yang terbuka.

use adw::prelude::*;
use gtk::glib;

use crate::ctx::Ctx;
use crate::theme::{self, Style};

/// Terapkan font & tema terminal bawaan ke semua sesi yang terbuka.
pub fn apply_terminals(ctx: &Ctx) {
    for s in ctx.sessions.borrow().iter() {
        theme::apply_term_font(&s.term);
        theme::apply_term_theme(&s.term, s.host.terminal_theme.as_deref());
    }
}

fn card(title: &str, icon: &str, tint: &str) -> gtk::Box {
    let c = gtk::Box::new(gtk::Orientation::Vertical, 14);
    c.add_css_class("djie-card");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    head.append(&theme::color_tile(tint, icon, 28));
    let t = gtk::Label::builder().label(title).xalign(0.0).build();
    t.add_css_class("title-4");
    head.append(&t);
    c.append(&head);
    c
}

/// Baris pengaturan: judul + keterangan di kiri, kontrol di kanan.
fn row(title: &str, sub: Option<&str>, control: &impl IsA<gtk::Widget>) -> (gtk::Box, Option<gtk::Label>) {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
    col.set_hexpand(true);
    col.set_valign(gtk::Align::Center);
    let t = gtk::Label::builder().label(title).xalign(0.0).wrap(true).build();
    col.append(&t);
    let s = sub.map(|s| {
        let l = gtk::Label::builder().label(s).xalign(0.0).wrap(true).build();
        l.add_css_class("djie-hint");
        col.append(&l);
        l
    });
    r.append(&col);
    control.set_valign(gtk::Align::Center);
    r.append(control);
    (r, s)
}

fn sep() -> gtk::Separator {
    let s = gtk::Separator::new(gtk::Orientation::Horizontal);
    s.set_opacity(0.5);
    s
}

/// Warna untuk pratinjau gaya: (latar, sidebar, kartu, aksen).
fn style_colors(s: Style, dark: bool) -> [&'static str; 4] {
    match (s, dark) {
        (Style::Calm, true) => ["#161618", "#1C1C1F", "#1E1F22", "#3FD0B4"],
        (Style::Calm, false) => ["#F5F5F7", "#FFFFFF", "#FFFFFF", "#3FD0B4"],
        (Style::Elegant, true) => ["#131211", "#1A1917", "#1F1D1A", "#C8A46A"],
        (Style::Elegant, false) => ["#F6F3EE", "#FFFDF9", "#FFFFFF", "#9A7638"],
        (Style::Aurora, true) => ["#0B0E13", "#0F131A", "#161B24", "#3FD0B4"],
        (Style::Aurora, false) => ["#F4F6F9", "#FBFCFD", "#FFFFFF", "#5B9CF5"],
    }
}

fn rounded(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    use std::f64::consts::PI;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

fn set_hex(cr: &gtk::cairo::Context, hex: &str, a: f64) {
    let c = theme::rgba(hex);
    cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, a);
}

/// Pratinjau mini jendela untuk satu gaya tema.
fn style_preview(s: Style) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder().content_width(150).content_height(84).build();
    area.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        let dark = adw::StyleManager::default().is_dark();
        let [bg, side, cardc, accent] = style_colors(s, dark);
        rounded(cr, 0.0, 0.0, w, h, 9.0);
        cr.clip();
        set_hex(cr, bg, 1.0);
        let _ = cr.paint();
        if s == Style::Aurora {
            for (x, y, col) in [(0.15, 0.0, "#3FD0B4"), (0.95, 0.1, "#5B9CF5"), (0.6, 1.0, "#9D7CF2")] {
                let g = gtk::cairo::RadialGradient::new(w * x, h * y, 0.0, w * x, h * y, w * 0.55);
                let c = theme::rgba(col);
                g.add_color_stop_rgba(0.0, c.red() as f64, c.green() as f64, c.blue() as f64, 0.35);
                g.add_color_stop_rgba(1.0, c.red() as f64, c.green() as f64, c.blue() as f64, 0.0);
                let _ = cr.set_source(&g);
                let _ = cr.paint();
            }
        }
        set_hex(cr, side, 1.0);
        cr.rectangle(0.0, 0.0, w * 0.28, h);
        let _ = cr.fill();
        // baris sidebar
        for i in 0..4 {
            set_hex(cr, if i == 1 { accent } else { if dark { "#FFFFFF" } else { "#000000" } }, if i == 1 { 0.8 } else { 0.12 });
            rounded(cr, 6.0, 12.0 + i as f64 * 12.0, w * 0.28 - 12.0, 6.0, 3.0);
            let _ = cr.fill();
        }
        // kartu
        for i in 0..2 {
            let x = w * 0.34 + i as f64 * (w * 0.32);
            set_hex(cr, cardc, 1.0);
            rounded(cr, x, 26.0, w * 0.28, h - 38.0, 6.0);
            let _ = cr.fill();
            set_hex(cr, if s == Style::Elegant { accent } else if dark { "#FFFFFF" } else { "#000000" }, if s == Style::Elegant { 0.5 } else { 0.1 });
            cr.set_line_width(1.0);
            rounded(cr, x + 0.5, 26.5, w * 0.28 - 1.0, h - 39.0, 6.0);
            let _ = cr.stroke();
            set_hex(cr, accent, 0.9);
            rounded(cr, x + 6.0, 32.0, 10.0, 10.0, 3.0);
            let _ = cr.fill();
        }
        // judul
        set_hex(cr, if dark { "#FFFFFF" } else { "#000000" }, 0.55);
        rounded(cr, w * 0.34, 10.0, w * 0.36, 8.0, 3.0);
        let _ = cr.fill();
    });
    area
}

/// Pratinjau tema terminal: latar + beberapa warna ANSI. `None` = Otomatis (separuh gelap/terang).
fn term_preview(id: Option<&'static str>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder().content_width(96).content_height(54).build();
    area.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        rounded(cr, 0.0, 0.0, w, h, 8.0);
        cr.clip();
        let draw = |cr: &gtk::cairo::Context, t: &theme::TermTheme, x0: f64, x1: f64| {
            set_hex(cr, t.bg, 1.0);
            cr.rectangle(x0, 0.0, x1 - x0, h);
            let _ = cr.fill();
            set_hex(cr, t.accent, 1.0);
            cr.rectangle(x0 + 8.0, 10.0, 6.0, 6.0);
            let _ = cr.fill();
            set_hex(cr, t.fg, 0.8);
            cr.rectangle(x0 + 18.0, 11.0, ((x1 - x0) - 28.0).max(4.0), 4.0);
            let _ = cr.fill();
            for (i, c) in [1, 2, 3, 4, 5, 6].iter().enumerate() {
                set_hex(cr, t.ansi[*c], 1.0);
                let x = x0 + 8.0 + i as f64 * 9.0;
                if x + 6.0 < x1 {
                    cr.arc(x + 3.0, h - 14.0, 3.0, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                }
            }
        };
        match id {
            Some(i) => draw(cr, theme::TERM_THEMES.iter().find(|t| t.id == i).unwrap_or(&theme::TERM_THEMES[0]), 0.0, w),
            None => {
                draw(cr, &theme::TERM_THEMES[0], 0.0, w / 2.0);
                draw(cr, &theme::TERM_THEMES[5], w / 2.0, w);
            }
        }
    });
    area
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let (root, body) = crate::page::scaffold(&tr!("Pengaturan"), &tr!("Tampilan, terminal, dan keamanan Djie Shell"), &[]);
    body.set_spacing(16);

    // ---- Tampilan ----
    let look = card(&tr!("Tampilan"), "applications-graphics-symbolic", "#6366F1");
    let gl = gtk::Label::builder().label(tr!("Gaya tema")).xalign(0.0).build();
    let gs = gtk::Label::builder().label(tr!("Tenang ala app native, Elegan yang hangat, atau Aurora dengan gradien & cahaya")).xalign(0.0).wrap(true).build();
    gs.add_css_class("djie-hint");
    look.append(&gl);
    look.append(&gs);
    let styles = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).homogeneous(true).max_children_per_line(3).min_children_per_line(1).column_spacing(10).row_spacing(10).build();
    let mut first: Option<gtk::ToggleButton> = None;
    let mut previews = Vec::new();
    for st in Style::ALL {
        let (title, sub) = match st {
            Style::Calm => (tr!("Tenang"), tr!("Polos, rapi, seperti app native")),
            Style::Elegant => (tr!("Elegan"), tr!("Arang hangat, emas sampanye, judul serif")),
            Style::Aurora => (tr!("Aurora"), tr!("Gradien & cahaya, tema lama")),
        };
        let b = gtk::ToggleButton::new();
        b.add_css_class("djie-style-card");
        let bx = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let pv = style_preview(st);
        previews.push(pv.clone());
        bx.append(&pv);
        let t = gtk::Label::builder().label(title).xalign(0.0).build();
        t.add_css_class("heading");
        let s = gtk::Label::builder().label(sub).xalign(0.0).wrap(true).max_width_chars(22).build();
        s.add_css_class("djie-hint");
        bx.append(&t);
        bx.append(&s);
        b.set_child(Some(&bx));
        if let Some(f) = &first {
            b.set_group(Some(f));
        } else {
            first = Some(b.clone());
        }
        b.set_active(theme::style() == st);
        let c = ctx.clone();
        b.connect_toggled(move |b| {
            if b.is_active() && theme::style() != st {
                theme::set_style(st);
                // Kartu host digambar ulang (rona warna host di gaya Tenang)
                c.changed();
            }
        });
        styles.append(&b);
    }
    adw::StyleManager::default().connect_dark_notify(move |_| previews.iter().for_each(|p| p.queue_draw()));
    look.append(&styles);
    look.append(&sep());
    let schemes = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    schemes.add_css_class("linked");
    let mut first: Option<gtk::ToggleButton> = None;
    for (id, label) in [("system", tr!("Ikuti sistem")), ("light", tr!("Terang")), ("dark", tr!("Gelap"))] {
        let b = gtk::ToggleButton::with_label(&label);
        if let Some(f) = &first {
            b.set_group(Some(f));
        } else {
            first = Some(b.clone());
        }
        b.set_active(theme::scheme() == id);
        b.connect_toggled(move |b| {
            if b.is_active() {
                theme::set_scheme(id);
            }
        });
        schemes.append(&b);
    }
    look.append(&row(&tr!("Mode"), Some(&tr!("Terang, gelap, atau ikuti sistem")), &schemes).0);
    look.append(&sep());
    let titles: Vec<String> = crate::i18n::CHOICES.iter().map(|c| crate::i18n::choice_title(c)).collect();
    let refs: Vec<&str> = titles.iter().map(String::as_str).collect();
    let lang = gtk::DropDown::from_strings(&refs);
    lang.set_selected(crate::i18n::CHOICES.iter().position(|c| *c == crate::i18n::choice()).unwrap_or(0) as u32);
    {
        let c = ctx.clone();
        lang.connect_selected_notify(move |d| {
            if let Some(choice) = crate::i18n::CHOICES.get(d.selected() as usize)
                && *choice != crate::i18n::choice() {
                    let _ = gtk::prelude::WidgetExt::activate_action(&c.window, "app.language", Some(&choice.to_variant()));
                }
        });
    }
    look.append(&row("Bahasa / Language", Some(&tr!("Bahasa diterapkan setelah app dibuka ulang")), &lang).0);
    body.append(&look);

    // ---- Terminal ----
    let term = card(&tr!("Terminal"), "utilities-terminal-symbolic", "#10B981");
    let tl = gtk::Label::builder().label(tr!("Tema terminal bawaan")).xalign(0.0).build();
    let ts = gtk::Label::builder().label(tr!("Dipakai host bertema \"Otomatis\". Tema per host tetap bisa diatur di editor host.")).xalign(0.0).wrap(true).build();
    ts.add_css_class("djie-hint");
    term.append(&tl);
    term.append(&ts);
    let swatches = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).homogeneous(true).max_children_per_line(8).min_children_per_line(2).column_spacing(6).row_spacing(6).build();
    let current = theme::default_term_theme();
    let mut first: Option<gtk::ToggleButton> = None;
    let items: Vec<(Option<&'static str>, String)> = std::iter::once((None, tr!("Otomatis (ikut mode)"))).chain(theme::TERM_THEMES.iter().map(|t| (Some(t.id), t.name.to_string()))).collect();
    for (id, name) in items {
        let b = gtk::ToggleButton::new();
        b.add_css_class("djie-term-swatch");
        b.set_tooltip_text(Some(&name));
        let bx = gtk::Box::new(gtk::Orientation::Vertical, 4);
        bx.append(&term_preview(id));
        let l = gtk::Label::builder().label(&name).ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(12).build();
        l.add_css_class("caption");
        bx.append(&l);
        b.set_child(Some(&bx));
        if let Some(f) = &first {
            b.set_group(Some(f));
        } else {
            first = Some(b.clone());
        }
        b.set_active(current.as_deref() == id);
        let c = ctx.clone();
        b.connect_toggled(move |b| {
            if b.is_active() {
                theme::set_default_term_theme(id);
                apply_terminals(&c);
            }
        });
        swatches.append(&b);
    }
    term.append(&swatches);
    term.append(&sep());
    let sizes: Vec<String> = theme::FONT_SIZES.iter().map(|s| format!("{s}")).collect();
    let srefs: Vec<&str> = sizes.iter().map(String::as_str).collect();
    let font = gtk::DropDown::from_strings(&srefs);
    let cur = theme::term_font_size();
    font.set_selected(theme::FONT_SIZES.iter().position(|s| (*s - cur).abs() < 0.01).unwrap_or(3) as u32);
    {
        let c = ctx.clone();
        font.connect_selected_notify(move |d| {
            if let Some(v) = theme::FONT_SIZES.get(d.selected() as usize) {
                theme::set_term_font_size(*v);
                apply_terminals(&c);
            }
        });
    }
    term.append(&row(&tr!("Ukuran font"), Some(&tr!("Ctrl+0 di terminal kembali ke ukuran ini")), &font).0);
    term.append(&sep());
    let ac = gtk::Switch::builder().active(crate::autocomplete::enabled()).build();
    ac.connect_active_notify(|s| crate::autocomplete::set_enabled(s.is_active()));
    term.append(&row(&tr!("Saran perintah saat mengetik"), Some(&tr!("Saran perintah dari riwayat, snippet, dan perintah umum")), &ac).0);
    let clear = gtk::Button::with_label(&tr!("Hapus riwayat"));
    let (hist_row, hist_label) = row(&tr!("Riwayat perintah"), Some(""), &clear);
    let hist_label = hist_label.unwrap();
    term.append(&hist_row);
    let refresh_hist = {
        let (l, b) = (hist_label.clone(), clear.clone());
        move || {
            let n = crate::autocomplete::history_count();
            l.set_label(&tr!("{} perintah tersimpan di komputer ini", n));
            b.set_sensitive(n > 0);
        }
    };
    refresh_hist();
    {
        let c = ctx.clone();
        let r = refresh_hist.clone();
        clear.connect_clicked(move |_| {
            let d = adw::AlertDialog::new(Some(&tr!("Hapus semua riwayat perintah?")), Some(&tr!("Riwayat hanya tersimpan di komputer ini dan dipakai untuk saran autocomplete.")));
            d.add_responses(&[("cancel", &tr!("Batal")), ("clear", &tr!("Hapus"))]);
            d.set_response_appearance("clear", adw::ResponseAppearance::Destructive);
            let r = r.clone();
            d.connect_response(None, move |_, resp| {
                if resp == "clear" {
                    crate::autocomplete::clear_history();
                    r();
                }
            });
            d.present(Some(&c.window));
        });
    }
    body.append(&term);

    // ---- Keamanan ----
    let sec = card(&tr!("Keamanan"), "security-high-symbolic", "#F59E0B");
    let mtitles: Vec<String> = crate::autolock::MODES.iter().map(|m| m.title()).collect();
    let mrefs: Vec<&str> = mtitles.iter().map(String::as_str).collect();
    let lock_dd = gtk::DropDown::from_strings(&mrefs);
    lock_dd.set_selected(crate::autolock::MODES.iter().position(|m| *m == crate::autolock::current()).unwrap_or(0) as u32);
    {
        let c = ctx.clone();
        lock_dd.connect_selected_notify(move |d| {
            if let Some(m) = crate::autolock::MODES.get(d.selected() as usize).filter(|m| **m != crate::autolock::current()) {
                crate::autolock::set(&c, *m);
            }
        });
    }
    sec.append(&row(&tr!("Kunci otomatis"), Some(&tr!("Tanpa ini, app langsung terbuka tanpa master password")), &lock_dd).0);
    sec.append(&sep());
    let lock_now = gtk::Button::with_label(&tr!("Kunci vault sekarang"));
    {
        let c = ctx.clone();
        lock_now.connect_clicked(move |_| crate::onboarding::lock(&c));
    }
    sec.append(&row(&tr!("Kunci vault sekarang"), Some(&tr!("Kunci vault disimpan di keyring sistem (Secret Service)")), &lock_now).0);
    body.append(&sec);

    // ---- Pembaruan ----
    let upd = card(&tr!("Pembaruan"), "software-update-available-symbolic", "#3B82F6");
    let ver = gtk::Label::builder().label(format!("{} · core {}", crate::updater::current(), djie_core::core_version())).selectable(true).build();
    ver.add_css_class("djie-mono");
    upd.append(&row(&tr!("Versi"), None, &ver).0);
    let check = gtk::Button::with_label(&tr!("Periksa pembaruan"));
    let status = gtk::Label::builder().xalign(0.0).wrap(true).build();
    status.add_css_class("djie-hint");
    let see = gtk::Button::with_label(&tr!("Lihat"));
    see.add_css_class("suggested-action");
    see.set_visible(false);
    let history = gtk::Button::with_label(&tr!("Riwayat versi"));
    let btns = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    btns.append(&see);
    btns.append(&check);
    btns.append(&history);
    let (urow, _) = row(&tr!("Pembaruan"), None, &btns);
    upd.append(&urow);
    upd.append(&status);
    let render = {
        let (status, see) = (status.clone(), see.clone());
        move || match crate::updater::available() {
            Some(u) => {
                status.set_label(&tr!("Versi baru tersedia: {}", u.version));
                see.set_visible(true);
            }
            None => see.set_visible(false),
        }
    };
    render();
    crate::updater::on_change(render.clone());
    {
        let c = ctx.clone();
        see.connect_clicked(move |_| {
            if let Some(u) = crate::updater::available() {
                crate::updater::prompt(&c, &u);
            }
        });
        let c = ctx.clone();
        history.connect_clicked(move |_| c.show_page("about"));
        let (status, r) = (status.clone(), render.clone());
        check.connect_clicked(move |b| {
            b.set_sensitive(false);
            b.set_label(&tr!("Memeriksa…"));
            let (b, status, r) = (b.clone(), status.clone(), r.clone());
            glib::spawn_future_local(async move {
                match crate::updater::check().await {
                    Ok(Some(_)) => r(),
                    Ok(None) => status.set_label(&tr!("Kamu memakai versi terbaru")),
                    Err(e) => status.set_label(&tr!("Gagal memeriksa pembaruan: {}", e)),
                }
                b.set_sensitive(true);
                b.set_label(&tr!("Periksa pembaruan"));
            });
        });
    }
    body.append(&upd);

    // Segarkan jumlah riwayat & pilihan saat halaman dibuka.
    root.connect_map(move |_| {
        refresh_hist();
        lock_dd.set_selected(crate::autolock::MODES.iter().position(|m| *m == crate::autolock::current()).unwrap_or(0) as u32);
        ac.set_active(crate::autocomplete::enabled());
    });
    root
}
