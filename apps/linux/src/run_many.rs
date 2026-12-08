//! Jalankan satu perintah non-interaktif di banyak server sekaligus (maks. 8 paralel),
//! hasil per server: sukses/gagal, exit code, output, durasi.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use djie_core::{Host, RemoteRun};
use gtk::glib;

use crate::ctx::{self, Ctx};
use crate::{rt, widgets};

const PARALLEL: usize = 8;
const TIMEOUTS: [(u32, &str); 5] = [(30, "30 detik"), (120, "2 menit"), (600, "10 menit"), (1800, "30 menit"), (0, "")];

#[derive(Clone)]
enum Outcome {
    Waiting,
    Running,
    Done(RemoteRun),
    Failed(String),
    Cancelled,
}

struct Item {
    host: Host,
    outcome: RefCell<Outcome>,
    row: adw::ExpanderRow,
    chip: gtk::Label,
    output: gtk::Label,
}

impl Item {
    fn render(&self) {
        for c in ["online", "offline", "warn"] {
            self.chip.remove_css_class(c);
        }
        let o = self.outcome.borrow().clone();
        let (text, class, sub, out) = match &o {
            Outcome::Waiting => (tr!("Menunggu"), "", String::new(), String::new()),
            Outcome::Running => (tr!("Berjalan…"), "", String::new(), String::new()),
            Outcome::Cancelled => (tr!("Dibatalkan"), "", String::new(), String::new()),
            Outcome::Failed(m) => (tr!("Gagal"), "offline", String::new(), m.clone()),
            Outcome::Done(r) => {
                let dur = if r.duration_ms < 1000 { tr!("{} ms", r.duration_ms) } else { format!("{:.1} s", r.duration_ms as f64 / 1000.0) };
                let mut out = if r.output.trim().is_empty() { tr!("(tidak ada output)") } else { r.output.clone() };
                if r.truncated {
                    out.push_str(&tr!("\n… (output dipotong di 256 KB)"));
                }
                if r.timed_out {
                    (tr!("Timeout"), "warn", dur, out)
                } else if r.exit_code == Some(0) {
                    (tr!("Sukses"), "online", dur, out)
                } else {
                    (tr!("Gagal · exit {}", r.exit_code.map(|c| c.to_string()).unwrap_or("?".into())), "offline", dur, out)
                }
            }
        };
        self.chip.set_label(&text);
        if !class.is_empty() {
            self.chip.add_css_class(class);
        }
        self.row.set_subtitle(&glib::markup_escape_text(&[ctx::host_address(&self.host, false), sub].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")));
        self.output.set_label(&out);
        // set_enable_expansion(true) ikut membuka baris; hanya yang gagal dibiarkan terbuka
        let was = self.row.enables_expansion();
        self.row.set_enable_expansion(!out.is_empty());
        if !was && !out.is_empty() {
            self.row.set_expanded(self.failed());
        }
    }

    fn failed(&self) -> bool {
        match &*self.outcome.borrow() {
            Outcome::Failed(_) | Outcome::Cancelled => true,
            Outcome::Done(r) => r.exit_code != Some(0) || r.timed_out,
            _ => false,
        }
    }
}

struct Run {
    ctx: Ctx,
    items: RefCell<Vec<Rc<Item>>>,
    results: gtk::ListBox,
    summary: gtk::Label,
    run_btn: gtk::Button,
    cancel_btn: gtk::Button,
    retry_btn: gtk::Button,
    aborts: RefCell<Vec<tokio::task::AbortHandle>>,
    running: std::cell::Cell<usize>,
}

/// `preset` = perintah awal (mis. dari Snippet).
pub fn open(ctx: &Ctx, preset: Option<String>) {
    let hosts = ctx.hosts();
    if hosts.is_empty() {
        return ctx.toast(&tr!("Belum ada host"));
    }
    let dialog = adw::Dialog::builder().title(tr!("Jalankan perintah")).content_width(820).content_height(700).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_start(18);
    body.set_margin_end(18);
    body.set_margin_bottom(18);
    let intro = widgets::hint(&tr!("Satu perintah di banyak server sekaligus — hasilnya per server"));
    body.append(&intro);

    // ---- Perintah ----
    let cmd_head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let k = gtk::Label::builder().label(tr!("PERINTAH")).xalign(0.0).hexpand(true).build();
    k.add_css_class("djie-kicker");
    cmd_head.append(&k);
    let snippets = ctx.snippets();
    let snip_btn = gtk::MenuButton::builder().label(tr!("Snippet")).sensitive(!snippets.is_empty()).build();
    snip_btn.add_css_class("flat");
    cmd_head.append(&snip_btn);
    body.append(&cmd_head);
    let cmd = gtk::TextView::builder().monospace(true).wrap_mode(gtk::WrapMode::WordChar).top_margin(8).bottom_margin(8).left_margin(10).right_margin(10).build();
    cmd.buffer().set_text(preset.as_deref().unwrap_or(""));
    let frame = gtk::Frame::new(None);
    frame.set_child(Some(&gtk::ScrolledWindow::builder().child(&cmd).min_content_height(70).max_content_height(140).propagate_natural_height(true).build()));
    body.append(&frame);
    let placeholder = widgets::hint(&tr!("mis. df -h /   ·   uptime   ·   apt list --upgradable 2>/dev/null | wc -l"));
    placeholder.add_css_class("djie-mono");
    body.append(&placeholder);
    {
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let pop = gtk::Popover::builder().child(&gtk::ScrolledWindow::builder().child(&list).max_content_height(320).propagate_natural_height(true).min_content_width(280).build()).build();
        for s in snippets {
            let b = gtk::Button::with_label(&s.label);
            b.add_css_class("flat");
            b.set_tooltip_text(Some(&s.command));
            let (cmd, pop2) = (cmd.clone(), pop.clone());
            b.connect_clicked(move |_| {
                cmd.buffer().set_text(&s.command);
                pop2.popdown();
            });
            list.append(&b);
        }
        snip_btn.set_popover(Some(&pop));
    }
    let opts = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    opts.append(&widgets::hint(&tr!("Batas waktu")));
    let labels: Vec<String> = TIMEOUTS.iter().filter(|(s, _)| *s > 0).map(|(_, l)| tr!(*l)).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let timeout = gtk::DropDown::from_strings(&refs);
    timeout.set_selected(1);
    opts.append(&timeout);
    body.append(&opts);
    let warn = widgets::hint(&tr!("Berjalan tanpa terminal interaktif. Perintah yang menunggu input (mis. sudo dengan password) akan berhenti di batas waktu — pakai user root atau sudo -n."));
    warn.set_wrap(true);
    body.append(&warn);

    // ---- Server ----
    let picked: Rc<RefCell<HashSet<String>>> = Rc::new(RefCell::new(hosts.iter().map(|h| h.id.clone()).collect()));
    let srv_head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let sk = gtk::Label::builder().xalign(0.0).hexpand(true).build();
    sk.add_css_class("djie-kicker");
    srv_head.append(&sk);
    let all_btn = gtk::Button::with_label(&tr!("Semua"));
    all_btn.add_css_class("flat");
    let none_btn = gtk::Button::with_label(&tr!("Kosongkan"));
    none_btn.add_css_class("flat");
    srv_head.append(&all_btn);
    srv_head.append(&none_btn);
    body.append(&srv_head);
    let flow = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).max_children_per_line(4).min_children_per_line(2).column_spacing(6).row_spacing(6).homogeneous(true).build();
    let mut checks = Vec::new();
    for h in &hosts {
        let c = gtk::CheckButton::builder().label(ctx::host_title(h)).active(true).build();
        let (p, id) = (picked.clone(), h.id.clone());
        let sk2 = sk.clone();
        c.connect_toggled(move |c| {
            if c.is_active() { p.borrow_mut().insert(id.clone()) } else { p.borrow_mut().remove(&id) };
            sk2.set_label(&tr!("SERVER · {} DIPILIH", p.borrow().len()));
        });
        flow.append(&c);
        checks.push(c);
    }
    sk.set_label(&tr!("SERVER · {} DIPILIH", hosts.len()));
    body.append(&flow);
    {
        let cs = checks.clone();
        all_btn.connect_clicked(move |_| cs.iter().for_each(|c| c.set_active(true)));
        let cs = checks.clone();
        none_btn.connect_clicked(move |_| cs.iter().for_each(|c| c.set_active(false)));
    }

    // ---- Hasil ----
    let res_head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let rk = gtk::Label::builder().label(tr!("HASIL")).xalign(0.0).build();
    rk.add_css_class("djie-kicker");
    let summary = widgets::hint("");
    summary.set_hexpand(true);
    let retry_btn = gtk::Button::with_label(&tr!("Ulangi yang gagal"));
    retry_btn.add_css_class("flat");
    retry_btn.set_visible(false);
    let copy_btn = gtk::Button::with_label(&tr!("Salin semua"));
    copy_btn.add_css_class("flat");
    res_head.append(&rk);
    res_head.append(&summary);
    res_head.append(&retry_btn);
    res_head.append(&copy_btn);
    body.append(&res_head);
    let results = gtk::ListBox::new();
    results.add_css_class("boxed-list");
    results.set_selection_mode(gtk::SelectionMode::None);
    body.append(&results);

    // ---- Header ----
    let header = adw::HeaderBar::new();
    let run_btn = gtk::Button::new();
    run_btn.add_css_class("suggested-action");
    let cancel_btn = gtk::Button::with_label(&tr!("Batalkan"));
    cancel_btn.set_visible(false);
    header.pack_end(&run_btn);
    header.pack_end(&cancel_btn);
    let upd_run = {
        let (run_btn, picked) = (run_btn.clone(), picked.clone());
        move || run_btn.set_label(&tr!("Jalankan di {} server", picked.borrow().len()))
    };
    upd_run();
    for c in &checks {
        let u = upd_run.clone();
        c.connect_toggled(move |_| u());
    }

    let me = Rc::new(Run {
        ctx: ctx.clone(),
        items: RefCell::new(Vec::new()),
        results,
        summary,
        run_btn: run_btn.clone(),
        cancel_btn: cancel_btn.clone(),
        retry_btn: retry_btn.clone(),
        aborts: RefCell::new(Vec::new()),
        running: std::cell::Cell::new(0),
    });
    let get_cmd = {
        let cmd = cmd.clone();
        move || {
            let b = cmd.buffer();
            b.text(&b.start_iter(), &b.end_iter(), false).trim().to_string()
        }
    };
    let get_timeout = {
        let t = timeout.clone();
        move || TIMEOUTS.get(t.selected() as usize).map(|x| x.0).unwrap_or(120)
    };
    {
        let (me, hosts, picked, gc, gt) = (me.clone(), hosts.clone(), picked.clone(), get_cmd.clone(), get_timeout.clone());
        run_btn.connect_clicked(move |_| {
            let command = gc();
            if command.is_empty() {
                return;
            }
            let chosen: Vec<Host> = hosts.iter().filter(|h| picked.borrow().contains(&h.id)).cloned().collect();
            me.start(chosen, command, gt());
        });
    }
    {
        let me = me.clone();
        cancel_btn.connect_clicked(move |_| me.cancel());
    }
    {
        let (me, gc, gt) = (me.clone(), get_cmd.clone(), get_timeout.clone());
        retry_btn.connect_clicked(move |_| {
            let failed: Vec<Host> = me.items.borrow().iter().filter(|i| i.failed()).map(|i| i.host.clone()).collect();
            me.start(failed, gc(), gt());
        });
    }
    {
        let (me, gc) = (me.clone(), get_cmd.clone());
        copy_btn.connect_clicked(move |_| {
            let cmd = gc();
            let text: Vec<String> = me
                .items
                .borrow()
                .iter()
                .map(|i| tr!("=== {} — {} ===\n{}", ctx::host_title(&i.host), cmd, i.output.label()))
                .collect();
            ctx::copy_text(&text.join("\n\n"));
            me.ctx.toast(&tr!("Output semua server disalin"));
        });
    }
    {
        let me = me.clone();
        dialog.connect_closed(move |_| me.cancel());
    }

    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&body).build()));
    dialog.set_child(Some(&view));
    dialog.present(Some(&ctx.window));
}

