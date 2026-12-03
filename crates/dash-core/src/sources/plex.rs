//! Plex Media Server (status and libraries) and Tautulli (what's playing and
//! watch history). Both run on the Fedora host.

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, TimeZone, Utc};
use serde_json::Value;

use super::{as_str, as_u64};
use crate::model::{HistoryItem, Library, PlexServer, Stream};

async fn get_json(req: reqwest::RequestBuilder) -> Result<Value> {
    let resp = req.header("Accept", "application/json").send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(anyhow!("HTTP {status}"));
    }
    resp.json::<Value>().await.context("invalid JSON")
}

/// Server name, version and library sizes, straight from Plex.
pub async fn fetch_server(client: &reqwest::Client, base: &str, token: &str) -> Result<PlexServer> {
    let base = base.trim_end_matches('/');
    let root = get_json(client.get(format!("{base}/")).header("X-Plex-Token", token))
        .await
        .context("Plex did not answer")?;
    let sections = get_json(
        client
            .get(format!("{base}/library/sections"))
            .header("X-Plex-Token", token),
    )
    .await
    .context("reading Plex libraries")?;

    let mut libraries = Vec::new();
    for dir in sections["MediaContainer"]["Directory"]
        .as_array()
        .cloned()
        .unwrap_or_default()
    {
        let key = as_str(&dir["key"]).unwrap_or_default().to_string();
        let count = get_json(
            client
                .get(format!("{base}/library/sections/{key}/all"))
                .header("X-Plex-Token", token)
                .header("X-Plex-Container-Start", "0")
                .header("X-Plex-Container-Size", "0"),
        )
        .await
        .ok()
        .and_then(|v| {
            as_u64(&v["MediaContainer"]["totalSize"])
                .or_else(|| as_u64(&v["MediaContainer"]["size"]))
        });
        libraries.push(Library {
            title: as_str(&dir["title"]).unwrap_or("Library").to_string(),
            kind: as_str(&dir["type"]).unwrap_or("").to_string(),
            count,
        });
    }

    Ok(PlexServer {
        online: true,
        name: as_str(&root["MediaContainer"]["friendlyName"]).map(String::from),
        version: as_str(&root["MediaContainer"]["version"]).map(String::from),
        libraries,
    })
}

async fn tautulli(
    client: &reqwest::Client,
    base: &str,
    api_key: &str,
    cmd: &str,
    extra: &[(&str, &str)],
) -> Result<Value> {
    let base = base.trim_end_matches('/');
    let mut query = vec![("apikey", api_key), ("cmd", cmd)];
    query.extend_from_slice(extra);
    let v = get_json(client.get(format!("{base}/api/v2")).query(&query))
        .await
        .with_context(|| format!("Tautulli {cmd} failed"))?;
    if v["response"]["result"].as_str() != Some("success") {
        let msg = as_str(&v["response"]["message"]).unwrap_or("unknown error");
        return Err(anyhow!("Tautulli {cmd}: {msg}"));
    }
    Ok(v["response"]["data"].clone())
}

pub async fn fetch_activity(
    client: &reqwest::Client,
    base: &str,
    api_key: &str,
) -> Result<Vec<Stream>> {
    Ok(parse_activity(
        &tautulli(client, base, api_key, "get_activity", &[]).await?,
    ))
}

pub async fn fetch_history(
    client: &reqwest::Client,
    base: &str,
    api_key: &str,
    length: u32,
) -> Result<Vec<HistoryItem>> {
    let len = length.to_string();
    Ok(parse_history(
        &tautulli(client, base, api_key, "get_history", &[("length", &len)]).await?,
    ))
}

