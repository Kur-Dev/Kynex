use crate::ui::history_library_modal::LibraryEntry;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamerPlatform {
    Twitch,
    Kick,
}

impl StreamerPlatform {
    pub fn label(self) -> &'static str {
        match self {
            StreamerPlatform::Twitch => "Twitch",
            StreamerPlatform::Kick => "Kick",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ChannelLiveInfo {
    pub is_live: bool,
    pub channel_name: String,
    pub title: String,
    pub category: String,
    pub viewers: u64,
    pub stream_id: String,
}

#[derive(Clone, Debug)]
pub struct LiveNotification {
    pub target: String,
    pub channel_name: String,
    pub platform_label: &'static str,
    pub title: String,
    pub expires_at: Instant,
}

pub fn parse_streamer_channel(target: &str) -> Option<(StreamerPlatform, String)> {
    let trimmed = target.trim();
    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return None;
    };

    let path_only = rest.split(['?', '#']).next().unwrap_or(rest);
    let mut parts = path_only.split('/').filter(|s| !s.is_empty());
    let host = parts.next()?.split(':').next().unwrap_or("");
    let segs: Vec<&str> = parts.collect();
    let first = segs.first()?.trim();

    if first.is_empty()
        || matches!(
            first,
            "videos" | "directory" | "categories" | "browse" | "following" | "settings" | "search"
        )
    {
        return None;
    }

    if segs
        .iter()
        .any(|s| matches!(*s, "video" | "videos" | "clip" | "clips"))
    {
        return None;
    }

    if host.contains("twitch.tv") {
        Some((StreamerPlatform::Twitch, first.to_string()))
    } else if host.contains("kick.com") {
        Some((StreamerPlatform::Kick, first.to_string()))
    } else {
        None
    }
}

pub struct LiveMonitor {
    pub statuses: HashMap<String, ChannelLiveInfo>,
    pub checked_once: bool,
    pub checking: bool,
    last_check: Option<Instant>,
    rx: Option<Receiver<HashMap<String, ChannelLiveInfo>>>,
    notified_keys: HashSet<String>,
}

impl Default for LiveMonitor {
    fn default() -> Self {
        Self {
            statuses: HashMap::new(),
            checked_once: false,
            checking: false,
            last_check: None,
            rx: None,
            notified_keys: HashSet::new(),
        }
    }
}

impl LiveMonitor {
    pub fn request_refresh(&mut self, library: &[LibraryEntry]) {
        if self.checking {
            return;
        }
        let targets: Vec<(String, StreamerPlatform, String)> = library
            .iter()
            .filter_map(|entry| {
                parse_streamer_channel(&entry.target)
                    .map(|(plat, slug)| (entry.target.clone(), plat, slug))
            })
            .collect();

        if targets.is_empty() {
            self.checked_once = true;
            self.last_check = Some(Instant::now());
            return;
        }

        self.checking = true;
        self.last_check = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);

        std::thread::spawn(move || {
            let mut map = HashMap::new();
            for (target, plat, slug) in targets {
                let info = match plat {
                    StreamerPlatform::Twitch => fetch_twitch_channel_status(&slug),
                    StreamerPlatform::Kick => fetch_kick_channel_status(&slug),
                };
                if let Some(info) = info {
                    map.insert(target, info);
                }
            }
            let _ = tx.send(map);
        });
    }

    pub fn poll(
        &mut self,
        library: &[LibraryEntry],
        current_media_path: Option<&str>,
    ) -> (bool, Vec<LiveNotification>) {
        let mut updated = false;
        let mut notifications = Vec::new();

        if let Some(ref rx) = self.rx {
            if let Ok(new_map) = rx.try_recv() {
                self.statuses = new_map;
                self.checking = false;
                self.checked_once = true;
                self.rx = None;
                updated = true;

                for entry in library {
                    let Some((plat, slug)) = parse_streamer_channel(&entry.target) else {
                        continue;
                    };
                    let Some(info) = self.statuses.get(&entry.target) else {
                        continue;
                    };
                    let prefix = format!("{}::", entry.target);
                    if !info.is_live {
                        self.notified_keys.retain(|k| !k.starts_with(&prefix));
                        continue;
                    }
                    if !entry.notify_live {
                        continue;
                    }
                    if current_media_path == Some(entry.target.as_str()) {
                        continue;
                    }
                    let stream_key = if !info.stream_id.is_empty() {
                        info.stream_id.clone()
                    } else if !info.title.is_empty() {
                        info.title.clone()
                    } else {
                        "live".to_string()
                    };
                    let dedup_key = format!("{prefix}{stream_key}");
                    if self.notified_keys.insert(dedup_key) {
                        let channel_name = if !info.channel_name.trim().is_empty() {
                            info.channel_name.trim().to_string()
                        } else if !entry.title.trim().is_empty()
                            && !entry.title.contains("http://")
                            && !entry.title.contains("https://")
                        {
                            entry.title.trim().to_string()
                        } else {
                            slug
                        };
                        notifications.push(LiveNotification {
                            target: entry.target.clone(),
                            channel_name,
                            platform_label: plat.label(),
                            title: info.title.clone(),
                            expires_at: Instant::now() + Duration::from_secs(12),
                        });
                    }
                }
            }
        }

        let has_streamers = library
            .iter()
            .any(|e| parse_streamer_channel(&e.target).is_some());
        if has_streamers && !self.checking {
            let due = self
                .last_check
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(45));
            if due {
                self.request_refresh(library);
            }
        }

