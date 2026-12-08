use crate::browser_cookies;
use crate::streaming;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MAX_CHAT_MESSAGES: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatSegment {
    Text(String),
    Emote { key: String, name: String },
}

#[derive(Clone, Debug)]
pub struct ThirdPartyEmote {
    pub key: String,
    pub url: String,
}

pub type ThirdPartyEmoteMap = HashMap<String, ThirdPartyEmote>;

pub fn parse_kick_chat_segments(text: &str) -> Vec<ChatSegment> {
    let mut out = Vec::new();
    let mut rest = text;

    while let Some(start) = rest.find("[emote:") {
        if start > 0 {
            out.push(ChatSegment::Text(rest[..start].to_string()));
        }
        let after_prefix = &rest[start + 7..];
        if let Some(end) = after_prefix.find(']') {
            let inner = &after_prefix[..end];
            if let Some((id, name)) = inner.split_once(':') {
                let id_clean = id.trim();
                let name_clean = name.trim();
                if !id_clean.is_empty()
                    && id_clean.chars().all(|c| c.is_ascii_digit())
                    && !name_clean.is_empty()
                {
                    out.push(ChatSegment::Emote {
                        key: format!("kick_{id_clean}"),
                        name: name_clean.to_string(),
                    });
                    rest = &after_prefix[end + 1..];
                    continue;
                }
            }
        }
        out.push(ChatSegment::Text("[".to_string()));
        rest = &rest[start + 1..];
    }

    if !rest.is_empty() {
        out.push(ChatSegment::Text(rest.to_string()));
    }
    out
}

fn split_text_with_third_party_emotes(
    text: &str,
    tp_map: &ThirdPartyEmoteMap,
    out: &mut Vec<ChatSegment>,
) -> Vec<(String, String)> {
    let mut to_fetch = Vec::new();
    if tp_map.is_empty() {
        if !text.is_empty() {
            out.push(ChatSegment::Text(text.to_string()));
        }
        return to_fetch;
    }

    let mut cur_text = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(ch) = rest.chars().next() {
            if ch.is_whitespace() {
                cur_text.push(ch);
                rest = &rest[ch.len_utf8()..];
                continue;
            }
        }
        let end_idx = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let word = &rest[..end_idx];
        let trimmed_word = word.trim_matches(|c: char| matches!(c, ',' | '.' | '!' | '?'));
        let lookup = if tp_map.contains_key(word) {
            Some(word)
        } else if !trimmed_word.is_empty() && tp_map.contains_key(trimmed_word) {
            Some(trimmed_word)
        } else {
            None
        };

        if let Some(matched) = lookup {
            if !cur_text.is_empty() {
                out.push(ChatSegment::Text(std::mem::take(&mut cur_text)));
            }
            let tp = &tp_map[matched];
            out.push(ChatSegment::Emote {
                key: tp.key.clone(),
                name: matched.to_string(),
            });
            to_fetch.push((tp.key.clone(), tp.url.clone()));
            if matched != word {
                let suffix = &word[matched.len()..];
                if !suffix.is_empty() {
                    cur_text.push_str(suffix);
                }
            }
        } else {
            cur_text.push_str(word);
        }
        rest = &rest[end_idx..];
    }

    if !cur_text.is_empty() {
        out.push(ChatSegment::Text(cur_text));
    }
    to_fetch
}

pub fn parse_twitch_chat_segments(
    text: &str,
    emotes_tag: &str,
    tp_map: &ThirdPartyEmoteMap,
) -> (Vec<ChatSegment>, Vec<(String, String)>) {
    let mut tp_to_fetch = Vec::new();
    if emotes_tag.trim().is_empty() {
        let mut out = Vec::new();
        tp_to_fetch.extend(split_text_with_third_party_emotes(text, tp_map, &mut out));
        if out.is_empty() {
            out.push(ChatSegment::Text(text.to_string()));
        }
        return (out, tp_to_fetch);
    }

    let chars: Vec<char> = text.chars().collect();
    let mut spans: Vec<(usize, usize, String)> = Vec::new();

    for entry in emotes_tag.split('/') {
        let Some((id_part, ranges_part)) = entry.split_once(':') else {
            continue;
        };
        let emote_id = id_part.trim();
        if emote_id.is_empty() {
            continue;
        }
        for range in ranges_part.split(',') {
            let Some((s_str, e_str)) = range.split_once('-') else {
                continue;
            };
            if let (Ok(s), Ok(e)) = (s_str.trim().parse::<usize>(), e_str.trim().parse::<usize>()) {
                if s <= e && e < chars.len() {
                    spans.push((s, e, emote_id.to_string()));
                }
            }
        }
    }

    if spans.is_empty() {
        let mut out = Vec::new();
        tp_to_fetch.extend(split_text_with_third_party_emotes(text, tp_map, &mut out));
        if out.is_empty() {
            out.push(ChatSegment::Text(text.to_string()));
        }
        return (out, tp_to_fetch);
    }

    spans.sort_by_key(|(s, _, _)| *s);

    let mut out = Vec::new();
    let mut pos = 0usize;

    for (s, e, id) in spans {
        if s < pos {
            continue;
        }
        if s > pos {
            let chunk: String = chars[pos..s].iter().collect();
            if !chunk.is_empty() {
                tp_to_fetch.extend(split_text_with_third_party_emotes(&chunk, tp_map, &mut out));
            }
        }
        let name: String = chars[s..=e].iter().collect();
        out.push(ChatSegment::Emote {
            key: format!("tw_{id}"),
            name,
        });
        pos = e + 1;
    }

    if pos < chars.len() {
        let tail: String = chars[pos..].iter().collect();
        if !tail.is_empty() {
            tp_to_fetch.extend(split_text_with_third_party_emotes(&tail, tp_map, &mut out));
        }
    }

    if out.is_empty() {
        out.push(ChatSegment::Text(text.to_string()));
    }
    (out, tp_to_fetch)
}

