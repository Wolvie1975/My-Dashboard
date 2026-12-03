//! Calendar feeds in iCalendar (ICS) format.
//!
//! The POC reads both calendars from their private ICS links:
//! - Google Calendar: Settings > your calendar > "Secret address in iCal format".
//! - Outlook / Office 365: Settings > Calendar > Shared calendars > Publish a calendar.
//!
//! Recurring events (RRULE), cancelled instances (EXDATE) and moved instances
//! (RECURRENCE-ID) are handled. Outlook writes Windows time zone names, which
//! are mapped to IANA names for the common US zones.

use std::collections::HashSet;

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use ical::parser::ical::component::IcalEvent;
use ical::property::Property;

use crate::model::Event;

/// Download an ICS feed.
pub async fn fetch_ics(client: &reqwest::Client, url: &str) -> Result<String> {
    // Google and Outlook both hand out webcal:// links; they are plain HTTPS.
    let url = url.trim();
    let url = if let Some(rest) = url.strip_prefix("webcal://") {
        format!("https://{rest}")
    } else {
        url.to_string()
    };
    let resp = client
        .get(&url)
        .send()
        .await
        .context("calendar request failed")?;
    let status = resp.status();
    if !status.is_success() {
        return Err(anyhow!("calendar feed returned HTTP {status}"));
    }
    resp.text().await.context("reading calendar feed")
}

/// Parse an ICS document into events that overlap `[from, to)`.
pub fn parse_ics(
    text: &str,
    calendar_id: &str,
    local: Tz,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<Vec<Event>> {
    let reader = ical::IcalParser::new(text.as_bytes());
    let mut out = Vec::new();
    // Moved or edited instances of a series: (UID, original start) to skip.
    let mut overridden: HashSet<(String, DateTime<Utc>)> = HashSet::new();
    let mut series: Vec<IcalEvent> = Vec::new();

    for cal in reader {
        let cal = cal.map_err(|e| anyhow!("invalid calendar feed: {e}"))?;
        for ev in cal.events {
            if prop(&ev, "STATUS").and_then(|p| p.value.as_deref()) == Some("CANCELLED") {
                continue;
            }
            if let Some(rid) = prop(&ev, "RECURRENCE-ID") {
                if let (Some(uid), Ok(t)) = (prop_value(&ev, "UID"), parse_dt(rid, local)) {
                    overridden.insert((uid.to_string(), t.0));
                }
            }
            if prop(&ev, "RRULE").is_some() && prop(&ev, "RECURRENCE-ID").is_none() {
                series.push(ev);
                continue;
            }
            match single_event(&ev, calendar_id, local) {
                Ok(Some(e)) if e.end > from && e.start < to => out.push(e),
                Ok(_) => {}
                Err(err) => tracing::debug!("skipping event: {err:#}"),
            }
        }
    }

    for ev in &series {
        match expand_series(ev, calendar_id, local, from, to, &overridden) {
            Ok(mut evs) => out.append(&mut evs),
            Err(err) => tracing::warn!(
                "skipping recurring event {:?}: {err:#}",
                prop_value(ev, "SUMMARY").unwrap_or("?")
            ),
        }
    }

    out.sort_by(|a, b| a.start.cmp(&b.start).then(a.title.cmp(&b.title)));
    Ok(out)
}

fn prop<'a>(ev: &'a IcalEvent, name: &str) -> Option<&'a Property> {
    ev.properties
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(name))
}

fn props<'a>(ev: &'a IcalEvent, name: &'a str) -> impl Iterator<Item = &'a Property> + 'a {
    ev.properties
        .iter()
        .filter(move |p| p.name.eq_ignore_ascii_case(name))
}

fn prop_value<'a>(ev: &'a IcalEvent, name: &str) -> Option<&'a str> {
    prop(ev, name).and_then(|p| p.value.as_deref())
}

fn param<'a>(p: &'a Property, name: &str) -> Option<&'a str> {
    p.params
        .as_ref()?
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .and_then(|(_, v)| v.first())
        .map(|s| s.trim_matches('"'))
}

/// Undo ICS text escaping in SUMMARY and LOCATION.
fn unescape(s: &str) -> String {
    s.replace("\\n", " ")
        .replace("\\N", " ")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
}

