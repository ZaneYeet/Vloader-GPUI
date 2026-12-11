use std::collections::HashSet;

use serde_json::{json, Value};

use crate::binaries::resolve_tool_path;
use crate::process::spawn_hidden_command;
use crate::types::{format_duration, SearchFilter, SearchItem};

const INNERTUBE_SEARCH_URL: &str = "https://www.youtube.com/youtubei/v1/search?prettyPrint=false";

fn filter_params(filter: SearchFilter) -> Option<&'static str> {
    match filter {
        SearchFilter::All => None,
        SearchFilter::Videos => Some("EgIQAQ=="),
        SearchFilter::Live => Some("EgJAAQ=="),
        SearchFilter::Shorts => Some("EgIYAQ=="),
    }
}

pub async fn search_initial(
    query: &str,
    filter: SearchFilter,
    seen_ids: &mut HashSet<String>,
) -> Result<(Vec<SearchItem>, Option<String>), String> {
    let mut body = json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250101.00.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": query
    });
    if let Some(params) = filter_params(filter) {
        body["params"] = json!(params);
    }

    match innertube_post(&body).await {
        Ok(val) => {
            let parsed = parse_innertube_response(&val, filter, seen_ids);
            if !parsed.0.is_empty() || parsed.1.is_some() {
                return Ok(parsed);
            }
        }
        Err(_) => {}
    }

    // Automatic fallback to yt-dlp flat-playlist search
    ytdlp_search_fallback(query, filter, 1, 20, seen_ids).await
}

pub async fn search_more(
    continuation_token: &str,
    filter: SearchFilter,
    seen_ids: &mut HashSet<String>,
) -> Result<(Vec<SearchItem>, Option<String>), String> {
    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250101.00.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "continuation": continuation_token
    });
    let val = innertube_post(&body).await?;
    Ok(parse_innertube_response(&val, filter, seen_ids))
}

async fn innertube_post(body: &Value) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(INNERTUBE_SEARCH_URL)
        .header("Content-Type", "application/json")
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        )
        .json(body)
        .send()
        .await
        .map_err(|e| format!("Innertube request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Innertube HTTP {}", resp.status()));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Innertube JSON error: {e}"))
}

pub fn parse_innertube_response(
    root: &Value,
    filter: SearchFilter,
    seen_ids: &mut HashSet<String>,
) -> (Vec<SearchItem>, Option<String>) {
    let mut items = Vec::new();
    let mut continuation: Option<String> = None;
    collect_renderers(root, filter, seen_ids, &mut items, &mut continuation);
    (items, continuation)
}

fn item_matches_filter(item: &SearchItem, filter: SearchFilter) -> bool {
    match filter {
        SearchFilter::All => true,
        SearchFilter::Videos => !item.is_live && !item.is_short,
        SearchFilter::Live => item.is_live,
        SearchFilter::Shorts => item.is_short,
    }
}

fn collect_renderers(
    node: &Value,
    filter: SearchFilter,
    seen_ids: &mut HashSet<String>,
    items: &mut Vec<SearchItem>,
    continuation: &mut Option<String>,
) {
    match node {
        Value::Object(map) => {
            if let Some(vr) = map.get("videoRenderer") {
                if let Some(item) = parse_video_renderer(vr) {
                    if item_matches_filter(&item, filter) && seen_ids.insert(item.id.clone()) {
                        items.push(item);
                    }
                }
            }
            if let Some(sl) = map.get("shortsLockupViewModel") {
                if let Some(item) = parse_shorts_lockup(sl) {
                    if item_matches_filter(&item, filter) && seen_ids.insert(item.id.clone()) {
                        items.push(item);
                    }
                }
            }
            if let Some(ri) = map.get("reelItemRenderer") {
                if let Some(item) = parse_reel_item(ri) {
                    if item_matches_filter(&item, filter) && seen_ids.insert(item.id.clone()) {
                        items.push(item);
                    }
                }
            }
            if continuation.is_none() {
                if let Some(cmd) = map
                    .get("continuationItemRenderer")
                    .and_then(|c| c.get("continuationEndpoint"))
                    .and_then(|e| e.get("continuationCommand"))
                    .and_then(|c| c.get("token"))
                    .and_then(|t| t.as_str())
                {
                    *continuation = Some(cmd.to_string());
                }
            }
            for v in map.values() {
                collect_renderers(v, filter, seen_ids, items, continuation);
            }
        }
        Value::Array(arr) => {
            for v in arr {
                collect_renderers(v, filter, seen_ids, items, continuation);
            }
        }
        _ => {}
    }
}

fn read_text(val: Option<&Value>) -> String {
    let Some(v) = val else {
        return String::new();
    };
    if let Some(s) = v.get("simpleText").and_then(|x| x.as_str()) {
        return s.to_string();
    }
    if let Some(runs) = v.get("runs").and_then(|x| x.as_array()) {
        return runs
            .iter()
            .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("");
    }
    String::new()
}