#[derive(Clone, Debug)]
enum EmoteEntry {
    Pending,
    Ready(PathBuf),
    Failed,
}

fn detect_image_ext(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"GIF8") {
        "gif"
    } else if bytes.starts_with(b"\x89PNG") {
        "png"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "jpg"
    } else {
        "png"
    }
}

fn fetch_emote_bytes(url: &str, referer: Option<&str>) -> Option<Vec<u8>> {
    let mut req = ureq::get(url)
        .set(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .timeout(Duration::from_secs(6));
    if let Some(ref_url) = referer {
        req = req.set("Referer", ref_url);
    }
    let resp = req.call().ok()?;
    let mut bytes = Vec::new();
    resp.into_reader().read_to_end(&mut bytes).ok()?;
    if bytes.is_empty() || bytes.starts_with(b"<") {
        return None;
    }
    Some(bytes)
}

fn fetch_json_url(url: &str) -> Option<Value> {
    let resp = ureq::get(url)
        .set(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .timeout(Duration::from_secs(6))
        .call()
        .ok()?;
    resp.into_json::<Value>().ok()
}

fn load_twitch_third_party_emotes(room_id: &str, target: &Arc<Mutex<ThirdPartyEmoteMap>>) {
    let mut collected = HashMap::new();

    // 1) 7TV Global + Channel (3x para renderizado nítido a 64x64px)
    if let Some(json) = fetch_json_url("https://7tv.io/v3/emote-sets/global") {
        if let Some(emotes) = json.get("emotes").and_then(|v| v.as_array()) {
            for em in emotes {
                if let (Some(id), Some(name)) = (
                    em.get("id").and_then(|v| v.as_str()),
                    em.get("name").and_then(|v| v.as_str()),
                ) {
                    collected.insert(
                        name.to_string(),
                        ThirdPartyEmote {
                            key: format!("7tv_{id}"),
                            url: format!("https://cdn.7tv.app/emote/{id}/3x.webp"),
                        },
                    );
                }
            }
        }
    }
    if let Some(json) = fetch_json_url(&format!("https://7tv.io/v3/users/twitch/{room_id}")) {
        if let Some(emotes) = json.pointer("/emote_set/emotes").and_then(|v| v.as_array()) {
            for em in emotes {
                if let (Some(id), Some(name)) = (
                    em.get("id").and_then(|v| v.as_str()),
                    em.get("name").and_then(|v| v.as_str()),
                ) {
                    collected.insert(
                        name.to_string(),
                        ThirdPartyEmote {
                            key: format!("7tv_{id}"),
                            url: format!("https://cdn.7tv.app/emote/{id}/3x.webp"),
                        },
                    );
                }
            }
        }
    }

    // 2) BetterTTV Global + Channel (3x para renderizado nítido a 64x64px)
    if let Some(json) = fetch_json_url("https://api.betterttv.net/3/cached/emotes/global") {
        if let Some(arr) = json.as_array() {
            for em in arr {
                if let (Some(id), Some(code)) = (
                    em.get("id").and_then(|v| v.as_str()),
                    em.get("code").and_then(|v| v.as_str()),
                ) {
                    collected.insert(
                        code.to_string(),
                        ThirdPartyEmote {
                            key: format!("bttv_{id}"),
                            url: format!("https://cdn.betterttv.net/emote/{id}/3x"),
                        },
                    );
                }
            }
        }
    }
    if let Some(json) = fetch_json_url(&format!(
        "https://api.betterttv.net/3/cached/users/twitch/{room_id}"
    )) {
        for section in ["channelEmotes", "sharedEmotes"] {
            if let Some(arr) = json.get(section).and_then(|v| v.as_array()) {
                for em in arr {
                    if let (Some(id), Some(code)) = (
                        em.get("id").and_then(|v| v.as_str()),
                        em.get("code").and_then(|v| v.as_str()),
                    ) {
                        collected.insert(
                            code.to_string(),
                            ThirdPartyEmote {
                                key: format!("bttv_{id}"),
                                url: format!("https://cdn.betterttv.net/emote/{id}/3x"),
                            },
                        );
                    }
                }
            }
        }
    }

    // 3) FrankerFaceZ Channel (prioriza 4x, luego 2x = 64px)
    if let Some(json) = fetch_json_url(&format!(
        "https://api.frankerfacez.com/v1/room/id/{room_id}"
    )) {
        if let Some(sets) = json.get("sets").and_then(|v| v.as_object()) {
            for (_set_id, set_val) in sets {
                if let Some(arr) = set_val.get("emoticons").and_then(|v| v.as_array()) {
                    for em in arr {
                        if let (Some(id), Some(name)) = (
                            em.get("id").and_then(|v| v.as_u64()),
                            em.get("name").and_then(|v| v.as_str()),
                        ) {
                            let url = em
                                .pointer("/urls/4")
                                .or_else(|| em.pointer("/urls/2"))
                                .or_else(|| em.pointer("/urls/1"))
                                .and_then(|v| v.as_str())
                                .map(|u| {
                                    if u.starts_with("//") {
                                        format!("https:{u}")
                                    } else {
                                        u.to_string()
                                    }
                                })
                                .unwrap_or_else(|| {
                                    format!("https://cdn.frankerfacez.com/emote/{id}/2")
                                });
                            collected.insert(
                                name.to_string(),
                                ThirdPartyEmote {
                                    key: format!("ffz_{id}"),
                                    url,
                                },
                            );
                        }
                    }
                }
            }
        }
    }

    if let Ok(mut guard) = target.lock() {
        *guard = collected;
    }
}

fn queue_kick_emotes(
    segments: &[ChatSegment],
    emote_cache: &Arc<Mutex<HashMap<String, EmoteEntry>>>,
    emote_dir: &PathBuf,
) {
    for seg in segments {
        let ChatSegment::Emote { key, .. } = seg else {
            continue;
        };
        let Some(raw_id) = key.strip_prefix("kick_") else {
            continue;
        };
        let should_fetch = {
            let Ok(mut guard) = emote_cache.lock() else {
                continue;
            };
            if guard.contains_key(key) {
                false
            } else {
                guard.insert(key.clone(), EmoteEntry::Pending);
                true
            }
        };
        if !should_fetch {
            continue;
        }

        let key_owned = key.clone();
        let id_owned = raw_id.to_string();
        let cache_clone = Arc::clone(emote_cache);
        let dir_clone = emote_dir.clone();
        std::thread::spawn(move || {
            let url = format!("https://files.kick.com/emotes/{id_owned}/fullsize");
            let fetched = fetch_emote_bytes(&url, Some("https://kick.com/")).and_then(|bytes| {
                let ext = detect_image_ext(&bytes);
                let _ = fs::create_dir_all(&dir_clone);
                let path = dir_clone.join(format!("{key_owned}.{ext}"));
                fs::write(&path, &bytes).ok()?;
                Some(path)
            });

            if let Ok(mut guard) = cache_clone.lock() {
                match fetched {
                    Some(path) => {
                        guard.insert(key_owned, EmoteEntry::Ready(path));
                    }
                    None => {
                        guard.insert(key_owned, EmoteEntry::Failed);
                    }
                }
            }
        });
    }
}

fn queue_twitch_emotes(
    segments: &[ChatSegment],
    tp_to_fetch: &[(String, String)],
    emote_cache: &Arc<Mutex<HashMap<String, EmoteEntry>>>,
    emote_dir: &PathBuf,
) {
    for seg in segments {
        let ChatSegment::Emote { key, .. } = seg else {
            continue;
        };
        let Some(raw_id) = key.strip_prefix("tw_") else {
            continue;
        };
        let should_fetch = {
            let Ok(mut guard) = emote_cache.lock() else {
                continue;
            };
            if guard.contains_key(key) {
                false
            } else {
                guard.insert(key.clone(), EmoteEntry::Pending);
                true
            }
        };
        if !should_fetch {
            continue;
        }

        let key_owned = key.clone();
        let id_owned = raw_id.to_string();
        let cache_clone = Arc::clone(emote_cache);
        let dir_clone = emote_dir.clone();
        std::thread::spawn(move || {
            let url_3x =
                format!("https://static-cdn.jtvnw.net/emoticons/v2/{id_owned}/default/dark/3.0");
            let url_2x =
                format!("https://static-cdn.jtvnw.net/emoticons/v2/{id_owned}/default/dark/2.0");
            let url_1x =
                format!("https://static-cdn.jtvnw.net/emoticons/v2/{id_owned}/default/dark/1.0");
            let bytes_opt = fetch_emote_bytes(&url_3x, None)
                .or_else(|| fetch_emote_bytes(&url_2x, None))
                .or_else(|| fetch_emote_bytes(&url_1x, None));

            let fetched = bytes_opt.and_then(|bytes| {
                let ext = detect_image_ext(&bytes);
                let _ = fs::create_dir_all(&dir_clone);
                let path = dir_clone.join(format!("{key_owned}.{ext}"));
                fs::write(&path, &bytes).ok()?;
                Some(path)
            });

            if let Ok(mut guard) = cache_clone.lock() {
                match fetched {
                    Some(path) => {
                        guard.insert(key_owned, EmoteEntry::Ready(path));
                    }
                    None => {
                        guard.insert(key_owned, EmoteEntry::Failed);
                    }
                }
            }
        });
    }

    for (key, url) in tp_to_fetch {
        let should_fetch = {
            let Ok(mut guard) = emote_cache.lock() else {
                continue;
            };
            if guard.contains_key(key) {
                false
            } else {
                guard.insert(key.clone(), EmoteEntry::Pending);
                true
            }
        };
        if !should_fetch {
            continue;
        }

        let key_owned = key.clone();
        let url_owned = url.clone();
        let cache_clone = Arc::clone(emote_cache);
        let dir_clone = emote_dir.clone();
        std::thread::spawn(move || {
            let fetched = fetch_emote_bytes(&url_owned, None).and_then(|bytes| {
                let ext = detect_image_ext(&bytes);
                let _ = fs::create_dir_all(&dir_clone);
                let path = dir_clone.join(format!("{key_owned}.{ext}"));
                fs::write(&path, &bytes).ok()?;
                Some(path)
            });

            if let Ok(mut guard) = cache_clone.lock() {
                match fetched {
                    Some(path) => {
                        guard.insert(key_owned, EmoteEntry::Ready(path));
                    }
                    None => {
                        guard.insert(key_owned, EmoteEntry::Failed);
                    }
                }
            }
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LivePlatform {
    YouTube,
    Twitch,
    Kick,
}

impl LivePlatform {
    pub fn label(self) -> &'static str {
        match self {
            LivePlatform::YouTube => "YouTube Live",
            LivePlatform::Twitch => "Twitch",
            LivePlatform::Kick => "Kick",
        }
    }

    pub fn from_url(url: &str) -> Option<Self> {
        let host = streaming::stream_host_label(url)
            .split(':')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if host.contains("youtube.com") || host == "youtu.be" || host.ends_with(".youtu.be") {
            Some(LivePlatform::YouTube)
        } else if host.contains("twitch.tv") {
            extract_channel_slug(url).map(|_| LivePlatform::Twitch)
        } else if host.contains("kick.com") {
            extract_channel_slug(url).map(|_| LivePlatform::Kick)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatMessageKind {
    Normal,
    Event(String),
}

#[derive(Clone, Debug)]
pub struct ChatMessage {
    pub author: String,
    pub segments: Vec<ChatSegment>,
    pub is_mod: bool,
    pub kind: ChatMessageKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatStatus {
    Connecting,
    Connected,
    Error(String),
}

#[derive(Clone, Debug)]
pub struct LiveChatSnapshot {
    pub platform: Option<LivePlatform>,
    pub status: ChatStatus,
    pub messages: Vec<ChatMessage>,
    pub emotes: HashMap<String, PathBuf>,
    pub can_send: bool,
    pub send_hint: String,
}

impl Default for LiveChatSnapshot {
    fn default() -> Self {
        Self {
            platform: None,
            status: ChatStatus::Connecting,
            messages: Vec::new(),
            emotes: HashMap::new(),
            can_send: false,
            send_hint: "Solo lectura".to_string(),
        }
    }
}

struct SharedChatBuffer {
    platform: Option<LivePlatform>,
    status: ChatStatus,
    messages: VecDeque<ChatMessage>,
    can_send: bool,
    send_hint: String,
}

impl SharedChatBuffer {
    fn new(platform: LivePlatform) -> Self {
        let send_hint = match platform {
            LivePlatform::YouTube => "Chat en vivo de YouTube (solo lectura)".to_string(),
            LivePlatform::Twitch | LivePlatform::Kick => {
                "Buscando sesión del navegador para escribir…".to_string()
            }
        };
        Self {
            platform: Some(platform),
            status: ChatStatus::Connecting,
            messages: VecDeque::with_capacity(MAX_CHAT_MESSAGES),
            can_send: false,
            send_hint,
        }
    }

    fn push_message(
        &mut self,
        author: String,
        text: String,
        segments: Vec<ChatSegment>,
        is_mod: bool,
        kind: ChatMessageKind,
    ) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let author = if author.trim().is_empty() {
            "Canal".to_string()
        } else {
            author.trim().to_string()
        };
        if self.messages.len() >= MAX_CHAT_MESSAGES {
            self.messages.pop_front();
        }
        self.messages.push_back(ChatMessage {
            author,
            segments,
            is_mod,
            kind,
        });
    }
}

pub struct LiveChatManager {
    active_channel_key: Option<String>,
    stop_flag: Option<Arc<AtomicBool>>,
    buffer: Option<Arc<Mutex<SharedChatBuffer>>>,
    outgoing_tx: Option<Sender<String>>,
    emote_dir: PathBuf,
    emote_cache: Arc<Mutex<HashMap<String, EmoteEntry>>>,
}

impl Default for LiveChatManager {
    fn default() -> Self {
        let emote_dir = std::env::temp_dir().join(format!("kynex_emotes_{}", std::process::id()));
        Self {
            active_channel_key: None,
            stop_flag: None,
            buffer: None,
            outgoing_tx: None,
            emote_dir,
            emote_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl Drop for LiveChatManager {
    fn drop(&mut self) {
        self.stop();
        if self.emote_dir.exists() {
            let _ = fs::remove_dir_all(&self.emote_dir);
        }
    }
}

pub fn canonical_channel_key(url: &str) -> Option<String> {
    let platform = LivePlatform::from_url(url)?;
    match platform {
        LivePlatform::Twitch => Some(format!("twitch:{}", extract_channel_slug(url)?)),
        LivePlatform::Kick => Some(format!("kick:{}", extract_channel_slug(url)?)),
        LivePlatform::YouTube => Some(format!("youtube:{}", url.trim())),
    }
}

impl LiveChatManager {
    pub fn stop(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.active_channel_key = None;
        self.buffer = None;
        self.outgoing_tx = None;
    }

    pub fn start_or_keep(&mut self, url: &str) {
        let Some(new_key) = canonical_channel_key(url) else {
            return;
        };
        if self.active_channel_key.as_deref() == Some(new_key.as_str()) && self.stop_flag.is_some()
        {
            return;
        }
        self.start(url);
    }

    pub fn start(&mut self, url: &str) {
        let Some(new_key) = canonical_channel_key(url) else {
            return;
        };
        if self.active_channel_key.as_deref() == Some(new_key.as_str()) && self.stop_flag.is_some()
        {
            return;
        }
        self.stop();

        let Some(platform) = LivePlatform::from_url(url) else {
            return;
        };

        let stop = Arc::new(AtomicBool::new(false));
        let buffer = Arc::new(Mutex::new(SharedChatBuffer::new(platform)));
        let (tx, rx) = mpsc::channel::<String>();
        self.active_channel_key = Some(new_key);
        self.stop_flag = Some(Arc::clone(&stop));
        self.buffer = Some(Arc::clone(&buffer));
        self.outgoing_tx = Some(tx);

        let url_owned = url.to_string();
        let emote_cache = Arc::clone(&self.emote_cache);
        let emote_dir = self.emote_dir.clone();
        std::thread::spawn(move || match platform {
            LivePlatform::Twitch => {
                run_twitch_chat(&url_owned, &stop, &buffer, rx, &emote_cache, &emote_dir)
            }
            LivePlatform::Kick => {
                run_kick_chat(&url_owned, &stop, &buffer, rx, &emote_cache, &emote_dir)
            }
            LivePlatform::YouTube => run_youtube_chat(&url_owned, &stop, &buffer),
        });
    }

    pub fn send_message(&self, text: &str) -> bool {
        let cleaned = text.trim();
        if cleaned.is_empty() {
            return false;
        }
        let Some(ref tx) = self.outgoing_tx else {
            return false;
        };
        tx.send(cleaned.to_string()).is_ok()
    }

    pub fn snapshot(&self) -> LiveChatSnapshot {
        let Some(ref buf) = self.buffer else {
            return LiveChatSnapshot::default();
        };
        let Ok(guard) = buf.lock() else {
            return LiveChatSnapshot::default();
        };
        let mut emotes = HashMap::new();
        if let Ok(ec) = self.emote_cache.lock() {
            for (id, entry) in ec.iter() {
                if let EmoteEntry::Ready(path) = entry {
                    emotes.insert(id.clone(), path.clone());
                }
            }
        }
        LiveChatSnapshot {
            platform: guard.platform,
            status: guard.status.clone(),
            messages: guard.messages.iter().cloned().collect(),
            emotes,
            can_send: guard.can_send,
            send_hint: guard.send_hint.clone(),
        }
    }
}

fn export_cookies_for_domain(target_url: &str, domain_filter: &str) -> Vec<(String, String)> {
    let candidates = browser_cookies::detect_browser_candidates();
    let temp_file = std::env::temp_dir().join(format!(
        "kynex_chat_ck_{}_{}.txt",
        std::process::id(),
        domain_filter.replace('.', "_")
    ));

    let mut pairs = Vec::new();
    for cand in candidates {
        let _ = fs::remove_file(&temp_file);
        let mut cmd = Command::new("yt-dlp");
        cmd.args([
            "--cookies-from-browser",
            &cand.ytdl_spec,
            "--cookies",
            &temp_file.to_string_lossy(),
            "--skip-download",
            "--no-warnings",
            "--playlist-items",
            "0",
            target_url,
        ]);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let _ = cmd.output();
        if let Ok(content) = fs::read_to_string(&temp_file) {
            for line in content.lines() {
                if line.starts_with('#') || line.trim().is_empty() {
                    continue;
                }
                let cols: Vec<&str> = line.split('\t').collect();
                if cols.len() >= 7 && cols[0].to_ascii_lowercase().contains(domain_filter) {
                    pairs.push((cols[5].trim().to_string(), cols[6].trim().to_string()));
                }
            }
            if !pairs.is_empty() {
                break;
            }
        }
    }
    let _ = fs::remove_file(&temp_file);
    pairs
}

fn curl_get(url: &str) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sL",
        "--max-time",
        "8",
        "-A",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        url,
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd
        .output()
        .map_err(|_| "No se pudo ejecutar curl".to_string())?;
    if !out.status.success() {
        return Err("Error de red al consultar el chat".to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn curl_post_json(url: &str, body: &str) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sL",
        "--max-time",
        "8",
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
        "-A",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        "-d",
        body,
        url,
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd
        .output()
        .map_err(|_| "No se pudo ejecutar curl".to_string())?;
    if !out.status.success() {
        return Err("Error de red al consultar el chat".to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn extract_channel_slug(url: &str) -> Option<String> {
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
    let segs: Vec<&str> = path_only
        .split('/')
        .skip(1)
        .filter(|s| !s.is_empty())
        .collect();
    let first = segs.first()?.trim();
    if matches!(
        first.to_ascii_lowercase().as_str(),
        "videos" | "directory" | "categories" | "browse" | "following" | "settings"
    ) {
        return None;
    }
    if segs.iter().any(|s| {
        let sl = s.to_ascii_lowercase();
        sl == "video" || sl == "videos" || sl == "clip" || sl == "clips"
    }) {
        return None;
    }
    Some(first.to_ascii_lowercase())
}

fn unescape_irc_tag(raw: &str) -> String {
    raw.replace("\\s", " ")
        .replace("\\:", ";")
        .replace("\\r", "")
        .replace("\\n", " ")
        .replace("\\\\", "\\")
}

fn run_twitch_chat(
    url: &str,
    stop: &Arc<AtomicBool>,
    buffer: &Arc<Mutex<SharedChatBuffer>>,
    rx: mpsc::Receiver<String>,
    emote_cache: &Arc<Mutex<HashMap<String, EmoteEntry>>>,
    emote_dir: &PathBuf,
) {
    let Some(channel) = extract_channel_slug(url) else {
        if let Ok(mut g) = buffer.lock() {
            g.status = ChatStatus::Error("Canal de Twitch no reconocido".into());
        }
        return;
    };

    let cookies = export_cookies_for_domain("https://www.twitch.tv", "twitch.tv");
    let auth_token = cookies
        .iter()
        .find(|(k, _)| k == "auth-token")
        .map(|(_, v)| v.clone())
        .filter(|v| !v.is_empty());
    let login_name = cookies
        .iter()
        .find(|(k, _)| k == "login" || k == "name")
        .map(|(_, v)| v.to_ascii_lowercase())
        .filter(|v| !v.is_empty());

    let (nick, pass, can_send) = match (auth_token, login_name) {
        (Some(tok), Some(user)) => (user, format!("oauth:{tok}"), true),
        _ => (
            "justinfan58291".to_string(),
            "SCHMOOPIIE".to_string(),
            false,
        ),
    };

    if let Ok(mut g) = buffer.lock() {
        g.can_send = can_send;
        g.send_hint = if can_send {
            format!("Escribir como {nick}…")
        } else {
            "Iniciá sesión en Twitch en tu navegador para escribir".to_string()
        };
    }

    let Ok(mut stream) = TcpStream::connect("irc.chat.twitch.tv:6667") else {
        if let Ok(mut g) = buffer.lock() {
            g.status = ChatStatus::Error("No se pudo conectar al IRC de Twitch".into());
        }
        return;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));

    let handshake = format!(
        "CAP REQ :twitch.tv/tags twitch.tv/commands\r\nPASS {pass}\r\nNICK {nick}\r\nJOIN #{channel}\r\n"
    );
    if stream.write_all(handshake.as_bytes()).is_err() {
        if let Ok(mut g) = buffer.lock() {
            g.status = ChatStatus::Error("No se pudo iniciar sesión en el chat de Twitch".into());
        }
        return;
    }

    if let Ok(mut g) = buffer.lock() {
        g.status = ChatStatus::Connected;
    }

    let tp_emotes: Arc<Mutex<ThirdPartyEmoteMap>> = Arc::new(Mutex::new(HashMap::new()));
    let mut tp_loaded_for_room = false;

    let Ok(clone_stream) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(clone_stream);
    let mut line = String::new();

    while !stop.load(Ordering::Relaxed) {
        while let Ok(msg_to_send) = rx.try_recv() {
            if can_send {
                let irc_line = format!("PRIVMSG #{channel} :{msg_to_send}\r\n");
                if stream.write_all(irc_line.as_bytes()).is_ok() {
                    let tp_snapshot = tp_emotes.lock().map(|g| g.clone()).unwrap_or_default();
                    let (segs, tp_fetch) =
                        parse_twitch_chat_segments(&msg_to_send, "", &tp_snapshot);
                    queue_twitch_emotes(&segs, &tp_fetch, emote_cache, emote_dir);
                    if let Ok(mut g) = buffer.lock() {
                        g.push_message(
                            nick.clone(),
                            msg_to_send,
                            segs,
                            false,
                            ChatMessageKind::Normal,
                        );
                    }
                }
            }
        }

        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let trimmed = line.trim_end_matches(['\r', '\n']);
                if trimmed.starts_with("PING") {
                    let pong = trimmed.replacen("PING", "PONG", 1);
                    let _ = stream.write_all(format!("{pong}\r\n").as_bytes());
                    continue;
                }

                if !tp_loaded_for_room {
                    if let Some(rs_idx) = trimmed.find(" ROOMSTATE #") {
                        if trimmed.starts_with('@') {
                            for tag in trimmed[1..rs_idx].split(';') {
                                if let Some(rid) = tag.strip_prefix("room-id=") {
                                    let rid = rid.trim();
                                    if !rid.is_empty() {
                                        tp_loaded_for_room = true;
                                        let rid_owned = rid.to_string();
                                        let tp_clone = Arc::clone(&tp_emotes);
                                        std::thread::spawn(move || {
                                            load_twitch_third_party_emotes(&rid_owned, &tp_clone);
                                        });
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }

                if let Some(un_idx) = trimmed.find(" USERNOTICE #") {
                    let mut sys_msg = String::new();
                    let mut msg_id = String::new();
                    let mut author = "Canal".to_string();
                    if trimmed.starts_with('@') {
                        for tag in trimmed[1..un_idx].split(';') {
                            if let Some(v) = tag.strip_prefix("system-msg=") {
                                sys_msg = unescape_irc_tag(v);
                            } else if let Some(v) = tag.strip_prefix("msg-id=") {
                                msg_id = v.to_string();
                            } else if let Some(v) = tag.strip_prefix("display-name=") {
                                if !v.is_empty() {
                                    author = v.to_string();
                                }
                            }
                        }
                    }
                    let badge = match msg_id.as_str() {
                        "sub" | "resub" | "primepaidupgrade" => "Suscripción",
                        "subgift" | "submysterygift" => "Regalo",
                        "raid" => "Raid",
                        _ => "Evento",
                    };
                    let after_un = &trimmed[un_idx + 13..];
                    let extra = after_un
                        .find(" :")
                        .map(|ci| after_un[ci + 2..].trim())
                        .unwrap_or("");
                    let full_text = if !sys_msg.is_empty() && !extra.is_empty() {
                        format!("{sys_msg} — {extra}")
                    } else if !sys_msg.is_empty() {
                        sys_msg
                    } else {
                        extra.to_string()
                    };
                    if let Ok(mut g) = buffer.lock() {
                        let segs = vec![ChatSegment::Text(full_text.clone())];
                        g.push_message(
                            author,
                            full_text,
                            segs,
                            true,
                            ChatMessageKind::Event(badge.to_string()),
                        );
                    }
                    continue;
                }

                if let Some(priv_idx) = trimmed.find(" PRIVMSG #") {
                    let after_priv = &trimmed[priv_idx + 10..];
                    if let Some(colon_idx) = after_priv.find(" :") {
                        let msg_text = &after_priv[colon_idx + 2..];
                        let mut author = String::new();
                        let mut is_mod = false;
                        let mut bits_amount: Option<String> = None;
                        let mut emotes_tag = String::new();
                        if trimmed.starts_with('@') {
                            let tags_part = &trimmed[1..priv_idx];
                            for tag in tags_part.split(';') {
                                if let Some(v) = tag.strip_prefix("display-name=") {
                                    if !v.is_empty() {
                                        author = v.to_string();
                                    }
                                } else if let Some(em) = tag.strip_prefix("emotes=") {
                                    emotes_tag = em.to_string();
                                } else if !tp_loaded_for_room && tag.starts_with("room-id=") {
                                    if let Some(rid) = tag.strip_prefix("room-id=") {
                                        let rid = rid.trim();
                                        if !rid.is_empty() {
                                            tp_loaded_for_room = true;
                                            let rid_owned = rid.to_string();
                                            let tp_clone = Arc::clone(&tp_emotes);
                                            std::thread::spawn(move || {
                                                load_twitch_third_party_emotes(
                                                    &rid_owned, &tp_clone,
                                                );
                                            });
                                        }
                                    }
                                } else if let Some(b) = tag.strip_prefix("bits=") {
                                    if !b.is_empty() && b != "0" {
                                        bits_amount = Some(b.to_string());
                                    }
                                } else if tag == "mod=1"
                                    || tag.contains("broadcaster/1")
                                    || tag.contains("moderator/1")
                                {
                                    is_mod = true;
                                }
                            }
                        }
                        if author.is_empty() {
                            if let Some(bang) = trimmed.find('!') {
                                let start = trimmed[..bang].rfind(':').map(|i| i + 1).unwrap_or(0);
                                author = trimmed[start..bang].to_string();
                            }
                        }
                        let kind = match bits_amount {
                            Some(b) => ChatMessageKind::Event(format!("{b} Bits")),
                            None => ChatMessageKind::Normal,
                        };
                        let tp_snapshot = tp_emotes.lock().map(|g| g.clone()).unwrap_or_default();
                        let (segments, tp_fetch) =
                            parse_twitch_chat_segments(msg_text, &emotes_tag, &tp_snapshot);
                        queue_twitch_emotes(&segments, &tp_fetch, emote_cache, emote_dir);
                        if let Ok(mut g) = buffer.lock() {
                            g.push_message(author, msg_text.to_string(), segments, is_mod, kind);
                        }
                    }
                }
            }
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => break,
        }
    }
}

fn run_kick_chat(
    url: &str,
    stop: &Arc<AtomicBool>,
    buffer: &Arc<Mutex<SharedChatBuffer>>,
    rx: mpsc::Receiver<String>,
    emote_cache: &Arc<Mutex<HashMap<String, EmoteEntry>>>,
    emote_dir: &PathBuf,
) {
    let Some(channel) = extract_channel_slug(url) else {
        if let Ok(mut g) = buffer.lock() {
            g.status = ChatStatus::Error("Canal de Kick no reconocido".into());
        }
        return;
    };

    let info_url = format!("https://kick.com/api/v2/channels/{channel}");
    let Ok(body) = curl_get(&info_url) else {
        if let Ok(mut g) = buffer.lock() {
            g.status = ChatStatus::Error("No se pudo conectar al chat de Kick".into());
        }
        return;
    };
    let Ok(json) = serde_json::from_str::<Value>(&body) else {
        if let Ok(mut g) = buffer.lock() {
            g.status = ChatStatus::Error("Kick bloqueó la lectura del chat".into());
        }
        return;
    };
    let Some(channel_id) = json.get("id").and_then(|v| v.as_u64()) else {
        if let Ok(mut g) = buffer.lock() {
            g.status = ChatStatus::Error("No se encontró la sala de chat de Kick".into());
        }
        return;
    };
    let chatroom_id = json
        .get("chatroom")
        .and_then(|c| c.get("id"))
        .and_then(|v| v.as_u64())
        .unwrap_or(channel_id);

    let cookies = export_cookies_for_domain("https://kick.com", "kick.com");
    let cookie_header = cookies
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ");
    let xsrf_token = cookies
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("xsrf-token"))
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    let has_session = cookies.iter().any(|(k, v)| {
        !v.is_empty() && (k == "kick_session" || k == "session_token" || k == "XSRF-TOKEN")
    });

    if let Ok(mut g) = buffer.lock() {
        g.status = ChatStatus::Connected;
        g.can_send = has_session;
        g.send_hint = if has_session {
            "Escribir en Kick…".to_string()
        } else {
            "Iniciá sesión en Kick en tu navegador para escribir".to_string()
        };
    }

    let mut seen_ids: VecDeque<String> = VecDeque::with_capacity(128);
    let msgs_url = format!("https://kick.com/api/v2/channels/{channel_id}/messages");
    let send_url = format!("https://kick.com/api/v2/messages/send/{chatroom_id}");

    while !stop.load(Ordering::Relaxed) {
        while let Ok(msg_to_send) = rx.try_recv() {
            if has_session {
                let payload = serde_json::json!({
                    "content": msg_to_send,
                    "type": "message"
                })
                .to_string();
                let mut cmd = Command::new("curl");
                cmd.args([
                    "-sL",
                    "--max-time",
                    "8",
                    "-X",
                    "POST",
                    "-H",
                    "Content-Type: application/json",
                    "-H",
                    &format!("Cookie: {cookie_header}"),
                    "-H",
                    &format!("X-XSRF-TOKEN: {xsrf_token}"),
                    "-A",
                    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
                    "-d",
                    &payload,
                    &send_url,
                ]);
                #[cfg(windows)]
                cmd.creation_flags(CREATE_NO_WINDOW);
                let _ = cmd.output();
            }
        }

        if let Ok(resp) = curl_get(&msgs_url) {
            if let Ok(parsed) = serde_json::from_str::<Value>(&resp) {
                if let Some(arr) = parsed
                    .get("data")
                    .and_then(|d| d.get("messages"))
                    .and_then(|m| m.as_array())
                {
                    for msg in arr.iter().rev() {
                        let msg_id = msg
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string();
                        if !msg_id.is_empty() && seen_ids.contains(&msg_id) {
                            continue;
                        }
                        if !msg_id.is_empty() {
                            if seen_ids.len() >= 120 {
                                seen_ids.pop_front();
                            }
                            seen_ids.push_back(msg_id);
                        }
                        let msg_type = msg
                            .get("type")
                            .and_then(|t| t.as_str())
                            .unwrap_or("message");
                        let author = msg
                            .get("sender")
                            .and_then(|s| s.get("username"))
                            .and_then(|u| u.as_str())
                            .unwrap_or("Canal")
                            .to_string();
                        let content = msg
                            .get("content")
                            .and_then(|c| c.as_str())
                            .unwrap_or("")
                            .to_string();
                        let segments = parse_kick_chat_segments(&content);
                        queue_kick_emotes(&segments, emote_cache, emote_dir);
                        let kind = match msg_type {
                            "subscription" => ChatMessageKind::Event("Suscripción".into()),
                            "gifted_subscriptions" => ChatMessageKind::Event("Regalo".into()),
                            "celebration" => ChatMessageKind::Event("Evento".into()),
                            "message" | "reply" => ChatMessageKind::Normal,
                            other => ChatMessageKind::Event(other.to_string()),
                        };
                        if let Ok(mut g) = buffer.lock() {
                            g.push_message(author, content, segments, false, kind);
                        }
                    }
                }
            }
        }

        for _ in 0..20 {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if let Ok(msg_to_send) = rx.try_recv() {
                if has_session {
                    let payload = serde_json::json!({
                        "content": msg_to_send,
                        "type": "message"
                    })
                    .to_string();
                    let mut cmd = Command::new("curl");
                    cmd.args([
                        "-sL",
                        "--max-time",
                        "8",
                        "-X",
                        "POST",
                        "-H",
                        "Content-Type: application/json",
                        "-H",
                        &format!("Cookie: {cookie_header}"),
                        "-H",
                        &format!("X-XSRF-TOKEN: {xsrf_token}"),
                        "-A",
                        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
                        "-d",
                        &payload,
                        &send_url,
                    ]);
                    #[cfg(windows)]
                    cmd.creation_flags(CREATE_NO_WINDOW);
                    let _ = cmd.output();
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn extract_between<'a>(haystack: &'a str, start_pat: &str, end_pat: &str) -> Option<&'a str> {
    let s = haystack.find(start_pat)? + start_pat.len();
    let rest = &haystack[s..];
    let e = rest.find(end_pat)?;
    Some(&rest[..e])
}

fn collect_yt_runs_text(val: &Value) -> String {
    if let Some(simple) = val.get("simpleText").and_then(|v| v.as_str()) {
        return simple.to_string();
    }
    if let Some(runs) = val.get("runs").and_then(|v| v.as_array()) {
        let mut out = String::new();
        for run in runs {
            if let Some(t) = run.get("text").and_then(|v| v.as_str()) {
                out.push_str(t);
            } else if let Some(emoji) = run
                .get("emoji")
                .and_then(|e| e.get("shortcuts"))
                .and_then(|s| s.get(0))
                .and_then(|v| v.as_str())
            {
                out.push_str(emoji);
            }
        }
        return out;
    }
    String::new()
}

fn run_youtube_chat(url: &str, stop: &Arc<AtomicBool>, buffer: &Arc<Mutex<SharedChatBuffer>>) {
    let Ok(html) = curl_get(url) else {
        if let Ok(mut g) = buffer.lock() {
            g.status = ChatStatus::Error("No se pudo conectar al chat de YouTube".into());
        }
        return;
    };

    let api_key = extract_between(&html, "\"INNERTUBE_API_KEY\":\"", "\"")
        .map(str::to_string)
        .unwrap_or_default();
    let mut continuation = extract_between(&html, "\"continuation\":\"", "\"")
        .map(str::to_string)
        .unwrap_or_default();

    if api_key.is_empty() || continuation.is_empty() {
        if let Ok(mut g) = buffer.lock() {
            g.status = ChatStatus::Error("Chat en vivo no disponible en este video".into());
        }
        return;
    }

    if let Ok(mut g) = buffer.lock() {
        g.status = ChatStatus::Connected;
    }

    let endpoint =
        format!("https://www.youtube.com/youtubei/v1/live_chat/get_live_chat?key={api_key}");

    while !stop.load(Ordering::Relaxed) {
        let payload = serde_json::json!({
            "context": {
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20241126.01.00"
                }
            },
            "continuation": continuation
        })
        .to_string();

        if let Ok(resp) = curl_post_json(&endpoint, &payload) {
            if let Ok(json) = serde_json::from_str::<Value>(&resp) {
                let lc = &json["continuationContents"]["liveChatContinuation"];
                if let Some(actions) = lc.get("actions").and_then(|a| a.as_array()) {
                    for action in actions {
                        let renderer =
                            &action["addChatItemAction"]["item"]["liveChatTextMessageRenderer"];
                        if renderer.is_object() {
                            let author = collect_yt_runs_text(&renderer["authorName"]);
                            let text = collect_yt_runs_text(&renderer["message"]);
                            let is_mod = renderer
                                .get("authorBadges")
                                .and_then(|b| b.as_array())
                                .map(|arr| !arr.is_empty())
                                .unwrap_or(false);
                            if let Ok(mut g) = buffer.lock() {
                                let segs = vec![ChatSegment::Text(text.clone())];
                                g.push_message(author, text, segs, is_mod, ChatMessageKind::Normal);
                            }
                        }
                    }
                }
                if let Some(next_cont) = lc
                    .get("continuations")
                    .and_then(|c| c.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|first| {
                        first["invalidationContinuationData"]["continuation"]
                            .as_str()
                            .or_else(|| first["timedContinuationData"]["continuation"].as_str())
                    })
                {
                    continuation = next_cont.to_string();
                }
            }
        }

        for _ in 0..25 {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
