//! The desktop window for the dashboard.
//!
//! It is a thin shell: the main window shows the web UI served by the
//! dashboard host, so the desktop app, a browser and a phone all show the
//! same thing. What the shell adds is the docked webmail panel: clicking a
//! mail account opens its webmail in a second window beside the dashboard
//! instead of navigating away.
//!
//! The host address comes from, in order: the DASHBOARD_URL environment
//! variable, `settings.json` in the app's config folder
//! (`{"host": "https://616home.tailbf31bc.ts.net/dashboard/"}`), the DASHBOARD_HOST
//! set when the app was built, or http://127.0.0.1:8080.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Deserialize;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl, WebviewWindowBuilder,
};

/// Sites that open in the webmail panel instead of the main window.
const WEBMAIL_HOSTS: &[(&str, &str)] = &[
    ("outlook.office.com", "Outlook"),
    ("outlook.office365.com", "Outlook"),
    ("outlook.live.com", "Outlook"),
    ("mail.google.com", "Gmail"),
    ("mail.proton.me", "Proton Mail"),
    ("account.proton.me", "Proton Mail"),
];

#[derive(Deserialize, Default)]
struct Settings {
    host: Option<String>,
}

fn host_url(app: &AppHandle) -> Url {
    let from_env = std::env::var("DASHBOARD_URL").ok();
    let from_file = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|dir| std::fs::read_to_string(dir.join("settings.json")).ok())
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .and_then(|s| s.host);
    // Built in with `DASHBOARD_HOST=https://... cargo tauri build`, so an
    // installed app finds the Fedora host without a settings file.
    let built_in = option_env!("DASHBOARD_HOST")
        .filter(|h| !h.is_empty())
        .map(String::from);
    let raw = from_env
        .or(from_file)
        .or(built_in)
        .unwrap_or_else(|| "http://127.0.0.1:8080/".into());
    let mut url: Url = raw
        .parse()
        .unwrap_or_else(|_| "http://127.0.0.1:8080/".parse().unwrap());
    // The host may serve the dashboard under a path (…/dashboard/). The page's
    // links are relative, so the path has to end in "/".
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    // Tells the web UI it is inside the desktop app, so mail links navigate
    // (and get caught below) instead of opening a browser tab, and which
    // version of the app this is.
    url.query_pairs_mut()
        .append_pair("shell", "desktop")
        .append_pair("app_version", env!("CARGO_PKG_VERSION"));
    url
}

fn webmail_title(url: &Url) -> Option<&'static str> {
    let host = url.host_str()?;
    WEBMAIL_HOSTS
        .iter()
        .find(|(h, _)| *h == host)
        .map(|(_, title)| *title)
}

/// Open (or bring forward) the webmail panel, docked to the right of the dashboard.
fn open_webmail(app: &AppHandle, url: Url, title: &'static str) {
    let label = format!("mail-{}", title.to_lowercase().replace(' ', "-"));
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.navigate(url);
        let _ = existing.show();
        let _ = existing.set_focus();
        return;
    }

    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(title)
        .inner_size(960.0, 900.0)
        .min_inner_size(480.0, 400.0);

    // Dock beside the main window when there is room for it.
    if let Some(main) = app.get_webview_window("main") {
        if let (Ok(pos), Ok(size), Ok(scale)) = (
            main.outer_position(),
            main.outer_size(),
            main.scale_factor(),
        ) {
            let pos: LogicalPosition<f64> = pos.to_logical(scale);
            let size: LogicalSize<f64> = size.to_logical(scale);
            builder = builder
                .position(pos.x + size.width, pos.y)
                .inner_size(960.0, size.height.max(600.0));
        }
    }

    // The webmail windows get no app permissions (see capabilities/default.json):
    // they are ordinary websites. Sign-ins are kept by the webview between runs.
    if let Err(err) = builder.build() {
        eprintln!("could not open {title}: {err}");
    }
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            let host = host_url(&handle);
            let nav_handle = handle.clone();
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(host))
                .title(concat!("Dashboard v", env!("CARGO_PKG_VERSION")))
                .inner_size(1440.0, 960.0)
                .min_inner_size(400.0, 600.0)
                .on_navigation(move |url| {
                    if let Some(title) = webmail_title(url) {
                        let app = nav_handle.clone();
                        let url = url.clone();
                        // Open the panel outside the navigation callback.
                        tauri::async_runtime::spawn(async move { open_webmail(&app, url, title) });
                        return false;
                    }
                    true
                })
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the dashboard");
}
