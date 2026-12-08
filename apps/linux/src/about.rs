//! Halaman Tentang: hero app (logo, versi, periksa pembaruan), keluarga produk Djie,
//! tautan & rincian teknis, lalu riwayat semua versi (CHANGELOG yang ikut di core), dalam bahasa app.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use djie_core::ChangelogRelease;
use gtk::{gdk, glib};

use crate::ctx::Ctx;
use crate::{page, theme};

const WEBSITE: &str = "https://masadjie.github.io/djie-shell/";
const GITHUB: &str = "https://github.com/masadjie/djie-shell";

/// Satu aplikasi di keluarga Djie.
struct Product {
    name: &'static str,
    /// Deskripsi (teks Indonesia, diterjemahkan lewat `tr!`).
    desc: &'static str,
    platforms: &'static [&'static str],
    url: &'static str,
    logo: &'static [u8],
    current: bool,
}

const PRODUCTS: [Product; 4] = [
    Product {
        name: "Djie Shell",
        desc: "SSH client untuk Mac, Windows & Linux",
        platforms: &["Mac", "Windows", "Linux"],
        url: WEBSITE,
        logo: include_bytes!("../../../assets/products/djie-shell.png"),
        current: true,
    },
    Product {
        name: "Djie Clean",
        desc: "Pembersih & perawatan Mac, gratis",
        platforms: &["macOS"],
        url: "https://masadjie.github.io/djie-clean/",
        logo: include_bytes!("../../../assets/products/djie-clean.png"),
        current: false,
    },
    Product {
        name: "Djie Cast",
        desc: "Mirror & kontrol HP Android/iOS dari komputer",
        platforms: &["Mac", "Windows"],
        url: "https://masadjie.github.io/djie-cast/",
        logo: include_bytes!("../../../assets/products/djie-cast.png"),
        current: false,
    },
    Product {
        name: "Djie CMS Pro",
        desc: "CMS modern untuk portal berita & website (self-hosted)",
        platforms: &["Web"],
        url: "https://github.com/masadjie/djie-cms-pro",
        logo: include_bytes!("../../../assets/products/djie-cms-pro.png"),
        current: false,
    },
];

/// Gambar PNG yang ikut di binary, dipotong membulat (`radius` px).
fn rounded_logo(bytes: &'static [u8], size: i32, class: &str) -> gtk::Widget {
    let img = match gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)) {
        Ok(t) => gtk::Image::from_paintable(Some(&t)),
        Err(_) => gtk::Image::from_icon_name("application-x-executable-symbolic"),
    };
    img.set_pixel_size(size);
    let frame = gtk::Box::builder().width_request(size).height_request(size).halign(gtk::Align::Center).valign(gtk::Align::Center).build();
    frame.set_overflow(gtk::Overflow::Hidden);
    frame.add_css_class(class);
    frame.append(&img);
    frame.upcast()
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let (root, body) = page::scaffold(&tr!("Tentang"), &tr!("Semua servermu, satu terminal."), &[]);
    body.append(&hero(ctx));
    body.append(&family(ctx));

    // Tautan lain
    let links = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).max_children_per_line(4).column_spacing(8).row_spacing(8).margin_top(6).build();
    for (title, icon, url) in [
        (tr!("Catatan rilis"), "starred-symbolic", "https://github.com/masadjie/djie-shell/releases"),
        (tr!("Laporkan bug"), "dialog-warning-symbolic", "https://github.com/masadjie/djie-shell/issues"),
        (tr!("Website"), "web-browser-symbolic", WEBSITE),
        (tr!("GitHub"), "applications-engineering-symbolic", GITHUB),
    ] {
        let b = gtk::Button::builder().build();
        b.set_child(Some(&adw::ButtonContent::builder().icon_name(icon).label(title).build()));
        b.add_css_class("pill");
        let c = ctx.clone();
        b.connect_clicked(move |_| c.open_url(url));
        links.append(&b);
    }
    body.append(&links);

    // Rincian teknis
    let info = gtk::ListBox::new();
    info.add_css_class("boxed-list");
    info.set_selection_mode(gtk::SelectionMode::None);
    for (k, v) in [
        (tr!("Dibuat oleh"), "Adjie Kurniawan".to_string()),
        (tr!("Antarmuka"), "GTK4 + libadwaita".to_string()),
        (tr!("Inti"), "djie-core · Rust".to_string()),
        (tr!("Enkripsi"), "Argon2id + XChaCha20-Poly1305".to_string()),
        (tr!("Terminal"), "VTE · OpenSSH".to_string()),
        (tr!("Lisensi"), "MIT".to_string()),
    ] {
        let row = adw::ActionRow::builder().title(k).build();
        let l = gtk::Label::new(Some(&v));
        l.add_css_class("djie-muted");
        l.set_selectable(true);
        row.add_suffix(&l);
        info.append(&row);
    }
    body.append(&info);

    body.append(&changelog_view());
    root
}

