//! Sample data shown for any source that isn't configured yet, so the whole
//! dashboard works on a fresh install. Every section built here is marked
//! `SourceKind::Sample`, and the UI labels it.

use chrono::{DateTime, Duration, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;

use crate::model::*;

pub fn mail() -> Mail {
    Mail {
        accounts: vec![
            MailAccount {
                id: "work".into(),
                name: "Work".into(),
                detail: "Office 365".into(),
                unread: Some(12),
                color: "#4C8DFF".into(),
                web_url: "https://outlook.office.com/mail/".into(),
                app_url: Some("ms-outlook://".into()),
            },
            MailAccount {
                id: "gmail".into(),
                name: "Gmail".into(),
                detail: "Personal".into(),
                unread: Some(4),
                color: "#F0A548".into(),
                web_url: "https://mail.google.com/mail/u/0/#inbox".into(),
                app_url: Some("googlegmail://".into()),
            },
            MailAccount {
                id: "proton".into(),
                name: "Proton".into(),
                detail: "Web only, no count".into(),
                unread: None,
                color: "#8B7CF6".into(),
                web_url: "https://mail.proton.me/u/0/inbox".into(),
                app_url: None,
            },
        ],
        meta: Meta::sample(),
    }
}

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

pub fn leaf(now: DateTime<Utc>) -> Leaf {
    Leaf {
        percent: Some(78),
        range_mi: Some(117),
        plugged_in: true,
        charging: true,
        full_at: Some(now + Duration::minutes(115)),
        reading_at: Some(now - Duration::minutes(12)),
        meta: Meta::sample(),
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
