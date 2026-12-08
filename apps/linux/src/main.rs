//! Djie Shell untuk Linux — GTK4 + libadwaita + VTE, memakai djie-core langsung.

#[macro_use]
mod i18n;
mod about;
mod account;
mod admin;
mod autocomplete;
mod autolock;
mod dashboard;
mod database;
mod docker;
mod donate;
mod import;
mod remote_edit;
mod rt;
mod secrets;
mod settings;
mod run_many;
mod sftp;
mod server_info;
mod widgets;
mod config;
mod ctx;
mod editor;
mod forwarding;
mod google;
mod history;
mod hosts;
mod keychain;
mod localserver;
mod onboarding;
mod page;
mod snippets;
mod sync;
mod team;
mod terminal;
mod theme;
mod updater;
mod window;

use adw::prelude::*;
use djie_core::{HostProxy, ProxyKind};

fn main() -> gtk::glib::ExitCode {
    let args: Vec<String> = std::env::args().collect();

    // Mode ProxyCommand: `ssh -o ProxyCommand="<app> --djie-proxy <socks5|http> <proxy-host> <proxy-port> %h %p"`.
    // Proses ini hanya menyalurkan stdin/stdout ke server lewat proxy, tanpa membuka UI.
    if args.len() >= 7 && args[1] == "--djie-proxy" {
        let proxy = HostProxy {
            kind: if args[2] == "http" { ProxyKind::Http } else { ProxyKind::Socks5 },
            host: args[3].clone(),
            port: args[4].parse().unwrap_or(1080),
            username: std::env::var("DJIE_PROXY_USER").ok(),
            password: std::env::var("DJIE_PROXY_PASS").ok(),
        };
        return match djie_core::proxy_stdio(proxy, args[5].clone(), args[6].parse().unwrap_or(22)) {
            Ok(()) => gtk::glib::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Djie Shell: {e}");
                gtk::glib::ExitCode::FAILURE
            }
        };
    }
    if args.get(1).map(String::as_str) == Some("--version") {
        println!("Djie Shell {} (core {})", env!("CARGO_PKG_VERSION"), djie_core::core_version());
        return gtk::glib::ExitCode::SUCCESS;
    }

    // AppImage: hook linuxdeploy-plugin-gtk memaksa GTK_THEME=Adwaita, yang menimpa gaya libadwaita.
    if std::env::var_os("APPIMAGE").is_some() {
        // SAFETY: masih satu thread, sebelum GTK dimulai.
        unsafe { std::env::remove_var("GTK_THEME") };
    }

    // Redirect login Google (skema URL) dibuka browser → diteruskan ke instance yang jalan (sinyal open)
    let app = adw::Application::builder().application_id(config::APP_ID).flags(gtk::gio::ApplicationFlags::HANDLES_OPEN).build();
    app.connect_open(|app, files, _| {
        if app.active_window().is_none() {
            window::build(app);
        }
        for f in files {
            google::handle_redirect(&f.uri());
        }
        if let Some(w) = app.active_window() {
            w.present();
        }
    });
    app.connect_startup(|_| {
        gtk::Window::set_default_icon_name(config::APP_ID);
        theme::load_css();
        theme::install_symbol_font();
    });
    // Tunnel ssh -N ikut berhenti saat app ditutup
    app.connect_shutdown(|_| {
        forwarding::stop_all();
        localserver::stop_all();
    });
    app.connect_activate(|app| {
        if let Some(w) = app.active_window() {
            w.present();
        } else {
            window::build(app);
        }
    });
    // Argumen lain (opsi GTK, dsb.) tidak diteruskan; URL redirect login Google diteruskan
    let pass: Vec<String> = args.iter().take(1).chain(args.iter().skip(1).filter(|a| a.starts_with(&google::scheme()))).cloned().collect();
    app.run_with_args(&pass)
}