/// Resolve a TZID to a time zone: IANA names first, then the Windows names
/// Outlook uses, then the host's own zone.
pub fn resolve_tz(tzid: &str, local: Tz) -> Tz {
    let tzid = tzid.trim().trim_matches('"').trim_start_matches('/');
    if let Ok(tz) = tzid.parse::<Tz>() {
        return tz;
    }
    let mapped = match tzid {
        "Eastern Standard Time" => "America/New_York",
        "Central Standard Time" => "America/Chicago",
        "Mountain Standard Time" => "America/Denver",
        "US Mountain Standard Time" => "America/Phoenix",
        "Pacific Standard Time" => "America/Los_Angeles",
        "Alaskan Standard Time" => "America/Anchorage",
        "Hawaiian Standard Time" => "Pacific/Honolulu",
        "Atlantic Standard Time" => "America/Halifax",
        "GMT Standard Time" => "Europe/London",
        "W. Europe Standard Time" => "Europe/Berlin",
        "UTC" | "Coordinated Universal Time" => "UTC",
        _ => return local,
    };
    mapped.parse().unwrap_or(local)
}

/// Parse DTSTART/DTEND-style values. Returns the instant, whether it was a
/// whole-day date, and the zone the value was written in.
fn parse_dt(p: &Property, local: Tz) -> Result<(DateTime<Utc>, bool, Tz)> {
    let v = p
        .value
        .as_deref()
        .ok_or_else(|| anyhow!("{} has no value", p.name))?
        .trim();
    if v.len() == 8 {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d")?;
        let t = local
            .from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap())
            .earliest()
            .ok_or_else(|| anyhow!("invalid local date {v}"))?;
        return Ok((t.with_timezone(&Utc), true, local));
    }
    if let Some(stripped) = v.strip_suffix('Z') {
        let n = NaiveDateTime::parse_from_str(stripped, "%Y%m%dT%H%M%S")?;
        return Ok((Utc.from_utc_datetime(&n), false, chrono_tz::UTC));
    }
    let tz = param(p, "TZID")
        .map(|id| resolve_tz(id, local))
        .unwrap_or(local);
    let n = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S")?;
    let t = tz
        .from_local_datetime(&n)
        .earliest()
        .ok_or_else(|| anyhow!("invalid local time {v}"))?;
    Ok((t.with_timezone(&Utc), false, tz))
}

fn event_bounds(ev: &IcalEvent, local: Tz) -> Result<(DateTime<Utc>, DateTime<Utc>, bool, Tz)> {
    let start_p = prop(ev, "DTSTART").ok_or_else(|| anyhow!("no DTSTART"))?;
    let (start, all_day, tz) = parse_dt(start_p, local)?;
    let end = match prop(ev, "DTEND") {
        Some(p) => parse_dt(p, local)?.0,
        None if all_day => start + Duration::days(1),
        None => start + Duration::hours(1),
    };
    Ok((start, end.max(start), all_day, tz))
}

fn single_event(ev: &IcalEvent, calendar_id: &str, local: Tz) -> Result<Option<Event>> {
    let (start, end, all_day, _) = event_bounds(ev, local)?;
    Ok(Some(Event {
        calendar: calendar_id.to_string(),
        title: prop_value(ev, "SUMMARY")
            .map(unescape)
            .unwrap_or_else(|| "(No title)".into()),
        start,
        end,
        all_day,
        location: prop_value(ev, "LOCATION")
            .map(unescape)
            .filter(|s| !s.is_empty()),
    }))
}

fn expand_series(
    ev: &IcalEvent,
    calendar_id: &str,
    local: Tz,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    overridden: &HashSet<(String, DateTime<Utc>)>,
) -> Result<Vec<Event>> {
    let (start, end, all_day, tz) = event_bounds(ev, local)?;
    let length = end - start;
    let rule = prop_value(ev, "RRULE").ok_or_else(|| anyhow!("no RRULE"))?;

    // Rebuild DTSTART in a form the rrule crate accepts (it wants an IANA TZID).
    let local_start = start.with_timezone(&tz).naive_local();
    let dtstart = if tz == chrono_tz::UTC {
        format!("DTSTART:{}Z", local_start.format("%Y%m%dT%H%M%S"))
    } else {
        format!(
            "DTSTART;TZID={}:{}",
            tz.name(),
            local_start.format("%Y%m%dT%H%M%S")
        )
    };
    // Whole-day series often end with a date-only UNTIL; make it a UTC time.
    let rule = fix_date_only_until(rule);
    let set: rrule::RRuleSet = format!("{dtstart}\nRRULE:{rule}")
        .parse()
        .map_err(|e| anyhow!("unsupported RRULE {rule:?}: {e}"))?;

    let mut excluded: HashSet<DateTime<Utc>> = HashSet::new();
    for p in props(ev, "EXDATE") {
        // An EXDATE line can hold several comma-separated values.
        for v in p.value.as_deref().unwrap_or("").split(',') {
            let single = Property {
                name: p.name.clone(),
                params: p.params.clone(),
                value: Some(v.to_string()),
            };
            if let Ok((t, _, _)) = parse_dt(&single, local) {
                excluded.insert(t);
            }
        }
    }
    let uid = prop_value(ev, "UID").unwrap_or_default().to_string();

    let after = (from - length - Duration::seconds(1)).with_timezone(&rrule::Tz::UTC);
    let before = to.with_timezone(&rrule::Tz::UTC);
    let occurrences = set.after(after).before(before).all(500);

    let title = prop_value(ev, "SUMMARY")
        .map(unescape)
        .unwrap_or_else(|| "(No title)".into());
    let location = prop_value(ev, "LOCATION")
        .map(unescape)
        .filter(|s| !s.is_empty());
    Ok(occurrences
        .dates
        .into_iter()
        .map(|d| d.with_timezone(&Utc))
        .filter(|s| !excluded.contains(s) && !overridden.contains(&(uid.clone(), *s)))
        .map(|s| Event {
            calendar: calendar_id.to_string(),
            title: title.clone(),
            start: s,
            end: s + length,
            all_day,
            location: location.clone(),
        })
        .filter(|e| e.end > from && e.start < to)
        .collect())
}

