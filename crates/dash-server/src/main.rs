//! The dashboard host. Run it on the Fedora machine (or on Windows while
//! developing) and open http://127.0.0.1:8080. Expose it to your tailnet with
//! `tailscale serve --bg --set-path /dashboard http://127.0.0.1:8090` (see docs/fedora-setup.md).

//!
//! `dashboard google-login` signs in to Google once for the charging
//! reminders (see docs/BUILD.md, section 5).

mod charge;
mod config;
mod google;
mod pollers;
mod state;
mod web;

use std::sync::Arc;

use anyhow::Context;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load_env_file("dashboard.env");
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_env("DASH_LOG").unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cfg = config::Config::from_env()?;

    match std::env::args().nth(1).as_deref() {
        None => {}
        Some("--version" | "version") => {
            println!("dashboard {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("google-login") => {
            let google = cfg
                .google
                .as_ref()
                .context("set GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET in dashboard.env first")?;
            return google::login(&reqwest::Client::new(), google).await;
        }
        Some(other) => {
            anyhow::bail!("unknown command {other:?}; the commands are google-login and --version")
        }
    }

    tracing::info!("dashboard v{}", env!("CARGO_PKG_VERSION"));
    tracing::info!(
        "calendars: work={}, google={} · plex={} · weather={} · tz={}",
        on(cfg.cal_work_ics.is_some()),
        on(cfg.cal_google_ics.is_some()),
        on(cfg.plex().is_some()),
        on(cfg.weather_zip.is_some()),
        cfg.tz.name()
    );
    let bind = cfg.bind;
    let state = Arc::new(state::AppState::new(cfg)?);
    tracing::info!(
        "charging reminders: {}",
        if state.calendar.is_some() {
            "Google Calendar"
        } else {
            "off"
        }
    );
    pollers::spawn_all(state.clone());

    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!("dashboard on http://{bind}");
    axum::serve(listener, web::router(state))
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

fn on(b: bool) -> &'static str {
    if b {
        "live"
    } else {
        "sample"
    }
}

async fn shutdown() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down");
}
