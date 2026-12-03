use chrono::Utc;
use dash_core::charge::Charge;
use dash_core::{sample, Snapshot};
use tokio::sync::{broadcast, Mutex, Notify, RwLock};

use crate::config::Config;
use crate::google::Calendar;

/// Everything the server shares between its pollers and request handlers.
pub struct AppState {
    pub cfg: Config,
    pub http: reqwest::Client,
    snapshot: RwLock<Snapshot>,
    changed: broadcast::Sender<()>,
    /// Woken by the Tautulli webhook so playback changes show up at once.
    pub plex_kick: Notify,
    /// Google Calendar, when set up and signed in: charging reminders.
    pub calendar: Option<Calendar>,
    /// Serializes changes to the charging session and its reminder.
    pub charge_lock: Mutex<()>,
}

impl AppState {
    pub fn new(cfg: Config) -> anyhow::Result<Self> {
        let now = Utc::now();
        let host = std::env::var("HOSTNAME")
            .or_else(|_| std::env::var("COMPUTERNAME"))
            .unwrap_or_else(|_| "dashboard host".into());
        let http = reqwest::Client::builder()
            .user_agent("personal-dashboard/0.1")
            .timeout(std::time::Duration::from_secs(20))
            .build()?;
        let calendar = Calendar::load(http.clone(), cfg.google.as_ref(), cfg.tz.name());
        let snapshot = Snapshot {
            generated_at: now,
            tz: cfg.tz.name().to_string(),
            host,
            mail: dash_core::mail::links(),
            agenda: dash_core::Agenda {
                events: Vec::new(),
                calendars: sample::calendar_infos(),
                meta: Default::default(),
            },
            charge: Charge::new(calendar.is_some(), crate::charge::load_session()),
            plex: Default::default(),
            weather: Default::default(),
        };
        let (changed, _) = broadcast::channel(16);
        Ok(AppState {
            http,
            cfg,
            snapshot: RwLock::new(snapshot),
            changed,
            plex_kick: Notify::new(),
            calendar,
            charge_lock: Mutex::new(()),
        })
    }

    pub async fn snapshot(&self) -> Snapshot {
        self.snapshot.read().await.clone()
    }

    /// Change part of the snapshot and tell every connected screen.
    pub async fn update(&self, f: impl FnOnce(&mut Snapshot)) {
        {
            let mut s = self.snapshot.write().await;
            f(&mut s);
            s.generated_at = Utc::now();
        }
        let _ = self.changed.send(());
    }

    pub fn subscribe(&self) -> broadcast::Receiver<()> {
        self.changed.subscribe()
    }
}
