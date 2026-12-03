//! Weather: the forecast from Open-Meteo and severe weather alerts from the
//! US National Weather Service. Neither needs an account or an API key.
//!
//! The location is a ZIP code, looked up once with Open-Meteo's geocoder.
//! That gives the town's centre, which is close enough for a forecast.

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, TimeZone, Utc};
use serde_json::Value;

use super::as_str;
use crate::model::{CurrentWeather, DayWeather, HourWeather, Place, WeatherAlert};

const GEOCODE_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";
const ALERTS_URL: &str = "https://api.weather.gov/alerts/active";

/// Hours shown in the hourly strip.
pub const HOURS: usize = 8;
/// Days in the daily forecast, today included.
pub const DAYS: usize = 5;

async fn get_json(req: reqwest::RequestBuilder) -> Result<Value> {
    let resp = req.send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(anyhow!("HTTP {status}"));
    }
    resp.json::<Value>().await.context("invalid JSON")
}

/// Find a US ZIP code's town.
pub async fn geocode_zip(client: &reqwest::Client, zip: &str) -> Result<Place> {
    let v = get_json(client.get(GEOCODE_URL).query(&[
        ("name", zip),
        ("count", "1"),
        ("countryCode", "US"),
        ("language", "en"),
        ("format", "json"),
    ]))
    .await
    .context("ZIP code lookup failed")?;
    parse_place(&v).ok_or_else(|| anyhow!("no US town found for ZIP code {zip}"))
}

pub fn parse_place(v: &Value) -> Option<Place> {
    let r = &v["results"][0];
    let name = as_str(&r["name"])?;
    Some(Place {
        name: match as_str(&r["admin1"]) {
            Some(state) => format!("{name}, {}", state_abbrev(state)),
            None => name.to_string(),
        },
        lat: r["latitude"].as_f64()?,
        lon: r["longitude"].as_f64()?,
    })
}

/// The forecast for a place: now, the next hours and the next days.
pub async fn fetch_forecast(
    client: &reqwest::Client,
    place: &Place,
) -> Result<(CurrentWeather, Vec<HourWeather>, Vec<DayWeather>)> {
    let days = DAYS.to_string();
    let v = get_json(client.get(FORECAST_URL).query(&[
        ("latitude", place.lat.to_string().as_str()),
        ("longitude", place.lon.to_string().as_str()),
        (
            "current",
            "temperature_2m,apparent_temperature,weather_code,is_day,wind_speed_10m,relative_humidity_2m",
        ),
        ("hourly", "temperature_2m,weather_code,precipitation_probability,is_day"),
        (
            "daily",
            "weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max",
        ),
        ("temperature_unit", "fahrenheit"),
        ("wind_speed_unit", "mph"),
        ("timezone", "auto"),
        ("forecast_days", days.as_str()),
        ("timeformat", "unixtime"),
    ]))
    .await
    .context("Open-Meteo forecast failed")?;
    parse_forecast(&v, Utc::now()).ok_or_else(|| anyhow!("Open-Meteo sent an incomplete forecast"))
}

/// Parse an Open-Meteo forecast (requested with `timeformat=unixtime`).
pub fn parse_forecast(
    v: &Value,
    now: DateTime<Utc>,
) -> Option<(CurrentWeather, Vec<HourWeather>, Vec<DayWeather>)> {
    let c = &v["current"];
    let code = c["weather_code"].as_u64()? as u8;
    let current = CurrentWeather {
        temp_f: c["temperature_2m"].as_f64()?,
        feels_like_f: c["apparent_temperature"].as_f64()?,
        code,
        summary: describe(code).to_string(),
        icon: icon(code, c["is_day"].as_u64() == Some(1)).to_string(),
        is_day: c["is_day"].as_u64() == Some(1),
        wind_mph: c["wind_speed_10m"].as_f64(),
        humidity_pct: c["relative_humidity_2m"].as_u64().map(|h| h as u8),
    };

    // Hourly: from the current hour on, so "now" is the first column.
    let h = &v["hourly"];
    // Whole seconds: `now` has a fraction that would push 17:00:00 past the cut.
    let ts = now.timestamp();
    let hour_start = Utc.timestamp_opt(ts - ts.rem_euclid(3600), 0).single()?;
    let hourly = h["time"]
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let at = Utc.timestamp_opt(t.as_i64()?, 0).single()?;
            let code = h["weather_code"][i].as_u64()? as u8;
            let is_day = h["is_day"][i].as_u64() == Some(1);
            Some(HourWeather {
                at,
                temp_f: h["temperature_2m"][i].as_f64()?,
                code,
                summary: describe(code).to_string(),
                icon: icon(code, is_day).to_string(),
                is_day,
                precip_pct: h["precipitation_probability"][i].as_u64().map(|p| p as u8),
            })
        })
        .filter(|hw| hw.at >= hour_start)
        .take(HOURS)
        .collect();

    // Daily times are local midnight; shift by the place's offset to get the date.
    let d = &v["daily"];
    let offset = v["utc_offset_seconds"].as_i64().unwrap_or(0);
    let daily = d["time"]
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let date = DateTime::<Utc>::from_timestamp(t.as_i64()? + offset, 0)?.date_naive();
            let code = d["weather_code"][i].as_u64()? as u8;
            Some(DayWeather {
                date,
                high_f: d["temperature_2m_max"][i].as_f64()?,
                low_f: d["temperature_2m_min"][i].as_f64()?,
                code,
                summary: describe(code).to_string(),
                icon: icon(code, true).to_string(),
                precip_pct: d["precipitation_probability_max"][i]
                    .as_u64()
                    .map(|p| p as u8),
            })
        })
        .take(DAYS)
        .collect();

    Some((current, hourly, daily))
}