fn parse_duration_text(text: &str) -> u64 {
    let parts: Vec<u64> = text
        .trim()
        .split(':')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect();
    match parts.as_slice() {
        [m, s] => m * 60 + s,
        [h, m, s] => h * 3600 + m * 60 + s,
        _ => 0,
    }
}

fn parse_video_renderer(vr: &Value) -> Option<SearchItem> {
    let id = vr.get("videoId")?.as_str()?.to_string();
    let title = read_text(vr.get("title"));
    if title.is_empty() {
        return None;
    }

    let thumbnail_url = vr
        .get("thumbnail")
        .and_then(|t| t.get("thumbnails"))
        .and_then(|a| a.as_array())
        .and_then(|a| a.last())
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));

    let duration_text = read_text(vr.get("lengthText"));
    let is_live = duration_text.is_empty()
        && vr
            .get("badges")
            .and_then(|b| b.as_array())
            .map(|arr| {
                arr.iter().any(|b| {
                    b.pointer("/metadataBadgeRenderer/style")
                        .and_then(|s| s.as_str())
                        .map(|s| s.contains("LIVE"))
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false);

    let nav_url = vr
        .pointer("/navigationEndpoint/commandMetadata/webCommandMetadata/url")
        .and_then(|u| u.as_str())
        .unwrap_or("");
    let has_reel_endpoint = vr.pointer("/navigationEndpoint/reelWatchEndpoint").is_some();
    let duration_sec = parse_duration_text(&duration_text);
    let is_short = has_reel_endpoint
        || nav_url.contains("/shorts/")
        || (duration_sec > 0 && duration_sec <= 60);
    let channel = read_text(vr.get("ownerText"))
        .trim()
        .to_string();
    let views_text = read_text(vr.get("shortViewCountText"));

    let url = if is_short {
        format!("https://www.youtube.com/shorts/{id}")
    } else {
        format!("https://www.youtube.com/watch?v={id}")
    };

    Some(SearchItem {
        url,
        id,
        title,
        thumbnail_url,
        duration_text: if is_live {
            "LIVE".to_string()
        } else if is_short && duration_text.is_empty() {
            "SHORT".to_string()
        } else {
            duration_text
        },
        duration_sec,
        channel,
        views_text,
        is_live,
        is_short,
    })
}

fn parse_shorts_lockup(sl: &Value) -> Option<SearchItem> {
    let id = sl
        .pointer("/onTap/innertubeCommand/reelWatchEndpoint/videoId")
        .and_then(|v| v.as_str())
        .or_else(|| {
            sl.get("entityId")
                .and_then(|v| v.as_str())
                .and_then(|s| s.strip_prefix("shorts-shelf-item-"))
        })?
        .to_string();

    let title = sl
        .pointer("/overlayMetadata/primaryText/content")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            sl.get("accessibilityText")
                .and_then(|v| v.as_str())
                .map(|s| s.split(" - play Short").next().unwrap_or(s).trim().to_string())
        })?;

    if title.is_empty() {
        return None;
    }

    let thumbnail_url = sl
        .pointer("/thumbnailViewModel/thumbnailViewModel/image/sources")
        .or_else(|| sl.pointer("/onTap/innertubeCommand/reelWatchEndpoint/thumbnail/thumbnails"))
        .and_then(|a| a.as_array())
        .and_then(|a| a.last())
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));

    let views_text = sl
        .pointer("/overlayMetadata/secondRow/metadataParts/0/text/content")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    Some(SearchItem {
        url: format!("https://www.youtube.com/shorts/{id}"),
        id,
        title,
        thumbnail_url,
        duration_text: "SHORT".to_string(),
        duration_sec: 0,
        channel: String::new(),
        views_text,
        is_live: false,
        is_short: true,
    })
}

fn parse_reel_item(ri: &Value) -> Option<SearchItem> {
    let id = ri.get("videoId")?.as_str()?.to_string();
    let title = read_text(ri.get("headline"));
    if title.is_empty() {
        return None;
    }
    let thumbnail_url = ri
        .pointer("/thumbnail/thumbnails")
        .and_then(|a| a.as_array())
        .and_then(|a| a.last())
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
    let views_text = read_text(ri.get("viewCountText"));

    Some(SearchItem {
        url: format!("https://www.youtube.com/shorts/{id}"),
        id,
        title,
        thumbnail_url,
        duration_text: "SHORT".to_string(),
        duration_sec: 0,
        channel: String::new(),
        views_text,
        is_live: false,
        is_short: true,
    })
}

