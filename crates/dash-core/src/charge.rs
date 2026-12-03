//! Charge timing for the 2020 Leaf SV on a 6.5 kW Level 2 charger. The car
//! can't stop itself at 85%, so the dashboard works out when to turn the
//! charger off and sets a reminder for that minute.
//!
//! Rates are minutes per 1% of battery. In the cold the guide gives a range;
//! the high end is used so a session never stops short of the target.

use chrono::{DateTime, Duration, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

pub const TARGET_PCT: u8 = 85;

/// Outside temperature, which sets the charging rate.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TempBand {
    /// 32°F and above, or garaged.
    #[default]
    Normal,
    /// 15–31°F, cold-soaked outdoors.
    Cold,
    /// Below 15°F, battery heater active.
    Deep,
}

impl TempBand {
    /// Tenths of a minute per 1%, so the math stays in whole numbers.
    fn tenths_per_pct(self) -> u32 {
        match self {
            TempBand::Normal => 30,
            TempBand::Cold => 35,
            TempBand::Deep => 45,
        }
    }

    pub fn minutes_per_pct(self) -> f64 {
        f64::from(self.tenths_per_pct()) / 10.0
    }

    pub fn label(self) -> &'static str {
        match self {
            TempBand::Normal => "32°F and above",
            TempBand::Cold => "15–31°F",
            TempBand::Deep => "Below 15°F",
        }
    }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub needed_pct: u8,
    pub minutes: u32,
    pub stop_at: DateTime<Utc>,
}

/// How long to charge from `start_pct` to 85%, and when to stop. `None` when
/// the battery is already at or above the target.
pub fn plan(start_pct: u8, plugged_in_at: DateTime<Utc>, band: TempBand) -> Option<Plan> {
    let needed_pct = TARGET_PCT.checked_sub(start_pct).filter(|n| *n > 0)?;
    // Round partial minutes up: stopping a minute late beats stopping short.
    let minutes = (u32::from(needed_pct) * band.tenths_per_pct()).div_ceil(10);
    Some(Plan {
        needed_pct,
        minutes,
        stop_at: plugged_in_at + Duration::minutes(i64::from(minutes)),
    })
}

/// The charging card's section of the snapshot.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Charge {
    pub target_pct: u8,
    /// Whether Google Calendar reminders are set up on this host.
    pub reminders: bool,
    pub session: Option<ChargeSession>,
}

impl Charge {
    pub fn new(reminders: bool, session: Option<ChargeSession>) -> Self {
        Charge {
            target_pct: TARGET_PCT,
            reminders,
            session,
        }
    }
}

impl Default for Charge {
    fn default() -> Self {
        Charge::new(false, None)
    }
}

/// One charging session, saved to disk so a restart doesn't lose it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ChargeSession {
    pub start_pct: u8,
    pub band: TempBand,
    pub minutes_per_pct: f64,
    pub plugged_in_at: DateTime<Utc>,
    pub needed_pct: u8,
    pub minutes: u32,
    pub stop_at: DateTime<Utc>,
    /// The Google Calendar reminder, once created.
    pub event_id: Option<String>,
    /// Why the reminder couldn't be set or moved, if it couldn't.
    pub reminder_error: Option<String>,
}

impl ChargeSession {
    /// `None` when the battery is already at or above the target.
    pub fn new(start_pct: u8, band: TempBand, plugged_in_at: DateTime<Utc>) -> Option<Self> {
        let p = plan(start_pct, plugged_in_at, band)?;
        Some(ChargeSession {
            start_pct,
            band,
            minutes_per_pct: band.minutes_per_pct(),
            plugged_in_at,
            needed_pct: p.needed_pct,
            minutes: p.minutes,
            stop_at: p.stop_at,
            event_id: None,
            reminder_error: None,
        })
    }

    /// Plugged in at a different time: the duration stays, the stop time moves.
    pub fn replug(&mut self, plugged_in_at: DateTime<Utc>) {
        self.plugged_in_at = plugged_in_at;
        self.stop_at = plugged_in_at + Duration::minutes(i64::from(self.minutes));
    }
}

/// How far back a typed time can be and still mean "earlier today/tonight".
/// The longest charge (0% → 85% below 15°F) takes about 6.4 hours.
const LOOKBACK_HOURS: i64 = 8;