// ---- Hero ----

fn hero(ctx: &Ctx) -> gtk::Widget {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 14);
    card.add_css_class("djie-about-hero");
    card.set_overflow(gtk::Overflow::Hidden);

    let logo_wrap = gtk::Box::builder().halign(gtk::Align::Center).build();
    logo_wrap.add_css_class("djie-about-logo");
    logo_wrap.append(&theme::logo(104));
    card.append(&logo_wrap);

    let name = gtk::Label::new(Some("Djie Shell"));
    name.add_css_class("djie-about-name");
    card.append(&name);

    let pills = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).build();
    let ver = gtk::Label::new(Some(&format!("v{}", env!("CARGO_PKG_VERSION"))));
    ver.add_css_class("djie-about-pill");
    ver.add_css_class("strong");
    let core = gtk::Label::new(Some(&format!("core {}", djie_core::core_version())));
    core.add_css_class("djie-about-pill");
    let os = gtk::Label::new(Some("Linux · GTK4"));
    os.add_css_class("djie-about-pill");
    pills.append(&ver);
    pills.append(&core);
    pills.append(&os);
    card.append(&pills);

    let tag = gtk::Label::builder()
        .label(tr!("SSH client untuk Mac, Windows & Linux — gratis & open source"))
        .wrap(true)
        .justify(gtk::Justification::Center)
        .build();
    tag.add_css_class("djie-about-tagline");
    card.append(&tag);

    let actions = gtk::Box::builder().spacing(10).halign(gtk::Align::Center).margin_top(4).build();
    let check = gtk::Button::new();
    let check_content = adw::ButtonContent::builder().icon_name("software-update-available-symbolic").label(tr!("Periksa pembaruan")).build();
    check.set_child(Some(&check_content));
    check.add_css_class("pill");
    check.add_css_class("suggested-action");
    {
        let c = ctx.clone();
        check.connect_clicked(move |b| {
            b.set_sensitive(false);
            check_content.set_label(&tr!("Memeriksa…"));
            let (b, c, content) = (b.clone(), c.clone(), check_content.clone());
            glib::spawn_future_local(async move {
                match crate::updater::check().await {
                    Ok(Some(u)) => crate::updater::prompt(&c, &u),
                    Ok(None) => c.toast(&tr!("Kamu memakai versi terbaru")),
                    Err(e) => c.toast(&tr!("Gagal memeriksa pembaruan: {}", e)),
                }
                b.set_sensitive(true);
                content.set_label(&tr!("Periksa pembaruan"));
            });
        });
    }
    actions.append(&check);
    for (label, icon, url) in [(tr!("GitHub"), "applications-engineering-symbolic", GITHUB), (tr!("Website"), "web-browser-symbolic", WEBSITE)] {
        let b = gtk::Button::new();
        b.set_child(Some(&adw::ButtonContent::builder().icon_name(icon).label(label).build()));
        b.add_css_class("pill");
        b.add_css_class("djie-about-ghost");
        let c = ctx.clone();
        b.connect_clicked(move |_| c.open_url(url));
        actions.append(&b);
    }
    card.append(&actions);
    card.upcast()
}

// ---- Keluarga Djie ----