impl Run {
    fn start(self: &Rc<Self>, hosts: Vec<Host>, command: String, timeout: u32) {
        if hosts.is_empty() || self.running.get() > 0 {
            return;
        }
        self.results.remove_all();
        self.items.borrow_mut().clear();
        self.aborts.borrow_mut().clear();
        self.retry_btn.set_visible(false);
        let sem = Arc::new(tokio::sync::Semaphore::new(PARALLEL));
        for h in hosts {
            let row = adw::ExpanderRow::builder().title(glib::markup_escape_text(&ctx::host_title(&h))).build();
            let chip = gtk::Label::new(None);
            chip.add_css_class("djie-chip");
            chip.set_valign(gtk::Align::Center);
            row.add_suffix(&chip);
            let output = gtk::Label::builder().xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).selectable(true).build();
            output.add_css_class("djie-mono");
            output.set_margin_top(8);
            output.set_margin_bottom(8);
            output.set_margin_start(12);
            output.set_margin_end(12);
            row.add_row(&gtk::ListBoxRow::builder().activatable(false).child(&output).build());
            self.results.append(&row);
            let item = Rc::new(Item { host: h.clone(), outcome: RefCell::new(Outcome::Waiting), row, chip, output });
            item.render();
            self.items.borrow_mut().push(item.clone());

            let (_, target) = self.ctx.targets(&h);
            let (sem, command, it) = (sem.clone(), command.clone(), item.clone());
            let handle = rt::runtime().spawn(async move {
                let _permit = sem.acquire_owned().await.ok();
                djie_core::run_remote(target, command, timeout).await
            });
            self.aborts.borrow_mut().push(handle.abort_handle());
            self.running.set(self.running.get() + 1);
            let me = self.clone();
            *it.outcome.borrow_mut() = Outcome::Running;
            it.render();
            glib::spawn_future_local(async move {
                let o = match handle.await {
                    Ok(Ok(r)) => Outcome::Done(r),
                    Ok(Err(e)) => Outcome::Failed(crate::i18n::msg(&e.to_string())),
                    Err(_) => Outcome::Cancelled,
                };
                *it.outcome.borrow_mut() = o;
                it.render();
                me.running.set(me.running.get() - 1);
                me.update();
            });
        }
        self.update();
    }

    fn cancel(&self) {
        for a in self.aborts.borrow_mut().drain(..) {
            a.abort();
        }
    }

    fn update(&self) {
        let items = self.items.borrow();
        let ok = items.iter().filter(|i| matches!(&*i.outcome.borrow(), Outcome::Done(r) if r.exit_code == Some(0) && !r.timed_out)).count();
        let bad = items.iter().filter(|i| i.failed()).count();
        let running = self.running.get();
        self.summary.set_label(&format!("{ok} {} · {bad} {} · {running} {}", tr!("sukses"), tr!("gagal"), tr!("berjalan")));
        self.run_btn.set_sensitive(running == 0);
        self.cancel_btn.set_visible(running > 0);
        self.retry_btn.set_visible(running == 0 && bad > 0);
        if running > 0 {
            self.run_btn.set_label(&tr!("Menjalankan…"));
        } else {
            self.run_btn.set_label(&tr!("Jalankan di {} server", items.len()));
        }
    }
}
