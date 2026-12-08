//! Komponen kecil bersama: grafik garis live, bar pemakaian, dan format angka (byte, kecepatan, uptime).

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;

use crate::theme;

// ---- Format ----

/// Byte gaya biner (KB/MB/GB = 1024), mis. "3.2 GB".
pub fn bytes(b: u64) -> String {
    const U: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{b} B") } else if v >= 100.0 { format!("{v:.0} {}", U[i]) } else { format!("{v:.1} {}", U[i]) }
}

/// Kecepatan, mis. "1.4 MB/s".
pub fn rate(bps: f64) -> String {
    if bps < 1.0 { "0 B/s".into() } else { format!("{}/s", bytes(bps as u64)) }
}

pub fn uptime(s: u64) -> String {
    let (d, h, m) = (s / 86_400, (s % 86_400) / 3_600, (s % 3_600) / 60);
    if d > 0 {
        tr!("{} hari {} jam", d, h)
    } else if h > 0 {
        tr!("{} jam {} menit", h, m)
    } else {
        tr!("{} menit", m)
    }
}

/// Uptime singkat untuk kartu, mis. "12 hari".
pub fn uptime_short(s: u64) -> String {
    let (d, h, m) = (s / 86_400, (s % 86_400) / 3_600, (s % 3_600) / 60);
    if d > 0 {
        tr!("{} hari", d)
    } else if h > 0 {
        tr!("{} jam", h)
    } else {
        tr!("{} mnt", m)
    }
}

pub fn fraction(used: u64, total: u64) -> f64 {
    if total == 0 { 0.0 } else { (used as f64 / total as f64).clamp(0.0, 1.0) }
}

/// Warna level: hijau-teal normal, oranye ≥ 75%, merah ≥ 90%.
pub fn level_color(f: f64, normal: &str) -> &str {
    if f >= 0.9 {
        "#F0616D"
    } else if f >= 0.75 {
        "#F2A65A"
    } else {
        normal
    }
}

// ---- Grafik garis ----

/// Grafik garis dengan beberapa seri dan jendela waktu tetap (titik terbaru di kanan).
#[derive(Clone)]
pub struct Chart {
    pub area: gtk::DrawingArea,
    series: Rc<RefCell<Vec<Vec<f64>>>>,
}

impl Chart {
    /// `max = Some(100.0)` untuk persen; `None` = skala otomatis.
    pub fn new(colors: &[&str], window: usize, height: i32, max: Option<f64>, fill: bool) -> Self {
        let series = Rc::new(RefCell::new(vec![Vec::new(); colors.len()]));
        let area = gtk::DrawingArea::builder().content_height(height).hexpand(true).build();
        let cols: Vec<gtk::gdk::RGBA> = colors.iter().map(|c| theme::rgba(c)).collect();
        let s = series.clone();
        area.set_draw_func(move |w, cr, width, height| {
            let (wf, hf) = (width as f64, height as f64);
            let fg = w.color();
            // Garis bantu
            cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.08);
            cr.set_line_width(1.0);
            for i in 1..4 {
                let y = (hf * i as f64 / 4.0).round() + 0.5;
                cr.move_to(0.0, y);
                cr.line_to(wf, y);
            }
            let _ = cr.stroke();
            let data = s.borrow();
            let top = max.unwrap_or_else(|| data.iter().flatten().cloned().fold(1.0, f64::max) * 1.15);
            let step = wf / (window.max(2) - 1) as f64;
            for (k, pts) in data.iter().enumerate() {
                if pts.len() < 2 {
                    continue;
                }
                let c = &cols[k];
                let x0 = wf - (pts.len() - 1) as f64 * step;
                let y = |v: f64| hf - (v / top).clamp(0.0, 1.0) * (hf - 3.0) - 1.5;
                cr.move_to(x0, y(pts[0]));
                for (i, v) in pts.iter().enumerate().skip(1) {
                    cr.line_to(x0 + i as f64 * step, y(*v));
                }
                if fill {
                    let path = cr.copy_path().ok();
                    cr.line_to(wf, hf);
                    cr.line_to(x0, hf);
                    cr.close_path();
                    cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, 0.16);
                    let _ = cr.fill();
                    if let Some(p) = path {
                        cr.append_path(&p);
                    }
                }
                cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, 1.0);
                cr.set_line_width(1.8);
                cr.set_line_join(gtk::cairo::LineJoin::Round);
                let _ = cr.stroke();
            }
        });
        Chart { area, series }
    }

    /// Tambahkan satu titik per seri; titik lama di luar jendela dibuang.
    pub fn push(&self, values: &[f64], window: usize) {
        let mut s = self.series.borrow_mut();
        for (k, v) in values.iter().enumerate() {
            if let Some(pts) = s.get_mut(k) {
                pts.push(*v);
                if pts.len() > window {
                    let extra = pts.len() - window;
                    pts.drain(..extra);
                }
            }
        }
        drop(s);
        self.area.queue_draw();
    }

    pub fn clear(&self) {
        for pts in self.series.borrow_mut().iter_mut() {
            pts.clear();
        }
        self.area.queue_draw();
    }
}

// ---- Bar pemakaian ----

/// Bar tipis berwarna (0..1), warna mengikuti level.
#[derive(Clone)]
pub struct Meter {
    pub area: gtk::DrawingArea,
    value: Rc<RefCell<(f64, String)>>,
}

impl Meter {
    pub fn new(color: &str) -> Self {
        let value = Rc::new(RefCell::new((0.0, color.to_string())));
        let area = gtk::DrawingArea::builder().content_height(6).hexpand(true).build();
        let v = value.clone();
        area.set_draw_func(move |w, cr, width, height| {
            let (wf, hf) = (width as f64, height as f64);
            let r = hf / 2.0;
            let pill = |cr: &gtk::cairo::Context, len: f64| {
                cr.new_sub_path();
                cr.arc(len - r, r, r, -std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
                cr.arc(r, r, r, std::f64::consts::FRAC_PI_2, 1.5 * std::f64::consts::PI);
                cr.close_path();
            };
            let fg = w.color();
            cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.09);
            pill(cr, wf);
            let _ = cr.fill();
            let (f, color) = v.borrow().clone();
            if f > 0.0 {
                let c = theme::rgba(level_color(f, &color));
                cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, 1.0);
                pill(cr, (wf * f).max(hf));
                let _ = cr.fill();
            }
        });
        Meter { area, value }
    }

    pub fn set(&self, f: f64) {
        self.value.borrow_mut().0 = f.clamp(0.0, 1.0);
        self.area.queue_draw();
    }
}

/// Label kecil abu-abu.
pub fn hint(text: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(text).xalign(0.0).build();
    l.add_css_class("djie-hint");
    l
}

/// Kartu dengan judul + nilai di kanan (untuk grafik).
pub fn titled_card(title: &str, dot: &str) -> (gtk::Box, gtk::Label) {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    card.add_css_class("djie-card");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    head.append(&theme::dot(dot, 8));
    let t = gtk::Label::builder().label(title).xalign(0.0).hexpand(true).build();
    t.add_css_class("heading");
    let value = gtk::Label::builder().label("—").xalign(1.0).build();
    value.add_css_class("djie-card-addr");
    head.append(&t);
    head.append(&value);
    card.append(&head);
    (card, value)
}