fn family(ctx: &Ctx) -> gtk::Widget {
    let wrap = gtk::Box::new(gtk::Orientation::Vertical, 10);
    wrap.set_margin_top(10);
    let head = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let kicker = gtk::Label::builder().label(tr!("PRODUK LAIN")).xalign(0.0).build();
    kicker.add_css_class("djie-kicker");
    let title = gtk::Label::builder().label(tr!("Keluarga Djie")).xalign(0.0).build();
    title.add_css_class("djie-section-title");
    let sub = gtk::Label::builder().label(tr!("Aplikasi lain dari pembuat Djie Shell — semuanya gratis.")).xalign(0.0).wrap(true).build();
    sub.add_css_class("djie-muted");
    head.append(&kicker);
    head.append(&title);
    head.append(&sub);
    wrap.append(&head);

    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(2)
        .column_spacing(12)
        .row_spacing(12)
        .build();
    for p in &PRODUCTS {
        flow.append(&product_card(ctx, p));
    }
    // Jendela lebar: paksa 2 kartu per baris (lebar isi halaman mengikuti lebar alami isinya)
    let bp = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MinWidth, 1000.0, adw::LengthUnit::Sp));
    bp.add_setter(&flow, "min-children-per-line", Some(&2u32.to_value()));
    ctx.window.add_breakpoint(bp);
    // Kartu tidak bisa difokus/diklik sebagai item FlowBox (tombol "Buka" yang dipakai)
    let mut child = flow.first_child();
    while let Some(c) = child {
        c.set_focusable(false);
        child = c.next_sibling();
    }
    wrap.append(&flow);
    wrap.upcast()
}

fn product_card(ctx: &Ctx, p: &Product) -> gtk::Widget {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 12);
    card.add_css_class("djie-card");
    card.add_css_class("djie-product");
    if p.current {
        card.add_css_class("current");
    }

    // Logo + nama + deskripsi
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    top.append(&rounded_logo(p.logo, 56, "djie-product-logo"));
    let text = gtk::Box::new(gtk::Orientation::Vertical, 4);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    let name_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let name = gtk::Label::builder().label(p.name).xalign(0.0).build();
    name.add_css_class("djie-product-name");
    name_row.append(&name);
    if p.current {
        let badge = gtk::Label::new(Some(&tr!("Sedang dipakai")));
        badge.add_css_class("djie-badge");
        badge.add_css_class("current");
        badge.set_valign(gtk::Align::Center);
        name_row.append(&badge);
    }
    text.append(&name_row);
    // Lebar minimum kartu kecil supaya 2 kartu muat per baris saat halaman cukup lebar
    let desc = gtk::Label::builder().label(tr!(p.desc)).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).width_chars(12).max_width_chars(40).build();
    desc.add_css_class("djie-muted");
    text.append(&desc);
    top.append(&text);
    card.append(&top);

    // Platform + tombol Buka
    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    for pl in p.platforms {
        let c = gtk::Label::new(Some(pl));
        c.add_css_class("djie-chip");
        c.add_css_class("djie-platform");
        c.set_valign(gtk::Align::Center);
        bottom.append(&c);
    }
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    bottom.append(&spacer);
    let open = gtk::Button::builder().valign(gtk::Align::Center).tooltip_text(p.url).build();
    open.set_child(Some(&adw::ButtonContent::builder().icon_name("adw-external-link-symbolic").label(tr!("Buka")).build()));
    open.add_css_class("pill");
    open.add_css_class("small");
    let (c, url) = (ctx.clone(), p.url);
    open.connect_clicked(move |_| c.open_url(url));
    bottom.append(&open);
    card.append(&bottom);
    card.upcast()
}

// ---- Riwayat versi ----

