use crate::browser_cookies;
use crate::streaming;
use crate::temp_video_cache::{TempQualityOption, build_quality_options_from_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const VOD_CACHE_TTL: Duration = Duration::from_secs(2 * 60 * 60);
const LIVE_CACHE_TTL: Duration = Duration::from_secs(15 * 60);
const KICK_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CachedStreamEntry {
    pub original_url: String,
    pub title: Option<String>,
    pub is_live: Option<bool>,
    pub resolved_url: Option<String>,
    pub audio_url: Option<String>,
    pub user_agent: Option<String>,
    #[serde(skip)]
    pub temp_options: Option<Vec<TempQualityOption>>,
    #[serde(skip, default = "Instant::now")]
    pub cached_at: Instant,
}

impl CachedStreamEntry {
    pub fn is_fresh(&self) -> bool {
        let ttl = if self.is_live == Some(true) {
            LIVE_CACHE_TTL
        } else {
            VOD_CACHE_TTL
        };
        self.cached_at.elapsed() <= ttl
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedStreamUpdate {
    pub url: String,
    pub title: Option<String>,
    pub is_live: Option<bool>,
}

struct CacheInner {
    entries: HashMap<String, CachedStreamEntry>,
    in_flight: HashSet<String>,
    pending_updates: Vec<ResolvedStreamUpdate>,
}

pub struct StreamCache {
    cache_dir: PathBuf,
    inner: Arc<Mutex<CacheInner>>,
}

impl Default for StreamCache {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for StreamCache {
    fn drop(&mut self) {
        self.cleanup_all();
    }
}

fn hash_url(url: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in url.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

pub fn twitch_channel_from_url(url: &str) -> Option<String> {
    let host = streaming::stream_host_label(url)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if !host.contains("twitch.tv") || !streaming::is_likely_live_channel_url(url) {
        return None;
    }
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &trimmed[8..]
    } else if lower.starts_with("http://") {
        &trimmed[7..]
    } else {
        trimmed
    };
    let path_only = rest.split(['?', '#']).next().unwrap_or(rest);
    path_only
        .split('/')
        .skip(1)
        .find(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_ascii_lowercase())
}

pub fn kick_channel_from_url(url: &str) -> Option<String> {
    let host = streaming::stream_host_label(url)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if !host.contains("kick.com") || !streaming::is_likely_live_channel_url(url) {
        return None;
    }
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &trimmed[8..]
    } else if lower.starts_with("http://") {
        &trimmed[7..]
    } else {
        trimmed
    };
    let path_only = rest.split(['?', '#']).next().unwrap_or(rest);
    path_only
        .split('/')
        .skip(1)
        .find(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_ascii_lowercase())
}

impl StreamCache {
    pub fn new() -> Self {
        let cache_dir =
            std::env::temp_dir().join(format!("kynex_session_cache_{}", std::process::id()));
        let _ = fs::create_dir_all(&cache_dir);
        Self {
            cache_dir,
            inner: Arc::new(Mutex::new(CacheInner {
                entries: HashMap::new(),
                in_flight: HashSet::new(),
                pending_updates: Vec::new(),
            })),
        }
    }

    pub fn cleanup_all(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.entries.clear();
            guard.in_flight.clear();
            guard.pending_updates.clear();
        }
        if self.cache_dir.exists() {
            let _ = fs::remove_dir_all(&self.cache_dir);
        }
    }

    pub fn get_ready(&self, url: &str) -> Option<CachedStreamEntry> {
        let mut guard = self.inner.lock().ok()?;
        if let Some(entry) = guard.entries.get(url) {
            if entry.is_fresh() {
                return Some(entry.clone());
            }
            guard.entries.remove(url);
        }
        None
    }

    pub fn get_title(&self, url: &str) -> Option<String> {
        let guard = self.inner.lock().ok()?;
        guard.entries.get(url).and_then(|e| e.title.clone())
    }

    pub fn is_live_hint(&self, url: &str) -> Option<bool> {
        let guard = self.inner.lock().ok()?;
        guard.entries.get(url).and_then(|e| e.is_live)
    }

    pub fn invalidate(&self, url: &str) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.entries.remove(url);
        }
        let disk_path = self.cache_dir.join(format!("{}.json", hash_url(url)));
        let _ = fs::remove_file(disk_path);
    }

    pub fn poll_updates(&self) -> Vec<ResolvedStreamUpdate> {
        let Ok(mut guard) = self.inner.lock() else {
            return Vec::new();
        };
        std::mem::take(&mut guard.pending_updates)
    }

    pub fn prefetch_in_background(&self, url: &str, ytdl_format: &str) {
        if !streaming::is_stream_url(url) {
            return;
        }
        {
            let Ok(mut guard) = self.inner.lock() else {
                return;
            };
            if let Some(existing) = guard.entries.get(url) {
                if existing.is_fresh() {
                    return;
                }
            }
            if !guard.in_flight.insert(url.to_string()) {
                return;
            }
        }

        let url_owned = url.to_string();
        let format_owned = ytdl_format.to_string();
        let cache_dir = self.cache_dir.clone();
        let inner = Arc::clone(&self.inner);

        std::thread::spawn(move || {
            let resolved = resolve_url_with_ytdlp(&url_owned, &format_owned);

            if let Some(ref entry) = resolved {
                let _ = fs::create_dir_all(&cache_dir);
                let disk_path = cache_dir.join(format!("{}.json", hash_url(&url_owned)));
                if let Ok(json_str) = serde_json::to_string(entry) {
                    let _ = fs::write(disk_path, json_str);
                }
            }

            if let Ok(mut guard) = inner.lock() {
                guard.in_flight.remove(&url_owned);
                if let Some(entry) = resolved {
                    guard.pending_updates.push(ResolvedStreamUpdate {
                        url: url_owned.clone(),
                        title: entry.title.clone(),
                        is_live: entry.is_live,
                    });
                    guard.entries.insert(url_owned, entry);
                }
            }
        });
    }
}

