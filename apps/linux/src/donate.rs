//! Donasi lewat Saweria (buka halaman + salin link), sama dengan versi iOS.

use adw::prelude::*;

use crate::ctx::{self, Ctx};
use crate::theme;

pub const SAWERIA: &str = "https://saweria.co/adjiedotapk";

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 14);
    col.set_valign(gtk::Align::Center);

    let heart = theme::color_tile("#F0616D", "emblem-favorite-symbolic", 64);
    heart.set_halign(gtk::Align::Start);
    col.append(&heart);

    let kicker = gtk::Label::builder().label(tr!("DONASI")).xalign(0.0).build();
    kicker.add_css_class("djie-kicker");
    col.append(&kicker);

    let title = gtk::Label::builder().label(tr!("Traktir kopi\npembuatnya.")).xalign(0.0).build();
    title.add_css_class("djie-hero");
    col.append(&title);

    let by = gtk::Label::builder().xalign(0.0).wrap(true).build();
    by.set_markup(&format!(
        "{}<b>Adjie Kurniawan</b>{}",
        gtk::glib::markup_escape_text(&tr!("Djie Shell dibuat oleh ")),
        gtk::glib::markup_escape_text(&tr!(" dan dibagikan gratis. Donasi membantu fitur berikutnya lahir lebih cepat."))
    ));
    by.add_css_class("djie-muted");
    col.append(&by);

    let steps = gtk::Box::new(gtk::Orientation::Vertical, 10);
    steps.set_margin_top(6);
    for (i, s) in [
        tr!("Buka halaman Saweria"),
        tr!("Isi nominal seikhlasnya dan pesan (boleh pakai nama samaran)."),
        tr!("Bayar lewat QRIS, GoPay, OVO, DANA, atau LinkAja — selesai, tanpa perlu kirim bukti transfer."),
    ]
    .iter()
    .enumerate()
    {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let n = gtk::Label::new(Some(&(i + 1).to_string()));
        n.add_css_class("djie-step");
        n.set_valign(gtk::Align::Start);
        let t = gtk::Label::builder().label(s).xalign(0.0).wrap(true).hexpand(true).build();
        row.append(&n);
        row.append(&t);
        steps.append(&row);
    }
    col.append(&steps);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_margin_top(10);
    let open = gtk::Button::builder().build();
    open.set_child(Some(&adw::ButtonContent::builder().icon_name("emblem-favorite-symbolic").label(tr!("Dukung lewat Saweria")).build()));
    open.add_css_class("suggested-action");
    open.add_css_class("pill");
    let c = ctx.clone();
    open.connect_clicked(move |_| c.open_url(SAWERIA));
    let copy = gtk::Button::builder().build();
    copy.set_child(Some(&adw::ButtonContent::builder().icon_name("insert-link-symbolic").label(tr!("Salin link")).build()));
    copy.add_css_class("pill");
    let c = ctx.clone();
    copy.connect_clicked(move |_| {
        ctx::copy_text(SAWERIA);
        c.toast(&tr!("Tersalin!"));
    });
    buttons.append(&open);
    buttons.append(&copy);
    col.append(&buttons);

    let link = gtk::Label::new(Some("saweria.co/adjiedotapk"));
    link.add_css_class("djie-card-addr");
    link.set_xalign(0.0);
    col.append(&link);

    let clamp = adw::Clamp::builder().maximum_size(480).child(&col).build();
    clamp.set_margin_top(32);
    clamp.set_margin_bottom(32);
    clamp.set_margin_start(24);
    clamp.set_margin_end(24);
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&clamp).build().upcast()
}
