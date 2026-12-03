//! Background tasks that keep each section of the snapshot fresh. A source
//! that isn't configured shows sample data; a source that fails keeps its last
//! good data on screen and reports the error.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use chrono::{Duration as ChronoDuration, NaiveTime, TimeZone, Utc};
use dash_core::{sample, sources, Event, Meta, SourceKind};
use tokio::time::{interval, MissedTickBehavior};

use crate::state::AppState;

pub fn spawn_all(state: Arc<AppState>) {
    tokio::spawn(calendars(state.clone()));
    tokio::spawn(plex_server(state.clone()));
    tokio::spawn(plex_activity(state.clone()));
    tokio::spawn(weather(state.clone()));
    tokio::spawn(crate::charge::clear_when_done(state));
}

/// Forecast and alerts every 5 minutes. The ZIP code is looked up once (and
/// again after a failed lookup). If the alerts fail but the forecast works,
/// the forecast updates and the last alerts stay, with a warning.
async fn weather(state: Arc<AppState>) {
    let mut tick = interval(Duration::from_secs(300));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let Some(zip) = state.cfg.weather_zip.clone() else {
        loop {
            tick.tick().await;
            let w = sample::weather(state.cfg.tz, Utc::now());
            state.update(|s| s.weather = w).await;
        }
    };
    let mut place = None;
    loop {
        tick.tick().await;
        if place.is_none() {
            match sources::weather::geocode_zip(&state.http, &zip).await {
                Ok(p) => {
                    tracing::info!("weather: ZIP {zip} is {}", p.name);
                    place = Some(p);
                }
                Err(e) => {
                    tracing::warn!("weather: {e:#}");
                    state
                        .update(|s| s.weather.meta = err_meta(&s.weather.meta, &e))
                        .await;
                    continue;
                }
            }
        }
        let Some(p) = place.as_ref() else { continue };
        let forecast = sources::weather::fetch_forecast(&state.http, p).await;
        let alerts = sources::weather::fetch_alerts(&state.http, p).await;
        if let Err(e) = &forecast {
            tracing::warn!("weather: {e:#}");
        }
        if let Err(e) = &alerts {
            tracing::warn!("weather alerts: {e:#}");
        }
        state
            .update(|s| {
                let w = &mut s.weather;
                w.place = Some(p.clone());
                match forecast {
                    Ok((current, hourly, daily)) => {
                        w.current = Some(current);
                        w.hourly = hourly;
                        w.daily = daily;
                        w.meta = Meta::live_ok();
                    }
                    Err(e) => w.meta = err_meta(&w.meta, &e),
                }
                match alerts {
                    Ok(a) => w.alerts = a,
                    Err(e) if w.meta.error.is_none() => {
                        w.meta.error = Some(format!("alerts unavailable: {e:#}"))
                    }
                    Err(_) => {}
                }
            })
            .await;
    }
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

/// What's playing every 10 seconds; the watch history every minute (and
/// whenever a stream ends, since that's when a play lands in it).
async fn plex_activity(state: Arc<AppState>) {
    let mut tick = interval(Duration::from_secs(10));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let Some((url, token)) = state.cfg.plex() else {
        loop {
            tick.tick().await;
            let now = Utc::now();
            state
                .update(|s| {
                    s.plex.streams = sample::plex_streams();
                    s.plex.history = sample::plex_history(now);
                    s.plex.activity_meta = Meta::sample();
                })
                .await;
        }
    };
    let mut ticks: u32 = 0;
    let mut last_count = 0;
    loop {
        tick.tick().await;
        let result = async {
            let streams = sources::plex::fetch_sessions(&state.http, url, token).await?;
            let history = if ticks.is_multiple_of(6) || streams.len() < last_count {
                Some(sources::plex::fetch_history(&state.http, url, token, 6).await?)
            } else {
                None
            };
            anyhow::Ok((streams, history))
        }
        .await;
        ticks = ticks.wrapping_add(1);
        match result {
            Ok((streams, history)) => {
                last_count = streams.len();
                state
                    .update(|s| {
                        s.plex.streams = streams;
                        if let Some(h) = history {
                            s.plex.history = h;
                        }
                        s.plex.activity_meta = Meta::live_ok();
                    })
                    .await
            }
            Err(e) => {
                tracing::warn!("plex activity: {e:#}");
                state
                    .update(|s| s.plex.activity_meta = err_meta(&s.plex.activity_meta, &e))
                    .await
            }
        }
    }
}
