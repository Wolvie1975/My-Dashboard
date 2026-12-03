//! The dashboard host. Run it on the Fedora machine (or on Windows while
//! developing) and open http://127.0.0.1:8080. Expose it to your tailnet with
//! `tailscale serve --bg 8080`.

mod config;
mod pollers;
mod state;
mod web;

use std::sync::Arc;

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
    tracing::info!(
        "calendars: work={}, google={} · plex={} · tautulli={} · tz={}",
        on(cfg.cal_work_ics.is_some()),
        on(cfg.cal_google_ics.is_some()),
        on(cfg.plex().is_some()),
        on(cfg.tautulli().is_some()),
        cfg.tz.name()
    );
    let bind = cfg.bind;
    let state = Arc::new(state::AppState::new(cfg)?);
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
