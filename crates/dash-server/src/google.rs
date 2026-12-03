//! Google Calendar reminders for the charging card. Google Tasks can't hold a
//! time of day through its API, so the "turn off the charger" reminder is a
//! calendar event with a pop-up at its start, which the Google Calendar app
//! on the phone turns into a notification.
//!
//! Sign-in happens once, with `dashboard google-login`: it prints a Google
//! link, catches the redirect on a local port, and saves the refresh token to
//! `google-token.json` next to `dashboard.env`. Nothing here reads mail or
//! other calendars: the only permission asked for is creating and changing
//! events.

use std::collections::HashMap;

use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Mutex;

pub const TOKEN_FILE: &str = "google-token.json";
const SCOPE: &str = "https://www.googleapis.com/auth/calendar.events";
const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const EVENTS_BASE: &str = "https://www.googleapis.com/calendar/v3/calendars";
const EVENT_TITLE: &str = "Turn off car charger";

#[derive(Clone, Debug)]
pub struct GoogleConfig {
    pub client_id: String,
    pub client_secret: String,
    pub calendar_id: String,
}

#[derive(Serialize, Deserialize)]
struct SavedToken {
    refresh_token: String,
}

pub struct Calendar {
    http: reqwest::Client,
    cfg: GoogleConfig,
    /// IANA zone name, so the event shows at the right local time.
    tz: String,
    refresh_token: String,
    access: Mutex<Option<(String, DateTime<Utc>)>>,
}

impl Calendar {
    /// `None` when Google isn't set up in `dashboard.env` or nobody has signed in yet.
    pub fn load(http: reqwest::Client, cfg: Option<&GoogleConfig>, tz: &str) -> Option<Self> {
        let cfg = cfg?.clone();
        let saved = match std::fs::read_to_string(TOKEN_FILE) {
            Ok(text) => {
                match serde_json::from_str::<SavedToken>(&text) {
                    Ok(t) => t,
                    Err(e) => {
                        tracing::warn!("google: can't read {TOKEN_FILE} ({e}); run `dashboard google-login` again");
                        return None;
                    }
                }
            }
            Err(_) => {
                tracing::warn!(
                    "google: client set up but not signed in; run `dashboard google-login`"
                );
                return None;
            }
        };
        Some(Calendar {
            http,
            cfg,
            tz: tz.to_string(),
            refresh_token: saved.refresh_token,
            access: Mutex::new(None),
        })
    }

    async fn access_token(&self) -> Result<String> {
        let mut cached = self.access.lock().await;
        if let Some((token, expires)) = cached.as_ref() {
            if *expires > Utc::now() + Duration::seconds(60) {
                return Ok(token.clone());
            }
        }
        let res = self
            .http
            .post(TOKEN_URL)
            .form(&[
                ("client_id", self.cfg.client_id.as_str()),
                ("client_secret", self.cfg.client_secret.as_str()),
                ("refresh_token", self.refresh_token.as_str()),
                ("grant_type", "refresh_token"),
            ])
            .send()
            .await
            .context("couldn't reach Google")?;
        let status = res.status();
        let body: Value = res.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            if body["error"] == "invalid_grant" {
                bail!("Google sign-in expired or was revoked; run `dashboard google-login` again");
            }
            bail!("Google sign-in failed ({status}): {}", oauth_error(&body));
        }
        let token = body["access_token"]
            .as_str()
            .context("Google sent no access token")?
            .to_string();
        let expires_in = body["expires_in"].as_i64().unwrap_or(3600);
        *cached = Some((token.clone(), Utc::now() + Duration::seconds(expires_in)));
        Ok(token)
    }

    fn events_url(&self, event_id: Option<&str>) -> Url {
        let mut url = Url::parse(EVENTS_BASE).expect("valid base URL");
        {
            let mut path = url.path_segments_mut().expect("base URL has a path");
            path.push(&self.cfg.calendar_id).push("events");
            if let Some(id) = event_id {
                path.push(id);
            }
        }
        url
    }

    fn event_body(&self, stop_at: DateTime<Utc>, detail: &str) -> Value {
        json!({
            "summary": EVENT_TITLE,
            "description": detail,
            "start": { "dateTime": stop_at.to_rfc3339(), "timeZone": self.tz },
            "end": { "dateTime": (stop_at + Duration::minutes(10)).to_rfc3339(), "timeZone": self.tz },
            "reminders": { "useDefault": false, "overrides": [{ "method": "popup", "minutes": 0 }] },
        })
    }

    /// Create the reminder event and return its id.
    pub async fn create(&self, stop_at: DateTime<Utc>, detail: &str) -> Result<String> {
        let res = self
            .http
            .post(self.events_url(None))
            .bearer_auth(self.access_token().await?)
            .json(&self.event_body(stop_at, detail))
            .send()
            .await
            .context("couldn't reach Google Calendar")?;
        let body = calendar_result(res).await?;
        body["id"]
            .as_str()
            .map(str::to_string)
            .context("Google Calendar sent no event id")
    }

    /// Move the reminder. `Ok(false)` when the event no longer exists (deleted in Calendar).
    pub async fn update(
        &self,
        event_id: &str,
        stop_at: DateTime<Utc>,
        detail: &str,
    ) -> Result<bool> {
        let res = self
            .http
            .patch(self.events_url(Some(event_id)))
            .bearer_auth(self.access_token().await?)
            .json(&self.event_body(stop_at, detail))
            .send()
            .await
            .context("couldn't reach Google Calendar")?;
        if matches!(res.status(), StatusCode::NOT_FOUND | StatusCode::GONE) {
            return Ok(false);
        }
        calendar_result(res).await?;
        Ok(true)
    }

    /// Delete the reminder. Already gone counts as done.
    pub async fn delete(&self, event_id: &str) -> Result<()> {
        let res = self
            .http
            .delete(self.events_url(Some(event_id)))
            .bearer_auth(self.access_token().await?)
            .send()
            .await
            .context("couldn't reach Google Calendar")?;
        if res.status().is_success()
            || matches!(res.status(), StatusCode::NOT_FOUND | StatusCode::GONE)
        {
            return Ok(());
        }
        calendar_result(res).await.map(|_| ())
    }
}