        (updated, notifications)
    }
}

fn fetch_twitch_channel_status(slug: &str) -> Option<ChannelLiveInfo> {
    let body = serde_json::json!({
        "query": "query($login: String!) { user(login: $login) { displayName stream { id title viewersCount game { name } } } }",
        "variables": { "login": slug }
    });
    let resp = ureq::post("https://gql.twitch.tv/gql")
        .set("Client-Id", "kimne78kx3ncx6brgo4mv6wki5h1ko")
        .set("Content-Type", "application/json")
        .timeout(Duration::from_secs(6))
        .send_json(body)
        .ok()?;
    let json = resp.into_json::<Value>().ok()?;
    let user = json.pointer("/data/user")?;
    if user.is_null() {
        return None;
    }
    let channel_name = user
        .get("displayName")
        .and_then(|v| v.as_str())
        .unwrap_or(slug)
        .trim()
        .to_string();
    let stream = user.get("stream").filter(|s| !s.is_null());
    if let Some(s) = stream {
        let stream_id = s
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let title = s
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let category = s
            .pointer("/game/name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let viewers = s.get("viewersCount").and_then(|v| v.as_u64()).unwrap_or(0);
        Some(ChannelLiveInfo {
            is_live: true,
            channel_name,
            title,
            category,
            viewers,
            stream_id,
        })
    } else {
        Some(ChannelLiveInfo {
            channel_name,
            ..ChannelLiveInfo::default()
        })
    }
}

fn curl_get_json(url: &str) -> Option<Value> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sL",
        "--max-time",
        "8",
        "-H",
        "Accept: application/json",
        "-H",
        "Referer: https://kick.com/",
        "-A",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36",
        url,
    ]);
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    serde_json::from_slice::<Value>(&out.stdout).ok()
}

fn parse_kick_channel_json(json: &Value, fallback_slug: &str) -> Option<ChannelLiveInfo> {
    if !json.is_object() {
        return None;
    }
    if json.get("id").is_none() && json.get("slug").is_none() && json.get("livestream").is_none() {
        return None;
    }
    let channel_name = json
        .pointer("/user/username")
        .or_else(|| json.get("slug"))
        .and_then(|v| v.as_str())
        .unwrap_or(fallback_slug)
        .trim()
        .to_string();
    let live = json.get("livestream").filter(|l| !l.is_null());
    if let Some(ls) = live {
        let stream_id = ls
            .get("id")
            .and_then(|v| {
                v.as_u64()
                    .map(|n| n.to_string())
                    .or_else(|| v.as_str().map(str::to_string))
            })
            .unwrap_or_default();
        let title = ls
            .get("session_title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let category = ls
            .pointer("/categories/0/name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let viewers = ls.get("viewer_count").and_then(|v| v.as_u64()).unwrap_or(0);
        Some(ChannelLiveInfo {
            is_live: true,
            channel_name,
            title,
            category,
            viewers,
            stream_id,
        })
    } else {
        Some(ChannelLiveInfo {
            channel_name,
            ..ChannelLiveInfo::default()
        })
    }
}

fn fetch_kick_channel_status_via_ytdlp(slug: &str) -> Option<ChannelLiveInfo> {
    let url = format!("https://kick.com/{slug}");
    let mut cmd = Command::new("yt-dlp");
    cmd.args([
        "--dump-single-json",
        "--no-warnings",
        "--skip-download",
        "--no-playlist",
        &url,
    ]);
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return Some(ChannelLiveInfo {
            channel_name: slug.to_string(),
            ..ChannelLiveInfo::default()
        });
    }
    let json = serde_json::from_slice::<Value>(&out.stdout).ok()?;
    let channel_name = json
        .get("uploader")
        .or_else(|| json.get("channel"))
        .and_then(|v| v.as_str())
        .unwrap_or(slug)
        .trim()
        .to_string();
    let is_live = json
        .get("is_live")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || json.get("live_status").and_then(|v| v.as_str()) == Some("is_live");
    if !is_live {
        return Some(ChannelLiveInfo {
            channel_name,
            ..ChannelLiveInfo::default()
        });
    }
    let stream_id = json
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let title = json
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let viewers = json
        .get("concurrent_view_count")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    Some(ChannelLiveInfo {
        is_live: true,
        channel_name,
        title,
        category: String::new(),
        viewers,
        stream_id,
    })
}

fn fetch_kick_channel_status(slug: &str) -> Option<ChannelLiveInfo> {
    let v2_url = format!("https://kick.com/api/v2/channels/{slug}");
    if let Some(json) = curl_get_json(&v2_url) {
        if let Some(info) = parse_kick_channel_json(&json, slug) {
            return Some(info);
        }
    }

    let v1_url = format!("https://kick.com/api/v1/channels/{slug}");
    if let Some(json) = curl_get_json(&v1_url) {
        if let Some(info) = parse_kick_channel_json(&json, slug) {
            return Some(info);
        }
    }

    fetch_kick_channel_status_via_ytdlp(slug)
}
