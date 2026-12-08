//! Kerangka halaman sidebar: judul, deskripsi, tombol di kanan, lalu isi yang bisa di-scroll.

use gtk::prelude::*;

pub fn scaffold(title: &str, subtitle: &str, actions: &[gtk::Widget]) -> (gtk::Widget, gtk::Box) {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    header.set_margin_top(20);
    header.set_margin_start(24);
    header.set_margin_end(24);
    header.set_margin_bottom(12);
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 2);
    titles.set_hexpand(true);
    let t = gtk::Label::builder().label(title).xalign(0.0).build();
    t.add_css_class("djie-title");
    let s = gtk::Label::builder().label(subtitle).xalign(0.0).wrap(true).build();
    s.add_css_class("djie-muted");
    titles.append(&t);
    titles.append(&s);
    header.append(&titles);
    for a in actions {
        a.set_valign(gtk::Align::Center);
        header.append(a);
    }
    root.append(&header);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_start(24);
    body.set_margin_end(24);
    body.set_margin_bottom(24);
    let clamp = adw::Clamp::builder().maximum_size(900).tightening_threshold(600).child(&body).build();
    let scroll = gtk::ScrolledWindow::builder().vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).child(&clamp).build();
    root.append(&scroll);
    (root.upcast(), body)
}

pub fn clear(b: &gtk::Box) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}

/// Halaman "pilih server" (SFTP, Kelola Server): daftar host, klik untuk membuka.
pub fn host_picker(ctx: &crate::ctx::Ctx, title: &str, subtitle: &str, icon: &'static str, open: fn(&crate::ctx::Ctx, &djie_core::Host)) -> gtk::Widget {
    use adw::prelude::*;
    let (root, body) = scaffold(title, subtitle, &[]);
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    body.append(&crate::widgets::hint(&tr!("Pilih server")));
    body.append(&list);
    let empty = adw::StatusPage::builder().icon_name(icon).title(tr!("Belum ada host")).vexpand(true).build();
    body.append(&empty);
    let c = ctx.clone();
    ctx.on_change(move || {
        list.remove_all();
        let hosts = c.hosts();
        empty.set_visible(hosts.is_empty());
        list.set_visible(!hosts.is_empty());
        for h in hosts {
            let row = adw::ActionRow::builder()
                .title(gtk::glib::markup_escape_text(&crate::ctx::host_title(&h)))
                .subtitle(gtk::glib::markup_escape_text(&crate::ctx::host_address(&h, c.hide_addresses.get())))
                .activatable(true)
                .build();
            row.add_prefix(&crate::theme::color_tile(&h.color, icon, 32));
            row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            let c2 = c.clone();
            row.connect_activated(move |_| open(&c2, &h));
            list.append(&row);
        }
    });
    root
}
