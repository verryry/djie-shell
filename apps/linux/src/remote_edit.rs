//! Editor teks untuk file di server (lewat SFTP): Ctrl+S simpan, Ctrl+F cari, cek bentrok bila file
//! di server berubah sejak dibuka, dan tanya dulu sebelum menutup perubahan yang belum disimpan.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use djie_core::{Host, SftpClient};
use gtk::{gdk, glib};

use crate::ctx::{self, Ctx};
use crate::{rt, widgets};

const MAX_BYTES: u64 = 5 * 1024 * 1024;

pub fn open(ctx: &Ctx, host: &Host, client: Arc<SftpClient>, path: String, name: String, on_saved: impl Fn() + 'static) {
    let c = ctx.clone();
    let host = host.clone();
    glib::spawn_future_local(async move {
        let (cl, p) = (client.clone(), path.clone());
        let res = rt::run(async move {
            let st = cl.stat(p.clone()).await?;
            let data = cl.read_file(p, MAX_BYTES).await?;
            Ok::<_, djie_core::CoreError>((st.modified, data))
        })
        .await;
        let (mtime, data) = match res {
            Ok(v) => v,
            Err(djie_core::CoreError::Io { msg }) if msg.contains("terlalu besar") => {
                return c.toast(&tr!("{} terlalu besar untuk editor (maks 5 MB) — pakai “Buka dengan”", name));
            }
            Err(e) => return c.error(crate::i18n::msg(&e.to_string())),
        };
        let Ok(text) = String::from_utf8(data) else {
            return c.toast(&tr!("{} bukan file teks UTF-8 — pakai “Buka dengan”", name));
        };
        build(&c, &host, client, path, name, text, mtime, Rc::new(on_saved));
    });
}

