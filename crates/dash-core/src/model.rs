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
    /// The dashboard server's version, e.g. "1.0.0".
    pub version: String,
    /// IANA time zone the host runs in, used by clients to label times.
    pub tz: String,
    pub host: String,
    pub mail: Mail,
    pub agenda: Agenda,
    pub charge: crate::charge::Charge,
    pub plex: Plex,
    pub weather: Weather,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Weather {
    pub place: Option<Place>,
    pub current: Option<CurrentWeather>,
    /// The next 8 hours, starting with the current one.
    pub hourly: Vec<HourWeather>,
    /// Today and the next 4 days.
    pub daily: Vec<DayWeather>,
    /// Active NWS alerts, most severe first.
    pub alerts: Vec<WeatherAlert>,
    pub meta: Meta,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Place {
    /// "Overland Park, KS"
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CurrentWeather {
    pub temp_f: f64,
    pub feels_like_f: f64,
    /// WMO weather code.
    pub code: u8,
    pub summary: String,
    /// Which icon to draw: clear-day, partly-night, rain, snow, ...
    pub icon: String,
    pub is_day: bool,
    pub wind_mph: Option<f64>,
    pub humidity_pct: Option<u8>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct HourWeather {
    pub at: DateTime<Utc>,
    pub temp_f: f64,
    pub code: u8,
    pub summary: String,
    pub icon: String,
    pub is_day: bool,
    /// Chance of rain or snow, 0–100.
    pub precip_pct: Option<u8>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DayWeather {
    pub date: chrono::NaiveDate,
    pub high_f: f64,
    pub low_f: f64,
    pub code: u8,
    pub summary: String,
    pub icon: String,
    pub precip_pct: Option<u8>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct WeatherAlert {
    /// "Winter Storm Warning"
    pub event: String,
    pub headline: String,
    /// Extreme, Severe, Moderate, Minor or Unknown.
    pub severity: String,
    pub ends: Option<DateTime<Utc>>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Mail {
    pub accounts: Vec<MailAccount>,
}

#[derive(Serialize, Clone, Debug)]
pub struct MailAccount {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub color: String,
    /// Webmail address, opened in a docked panel on desktop.
    pub web_url: String,
    /// Opens the Android app, or `web_url` if it isn't installed.
    pub android_url: Option<String>,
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
    /// Plex's path to the poster: the show's for an episode, the album's for
    /// a track. The browser loads it through `/api/plex/poster`.
    pub poster: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct HistoryItem {
    pub title: String,
    pub user: String,
    pub player: String,
    pub watched_at: DateTime<Utc>,
}