/// Turn a clock time typed on the card ("21:11") into an instant. A time in
/// the last 8 hours means that one ("I plugged in at 9:11"); anything else
/// means the next time the clock shows it, so an evening time typed in the
/// morning means tonight, not last night.
pub fn resolve_clock_time(now: DateTime<Utc>, tz: Tz, time: NaiveTime) -> DateTime<Utc> {
    let today = now.with_timezone(&tz).date_naive();
    let candidates: Vec<DateTime<Utc>> = [-1, 0, 1]
        .into_iter()
        .filter_map(|d| {
            let date = today + Duration::days(d);
            // In a DST gap the time doesn't exist; use the instant just after.
            tz.from_local_datetime(&date.and_time(time))
                .earliest()
                .or_else(|| {
                    tz.from_local_datetime(&date.and_time(time + Duration::hours(1)))
                        .earliest()
                })
                .map(|t| t.with_timezone(&Utc))
        })
        .collect();
    let recent = candidates
        .iter()
        .filter(|t| **t <= now && now - **t <= Duration::hours(LOOKBACK_HOURS))
        .max();
    let next = candidates.iter().filter(|t| **t > now).min();
    recent.or(next).copied().unwrap_or(now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::America::Chicago;

    fn local(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
        Chicago
            .with_ymd_and_hms(y, mo, d, h, mi, 0)
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn guide_example_a() {
        let p = plan(57, local(2026, 12, 3, 21, 0), TempBand::Normal).unwrap();
        assert_eq!(p.needed_pct, 28);
        assert_eq!(p.minutes, 84);
        assert_eq!(p.stop_at, local(2026, 12, 3, 22, 24));
    }

    #[test]
    fn guide_example_b_late_plug_in() {
        let p = plan(57, local(2026, 12, 3, 21, 11), TempBand::Normal).unwrap();
        assert_eq!(p.stop_at, local(2026, 12, 3, 22, 35));
    }

    #[test]
    fn rolls_past_midnight() {
        let p = plan(50, local(2026, 12, 3, 23, 30), TempBand::Normal).unwrap();
        assert_eq!(p.minutes, 105);
        assert_eq!(p.stop_at, local(2026, 12, 4, 1, 15));
    }

    #[test]
    fn cold_bands_use_the_high_end_and_round_up() {
        // Guide table: a 20% charge takes 70 min at 15–31°F and 90 below 15°F.
        assert_eq!(plan(65, Utc::now(), TempBand::Cold).unwrap().minutes, 70);
        assert_eq!(plan(65, Utc::now(), TempBand::Deep).unwrap().minutes, 90);
        // 27% × 4.5 = 121.5 minutes, rounded up.
        assert_eq!(plan(58, Utc::now(), TempBand::Deep).unwrap().minutes, 122);
    }

    #[test]
    fn replug_keeps_the_duration() {
        let mut s = ChargeSession::new(57, TempBand::Normal, local(2026, 12, 3, 21, 0)).unwrap();
        s.replug(local(2026, 12, 3, 21, 11));
        assert_eq!(s.minutes, 84);
        assert_eq!(s.stop_at, local(2026, 12, 3, 22, 35));
    }

    #[test]
    fn nothing_to_do_at_or_above_target() {
        assert_eq!(plan(85, Utc::now(), TempBand::Normal), None);
        assert_eq!(plan(92, Utc::now(), TempBand::Normal), None);
    }

    #[test]
    fn typed_time_means_the_nearest_one() {
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        // Planning ahead in the afternoon: tonight.
        let now = local(2026, 12, 3, 18, 0);
        assert_eq!(
            resolve_clock_time(now, Chicago, t(21, 0)),
            local(2026, 12, 3, 21, 0)
        );
        // Just after midnight, "11:50 PM" was last night.
        let now = local(2026, 12, 4, 0, 10);
        assert_eq!(
            resolve_clock_time(now, Chicago, t(23, 50)),
            local(2026, 12, 3, 23, 50)
        );
        // Just before midnight, "12:05 AM" is in a few minutes.
        let now = local(2026, 12, 3, 23, 55);
        assert_eq!(
            resolve_clock_time(now, Chicago, t(0, 5)),
            local(2026, 12, 4, 0, 5)
        );
        // Planning in the morning: "11:30 PM" is tonight, even though last
        // night's 11:30 PM is closer.
        let now = local(2026, 12, 3, 10, 36);
        assert_eq!(
            resolve_clock_time(now, Chicago, t(23, 30)),
            local(2026, 12, 3, 23, 30)
        );
        // "I plugged in at 9:11", said at 9:15.
        let now = local(2026, 12, 3, 21, 15);
        assert_eq!(
            resolve_clock_time(now, Chicago, t(21, 11)),
            local(2026, 12, 3, 21, 11)
        );
    }
}