fn fix_date_only_until(rule: &str) -> String {
    rule.split(';')
        .map(|part| match part.split_once('=') {
            Some((k, v)) if k.eq_ignore_ascii_case("UNTIL") && v.len() == 8 => {
                format!("UNTIL={v}T235959Z")
            }
            _ => part.to_string(),
        })
        .collect::<Vec<_>>()
        .join(";")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = "BEGIN:VCALENDAR\r
VERSION:2.0\r
PRODID:-//test//EN\r
BEGIN:VEVENT\r
UID:standup@test\r
SUMMARY:Team standup\r
DTSTART;TZID=Central Standard Time:20261102T090000\r
DTEND;TZID=Central Standard Time:20261102T091500\r
RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR\r
EXDATE;TZID=Central Standard Time:20261203T090000\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:standup@test\r
RECURRENCE-ID;TZID=Central Standard Time:20261204T090000\r
SUMMARY:Team standup (moved)\r
DTSTART;TZID=Central Standard Time:20261204T100000\r
DTEND;TZID=Central Standard Time:20261204T101500\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:dentist@test\r
SUMMARY:Dentist\\, Dr. Lee\r
LOCATION:Main St\r
DTSTART:20261202T213000Z\r
DTEND:20261202T223000Z\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:trip@test\r
SUMMARY:Day off\r
DTSTART;VALUE=DATE:20261207\r
DTEND;VALUE=DATE:20261208\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:old@test\r
SUMMARY:Long ago\r
DTSTART:20200101T100000Z\r
DTEND:20200101T110000Z\r
END:VEVENT\r
END:VCALENDAR\r
";

    fn window() -> (Tz, DateTime<Utc>, DateTime<Utc>) {
        let tz: Tz = "America/Chicago".parse().unwrap();
        let from = tz
            .with_ymd_and_hms(2026, 12, 2, 0, 0, 0)
            .unwrap()
            .with_timezone(&Utc);
        (tz, from, from + Duration::days(7))
    }

    #[test]
    fn expands_recurring_and_skips_exceptions() {
        let (tz, from, to) = window();
        let evs = parse_ics(FEED, "work", tz, from, to).unwrap();
        let titles: Vec<String> = evs
            .iter()
            .map(|e| {
                format!(
                    "{} {}",
                    e.start.with_timezone(&tz).format("%a %d %H:%M"),
                    e.title
                )
            })
            .collect();
        assert_eq!(
            titles,
            vec![
                "Wed 02 09:00 Team standup",
                "Wed 02 15:30 Dentist, Dr. Lee",
                // Thu 3rd is an EXDATE; Fri 4th was moved to 10:00.
                "Fri 04 10:00 Team standup (moved)",
                "Mon 07 00:00 Day off",
                "Mon 07 09:00 Team standup",
                "Tue 08 09:00 Team standup",
            ]
        );
        assert!(evs.iter().any(|e| e.all_day && e.title == "Day off"));
        assert_eq!(evs[1].location.as_deref(), Some("Main St"));
    }

    #[test]
    fn maps_windows_zone_names() {
        let local: Tz = "UTC".parse().unwrap();
        assert_eq!(
            resolve_tz("Pacific Standard Time", local),
            chrono_tz::America::Los_Angeles
        );
        assert_eq!(
            resolve_tz("America/Denver", local),
            chrono_tz::America::Denver
        );
        assert_eq!(resolve_tz("Something Odd", local), local);
    }
}
