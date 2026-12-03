//! The data the dashboard shows. The server keeps one `Snapshot` in memory,
//! updates each section from its source, and pushes the whole thing to every
//! connected screen.

use chrono::{DateTime, Utc};
use serde::Serialize;

/// Where a section's data came from.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    /// Real data from a configured source.
    Live,
    /// Built-in sample data, because the source isn't configured yet.
    #[default]
    Sample,
}

/// Freshness and health of one section.
#[derive(Serialize, Clone, Debug, Default)]
pub struct Meta {
    pub source: SourceKind,
    /// When the last good reading arrived.
    pub updated_at: Option<DateTime<Utc>>,
    /// The last error, if the most recent refresh failed. The previous good
    /// data stays on screen.
    pub error: Option<String>,
}

impl Meta {
    pub fn sample() -> Self {
        Meta {
            source: SourceKind::Sample,
            updated_at: Some(Utc::now()),
            error: None,
        }
    }
    pub fn live_ok() -> Self {
        Meta {
            source: SourceKind::Live,
            updated_at: Some(Utc::now()),
            error: None,
        }
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Snapshot {
    pub generated_at: DateTime<Utc>,
    /// IANA time zone the host runs in, used by clients to label times.
    pub tz: String,
    pub host: String,
    pub mail: Mail,
    pub agenda: Agenda,
    pub leaf: Leaf,
    pub plex: Plex,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Mail {
    pub accounts: Vec<MailAccount>,
    pub meta: Meta,
}

#[derive(Serialize, Clone, Debug)]
pub struct MailAccount {
    pub id: String,
    pub name: String,
    pub detail: String,
    /// `None` when this account has no unread count (Proton on a free plan).
    pub unread: Option<u32>,
    pub color: String,
    /// Webmail address, opened in a docked panel on desktop.
    pub web_url: String,
    /// Native app link, used on phones. Falls back to `web_url`.
    pub app_url: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Agenda {
    /// Events from now-ish through the next 7 days, sorted by start.
    pub events: Vec<Event>,
    pub calendars: Vec<CalendarInfo>,
    pub meta: Meta,
}

#[derive(Serialize, Clone, Debug)]
pub struct CalendarInfo {
    pub id: String,
    pub name: String,
    pub color: String,
    pub meta: Meta,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Event {
    pub calendar: String,
    pub title: String,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub all_day: bool,
    pub location: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Leaf {
    pub percent: Option<u8>,
    pub range_mi: Option<u16>,
    pub plugged_in: bool,
    pub charging: bool,
    pub full_at: Option<DateTime<Utc>>,
    /// When the car itself reported this reading (can be older than `meta.updated_at`).
    pub reading_at: Option<DateTime<Utc>>,
    pub meta: Meta,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Plex {
    pub server: PlexServer,
    pub streams: Vec<Stream>,
    pub history: Vec<HistoryItem>,
    pub activity_meta: Meta,
    pub server_meta: Meta,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PlexServer {
    pub online: bool,
    pub name: Option<String>,
    pub version: Option<String>,
    pub libraries: Vec<Library>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Library {
    pub title: String,
    pub kind: String,
    pub count: Option<u64>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Stream {
    pub title: String,
    pub subtitle: String,
    pub user: String,
    pub player: String,
    pub progress_pct: u8,
    /// "Direct play", "Direct stream" or "Transcode".
    pub decision: String,
    pub bandwidth_kbps: Option<u32>,
    pub elapsed_s: Option<u64>,
    pub duration_s: Option<u64>,
    pub state: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct HistoryItem {
    pub title: String,
    pub user: String,
    pub player: String,
    pub watched_at: DateTime<Utc>,
}
