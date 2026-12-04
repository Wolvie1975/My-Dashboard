//! Sample data shown for any source that isn't configured yet, so the whole
//! dashboard works on a fresh install. Every section built here is marked
//! `SourceKind::Sample`, and the UI labels it.

use chrono::{DateTime, Duration, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;

use crate::model::*;

fn at(tz: Tz, day: DateTime<Tz>, days: i64, h: u32, m: u32) -> DateTime<Utc> {
    let date = (day + Duration::days(days)).date_naive();
    tz.from_local_datetime(&date.and_time(NaiveTime::from_hms_opt(h, m, 0).unwrap()))
        .earliest()
        .unwrap()
        .with_timezone(&Utc)
}

fn ev(cal: &str, title: &str, start: DateTime<Utc>, mins: i64, location: Option<&str>) -> Event {
    Event {
        calendar: cal.into(),
        title: title.into(),
        start,
        end: start + Duration::minutes(mins),
        all_day: false,
        location: location.map(String::from),
    }
}

pub fn calendar_infos() -> Vec<CalendarInfo> {
    vec![
        CalendarInfo {
            id: "work".into(),
            name: "Work".into(),
            color: "#4C8DFF".into(),
            meta: Meta::sample(),
        },
        CalendarInfo {
            id: "google".into(),
            name: "Google".into(),
            color: "#F0A548".into(),
            meta: Meta::sample(),
        },
    ]
}

/// Sample events for one calendar, placed around today in the host's zone.
pub fn calendar_events(calendar_id: &str, tz: Tz, now: DateTime<Utc>) -> Vec<Event> {
    let today = now.with_timezone(&tz);
    match calendar_id {
        "work" => vec![
            ev(
                "work",
                "Team standup",
                at(tz, today, 0, 9, 0),
                15,
                Some("Teams"),
            ),
            ev(
                "work",
                "Sprint review",
                at(tz, today, 0, 11, 30),
                60,
                Some("Room 4B"),
            ),
            ev(
                "work",
                "1:1 with manager",
                at(tz, today, 1, 10, 0),
                30,
                Some("Teams"),
            ),
            ev(
                "work",
                "Team standup",
                at(tz, today, 1, 9, 0),
                15,
                Some("Teams"),
            ),
        ],
        "google" => vec![
            ev("google", "Dentist", at(tz, today, 0, 15, 30), 60, None),
            ev(
                "google",
                "Plan dashboard v1",
                at(tz, today, 0, 19, 30),
                60,
                None,
            ),
            ev(
                "google",
                "Leaf tire rotation",
                at(tz, today, 1, 8, 0),
                60,
                None,
            ),
        ],
        _ => Vec::new(),
    }
}

pub fn plex_server() -> PlexServer {
    PlexServer {
        online: true,
        name: Some("fedora-host".into()),
        version: Some("sample".into()),
        libraries: vec![
            Library {
                title: "Movies".into(),
                kind: "movie".into(),
                count: Some(842),
            },
            Library {
                title: "TV Shows".into(),
                kind: "show".into(),
                count: Some(126),
            },
        ],
    }
}

pub fn plex_streams() -> Vec<Stream> {
    vec![
        Stream {
            title: "Nosferatu".into(),
            subtitle: "1922".into(),
            user: "Jason".into(),
            player: "Living Room TV".into(),
            progress_pct: 62,
            decision: "Direct play".into(),
            bandwidth_kbps: Some(8200),
            elapsed_s: Some(3490),
            duration_s: Some(5640),
            state: "playing".into(),
            poster: None,
        },
        Stream {
            title: "Night of the Living Dead".into(),
            subtitle: "1968".into(),
            user: "Guest".into(),
            player: "iPad".into(),
            progress_pct: 18,
            decision: "Transcode".into(),
            bandwidth_kbps: Some(4000),
            elapsed_s: Some(1042),
            duration_s: Some(5760),
            state: "playing".into(),
            poster: None,
        },
    ]
}

pub fn plex_history(now: DateTime<Utc>) -> Vec<HistoryItem> {
    let item = |title: &str, user: &str, player: &str, hours: i64| HistoryItem {
        title: title.into(),
        user: user.into(),
        player: player.into(),
        watched_at: now - Duration::hours(hours),
    };
    vec![
        item("The General (1926)", "Jason", "Living Room TV", 22),
        item("His Girl Friday (1940)", "Guest", "iPad", 25),
        item("Metropolis (1927)", "Jason", "Office PC", 44),
        item("Charade (1963)", "Jason", "Living Room TV", 70),
    ]
}

pub fn weather(tz: Tz, now: DateTime<Utc>) -> Weather {
    use crate::sources::weather::{describe, icon};
    let ts = now.timestamp();
    let hour_start = Utc.timestamp_opt(ts - ts.rem_euclid(3600), 0).unwrap();
    let today = now.with_timezone(&tz).date_naive();
    let temps = [31.0, 33.0, 35.0, 36.0, 34.0, 30.0, 27.0, 25.0];
    let hourly = temps
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let at = hour_start + Duration::hours(i as i64);
            let local_hour = at.with_timezone(&tz).format("%H").to_string();
            let is_day = ("07".."17").contains(&local_hour.as_str());
            let code = if i < 4 { 2 } else { 71 };
            HourWeather {
                at,
                temp_f: *t,
                code,
                summary: describe(code).into(),
                icon: icon(code, is_day).into(),
                is_day,
                precip_pct: Some(if i < 4 { 10 } else { 60 }),
            }
        })
        .collect();
    let days = [
        (36.0, 22.0, 71, 60),
        (29.0, 15.0, 3, 20),
        (34.0, 18.0, 0, 0),
        (41.0, 25.0, 2, 10),
        (45.0, 30.0, 61, 50),
    ];
    let daily = days
        .iter()
        .enumerate()
        .map(|(i, (hi, lo, code, p))| DayWeather {
            date: today + Duration::days(i as i64),
            high_f: *hi,
            low_f: *lo,
            code: *code,
            summary: describe(*code).into(),
            icon: icon(*code, true).into(),
            precip_pct: Some(*p),
        })
        .collect();
    Weather {
        place: Some(Place {
            name: "Sample town".into(),
            lat: 0.0,
            lon: 0.0,
        }),
        current: Some(CurrentWeather {
            temp_f: 31.0,
            feels_like_f: 24.0,
            code: 2,
            summary: describe(2).into(),
            icon: icon(2, true).into(),
            is_day: true,
            wind_mph: Some(11.0),
            humidity_pct: Some(72),
        }),
        hourly,
        daily,
        alerts: vec![WeatherAlert {
            event: "Winter Weather Advisory".into(),
            headline: "Sample alert: light snow this evening".into(),
            severity: "Moderate".into(),
            ends: Some(hour_start + Duration::hours(10)),
        }],
        meta: Meta::sample(),
    }
}