/// Active NWS alerts for a point (US only).
pub async fn fetch_alerts(client: &reqwest::Client, place: &Place) -> Result<Vec<WeatherAlert>> {
    // The NWS accepts at most four decimal places.
    let point = format!("{:.4},{:.4}", place.lat, place.lon);
    let v = get_json(
        client
            .get(ALERTS_URL)
            .query(&[("point", point.as_str())])
            .header("Accept", "application/geo+json"),
    )
    .await
    .context("NWS alerts failed")?;
    Ok(parse_alerts(&v))
}

/// Parse NWS alerts, most severe first.
pub fn parse_alerts(v: &Value) -> Vec<WeatherAlert> {
    let mut alerts: Vec<WeatherAlert> = v["features"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|f| {
            let p = &f["properties"];
            let time = |k: &str| {
                as_str(&p[k])
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .map(|t| t.with_timezone(&Utc))
            };
            Some(WeatherAlert {
                event: as_str(&p["event"])?.to_string(),
                headline: as_str(&p["headline"]).unwrap_or_default().to_string(),
                severity: as_str(&p["severity"]).unwrap_or("Unknown").to_string(),
                ends: time("ends").or_else(|| time("expires")),
            })
        })
        .collect();
    alerts.sort_by_key(|a| severity_rank(&a.severity));
    alerts
}

fn severity_rank(s: &str) -> u8 {
    match s {
        "Extreme" => 0,
        "Severe" => 1,
        "Moderate" => 2,
        "Minor" => 3,
        _ => 4,
    }
}

/// Words for a WMO weather code, as Open-Meteo reports them.
pub fn describe(code: u8) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Cloudy",
        45 | 48 => "Fog",
        51 => "Light drizzle",
        53 | 55 => "Drizzle",
        56 | 57 => "Freezing drizzle",
        61 => "Light rain",
        63 => "Rain",
        65 => "Heavy rain",
        66 | 67 => "Freezing rain",
        71 => "Light snow",
        73 => "Snow",
        75 => "Heavy snow",
        77 => "Snow grains",
        80 => "Light showers",
        81 => "Showers",
        82 => "Heavy showers",
        85 | 86 => "Snow showers",
        95 => "Thunderstorms",
        96 | 99 => "Thunderstorms with hail",
        _ => "Unknown",
    }
}

/// Which icon the UI draws for a WMO weather code. Day/night only matters for
/// clear and partly cloudy skies.
pub fn icon(code: u8, is_day: bool) -> &'static str {
    match (code, is_day) {
        (0 | 1, true) => "clear-day",
        (0 | 1, false) => "clear-night",
        (2, true) => "partly-day",
        (2, false) => "partly-night",
        (3, _) => "cloudy",
        (45 | 48, _) => "fog",
        (51 | 53 | 55, _) => "drizzle",
        (61 | 63 | 65 | 80 | 81 | 82, _) => "rain",
        (56 | 57 | 66 | 67, _) => "sleet",
        (71 | 73 | 75 | 77 | 85 | 86, _) => "snow",
        (95 | 96 | 99, _) => "storm",
        _ => "cloudy",
    }
}