#[allow(clippy::too_many_arguments)]
fn build(ctx: &Ctx, host: &Host, client: Arc<SftpClient>, path: String, name: String, text: String, mtime: i64, on_saved: Rc<dyn Fn()>) {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    // ---- Bar atas ----
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bar.set_margin_top(8);
    bar.set_margin_bottom(8);
    bar.set_margin_start(12);
    bar.set_margin_end(12);
    let names = gtk::Box::new(gtk::Orientation::Vertical, 1);
    names.set_hexpand(true);
    let t = gtk::Label::builder().label(&name).xalign(0.0).build();
    t.add_css_class("heading");
    let sub = widgets::hint(&format!("{} · {}", path, tr!("di {}", ctx::host_title(host))));
    sub.set_ellipsize(gtk::pango::EllipsizeMode::Start);
    names.append(&t);
    names.append(&sub);
    bar.append(&names);
    let state = widgets::hint("");
    bar.append(&state);
    let save = gtk::Button::with_label(&tr!("Simpan"));
    save.add_css_class("suggested-action");
    save.set_sensitive(false);
    bar.append(&save);
    root.append(&bar);

    // ---- Cari ----
    let search = gtk::SearchBar::new();
    let find = gtk::SearchEntry::builder().placeholder_text(tr!("Cari")).width_chars(30).build();
    search.set_child(Some(&find));
    search.connect_entry(&find);
    root.append(&search);

    let view = gtk::TextView::builder().monospace(true).wrap_mode(gtk::WrapMode::None).top_margin(10).bottom_margin(10).left_margin(12).right_margin(12).build();
    view.add_css_class("djie-editor");
    let buf = view.buffer();
    buf.set_text(&text);
    buf.place_cursor(&buf.start_iter());
    let scroll = gtk::ScrolledWindow::builder().vexpand(true).child(&view).build();
    root.append(&scroll);
    let foot = widgets::hint("");
    foot.set_margin_start(12);
    foot.set_margin_bottom(4);
    foot.set_margin_top(4);
    root.append(&foot);
    let hint = widgets::hint(&tr!("Ctrl+S simpan · Ctrl+F cari · Ctrl+Shift+W tutup"));
    hint.set_margin_start(12);
    hint.set_margin_bottom(6);
    root.append(&hint);

    let dirty = Rc::new(Cell::new(false));
    let mtime = Rc::new(Cell::new(mtime));
    let page_ref: Rc<RefCell<Option<adw::TabPage>>> = Rc::new(RefCell::new(None));
    let update_foot = {
        let (buf, foot) = (buf.clone(), foot.clone());
        move || foot.set_label(&tr!("{} baris", buf.line_count()))
    };
    update_foot();
    {
        let (dirty, save, state, page_ref, name) = (dirty.clone(), save.clone(), state.clone(), page_ref.clone(), name.clone());
        let uf = update_foot.clone();
        buf.connect_changed(move |_| {
            if !dirty.replace(true) {
                save.set_sensitive(true);
                state.set_label(&tr!("Belum disimpan"));
                if let Some(p) = page_ref.borrow().as_ref() {
                    p.set_title(&format!("● {name}"));
                }
            }
            uf();
        });
    }

    let ed = Rc::new(Editor {
        ctx: ctx.clone(),
        client: client.clone(),
        path: path.clone(),
        name: name.clone(),
        buf: buf.clone(),
        dirty: dirty.clone(),
        mtime: mtime.clone(),
        save: save.clone(),
        state: state.clone(),
        page: page_ref.clone(),
        on_saved: on_saved.clone(),
    });
    {
        let ed = ed.clone();
        save.connect_clicked(move |_| ed.save(false, None));
    }

    // Shortcut
    let keys = gtk::EventControllerKey::new();
    {
        let (ds, search, find) = (ed.clone(), search.clone(), find.clone());
        keys.connect_key_pressed(move |_, key, _, mods| {
            if mods.contains(gdk::ModifierType::CONTROL_MASK) && !mods.contains(gdk::ModifierType::SHIFT_MASK) {
                match key.to_lower() {
                    gdk::Key::s => {
                        ds.save(false, None);
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::f => {
                        search.set_search_mode(true);
                        find.grab_focus();
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }
            glib::Propagation::Proceed
        });
    }
    root.add_controller(keys);
    // Cari: pilih kemunculan berikutnya
    {
        let (buf, view) = (buf.clone(), view.clone());
        let go = move |q: &str, from_start: bool| {
            if q.is_empty() {
                return;
            }
            let start = if from_start {
                buf.start_iter()
            } else {
                let (_, end) = buf.selection_bounds().unwrap_or((buf.iter_at_mark(&buf.get_insert()), buf.iter_at_mark(&buf.get_insert())));
                end
            };
            let found = start
                .forward_search(q, gtk::TextSearchFlags::CASE_INSENSITIVE, None)
                .or_else(|| buf.start_iter().forward_search(q, gtk::TextSearchFlags::CASE_INSENSITIVE, None));
            if let Some((a, b)) = found {
                buf.select_range(&a, &b);
                let mut a2 = a;
                view.scroll_to_iter(&mut a2, 0.1, false, 0.0, 0.0);
            }
        };
        let g = go.clone();
        find.connect_search_changed(move |e| g(&e.text(), true));
        find.connect_activate(move |e| go(&e.text(), false));
    }

    let page = ctx.add_tab(&root, &name, "accessories-text-editor-symbolic", || {});
    *page_ref.borrow_mut() = Some(page.clone());
    // Tanya sebelum menutup perubahan yang belum disimpan
    {
        let (c, dirty, name, ds) = (ctx.clone(), dirty.clone(), name.clone(), ed.clone());
        let p = page.clone();
        ctx.set_close_veto(&page, move || {
            if !dirty.get() {
                return true;
            }
            let d = adw::AlertDialog::new(Some(&tr!("Simpan perubahan di {}?", name)), Some(&tr!("Perubahan belum disimpan ke server.")));
            d.add_responses(&[("cancel", &tr!("Batal")), ("discard", &tr!("Buang perubahan")), ("save", &tr!("Simpan & tutup"))]);
            d.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
            d.set_response_appearance("save", adw::ResponseAppearance::Suggested);
            d.set_default_response(Some("save"));
            let (c2, p2, ds2) = (c.clone(), p.clone(), ds.clone());
            d.connect_response(None, move |_, r| match r {
                "discard" => c2.force_close(&p2),
                "save" => {
                    let (c3, p3) = (c2.clone(), p2.clone());
                    ds2.save(false, Some(Box::new(move || c3.force_close(&p3))));
                }
                _ => {}
            });
            d.present(Some(&c.window));
            false
        });
    }
    view.grab_focus();
}

struct Editor {
    ctx: Ctx,
    client: Arc<SftpClient>,
    path: String,
    name: String,
    buf: gtk::TextBuffer,
    dirty: Rc<Cell<bool>>,
    mtime: Rc<Cell<i64>>,
    save: gtk::Button,
    state: gtk::Label,
    page: Rc<RefCell<Option<adw::TabPage>>>,
    on_saved: Rc<dyn Fn()>,
}

impl Editor {
    /// Simpan ke server. Tanpa `force`, batal jika file di server berubah sejak dibuka (lalu tanya).
    /// `then` dipanggil setelah berhasil.
    fn save(self: &Rc<Self>, force: bool, then: Option<Box<dyn Fn()>>) {
        let data = self.buf.text(&self.buf.start_iter(), &self.buf.end_iter(), false).to_string().into_bytes();
        self.save.set_sensitive(false);
        let me = self.clone();
        glib::spawn_future_local(async move {
            let expected = me.mtime.get();
            let (c, p) = (me.client.clone(), me.path.clone());
            let res = rt::run(async move {
                if !force {
                    let st = c.stat(p.clone()).await?;
                    if st.modified != expected {
                        return Ok(None);
                    }
                }
                c.write_file(p.clone(), data).await?;
                Ok::<_, djie_core::CoreError>(Some(c.stat(p).await.map(|s| s.modified).unwrap_or(expected)))
            })
            .await;
            match res {
                Ok(Some(new_mtime)) => {
                    me.mtime.set(new_mtime);
                    me.dirty.set(false);
                    let now = glib::DateTime::now_local().ok().and_then(|d| d.format("%H:%M").ok()).map(|s| s.to_string()).unwrap_or_default();
                    me.state.set_label(&tr!("Tersimpan {}", now));
                    if let Some(p) = me.page.borrow().as_ref() {
                        p.set_title(&me.name);
                    }
                    me.ctx.toast(&tr!("✓ {} tersimpan ke server", me.name));
                    (me.on_saved)();
                    if let Some(f) = then {
                        f();
                    }
                }
                Ok(None) => {
                    me.save.set_sensitive(true);
                    let d = adw::AlertDialog::new(
                        Some(&tr!("File di server sudah berubah")),
                        Some(&tr!("Seseorang (atau proses lain) mengubah {} setelah kamu membukanya. Menyimpan akan menimpa perubahan itu.", me.name)),
                    );
                    d.add_responses(&[("cancel", &tr!("Batal")), ("overwrite", &tr!("Timpa dengan versi saya"))]);
                    d.set_response_appearance("overwrite", adw::ResponseAppearance::Destructive);
                    let ed = me.clone();
                    let then = RefCell::new(then);
                    d.connect_response(None, move |_, r| {
                        if r == "overwrite" {
                            ed.save(true, then.borrow_mut().take());
                        }
                    });
                    d.present(Some(&me.ctx.window));
                }
                Err(e) => {
                    me.save.set_sensitive(true);
                    me.ctx.error(crate::i18n::msg(&e.to_string()));
                }
            }
        });
    }
}