/// Turn Tautulli's `get_activity` data into streams.
pub fn parse_activity(data: &Value) -> Vec<Stream> {
    let sessions = data["sessions"].as_array().cloned().unwrap_or_default();
    sessions
        .iter()
        .map(|s| {
            let media_type = as_str(&s["media_type"]).unwrap_or("");
            let (title, subtitle) = match media_type {
                "episode" => (
                    as_str(&s["grandparent_title"]).unwrap_or("").to_string(),
                    format!(
                        "S{}·E{} {}",
                        as_u64(&s["parent_media_index"]).unwrap_or(0),
                        as_u64(&s["media_index"]).unwrap_or(0),
                        as_str(&s["title"]).unwrap_or("")
                    ),
                ),
                "track" => (
                    as_str(&s["title"]).unwrap_or("").to_string(),
                    as_str(&s["grandparent_title"]).unwrap_or("").to_string(),
                ),
                _ => (
                    as_str(&s["title"]).unwrap_or("").to_string(),
                    as_u64(&s["year"])
                        .map(|y| y.to_string())
                        .unwrap_or_default(),
                ),
            };
            let decision = match as_str(&s["transcode_decision"]).unwrap_or("") {
                "transcode" => "Transcode",
                "copy" => "Direct stream",
                _ => "Direct play",
            };
            Stream {
                title,
                subtitle: subtitle.trim().to_string(),
                user: as_str(&s["friendly_name"])
                    .or_else(|| as_str(&s["user"]))
                    .unwrap_or("Someone")
                    .to_string(),
                player: as_str(&s["player"])
                    .or_else(|| as_str(&s["product"]))
                    .unwrap_or("")
                    .to_string(),
                progress_pct: as_u64(&s["progress_percent"]).unwrap_or(0).min(100) as u8,
                decision: decision.to_string(),
                bandwidth_kbps: as_u64(&s["bandwidth"]).map(|b| b as u32),
                elapsed_s: as_u64(&s["view_offset"]).map(|ms| ms / 1000),
                duration_s: as_u64(&s["duration"]).map(|ms| ms / 1000),
                state: as_str(&s["state"]).unwrap_or("playing").to_string(),
            }
        })
        .collect()
}

/// Turn Tautulli's `get_history` data into recent plays, newest first.
pub fn parse_history(data: &Value) -> Vec<HistoryItem> {
    let rows = data["data"].as_array().cloned().unwrap_or_default();
    rows.iter()
        .filter_map(|r| {
            let when = as_u64(&r["stopped"])
                .filter(|t| *t > 0)
                .or_else(|| as_u64(&r["date"]))?;
            let watched_at: DateTime<Utc> = Utc.timestamp_opt(when as i64, 0).single()?;
            Some(HistoryItem {
                title: as_str(&r["full_title"])
                    .or_else(|| as_str(&r["title"]))
                    .unwrap_or("")
                    .to_string(),
                user: as_str(&r["friendly_name"])
                    .or_else(|| as_str(&r["user"]))
                    .unwrap_or("")
                    .to_string(),
                player: as_str(&r["player"]).unwrap_or("").to_string(),
                watched_at,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_activity() {
        let data = json!({"stream_count": "2", "sessions": [
            {"media_type": "movie", "title": "Nosferatu", "year": "1922", "friendly_name": "Jason",
             "player": "Living Room TV", "progress_percent": "62", "transcode_decision": "direct play",
             "bandwidth": "8200", "view_offset": "3490000", "duration": "5640000", "state": "playing"},
            {"media_type": "episode", "grandparent_title": "The Twilight Zone", "title": "Time Enough at Last",
             "parent_media_index": "1", "media_index": 8, "user": "guest", "product": "Plex for iOS",
             "progress_percent": 18, "transcode_decision": "transcode", "state": "paused"}
        ]});
        let s = parse_activity(&data);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].title, "Nosferatu");
        assert_eq!(s[0].subtitle, "1922");
        assert_eq!(s[0].decision, "Direct play");
        assert_eq!(s[0].elapsed_s, Some(3490));
        assert_eq!(s[0].bandwidth_kbps, Some(8200));
        assert_eq!(s[1].title, "The Twilight Zone");
        assert_eq!(s[1].subtitle, "S1·E8 Time Enough at Last");
        assert_eq!(s[1].user, "guest");
        assert_eq!(s[1].player, "Plex for iOS");
        assert_eq!(s[1].decision, "Transcode");
        assert_eq!(s[1].state, "paused");
    }

    #[test]
    fn parses_history() {
        let data = json!({"recordsTotal": 2, "data": [
            {"full_title": "The General", "friendly_name": "Jason", "player": "Office PC", "date": 1764700000, "stopped": 1764705000},
            {"full_title": "Metropolis", "user": "guest", "player": "iPad", "date": "1764600000", "stopped": 0}
        ]});
        let h = parse_history(&data);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].watched_at.timestamp(), 1764705000);
        assert_eq!(h[1].watched_at.timestamp(), 1764600000);
        assert_eq!(h[1].user, "guest");
    }
}