fn changelog_view() -> gtk::Widget {
    let releases = djie_core::changelog(crate::i18n::english());
    let current = env!("CARGO_PKG_VERSION");

    let wrap = gtk::Box::new(gtk::Orientation::Vertical, 12);
    wrap.set_margin_top(12);

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let title = gtk::Label::builder().label(tr!("Riwayat versi")).xalign(0.0).build();
    title.add_css_class("djie-section-title");
    let count = gtk::Label::new(Some(&tr!("{} rilis", releases.len())));
    count.add_css_class("djie-muted");
    count.set_valign(gtk::Align::Baseline);
    title.set_valign(gtk::Align::Baseline);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    let toggle_all = gtk::Button::new();
    toggle_all.add_css_class("flat");
    toggle_all.add_css_class("accent");
    header.append(&title);
    header.append(&count);
    header.append(&spacer);
    header.append(&toggle_all);
    wrap.append(&header);

    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    let mut rows: Vec<adw::ExpanderRow> = Vec::new();
    for (i, r) in releases.iter().enumerate() {
        let row = release_row(r, r.version == current);
        // Rilis terbaru terbuka
        row.set_expanded(i == 0);
        list.append(&row);
        rows.push(row);
    }
    wrap.append(&list);

    // "Buka semua" / "Tutup semua"
    let rows = Rc::new(rows);
    let busy = Rc::new(Cell::new(false));
    let sync = {
        let (rows, b) = (rows.clone(), toggle_all.clone());
        move || {
            let all = !rows.is_empty() && rows.iter().all(|r| r.is_expanded());
            b.set_label(&if all { tr!("Tutup semua") } else { tr!("Buka semua") });
        }
    };
    sync();
    for r in rows.iter() {
        let (s, busy) = (sync.clone(), busy.clone());
        r.connect_expanded_notify(move |_| {
            if !busy.get() {
                s();
            }
        });
    }
    {
        let (rows, s) = (rows.clone(), sync.clone());
        toggle_all.connect_clicked(move |_| {
            let open = !rows.iter().all(|r| r.is_expanded());
            busy.set(true);
            for r in rows.iter() {
                r.set_expanded(open);
            }
            busy.set(false);
            s();
        });
    }
    wrap.upcast()
}

fn release_row(r: &ChangelogRelease, is_current: bool) -> adw::ExpanderRow {
    let changes: usize = r.sections.iter().map(|s| s.items.len()).sum();
    let row = adw::ExpanderRow::builder()
        .title(format!("<b>v{}</b>", gtk::glib::markup_escape_text(&r.version)))
        .use_markup(true)
        .subtitle(gtk::glib::markup_escape_text(&format!("{}  ·  {}", local_date(&r.date), tr!("{} perubahan", changes))))
        .build();
    if is_current {
        let badge = gtk::Label::new(Some(&tr!("VERSI INI")));
        badge.add_css_class("djie-badge");
        badge.add_css_class("current");
        badge.set_valign(gtk::Align::Center);
        row.add_suffix(&badge);
        row.add_css_class("djie-current-release");
    }

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(12);
    content.set_margin_bottom(14);
    content.set_margin_start(16);
    content.set_margin_end(16);
    if let Some(s) = &r.summary {
        let l = md_label(s);
        l.add_css_class("djie-muted");
        content.append(&l);
    }
    for sec in &r.sections {
        let sb = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let badge = gtk::Label::new(Some(&sec.title.to_uppercase()));
        badge.add_css_class("djie-badge");
        badge.add_css_class(section_class(&sec.title));
        badge.set_halign(gtk::Align::Start);
        sb.append(&badge);
        for item in &sec.items {
            sb.append(&bullet(&item.text, false));
            for c in &item.children {
                sb.append(&bullet(c, true));
            }
        }
        content.append(&sb);
    }
    // Isi ditaruh di baris tanpa sorotan klik
    let holder = gtk::ListBoxRow::builder().activatable(false).selectable(false).child(&content).build();
    row.add_row(&holder);
    row
}

fn bullet(text: &str, child: bool) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    if child {
        b.set_margin_start(18);
    }
    let dot = gtk::Label::new(Some("•"));
    dot.set_valign(gtk::Align::Start);
    dot.add_css_class("djie-muted");
    let l = md_label(text);
    if child {
        l.add_css_class("djie-muted");
    }
    b.append(&dot);
    b.append(&l);
    b.upcast()
}

