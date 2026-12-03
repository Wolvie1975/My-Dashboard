//! Background tasks that keep each section of the snapshot fresh. A source
//! that isn't configured shows sample data; a source that fails keeps its last
//! good data on screen and reports the error.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use chrono::{Duration as ChronoDuration, NaiveTime, TimeZone, Utc};
use dash_core::{sample, sources, Event, Meta, SourceKind};
use tokio::time::{interval, timeout, MissedTickBehavior};

use crate::state::AppState;

pub fn spawn_all(state: Arc<AppState>) {
    tokio::spawn(calendars(state.clone()));
    tokio::spawn(plex_server(state.clone()));
    tokio::spawn(plex_activity(state.clone()));
    tokio::spawn(leaf(state));
}

fn err_meta(prev: &Meta, err: &anyhow::Error) -> Meta {
    Meta {
        source: SourceKind::Live,
        updated_at: prev.updated_at,
        error: Some(format!("{err:#}")),
    }
}

async fn calendars(state: Arc<AppState>) {
    let feeds = [
        ("work", state.cfg.cal_work_ics.clone()),
        ("google", state.cfg.cal_google_ics.clone()),
    ];
    // Last good events per calendar, kept when a refresh fails.
    let mut last: BTreeMap<&str, Vec<Event>> = BTreeMap::new();
    let mut tick = interval(Duration::from_secs(120));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let tz = state.cfg.tz;
        let now = Utc::now();
        let today = now.with_timezone(&tz).date_naive();
        let from = tz
            .from_local_datetime(&today.and_time(NaiveTime::MIN))
            .earliest()
            .map(|t| t.with_timezone(&Utc))
            .unwrap_or(now);
        let to = from + ChronoDuration::days(8);

        let mut infos = sample::calendar_infos();
        for (id, url) in &feeds {
            let info = infos
                .iter_mut()
                .find(|c| c.id == *id)
                .expect("known calendar");
            match url {
                None => {
                    last.insert(id, sample::calendar_events(id, tz, now));
                    info.meta = Meta::sample();
                }
                Some(url) => {
                    let result = async {
                        let text = sources::calendar::fetch_ics(&state.http, url).await?;
                        sources::calendar::parse_ics(&text, id, tz, from, to)
                    }
                    .await;
                    match result {
                        Ok(evs) => {
                            last.insert(id, evs);
                            info.meta = Meta::live_ok();
                        }
                        Err(e) => {
                            tracing::warn!("calendar {id}: {e:#}");
                            info.meta = err_meta(&Meta::live_ok(), &e);
                        }
                    }
                }
            }
        }
        let mut events: Vec<Event> = last.values().flatten().cloned().collect();
        events.sort_by_key(|e| e.start);
        let all_sample = infos.iter().all(|c| c.meta.source == SourceKind::Sample);
        state
            .update(|s| {
                s.agenda.events = events;
                s.agenda.calendars = infos;
                s.agenda.meta = if all_sample {
                    Meta::sample()
                } else {
                    Meta::live_ok()
                };
            })
            .await;
    }
}

async fn plex_server(state: Arc<AppState>) {
    let mut tick = interval(Duration::from_secs(60));
    loop {
        tick.tick().await;
        match state.cfg.plex() {
            None => {
                state
                    .update(|s| {
                        s.plex.server = sample::plex_server();
                        s.plex.server_meta = Meta::sample();
                    })
                    .await
            }
            Some((url, token)) => {
                match sources::plex::fetch_server(&state.http, url, token).await {
                    Ok(server) => {
                        state
                            .update(|s| {
                                s.plex.server = server;
                                s.plex.server_meta = Meta::live_ok();
                            })
                            .await
                    }
                    Err(e) => {
                        tracing::warn!("plex: {e:#}");
                        state
                            .update(|s| {
                                s.plex.server.online = false;
                                s.plex.server_meta = err_meta(&s.plex.server_meta, &e);
                            })
                            .await
                    }
                }
            }
        }
    }
}

async fn plex_activity(state: Arc<AppState>) {
    loop {
        let now = Utc::now();
        match state.cfg.tautulli() {
            None => {
                state
                    .update(|s| {
                        s.plex.streams = sample::plex_streams();
                        s.plex.history = sample::plex_history(now);
                        s.plex.activity_meta = Meta::sample();
                    })
                    .await
            }
            Some((url, key)) => {
                let result = async {
                    let streams = sources::plex::fetch_activity(&state.http, url, key).await?;
                    let history = sources::plex::fetch_history(&state.http, url, key, 6).await?;
                    anyhow::Ok((streams, history))
                }
                .await;
                match result {
                    Ok((streams, history)) => {
                        state
                            .update(|s| {
                                s.plex.streams = streams;
                                s.plex.history = history;
                                s.plex.activity_meta = Meta::live_ok();
                            })
                            .await
                    }
                    Err(e) => {
                        tracing::warn!("tautulli: {e:#}");
                        state
                            .update(|s| s.plex.activity_meta = err_meta(&s.plex.activity_meta, &e))
                            .await
                    }
                }
            }
        }
        // Check again in 15 seconds, or right away when the webhook fires.
        let _ = timeout(Duration::from_secs(15), state.plex_kick.notified()).await;
    }
}

/// The Leaf is sample data in the POC. The real NissanConnect client plugs in here.
async fn leaf(state: Arc<AppState>) {
    loop {
        state.leaf_kick.notified().await;
        let now = Utc::now();
        state
            .update(|s| {
                s.leaf.reading_at = Some(now);
                s.leaf.meta = Meta::sample();
            })
            .await;
    }
}
