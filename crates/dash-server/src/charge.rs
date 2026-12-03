//! The charging card's session: start, re-plug and cancel from the web UI,
//! the Google Calendar reminder that goes with it, and clearing it once the
//! charge is done. The session is saved to `charge-session.json` so a restart
//! doesn't lose it.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Duration as ChronoDuration, NaiveTime, Utc};
use dash_core::charge::{resolve_clock_time, ChargeSession, TempBand, TARGET_PCT};
use serde::Deserialize;

use crate::state::AppState;

pub const SESSION_FILE: &str = "charge-session.json";
/// How long "Turn off the charger" stays on the card after the stop time.
const CLEAR_AFTER_MIN: i64 = 30;

#[derive(Deserialize)]
pub struct StartRequest {
    pub start_pct: u8,
    #[serde(default)]
    pub band: TempBand,
    /// Local clock time, "21:11". Missing means now.
    pub plugged_in_at: Option<String>,
}

#[derive(Deserialize)]
pub struct ReplugRequest {
    pub plugged_in_at: String,
}

fn expired(s: &ChargeSession, now: DateTime<Utc>) -> bool {
    now > s.stop_at + ChronoDuration::minutes(CLEAR_AFTER_MIN)
}

/// The saved session, unless it has already run its course.
pub fn load_session() -> Option<ChargeSession> {
    let text = std::fs::read_to_string(SESSION_FILE).ok()?;
    match serde_json::from_str::<ChargeSession>(&text) {
        Ok(s) if !expired(&s, Utc::now()) => Some(s),
        Ok(_) => {
            let _ = std::fs::remove_file(SESSION_FILE);
            None
        }
        Err(e) => {
            tracing::warn!("charge: ignoring unreadable {SESSION_FILE}: {e}");
            None
        }
    }
}

fn save_session(session: Option<&ChargeSession>) {
    let result = match session {
        Some(s) => serde_json::to_string_pretty(s)
            .map_err(std::io::Error::other)
            .and_then(|json| std::fs::write(SESSION_FILE, json)),
        None => match std::fs::remove_file(SESSION_FILE) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        },
    };
    if let Err(e) = result {
        tracing::warn!("charge: couldn't save {SESSION_FILE}: {e}");
    }
}

async fn commit(state: &AppState, session: Option<ChargeSession>) {
    save_session(session.as_ref());
    state.update(|s| s.charge.session = session).await;
}

fn parse_clock(state: &AppState, text: &str) -> Result<DateTime<Utc>, String> {
    let time = NaiveTime::parse_from_str(text.trim(), "%H:%M")
        .map_err(|_| format!("{text:?} isn't a time like 21:11"))?;
    Ok(resolve_clock_time(Utc::now(), state.cfg.tz, time))
}

pub async fn start(state: &AppState, req: StartRequest) -> Result<(), String> {
    if req.start_pct > 100 {
        return Err("The starting charge has to be between 0 and 100%.".into());
    }
    let at = match req
        .plugged_in_at
        .as_deref()
        .filter(|t| !t.trim().is_empty())
    {
        Some(t) => parse_clock(state, t)?,
        None => Utc::now(),
    };
    let mut session = ChargeSession::new(req.start_pct, req.band, at).ok_or_else(|| {
        format!("Already at {TARGET_PCT}% or more, so there's nothing to charge.")
    })?;
    if session.stop_at <= Utc::now() {
        return Err("That charge would already be finished. Check the plug-in time.".into());
    }
    let _guard = state.charge_lock.lock().await;
    // A new session replaces the old one and moves its reminder.
    let existing = state
        .snapshot()
        .await
        .charge
        .session
        .and_then(|s| s.event_id);
    sync_reminder(state, &mut session, existing).await;
    commit(state, Some(session)).await;
    Ok(())
}

pub async fn replug(state: &AppState, req: ReplugRequest) -> Result<(), String> {
    let at = parse_clock(state, &req.plugged_in_at)?;
    let _guard = state.charge_lock.lock().await;
    let mut session = state
        .snapshot()
        .await
        .charge
        .session
        .ok_or("There's no charging session to change.")?;
    session.replug(at);
    let existing = session.event_id.clone();
    sync_reminder(state, &mut session, existing).await;
    commit(state, Some(session)).await;
    Ok(())
}

pub async fn cancel(state: &AppState) {
    let _guard = state.charge_lock.lock().await;
    let session = state.snapshot().await.charge.session;
    if let (Some(cal), Some(id)) = (&state.calendar, session.and_then(|s| s.event_id)) {
        if let Err(e) = cal.delete(&id).await {
            tracing::warn!("charge: couldn't delete the reminder: {e:#}");
        }
    }
    commit(state, None).await;
}

/// Create or move the reminder event. A failure is shown on the card; the
/// session itself still stands.
async fn sync_reminder(state: &AppState, session: &mut ChargeSession, existing: Option<String>) {
    let Some(cal) = &state.calendar else {
        session.event_id = None;
        session.reminder_error = None;
        return;
    };
    let detail = format!(
        "Charging {}% → {}%: {} min at {} min per 1% ({}). Set by the dashboard.",
        session.start_pct,
        TARGET_PCT,
        session.minutes,
        session.minutes_per_pct,
        session.band.label()
    );
    let result = match &existing {
        Some(id) => match cal.update(id, session.stop_at, &detail).await {
            Ok(true) => Ok(id.clone()),
            // Deleted in Google Calendar: make a new one.
            Ok(false) => cal.create(session.stop_at, &detail).await,
            Err(e) => Err(e),
        },
        None => cal.create(session.stop_at, &detail).await,
    };
    match result {
        Ok(id) => {
            session.event_id = Some(id);
            session.reminder_error = None;
        }
        Err(e) => {
            tracing::warn!("charge: reminder not set: {e:#}");
            session.event_id = existing;
            session.reminder_error = Some(format!("{e:#}"));
        }
    }
}

/// Clear the session a while after the stop time. The calendar event stays as a record.
pub async fn clear_when_done(state: Arc<AppState>) {
    let mut tick = tokio::time::interval(Duration::from_secs(30));
    loop {
        tick.tick().await;
        let _guard = state.charge_lock.lock().await;
        if let Some(s) = state.snapshot().await.charge.session {
            if expired(&s, Utc::now()) {
                tracing::info!("charge: session finished, clearing the card");
                commit(&state, None).await;
            }
        }
    }
}