fn state_abbrev(name: &str) -> &str {
    const STATES: &[(&str, &str)] = &[
        ("Alabama", "AL"),
        ("Alaska", "AK"),
        ("Arizona", "AZ"),
        ("Arkansas", "AR"),
        ("California", "CA"),
        ("Colorado", "CO"),
        ("Connecticut", "CT"),
        ("Delaware", "DE"),
        ("District of Columbia", "DC"),
        ("Florida", "FL"),
        ("Georgia", "GA"),
        ("Hawaii", "HI"),
        ("Idaho", "ID"),
        ("Illinois", "IL"),
        ("Indiana", "IN"),
        ("Iowa", "IA"),
        ("Kansas", "KS"),
        ("Kentucky", "KY"),
        ("Louisiana", "LA"),
        ("Maine", "ME"),
        ("Maryland", "MD"),
        ("Massachusetts", "MA"),
        ("Michigan", "MI"),
        ("Minnesota", "MN"),
        ("Mississippi", "MS"),
        ("Missouri", "MO"),
        ("Montana", "MT"),
        ("Nebraska", "NE"),
        ("Nevada", "NV"),
        ("New Hampshire", "NH"),
        ("New Jersey", "NJ"),
        ("New Mexico", "NM"),
        ("New York", "NY"),
        ("North Carolina", "NC"),
        ("North Dakota", "ND"),
        ("Ohio", "OH"),
        ("Oklahoma", "OK"),
        ("Oregon", "OR"),
        ("Pennsylvania", "PA"),
        ("Rhode Island", "RI"),
        ("South Carolina", "SC"),
        ("South Dakota", "SD"),
        ("Tennessee", "TN"),
        ("Texas", "TX"),
        ("Utah", "UT"),
        ("Vermont", "VT"),
        ("Virginia", "VA"),
        ("Washington", "WA"),
        ("West Virginia", "WV"),
        ("Wisconsin", "WI"),
        ("Wyoming", "WY"),
    ];
    STATES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, a)| *a)
        .unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, NaiveDate};
    use serde_json::json;

    #[test]
    fn parses_place() {
        let v = json!({"results": [{
            "name": "Overland Park", "latitude": 38.98, "longitude": -94.67, "admin1": "Kansas"
        }]});
        let p = parse_place(&v).unwrap();
        assert_eq!(p.name, "Overland Park, KS");
        assert_eq!((p.lat, p.lon), (38.98, -94.67));
        assert!(parse_place(&json!({})).is_none());
    }

    #[test]
    fn parses_forecast_from_the_current_hour() {
        // 2026-12-03 16:30 UTC; the place is UTC-6.
        // With a fraction of a second, like a real clock.
        let now =
            Utc.with_ymd_and_hms(2026, 12, 3, 16, 30, 0).unwrap() + Duration::milliseconds(437);
        let h0 = Utc
            .with_ymd_and_hms(2026, 12, 3, 15, 0, 0)
            .unwrap()
            .timestamp();
        let hours: Vec<i64> = (0..12).map(|i| h0 + i * 3600).collect();
        let local_midnight = Utc
            .with_ymd_and_hms(2026, 12, 3, 6, 0, 0)
            .unwrap()
            .timestamp();
        let v = json!({
            "utc_offset_seconds": -21600,
            "current": {"temperature_2m": 28.4, "apparent_temperature": 19.0, "weather_code": 71,
                        "is_day": 1, "wind_speed_10m": 12.5, "relative_humidity_2m": 80},
            "hourly": {"time": hours, "temperature_2m": vec![30.0; 12], "weather_code": vec![3; 12],
                       "precipitation_probability": vec![20; 12], "is_day": vec![1; 12]},
            "daily": {"time": [local_midnight, local_midnight + 86400],
                      "weather_code": [71, 0], "temperature_2m_max": [33.0, 40.0],
                      "temperature_2m_min": [18.0, 22.0], "precipitation_probability_max": [60, 0]}
        });
        let (cur, hourly, daily) = parse_forecast(&v, now).unwrap();
        assert_eq!(cur.temp_f, 28.4);
        assert_eq!(cur.summary, "Light snow");
        assert_eq!(cur.humidity_pct, Some(80));
        // Starts at 16:00 (the current hour), not 15:00, and stops at 8.
        assert_eq!(hourly.len(), HOURS);
        assert_eq!(
            hourly[0].at,
            Utc.with_ymd_and_hms(2026, 12, 3, 16, 0, 0).unwrap()
        );
        assert_eq!(daily.len(), 2);
        assert_eq!(daily[0].date, NaiveDate::from_ymd_opt(2026, 12, 3).unwrap());
        assert_eq!(daily[1].summary, "Clear");
        assert_eq!(daily[0].precip_pct, Some(60));
    }

    #[test]
    fn picks_icons() {
        assert_eq!(icon(0, true), "clear-day");
        assert_eq!(icon(1, false), "clear-night");
        assert_eq!(icon(2, false), "partly-night");
        assert_eq!(icon(63, true), "rain");
        assert_eq!(icon(81, false), "rain");
        assert_eq!(icon(66, true), "sleet");
        assert_eq!(icon(86, true), "snow");
        assert_eq!(icon(99, true), "storm");
        assert_eq!(icon(42, true), "cloudy"); // unknown code
    }

    #[test]
    fn parses_alerts_most_severe_first() {
        let v = json!({"features": [
            {"properties": {"event": "Wind Advisory", "headline": "Wind Advisory until 6 PM",
                            "severity": "Moderate", "ends": "2026-12-03T18:00:00-06:00"}},
            {"properties": {"event": "Tornado Warning", "headline": "Tornado Warning until 2 PM",
                            "severity": "Extreme", "ends": null,
                            "expires": "2026-12-03T14:00:00-06:00"}},
            {"properties": {"headline": "no event name, skipped"}}
        ]});
        let a = parse_alerts(&v);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].event, "Tornado Warning");
        // No end time: falls back to when the alert expires.
        assert_eq!(
            a[0].ends,
            Some(Utc.with_ymd_and_hms(2026, 12, 3, 20, 0, 0).unwrap())
        );
        assert_eq!(a[1].severity, "Moderate");
        assert!(parse_alerts(&json!({"features": []})).is_empty());
    }
}