async fn ytdlp_search_fallback(
    query: &str,
    filter: SearchFilter,
    start: usize,
    end: usize,
    seen_ids: &mut HashSet<String>,
) -> Result<(Vec<SearchItem>, Option<String>), String> {
    let Some(yt_dlp) = resolve_tool_path("yt-dlp") else {
        return Err("yt-dlp.exe not found for fallback search".to_string());
    };
    let mut cmd = spawn_hidden_command(&yt_dlp);
    cmd.args([
        "--flat-playlist",
        "--dump-single-json",
        "--no-warnings",
        "--playlist-start",
        &start.to_string(),
        "--playlist-end",
        &end.to_string(),
        &format!("ytsearch{end}:{query}"),
    ]);
    let out = cmd
        .output()
        .await
        .map_err(|e| format!("yt-dlp fallback failed: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }
    let val: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let mut items = Vec::new();
    if let Some(entries) = val.get("entries").and_then(|e| e.as_array()) {
        for entry in entries {
            let Some(id) = entry.get("id").and_then(|x| x.as_str()) else {
                continue;
            };
            if !seen_ids.insert(id.to_string()) {
                continue;
            }
            let title = entry
                .get("title")
                .and_then(|x| x.as_str())
                .unwrap_or("Untitled")
                .to_string();
            let duration_sec = entry
                .get("duration")
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0) as u64;
            let is_live = entry
                .get("is_live")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let channel = entry
                .get("uploader")
                .or_else(|| entry.get("channel"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let is_short = duration_sec > 0 && duration_sec <= 60;
            let item = SearchItem {
                id: id.to_string(),
                title,
                url: if is_short {
                    format!("https://www.youtube.com/shorts/{id}")
                } else {
                    format!("https://www.youtube.com/watch?v={id}")
                },
                thumbnail_url: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
                duration_text: if is_live {
                    "LIVE".to_string()
                } else {
                    format_duration(duration_sec)
                },
                duration_sec,
                channel,
                views_text: String::new(),
                is_live,
                is_short,
            };
            if item_matches_filter(&item, filter) {
                items.push(item);
            }
        }
    }
    Ok((items, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_innertube_parse_pagination_and_dedup() {
        let sample = json!({
            "contents": {
                "twoColumnSearchResultsRenderer": {
                    "primaryContents": {
                        "sectionListRenderer": {
                            "contents": [
                                {
                                    "itemSectionRenderer": {
                                        "contents": [
                                            {
                                                "videoRenderer": {
                                                    "videoId": "abc123",
                                                    "title": { "runs": [{ "text": "Rust GPUI 3D" }] },
                                                    "lengthText": { "simpleText": "12:34" },
                                                    "ownerText": { "runs": [{ "text": "Vloader" }] },
                                                    "shortViewCountText": { "simpleText": "10K views" }
                                                }
                                            },
                                            {
                                                "videoRenderer": {
                                                    "videoId": "abc123",
                                                    "title": { "runs": [{ "text": "Duplicate" }] },
                                                    "lengthText": { "simpleText": "1:00" }
                                                }
                                            }
                                        ]
                                    }
                                },
                                {
                                    "continuationItemRenderer": {
                                        "continuationEndpoint": {
                                            "continuationCommand": {
                                                "token": "NEXT_PAGE_TOKEN_XYZ"
                                            }
                                        }
                                    }
                                }
                            ]
                        }
                    }
                }
            }
        });
        let mut seen = HashSet::new();
        let (items, token) = parse_innertube_response(&sample, SearchFilter::All, &mut seen);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "abc123");
        assert_eq!(items[0].duration_sec, 12 * 60 + 34);
        assert_eq!(token.as_deref(), Some("NEXT_PAGE_TOKEN_XYZ"));
    }

    #[test]
    fn test_shorts_and_all_filters() {
        let sample = json!({
            "contents": [
                {
                    "videoRenderer": {
                        "videoId": "vid_long",
                        "title": { "runs": [{ "text": "Long Video" }] },
                        "lengthText": { "simpleText": "10:00" }
                    }
                },
                {
                    "shortsLockupViewModel": {
                        "entityId": "shorts-shelf-item-short_1",
                        "onTap": {
                            "innertubeCommand": {
                                "reelWatchEndpoint": {
                                    "videoId": "short_1"
                                }
                            }
                        },
                        "overlayMetadata": {
                            "primaryText": { "content": "Cool Short" },
                            "secondRow": {
                                "metadataParts": [{ "text": { "content": "91K views" } }]
                            }
                        }
                    }
                }
            ]
        });

        let mut seen_all = HashSet::new();
        let (all_items, _) = parse_innertube_response(&sample, SearchFilter::All, &mut seen_all);
        assert_eq!(all_items.len(), 2);

        let mut seen_videos = HashSet::new();
        let (video_items, _) = parse_innertube_response(&sample, SearchFilter::Videos, &mut seen_videos);
        assert_eq!(video_items.len(), 1);
        assert_eq!(video_items[0].id, "vid_long");

        let mut seen_shorts = HashSet::new();
        let (short_items, _) = parse_innertube_response(&sample, SearchFilter::Shorts, &mut seen_shorts);
        assert_eq!(short_items.len(), 1);
        assert_eq!(short_items[0].id, "short_1");
        assert!(short_items[0].is_short);
        assert_eq!(short_items[0].url, "https://www.youtube.com/shorts/short_1");
    }
}