fn md_label(text: &str) -> gtk::Label {
    let l = gtk::Label::builder().wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).hexpand(true).selectable(true).build();
    l.set_markup(&md_to_pango(text));
    l
}

fn section_class(title: &str) -> &'static str {
    match title.to_lowercase().as_str() {
        "baru" | "new" => "new",
        "diperbaiki" | "fixed" => "fixed",
        _ => "changed",
    }
}

fn esc(s: &str) -> String {
    gtk::glib::markup_escape_text(s).to_string()
}

/// Markdown inline (**tebal**, `kode`, [tautan](url)) → Pango markup; sisa teks di-escape.
pub fn md_to_pango(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**") {
                out.push_str("<b>");
                out.push_str(&md_to_pango(&after[..end]));
                out.push_str("</b>");
                rest = &after[end + 2..];
                continue;
            }
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`') {
                out.push_str("<tt>");
                out.push_str(&esc(&after[..end]));
                out.push_str("</tt>");
                rest = &after[end + 1..];
                continue;
            }
        if let Some(after) = rest.strip_prefix('[')
            && let Some(close) = after.find("](")
                && let Some(end) = after[close + 2..].find(')') {
                    let label = &after[..close];
                    let url = &after[close + 2..close + 2 + end];
                    if !label.contains('[') && !url.contains(char::is_whitespace) {
                        out.push_str(&format!("<a href=\"{}\">{}</a>", esc(url), md_to_pango(label)));
                        rest = &after[close + 3 + end..];
                        continue;
                    }
                }
        // Salin sampai penanda berikutnya
        let first = rest.chars().next().map(char::len_utf8).unwrap_or(1);
        let next = rest[first..].find(['*', '`', '[']).map(|i| i + first).unwrap_or(rest.len());
        out.push_str(&esc(&rest[..next]));
        rest = &rest[next..];
    }
    out
}

/// "2026-12-01" → "1 Des 2026" / "1 Dec 2026"
fn local_date(iso: &str) -> String {
    const ID: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
    const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let p: Vec<&str> = iso.trim().split('-').collect();
    let (Some(y), Some(m), Some(d)) = (p.first(), p.get(1).and_then(|m| m.parse::<usize>().ok()), p.get(2).and_then(|d| d.parse::<u32>().ok())) else {
        return iso.to_string();
    };
    if !(1..=12).contains(&m) {
        return iso.to_string();
    }
    let months = if crate::i18n::english() { EN } else { ID };
    format!("{d} {} {y}", months[m - 1])
}

#[cfg(test)]
mod tests {
    use super::md_to_pango;

    #[test]
    fn inline_markdown() {
        assert_eq!(md_to_pango("**Baru** `a<b>` & [web](https://x.y/?a=1&b=2)"),
            "<b>Baru</b> <tt>a&lt;b&gt;</tt> &amp; <a href=\"https://x.y/?a=1&amp;b=2\">web</a>");
        assert_eq!(md_to_pango("2 * 3 [x] `"), "2 * 3 [x] `");
        assert_eq!(md_to_pango("🐧 **Linux (beta)** — ok"), "🐧 <b>Linux (beta)</b> — ok");
    }

    /// Semua teks CHANGELOG (ID & EN) harus jadi Pango markup yang valid.
    #[test]
    fn whole_changelog_is_valid_markup() {
        for english in [false, true] {
            let releases = djie_core::changelog(english);
            assert!(!releases.is_empty());
            for r in releases {
                let texts = r.summary.iter().cloned().chain(r.sections.iter().flat_map(|s| {
                    s.items.iter().flat_map(|i| std::iter::once(i.text.clone()).chain(i.children.iter().cloned()))
                }));
                for t in texts {
                    let m = md_to_pango(&t);
                    // <a> hanya dikenal GtkLabel, bukan parser Pango
                    let plain = m.replace("</a>", "</span>").replace("<a href=", "<span font_family=");
                    assert!(gtk::pango::parse_markup(&plain, '\0').is_ok(), "v{}: {m}", r.version);
                }
            }
        }
    }
}