fn resolve_kick_channel_direct(channel: &str, original_url: &str) -> Option<CachedStreamEntry> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(8))
        .build();

    for endpoint in [
        format!("https://kick.com/api/v2/channels/{channel}"),
        format!("https://kick.com/api/v1/channels/{channel}"),
    ] {
        let Ok(resp) = agent
            .get(&endpoint)
            .set("User-Agent", KICK_USER_AGENT)
            .set("Accept", "application/json")
            .set("Referer", "https://kick.com/")
            .set("Origin", "https://kick.com")
            .call()
        else {
            continue;
        };

        let Ok(text) = resp.into_string() else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<Value>(&text) else {
            continue;
        };

        let playback_url = json
            .get("playback_url")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            .map(str::to_string);

        let Some(resolved) = playback_url else {
            continue;
        };

        let session_title = json
            .get("livestream")
            .and_then(|ls| ls.get("session_title"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let username = json
            .get("user")
            .and_then(|u| u.get("username"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let title = match (username, session_title) {
            (Some(u), Some(t)) => Some(format!("{u} — {t}")),
            (Some(u), None) => Some(u),
            (None, Some(t)) => Some(t),
            (None, None) => Some(channel.to_string()),
        };

        let is_live = Some(json.get("livestream").is_some_and(|v| v.is_object()));

        return Some(CachedStreamEntry {
            original_url: original_url.to_string(),
            title,
            is_live,
            resolved_url: Some(resolved),
            audio_url: None,
            user_agent: Some(KICK_USER_AGENT.to_string()),
            temp_options: None,
            cached_at: Instant::now(),
        });
    }

    None
}

fn run_ytdlp_json(url: &str, ytdl_format: &str, cookie_arg: Option<&str>) -> Option<Value> {
    let mut cmd = Command::new("yt-dlp");
    cmd.args([
        "-J",
        "--no-playlist",
        "--no-warnings",
        "--socket-timeout",
        "10",
    ]);
    if !ytdl_format.trim().is_empty() {
        cmd.args(["-f", ytdl_format]);
    }
    if let Some(cookie) = cookie_arg {
        cmd.args(["--cookies-from-browser", cookie]);
    }
    cmd.arg(url);

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str::<Value>(&stdout).ok()
}

fn resolve_url_with_ytdlp(url: &str, ytdl_format: &str) -> Option<CachedStreamEntry> {
    if let Some(kick_slug) = kick_channel_from_url(url) {
        if let Some(direct) = resolve_kick_channel_direct(&kick_slug, url) {
            return Some(direct);
        }
    }

    let mut json_opt = run_ytdlp_json(url, ytdl_format, None);

    if json_opt.is_none() && streaming::needs_browser_cookies_fallback(url) {
        for cand in browser_cookies::detect_browser_candidates() {
            if let Some(parsed) = run_ytdlp_json(url, ytdl_format, Some(&cand.ytdl_spec)) {
                json_opt = Some(parsed);
                break;
            }
        }
    }

    let json = json_opt?;
    let title = json
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|t| streaming::is_meaningful_media_title(t, url))
        .map(str::to_string);

    let is_live = json.get("is_live").and_then(|v| v.as_bool());
    let user_agent = json
        .get("http_headers")
        .and_then(|h| h.get("User-Agent"))
        .and_then(|u| u.as_str())
        .map(str::to_string);

    let mut resolved_url: Option<String> = None;
    let mut audio_url: Option<String> = None;

    if let Some(req) = json.get("requested_formats").and_then(|v| v.as_array()) {
        for fmt in req {
            let fmt_url = fmt.get("url").and_then(|u| u.as_str()).map(str::to_string);
            let vcodec = fmt.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none");
            let acodec = fmt.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");
            if vcodec != "none" && resolved_url.is_none() {
                resolved_url = fmt_url;
            } else if acodec != "none" && vcodec == "none" && audio_url.is_none() {
                audio_url = fmt_url;
            }
        }
        if resolved_url.is_none() {
            resolved_url = req
                .first()
                .and_then(|f| f.get("url"))
                .and_then(|u| u.as_str())
                .map(str::to_string);
        }
    }

    if resolved_url.is_none() {
        resolved_url = json
            .get("manifest_url")
            .and_then(|u| u.as_str())
            .or_else(|| json.get("url").and_then(|u| u.as_str()))
            .map(str::to_string);
    }

    let temp_options = Some(build_quality_options_from_json(&json));

    Some(CachedStreamEntry {
        original_url: url.to_string(),
        title,
        is_live,
        resolved_url,
        audio_url,
        user_agent,
        temp_options,
        cached_at: Instant::now(),
    })
}
