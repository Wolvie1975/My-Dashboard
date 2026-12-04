use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};

use crate::charge;
use crate::state::AppState;

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route(
            "/",
            get(|s: State<Arc<AppState>>| asset(s, Path("index.html".to_string()))),
        )
        .route("/api/snapshot", get(snapshot))
        .route("/api/ws", get(ws))
        .route("/api/charge", post(charge_start).delete(charge_cancel))
        .route("/api/charge/plugged-in", post(charge_replug))
        .route("/api/plex/poster", get(plex_poster))
        .route("/healthz", get(|| async { "ok" }))
        .route("/{file}", get(asset))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            tailscale_allowlist,
        ))
        .with_state(state)
}

/// `tailscale serve` adds `Tailscale-User-Login` to requests from people on
/// your tailnet. When DASH_ALLOWED_USERS is set, only those logins get in.
/// Requests without the header come straight to 127.0.0.1 from this machine
/// (such as the Fedora desktop app) and are allowed.
async fn tailscale_allowlist(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    let allowed = &state.cfg.allowed_users;
    if !allowed.is_empty() {
        if let Some(login) = req
            .headers()
            .get("Tailscale-User-Login")
            .and_then(|v| v.to_str().ok())
        {
            if !allowed.iter().any(|a| a == &login.to_lowercase()) {
                tracing::warn!("refused tailnet user {login}");
                return (StatusCode::FORBIDDEN, "This dashboard is private.").into_response();
            }
        }
    }
    next.run(req).await
}

async fn snapshot(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(state.snapshot().await)
}

// The charging endpoints take JSON only, so a plain HTML form on another
// site can't post to them. The new state reaches every screen over the
// WebSocket; the response only says whether it worked.

fn charge_reply(result: Result<(), String>) -> Response {
    match result {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(msg) => (StatusCode::BAD_REQUEST, msg).into_response(),
    }
}

async fn charge_start(
    State(state): State<Arc<AppState>>,
    Json(req): Json<charge::StartRequest>,
) -> Response {
    charge_reply(charge::start(&state, req).await)
}

async fn charge_replug(
    State(state): State<Arc<AppState>>,
    Json(req): Json<charge::ReplugRequest>,
) -> Response {
    charge_reply(charge::replug(&state, req).await)
}

async fn charge_cancel(State(state): State<Arc<AppState>>) -> StatusCode {
    charge::cancel(&state).await;
    StatusCode::NO_CONTENT
}

#[derive(serde::Deserialize)]
struct PosterQuery {
    path: String,
}

/// A poster for the Now playing card. The browser never sees the Plex token:
/// this fetches the artwork from Plex and passes the image on.
async fn plex_poster(
    State(state): State<Arc<AppState>>,
    Query(q): Query<PosterQuery>,
) -> Response {
    let Some((url, token)) = state.cfg.plex() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !dash_core::sources::plex::is_poster_path(&q.path) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match dash_core::sources::plex::fetch_poster(&state.http, url, token, &q.path).await {
        Ok((mime, bytes)) => {
            let mut headers = HeaderMap::new();
            if let Ok(v) = mime.parse() {
                headers.insert(header::CONTENT_TYPE, v);
            }
            // The path changes when the artwork does, so it can be cached.
            headers.insert(
                header::CACHE_CONTROL,
                "private, max-age=86400".parse().unwrap(),
            );
            (headers, bytes).into_response()
        }
        Err(e) => {
            tracing::warn!("plex poster: {e:#}");
            StatusCode::BAD_GATEWAY.into_response()
        }
    }
}

async fn ws(State(state): State<Arc<AppState>>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(move |socket| push_updates(state, socket))
}

/// Send the snapshot now, then again after every change.
async fn push_updates(state: Arc<AppState>, mut socket: WebSocket) {
    let mut changes = state.subscribe();
    loop {
        let json = match serde_json::to_string(&state.snapshot().await) {
            Ok(j) => j,
            Err(_) => return,
        };
        if socket.send(Message::Text(json.into())).await.is_err() {
            return;
        }
        tokio::select! {
            changed = changes.recv() => {
                // Lagging behind is fine: the next send carries the latest state.
                if let Err(tokio::sync::broadcast::error::RecvError::Closed) = changed { return; }
            }
            msg = socket.recv() => match msg {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                _ => {}
            },
        }
    }
}

const INDEX_HTML: &str = include_str!("../../../web/index.html");
const APP_CSS: &str = include_str!("../../../web/app.css");
const APP_JS: &str = include_str!("../../../web/app.js");
const MANIFEST: &str = include_str!("../../../web/manifest.webmanifest");
const SW_JS: &str = include_str!("../../../web/sw.js");
const ICON_SVG: &str = include_str!("../../../web/icon.svg");

async fn asset(State(state): State<Arc<AppState>>, Path(file): Path<String>) -> Response {
    let (body, mime) = match file.as_str() {
        "index.html" => (INDEX_HTML, "text/html; charset=utf-8"),
        "app.css" => (APP_CSS, "text/css; charset=utf-8"),
        "app.js" => (APP_JS, "text/javascript; charset=utf-8"),
        "manifest.webmanifest" => (MANIFEST, "application/manifest+json"),
        "sw.js" => (SW_JS, "text/javascript; charset=utf-8"),
        "icon.svg" => (ICON_SVG, "image/svg+xml"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, mime.parse().unwrap());
    headers.insert(header::CACHE_CONTROL, "no-cache".parse().unwrap());
    // While working on the UI, read the file from disk so a browser refresh shows edits.
    if let Some(dir) = &state.cfg.web_dir {
        if let Ok(text) = tokio::fs::read_to_string(std::path::Path::new(dir).join(&file)).await {
            return (headers, text).into_response();
        }
    }
    (headers, body).into_response()
}
