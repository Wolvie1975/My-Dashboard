//! Plex Media Server: status, libraries, what's playing and watch history,
//! all from its own API on the Fedora host.

use std::collections::HashMap;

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

/// What's playing right now.
pub async fn fetch_sessions(
    client: &reqwest::Client,
    base: &str,
    token: &str,
) -> Result<Vec<Stream>> {
    let base = base.trim_end_matches('/');
    let v = get_json(
        client
            .get(format!("{base}/status/sessions"))
            .header("X-Plex-Token", token),
    )
    .await
    .context("reading Plex sessions")?;
    Ok(parse_sessions(&v))
}

/// The last `length` plays, newest first, with account and device names
/// filled in. The names are best effort: if Plex won't list them, the plays
/// still show.
pub async fn fetch_history(
    client: &reqwest::Client,
    base: &str,
    token: &str,
    length: u32,
) -> Result<Vec<HistoryItem>> {
    let base = base.trim_end_matches('/');
    let get = |path: &str| {
        client
            .get(format!("{base}{path}"))
            .header("X-Plex-Token", token)
    };
    let history = get_json(
        get("/status/sessions/history/all?sort=viewedAt:desc")
            .header("X-Plex-Container-Start", "0")
            .header("X-Plex-Container-Size", length.to_string()),
    )
    .await
    .context("reading Plex watch history")?;
    let accounts = get_json(get("/accounts")).await.ok();
    let devices = get_json(get("/devices")).await.ok();
    let mut items = parse_history(
        &history,
        &names(accounts.as_ref(), "Account"),
        &names(devices.as_ref(), "Device"),
    );
    items.truncate(length as usize);
    Ok(items)
}

/// id -> name from Plex's `/accounts` or `/devices` list.
fn names(v: Option<&Value>, kind: &str) -> HashMap<u64, String> {
    v.and_then(|v| v["MediaContainer"][kind].as_array())
        .into_iter()
        .flatten()
        .filter_map(|e| Some((as_u64(&e["id"])?, as_str(&e["name"])?.to_string())))
        .collect()
}

/// Title and subtitle for an item: the show and episode for TV, the track
/// and artist for music, the title and year for everything else.
fn titles(m: &Value) -> (String, String) {
    let title = as_str(&m["title"]).unwrap_or("").to_string();
    let parent = as_str(&m["grandparentTitle"]).unwrap_or("").to_string();
    match as_str(&m["type"]).unwrap_or("") {
        "episode" => (
            parent,
            format!(
                "S{}·E{} {title}",
                as_u64(&m["parentIndex"]).unwrap_or(0),
                as_u64(&m["index"]).unwrap_or(0)
            ),
        ),
        "track" => (title, parent),
        _ => (
            title,
            as_u64(&m["year"])
                .map(|y| y.to_string())
                .unwrap_or_default(),
        ),
    }
}

/// The poster path for an item: the show's poster for an episode and the
/// album cover for a track, since those are what people recognise.
fn poster(m: &Value) -> Option<String> {
    let keys: &[&str] = match as_str(&m["type"]).unwrap_or("") {
        "episode" => &["grandparentThumb", "parentThumb", "thumb"],
        "track" => &["parentThumb", "thumb", "grandparentThumb"],
        _ => &["thumb"],
    };
    keys.iter()
        .find_map(|k| as_str(&m[*k]))
        .filter(|p| is_poster_path(p))
        .map(String::from)
}

/// Only Plex's own artwork paths may be fetched through the poster proxy.
pub fn is_poster_path(p: &str) -> bool {
    p.starts_with("/library/metadata/")
        && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'/')
}

