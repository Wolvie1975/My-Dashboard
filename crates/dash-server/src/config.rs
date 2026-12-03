//! Settings come from environment variables. For convenience, a
//! `dashboard.env` file (KEY=VALUE lines) in the working directory is read
//! first; real environment variables win over it. On the Fedora host the
//! systemd unit points `EnvironmentFile=` at the same file.

use std::net::SocketAddr;

use chrono_tz::Tz;

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: SocketAddr,
    pub tz: Tz,
    /// Tailscale logins allowed through `tailscale serve`. Empty = anyone on the tailnet.
    pub allowed_users: Vec<String>,
    pub cal_work_ics: Option<String>,
    pub cal_google_ics: Option<String>,
    pub plex_url: Option<String>,
    pub plex_token: Option<String>,
    pub tautulli_url: Option<String>,
    pub tautulli_api_key: Option<String>,
    /// US ZIP code for the weather. `None` = sample weather.
    pub weather_zip: Option<String>,
    /// Google OAuth client for the charging reminders. `None` = no reminders.
    pub google: Option<crate::google::GoogleConfig>,
    /// Serve the web UI from this folder instead of the copy built into the binary (for UI work).
    pub web_dir: Option<String>,
}

fn var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Load `dashboard.env` (if present) into the process environment without
/// overriding variables that are already set.
pub fn load_env_file(path: &str) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            let v = v.trim().trim_matches('"');
            if std::env::var_os(k).is_none() {
                // Safe here: called once at startup, before any threads start.
                unsafe { std::env::set_var(k, v) };
            }
        }
    }
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let bind = var("DASH_BIND")
            .unwrap_or_else(|| "127.0.0.1:8080".into())
            .parse()?;
        let tz_name = var("DASH_TZ")
            .or_else(|| iana_time_zone::get_timezone().ok())
            .unwrap_or_else(|| "UTC".into());
        let tz = tz_name.parse::<Tz>().unwrap_or_else(|_| {
            tracing::warn!("unknown time zone {tz_name:?}, using UTC");
            chrono_tz::UTC
        });
        Ok(Config {
            bind,
            tz,
            allowed_users: var("DASH_ALLOWED_USERS")
                .map(|s| {
                    s.split(',')
                        .map(|u| u.trim().to_lowercase())
                        .filter(|u| !u.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            cal_work_ics: var("CAL_WORK_ICS"),
            cal_google_ics: var("CAL_GOOGLE_ICS"),
            plex_url: var("PLEX_URL"),
            plex_token: var("PLEX_TOKEN"),
            tautulli_url: var("TAUTULLI_URL"),
            tautulli_api_key: var("TAUTULLI_API_KEY"),
            weather_zip: var("WEATHER_ZIP"),
            google: match (var("GOOGLE_CLIENT_ID"), var("GOOGLE_CLIENT_SECRET")) {
                (Some(client_id), Some(client_secret)) => Some(crate::google::GoogleConfig {
                    client_id,
                    client_secret,
                    calendar_id: var("GOOGLE_CALENDAR_ID").unwrap_or_else(|| "primary".into()),
                }),
                _ => None,
            },
            web_dir: var("DASH_WEB_DIR"),
        })
    }

    pub fn plex(&self) -> Option<(&str, &str)> {
        Some((self.plex_url.as_deref()?, self.plex_token.as_deref()?))
    }

    pub fn tautulli(&self) -> Option<(&str, &str)> {
        Some((
            self.tautulli_url.as_deref()?,
            self.tautulli_api_key.as_deref()?,
        ))
    }
}