async fn calendar_result(res: reqwest::Response) -> Result<Value> {
    let status = res.status();
    let body: Value = res.json().await.unwrap_or(Value::Null);
    if status.is_success() {
        Ok(body)
    } else {
        let msg = body["error"]["message"].as_str().unwrap_or("no details");
        bail!("Google Calendar error ({status}): {msg}")
    }
}

fn oauth_error(body: &Value) -> &str {
    body["error_description"]
        .as_str()
        .or_else(|| body["error"].as_str())
        .unwrap_or("no details")
}

/// `dashboard google-login`: sign in once and save the refresh token.
pub async fn login(http: &reqwest::Client, cfg: &GoogleConfig) -> Result<()> {
    // Google sends the browser back to this port with the sign-in code.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let redirect_uri = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let verifier = random_token(32)?;
    let state = random_token(16)?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));

    let mut url = Url::parse(AUTH_URL)?;
    url.query_pairs_mut()
        .append_pair("client_id", &cfg.client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("state", &state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    println!("\nOpen this link in a browser on this computer and sign in to Google:\n\n{url}\n");
    println!("Waiting for the sign-in to finish...");

    let code = loop {
        let (mut sock, _) = listener.accept().await?;
        let mut buf = vec![0u8; 8192];
        let n = sock.read(&mut buf).await?;
        let request = String::from_utf8_lossy(&buf[..n]);
        let path = request
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .unwrap_or("/");
        let params: HashMap<String, String> = Url::parse(&format!("http://localhost{path}"))?
            .query_pairs()
            .into_owned()
            .collect();
        // The browser may also ask for /favicon.ico; ignore anything without a result.
        if !params.contains_key("code") && !params.contains_key("error") {
            reply(&mut sock, "404 Not Found", "Not found").await;
            continue;
        }
        if let Some(err) = params.get("error") {
            reply(
                &mut sock,
                "200 OK",
                "Sign-in was cancelled. You can close this tab.",
            )
            .await;
            bail!("Google sign-in didn't finish: {err}");
        }
        if params.get("state") != Some(&state) {
            reply(
                &mut sock,
                "400 Bad Request",
                "This sign-in link is stale. Run the command again.",
            )
            .await;
            bail!("sign-in response didn't match this request; run `dashboard google-login` again");
        }
        reply(
            &mut sock,
            "200 OK",
            "Signed in. You can close this tab and go back to the terminal.",
        )
        .await;
        break params["code"].clone();
    };

    let res = http
        .post(TOKEN_URL)
        .form(&[
            ("code", code.as_str()),
            ("client_id", cfg.client_id.as_str()),
            ("client_secret", cfg.client_secret.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
            ("code_verifier", verifier.as_str()),
        ])
        .send()
        .await
        .context("couldn't reach Google")?;
    let status = res.status();
    let body: Value = res.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        bail!("Google sign-in failed ({status}): {}", oauth_error(&body));
    }
    let refresh_token = body["refresh_token"]
        .as_str()
        .context("Google sent no refresh token")?
        .to_string();
    save_token(&SavedToken { refresh_token })?;
    println!("\nSigned in. Saved {TOKEN_FILE}; keep it private and out of git.");
    println!("Restart the dashboard to turn on charging reminders.");
    Ok(())
}

async fn reply(sock: &mut tokio::net::TcpStream, status: &str, text: &str) {
    let html = format!(
        "<!doctype html><meta charset=utf-8><title>Dashboard</title>\
         <body style=\"font:16px system-ui;padding:40px;background:#0B0F14;color:#E6EAF0\">{text}</body>"
    );
    let res = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = sock.write_all(res.as_bytes()).await;
    let _ = sock.shutdown().await;
}

fn random_token(bytes: usize) -> Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| anyhow!("no secure random numbers: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

fn save_token(token: &SavedToken) -> Result<()> {
    std::fs::write(TOKEN_FILE, serde_json::to_string_pretty(token)?)
        .with_context(|| format!("couldn't write {TOKEN_FILE}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(TOKEN_FILE, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}