/// Ask Plex for a poster scaled down to card size.
pub async fn fetch_poster(
    client: &reqwest::Client,
    base: &str,
    token: &str,
    path: &str,
) -> Result<(String, Vec<u8>)> {
    if !is_poster_path(path) {
        return Err(anyhow!("not a Plex artwork path"));
    }
    let base = base.trim_end_matches('/');
    let resp = client
        .get(format!("{base}/photo/:/transcode"))
        .query(&[
            ("width", "240"),
            ("height", "360"),
            ("minSize", "1"),
            ("upscale", "1"),
            ("url", path),
        ])
        .header("X-Plex-Token", token)
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(anyhow!("HTTP {status}"));
    }
    let mime = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .filter(|m| m.starts_with("image/"))
        .unwrap_or("image/jpeg")
        .to_string();
    Ok((mime, resp.bytes().await?.to_vec()))
}

/// Turn Plex's `/status/sessions` into streams.
pub fn parse_sessions(v: &Value) -> Vec<Stream> {
    let items = v["MediaContainer"]["Metadata"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    items
        .iter()
        .map(|m| {
            let (title, subtitle) = titles(m);
            let tc = &m["TranscodeSession"];
            let decision = if tc.is_null() {
                "Direct play"
            } else if as_str(&tc["videoDecision"]) == Some("transcode")
                || as_str(&tc["audioDecision"]) == Some("transcode")
            {
                "Transcode"
            } else {
                "Direct stream"
            };
            let elapsed_ms = as_u64(&m["viewOffset"]);
            let duration_ms = as_u64(&m["duration"]);
            let progress_pct = match (elapsed_ms, duration_ms) {
                (Some(e), Some(d)) if d > 0 => (e * 100 / d).min(100) as u8,
                _ => 0,
            };
            Stream {
                title,
                subtitle: subtitle.trim().to_string(),
                user: as_str(&m["User"]["title"]).unwrap_or("Someone").to_string(),
                player: as_str(&m["Player"]["title"])
                    .or_else(|| as_str(&m["Player"]["product"]))
                    .unwrap_or("")
                    .to_string(),
                progress_pct,
                decision: decision.to_string(),
                bandwidth_kbps: as_u64(&m["Session"]["bandwidth"]).map(|b| b as u32),
                elapsed_s: elapsed_ms.map(|ms| ms / 1000),
                duration_s: duration_ms.map(|ms| ms / 1000),
                state: as_str(&m["Player"]["state"])
                    .unwrap_or("playing")
                    .to_string(),
                poster: poster(m),
            }
        })
        .collect()
}

/// Turn Plex's watch history into recent plays, newest first.
pub fn parse_history(
    v: &Value,
    accounts: &HashMap<u64, String>,
    devices: &HashMap<u64, String>,
) -> Vec<HistoryItem> {
    let rows = v["MediaContainer"]["Metadata"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut items: Vec<HistoryItem> = rows
        .iter()
        .filter_map(|r| {
            let watched_at: DateTime<Utc> = Utc
                .timestamp_opt(as_u64(&r["viewedAt"])? as i64, 0)
                .single()?;
            let title = as_str(&r["title"]).unwrap_or("");
            let parent = as_str(&r["grandparentTitle"]);
            let title = match (as_str(&r["type"]).unwrap_or(""), parent) {
                ("episode" | "track", Some(p)) => format!("{p} - {title}"),
                _ => title.to_string(),
            };
            let lookup = |map: &HashMap<u64, String>, key: &str| {
                as_u64(&r[key])
                    .and_then(|id| map.get(&id).cloned())
                    .unwrap_or_default()
            };
            Some(HistoryItem {
                title,
                user: lookup(accounts, "accountID"),
                player: lookup(devices, "deviceID"),
                watched_at,
            })
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.watched_at));
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_sessions() {
        let v = json!({"MediaContainer": {"size": 3, "Metadata": [
            {"type": "movie", "title": "Nosferatu", "year": 1922, "viewOffset": 3490000, "duration": 5640000,
             "thumb": "/library/metadata/101/thumb/1700000000",
             "User": {"title": "Jason"}, "Player": {"title": "Living Room TV", "state": "playing"},
             "Session": {"bandwidth": 8200}},
            {"type": "episode", "grandparentTitle": "The Twilight Zone", "title": "Time Enough at Last",
             "parentIndex": 1, "index": "8", "viewOffset": 300000, "duration": 1500000,
             "thumb": "/library/metadata/202/thumb/1", "grandparentThumb": "/library/metadata/200/thumb/2",
             "User": {"title": "guest"}, "Player": {"product": "Plex for iOS", "state": "paused"},
             "TranscodeSession": {"videoDecision": "transcode", "audioDecision": "copy"}},
            {"type": "track", "title": "So What", "grandparentTitle": "Miles Davis",
             "User": {"title": "Jason"}, "Player": {"title": "Office PC", "state": "playing"},
             "TranscodeSession": {"videoDecision": "copy", "audioDecision": "copy"}}
        ]}});
        let s = parse_sessions(&v);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].title, "Nosferatu");
        assert_eq!(s[0].subtitle, "1922");
        assert_eq!(s[0].decision, "Direct play");
        assert_eq!(s[0].progress_pct, 61);
        assert_eq!(s[0].elapsed_s, Some(3490));
        assert_eq!(s[0].bandwidth_kbps, Some(8200));
        assert_eq!(s[1].title, "The Twilight Zone");
        assert_eq!(s[1].subtitle, "S1·E8 Time Enough at Last");
        assert_eq!(s[1].user, "guest");
        assert_eq!(s[1].player, "Plex for iOS");
        assert_eq!(s[1].decision, "Transcode");
        assert_eq!(s[1].progress_pct, 20);
        assert_eq!(s[1].state, "paused");
        assert_eq!(s[2].title, "So What");
        assert_eq!(s[2].subtitle, "Miles Davis");
        assert_eq!(s[2].decision, "Direct stream");
        assert_eq!(s[2].progress_pct, 0);
        assert_eq!(s[0].poster.as_deref(), Some("/library/metadata/101/thumb/1700000000"));
        assert_eq!(s[1].poster.as_deref(), Some("/library/metadata/200/thumb/2"));
        assert_eq!(s[2].poster, None);
    }

    #[test]
    fn poster_paths_are_checked() {
        assert!(is_poster_path("/library/metadata/5/thumb/17"));
        assert!(!is_poster_path("/library/metadata/5/../../accounts"));
        assert!(!is_poster_path("/accounts"));
        assert!(!is_poster_path("http://evil/library/metadata/1"));
        assert!(!is_poster_path("/library/metadata/1?X-Plex-Token=x"));
    }

    #[test]
    fn nothing_playing() {
        assert!(parse_sessions(&json!({"MediaContainer": {"size": 0}})).is_empty());
    }

    #[test]
    fn parses_history() {
        let v = json!({"MediaContainer": {"Metadata": [
            {"type": "movie", "title": "Metropolis", "viewedAt": "1764600000", "accountID": 2, "deviceID": 9},
            {"type": "episode", "grandparentTitle": "The Twilight Zone", "title": "The Lonely",
             "viewedAt": 1764705000, "accountID": 1, "deviceID": 5}
        ]}});
        let accounts = HashMap::from([(1, "Jason".to_string())]);
        let devices = HashMap::from([(5, "Office PC".to_string())]);
        let h = parse_history(&v, &accounts, &devices);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].title, "The Twilight Zone - The Lonely");
        assert_eq!(h[0].user, "Jason");
        assert_eq!(h[0].player, "Office PC");
        assert_eq!(h[1].title, "Metropolis");
        assert_eq!(h[1].watched_at.timestamp(), 1764600000);
        assert_eq!(h[1].user, "");
        assert_eq!(h[1].player, "");
    }

    #[test]
    fn reads_names() {
        let v = json!({"MediaContainer": {"Account": [{"id": 0, "name": ""}, {"id": 1, "name": "Jason"}]}});
        let n = names(Some(&v), "Account");
        assert_eq!(n.len(), 1);
        assert_eq!(n[&1], "Jason");
        assert!(names(None, "Device").is_empty());
    }
}
