use crate::browser_cookies;
use crate::config::{CookieBrowser, DecodeMode};
use crate::streaming;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const VOD_CACHE_TTL: Duration = Duration::from_secs(2 * 60 * 60);
const LIVE_CACHE_TTL: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CachedStreamEntry {
    pub original_url: String,
    pub title: Option<String>,
    pub is_live: Option<bool>,
    pub resolved_url: Option<String>,
    pub audio_url: Option<String>,
    pub user_agent: Option<String>,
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

#[derive(Clone, Debug)]
pub struct PlaylistImportResult {
    pub source_url: String,
    pub play_first: bool,
    pub entries: Vec<(String, String)>,
    pub error: Option<String>,
    pub hint: Option<streaming::StreamFailureHint>,
    pub tried_cookies: bool,
}

struct CacheInner {
    entries: HashMap<String, CachedStreamEntry>,
    in_flight: HashSet<String>,
    pending_updates: Vec<ResolvedStreamUpdate>,
    pending_playlists: Vec<PlaylistImportResult>,
    failure_hints: HashMap<String, streaming::StreamFailureHint>,
    cookie_browser: CookieBrowser,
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
        browser_cookies::cleanup_temp_cookies();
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

impl StreamCache {
    pub fn new() -> Self {
        let cache_dir =
            std::env::temp_dir().join(format!("nymex_session_cache_{}", std::process::id()));
        let _ = fs::create_dir_all(&cache_dir);
        Self {
            cache_dir,
            inner: Arc::new(Mutex::new(CacheInner {
                entries: HashMap::new(),
                in_flight: HashSet::new(),
                pending_updates: Vec::new(),
                pending_playlists: Vec::new(),
                failure_hints: HashMap::new(),
                cookie_browser: CookieBrowser::None,
            })),
        }
    }

    pub fn set_cookie_browser(&self, browser: CookieBrowser) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.cookie_browser = browser;
        }
    }

    pub fn cleanup_all(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.entries.clear();
            guard.in_flight.clear();
            guard.pending_updates.clear();
            guard.failure_hints.clear();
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

    pub fn poll_playlist_imports(&self) -> Vec<PlaylistImportResult> {
        let Ok(mut guard) = self.inner.lock() else {
            return Vec::new();
        };
        std::mem::take(&mut guard.pending_playlists)
    }

    pub fn fetch_playlist_in_background(&self, url: &str, play_first: bool) {
        if !streaming::is_stream_url(url) {
            return;
        }
        eprintln!(
            "[KYNEX] playlist/Mix: iniciando resolución en segundo plano play_first={} url={}",
            play_first, url
        );
        let cookie_browser = self
            .inner
            .lock()
            .map(|g| g.cookie_browser)
            .unwrap_or(CookieBrowser::None);
        let url_owned = url.to_string();
        let inner = Arc::clone(&self.inner);
        std::thread::spawn(move || {
            let (entries, error, hint, tried_cookies) =
                resolve_youtube_playlist_entries(&url_owned, 25, cookie_browser);
            eprintln!(
                "[KYNEX] playlist/Mix: finalizado entries={} hint={:?} error={:?} url={}",
                entries.len(),
                hint,
                error,
                url_owned
            );
            if let Ok(mut guard) = inner.lock() {
                guard.pending_playlists.push(PlaylistImportResult {
                    source_url: url_owned,
                    play_first,
                    entries,
                    error,
                    hint,
                    tried_cookies,
                });
            }
        });
    }

    pub fn prefetch_in_background(&self, url: &str, ytdl_format: &str, decode_mode: DecodeMode) {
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

        let cookie_browser = self
            .inner
            .lock()
            .map(|g| g.cookie_browser)
            .unwrap_or(CookieBrowser::None);
        let url_owned = url.to_string();
        let format_owned = ytdl_format.to_string();
        let cache_dir = self.cache_dir.clone();
        let inner = Arc::clone(&self.inner);

        std::thread::spawn(move || {
            let result =
                resolve_url_with_ytdlp(&url_owned, &format_owned, decode_mode, cookie_browser);

            if let Ok(ref entry) = result {
                let _ = fs::create_dir_all(&cache_dir);
                let disk_path = cache_dir.join(format!("{}.json", hash_url(&url_owned)));
                if let Ok(json_str) = serde_json::to_string(entry) {
                    let _ = fs::write(disk_path, json_str);
                }
            }

            if let Ok(mut guard) = inner.lock() {
                guard.in_flight.remove(&url_owned);
                match result {
                    Ok(entry) => {
                        guard.failure_hints.remove(&url_owned);
                        guard.pending_updates.push(ResolvedStreamUpdate {
                            url: url_owned.clone(),
                            title: entry.title.clone(),
                            is_live: entry.is_live,
                        });
                        guard.entries.insert(url_owned, entry);
                    }
                    Err(hint) => {
                        guard.failure_hints.insert(url_owned, hint);
                    }
                }
            }
        });
    }

    pub fn is_in_flight(&self, url: &str) -> bool {
        self.inner
            .lock()
            .ok()
            .is_some_and(|g| g.in_flight.contains(url))
    }

    pub fn failure_hint(&self, url: &str) -> Option<streaming::StreamFailureHint> {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.failure_hints.get(url).copied())
    }
}

fn ensure_video_format_spec(ytdl_format: &str, decode_mode: DecodeMode) -> String {
    let trimmed = ytdl_format.trim();
    let fallback = match decode_mode {
        DecodeMode::Hardware => {
            "bestvideo[vcodec!=none]+bestaudio[acodec!=none]/best[vcodec!=none]"
        }
        DecodeMode::PreferH264 => {
            "bestvideo[vcodec^=avc1]+bestaudio[acodec!=none]/best[vcodec^=avc1]/bestvideo[vcodec!=none][vcodec!^=av01][vcodec!^=vp9]+bestaudio[acodec!=none]/bestvideo[vcodec!=none][vcodec!^=av01]+bestaudio[acodec!=none]/best[vcodec!=none]"
        }
        DecodeMode::AutoSafe | DecodeMode::SoftwareCpu => {
            "bestvideo[vcodec!=none][vcodec!^=av01]+bestaudio[acodec!=none]/best[vcodec!=none][vcodec!^=av01]/bestvideo[vcodec!=none]+bestaudio[acodec!=none]/best[vcodec!=none]"
        }
    };
    if trimmed.is_empty() {
        return fallback.to_string();
    }
    let adapted = if trimmed.contains("vcodec") {
        trimmed.to_string()
    } else {
        match decode_mode {
            DecodeMode::Hardware => trimmed.to_string(),
            DecodeMode::PreferH264 => trimmed
                .replace("bestvideo", "bestvideo[vcodec^=avc1]")
                .replace("/best[", "/best[vcodec^=avc1]["),
            DecodeMode::AutoSafe | DecodeMode::SoftwareCpu => trimmed
                .replace("bestvideo", "bestvideo[vcodec!=none][vcodec!^=av01]")
                .replace("/best[", "/best[vcodec!=none][vcodec!^=av01]["),
        }
    };
    format!("{adapted}/{fallback}")
}

fn classify_ytdlp_stderr(stderr: &str) -> streaming::StreamFailureHint {
    let lower = stderr.to_ascii_lowercase();
    if browser_cookies::is_dpapi_error(stderr) {
        streaming::StreamFailureHint::CookieDpapiFailed
    } else if lower.contains("not a bot") || lower.contains("confirm you're not a bot") {
        streaming::StreamFailureHint::BotCheck
    } else if browser_cookies::is_auth_or_age_error(stderr) {
        streaming::StreamFailureHint::RequiresAuthOrAge
    } else if lower.contains("http error 403")
        || lower.contains("403 forbidden")
        || lower.contains("http error 429")
        || lower.contains("too many requests")
    {
        streaming::StreamFailureHint::HttpForbiddenOrRateLimit
    } else if lower.contains("ffmpeg")
        || lower.contains("js runtime")
        || lower.contains("javascript runtime")
        || lower.contains("deno")
    {
        streaming::StreamFailureHint::MissingDependency
    } else {
        streaming::StreamFailureHint::Other
    }
}

fn apply_cookie_args_to_cmd(
    cmd: &mut std::process::Command,
    cookie: Option<&browser_cookies::BrowserCandidate>,
) {
    if let Some(cand) = cookie {
        if let Some(ref cookies_file) = cand.cookies_file {
            cmd.args(["--cookies", &cookies_file.to_string_lossy()]);
        } else {
            cmd.args(["--cookies-from-browser", &cand.ytdl_spec]);
        }
    }
}

fn run_ytdlp_json(
    url: &str,
    ytdl_format: &str,
    decode_mode: DecodeMode,
    cookie_arg: Option<&browser_cookies::BrowserCandidate>,
    extra_args: &[&str],
) -> Result<Value, streaming::StreamFailureHint> {
    let mut cmd = streaming::ytdlp_command();
    let safe_fmt = ensure_video_format_spec(ytdl_format, decode_mode);
    cmd.args([
        "-J",
        "--no-playlist",
        "--no-warnings",
        "--socket-timeout",
        "15",
        "-f",
        &safe_fmt,
    ]);
    apply_cookie_args_to_cmd(&mut cmd, cookie_arg);
    if !extra_args.is_empty() {
        cmd.args(extra_args);
    }
    cmd.arg(url);

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd.output().map_err(|e| {
        eprintln!("[KYNEX] No se pudo ejecutar yt-dlp: {e}");
        streaming::StreamFailureHint::Other
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        eprintln!(
            "[KYNEX] yt-dlp falló (cookies={:?}) url={} stderr={}",
            cookie_arg,
            url,
            stderr.trim()
        );
        return Err(classify_ytdlp_stderr(&stderr));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str::<Value>(&stdout).map_err(|e| {
        eprintln!("[KYNEX] Error parseando JSON de yt-dlp: {e}");
        streaming::StreamFailureHint::Other
    })
}

fn resolve_url_with_ytdlp(
    url: &str,
    ytdl_format: &str,
    decode_mode: DecodeMode,
    cookie_browser: CookieBrowser,
) -> Result<CachedStreamEntry, streaming::StreamFailureHint> {
    let initial_candidates = browser_cookies::resolve_cookie_candidates(cookie_browser);
    let initial_cookie = if !matches!(cookie_browser, CookieBrowser::None | CookieBrowser::Auto) {
        initial_candidates.first()
    } else {
        None
    };

    let fast_yt_args: &[&str] = if streaming::is_youtube_url(url) && initial_cookie.is_none() {
        &["--extractor-args", "youtube:player_client=android,web"]
    } else {
        &[]
    };

    let json = match run_ytdlp_json(url, ytdl_format, decode_mode, initial_cookie, fast_yt_args) {
        Ok(v) => v,
        Err(err) => {
            let mut last_err = err;
            let mut found: Option<Value> = None;

            if initial_cookie.is_some() || !fast_yt_args.is_empty() {
                if let Ok(parsed) = run_ytdlp_json(url, ytdl_format, decode_mode, None, &[]) {
                    found = Some(parsed);
                }
            }

            if found.is_none()
                && streaming::is_youtube_url(url)
                && fast_yt_args.is_empty()
                && matches!(
                    err,
                    streaming::StreamFailureHint::BotCheck
                        | streaming::StreamFailureHint::HttpForbiddenOrRateLimit
                        | streaming::StreamFailureHint::Other
                )
            {
                if let Ok(parsed) = run_ytdlp_json(
                    url,
                    ytdl_format,
                    decode_mode,
                    None,
                    &["--extractor-args", "youtube:player_client=android,web"],
                ) {
                    found = Some(parsed);
                }
            }

            if found.is_none()
                && matches!(
                    err,
                    streaming::StreamFailureHint::RequiresAuthOrAge
                        | streaming::StreamFailureHint::BotCheck
                )
                && streaming::needs_browser_cookies_fallback(url)
                && cookie_browser != CookieBrowser::None
            {
                for cand in &initial_candidates {
                    match run_ytdlp_json(url, ytdl_format, decode_mode, Some(cand), &[]) {
                        Ok(parsed) => {
                            browser_cookies::mark_working_browser(cand.name);
                            found = Some(parsed);
                            break;
                        }
                        Err(cookie_err) => {
                            if cookie_err == streaming::StreamFailureHint::CookieDpapiFailed {
                                eprintln!(
                                    "[KYNEX] DPAPI error leyendo cookies de {}, probando siguiente navegador",
                                    cand.name
                                );
                                browser_cookies::mark_browser_dpapi_failed(cand.name);
                                last_err = streaming::StreamFailureHint::CookieDpapiFailed;
                            } else {
                                last_err = cookie_err;
                            }
                        }
                    }
                }
            }
            found.ok_or(last_err)?
        }
    };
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
    }

    if resolved_url.is_none() {
        let single_vcodec = json
            .get("vcodec")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        if single_vcodec != "none" {
            resolved_url = json
                .get("manifest_url")
                .and_then(|u| u.as_str())
                .or_else(|| json.get("url").and_then(|u| u.as_str()))
                .map(str::to_string);
        }
    }

    resolved_url
        .as_ref()
        .ok_or(streaming::StreamFailureHint::Other)?;

    Ok(CachedStreamEntry {
        original_url: url.to_string(),
        title,
        is_live,
        resolved_url,
        audio_url,
        user_agent,
        cached_at: Instant::now(),
    })
}

fn run_flat_playlist_json(
    url: &str,
    max_items: usize,
    cookie_arg: Option<&browser_cookies::BrowserCandidate>,
) -> Result<Value, streaming::StreamFailureHint> {
    let mut cmd = streaming::ytdlp_command();
    let end_str = max_items.max(1).to_string();
    cmd.args([
        "--flat-playlist",
        "--yes-playlist",
        "--ignore-errors",
        "--no-warnings",
        "--socket-timeout",
        "20",
        "--playlist-end",
        &end_str,
        "-J",
    ]);
    apply_cookie_args_to_cmd(&mut cmd, cookie_arg);
    cmd.arg(url);

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    eprintln!(
        "[KYNEX] playlist/Mix: ejecutando yt-dlp --flat-playlist --yes-playlist -J (cookies={:?}) url={}",
        cookie_arg, url
    );

    let output = cmd.output().map_err(|e| {
        eprintln!("[KYNEX] playlist/Mix: no se pudo ejecutar yt-dlp: {e}");
        streaming::StreamFailureHint::Other
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        eprintln!(
            "[KYNEX] playlist/Mix: yt-dlp falló status={} stderr={}",
            output.status,
            stderr.trim()
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Ok(parsed) = serde_json::from_str::<Value>(&stdout) {
            if parsed
                .get("entries")
                .and_then(|v| v.as_array())
                .is_some_and(|arr| !arr.is_empty())
            {
                return Ok(parsed);
            }
        }
        return Err(classify_ytdlp_stderr(&stderr));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str::<Value>(&stdout).map_err(|e| {
        eprintln!("[KYNEX] playlist/Mix: error parseando JSON de yt-dlp: {e}");
        streaming::StreamFailureHint::Other
    })
}

fn extract_playlist_entries_from_json(json: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let push_item = |item: &Value, out: &mut Vec<(String, String)>| {
        let raw_url = item
            .get("webpage_url")
            .or_else(|| item.get("url"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        let id = item
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        let video_url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
            raw_url.to_string()
        } else if raw_url.starts_with('/') {
            format!("https://www.youtube.com{raw_url}")
        } else if !id.is_empty() {
            format!("https://www.youtube.com/watch?v={id}")
        } else if !raw_url.is_empty() && !raw_url.contains('/') && !raw_url.contains('.') {
            format!("https://www.youtube.com/watch?v={raw_url}")
        } else {
            return;
        };
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|t| !t.is_empty() && *t != "[Private video]" && *t != "[Deleted video]")
            .map(str::to_string)
            .unwrap_or_else(|| streaming::stream_display_title(&video_url));
        out.push((video_url, title));
    };

    if let Some(entries) = json.get("entries").and_then(|v| v.as_array()) {
        for item in entries {
            push_item(item, &mut out);
        }
    } else {
        push_item(json, &mut out);
    }
    out
}

fn public_radio_mix_fallback_url(url: &str) -> Option<String> {
    let (_, query) = url.split_once('?')?;
    let mut list_id: Option<&str> = None;
    let mut video_id: Option<&str> = None;
    for pair in query.split('&') {
        let pair_clean = pair.split('#').next().unwrap_or(pair);
        if let Some((k, v)) = pair_clean.split_once('=') {
            let v = v.trim();
            if k == "list" && !v.is_empty() {
                list_id = Some(v);
            } else if k == "v" && !v.is_empty() {
                video_id = Some(v);
            }
        }
    }
    let list_id = list_id?;
    let seed = if list_id.starts_with("RDAMVM") && list_id.len() == 17 {
        Some(&list_id[6..])
    } else if (list_id.starts_with("RDMM")
        || list_id.starts_with("RDQM")
        || list_id.starts_with("RDEM"))
        && list_id.len() == 15
    {
        Some(&list_id[4..])
    } else {
        None
    }
    .or_else(|| {
        if list_id.starts_with("RDMM")
            || list_id.starts_with("RDQM")
            || list_id.starts_with("RDEM")
            || list_id.starts_with("RDAMVM")
        {
            video_id
        } else {
            None
        }
    })?;
    Some(format!(
        "https://www.youtube.com/watch?v={seed}&list=RD{seed}&start_radio=1"
    ))
}

fn resolve_youtube_playlist_entries(
    url: &str,
    max_items: usize,
    cookie_browser: CookieBrowser,
) -> (
    Vec<(String, String)>,
    Option<String>,
    Option<streaming::StreamFailureHint>,
    bool,
) {
    let mut last_err = streaming::StreamFailureHint::Other;
    let mut tried_cookies = false;
    let mut json_opt = match run_flat_playlist_json(url, max_items, None) {
        Ok(v) => Some(v),
        Err(e) => {
            last_err = e;
            None
        }
    };
    let mut entries = json_opt
        .as_ref()
        .map(extract_playlist_entries_from_json)
        .unwrap_or_default();

    if entries.len() <= 1
        && cookie_browser != CookieBrowser::None
        && (!entries.is_empty()
            || matches!(
                last_err,
                streaming::StreamFailureHint::RequiresAuthOrAge
                    | streaming::StreamFailureHint::Other
            ))
    {
        for cand in browser_cookies::resolve_cookie_candidates(cookie_browser) {
            tried_cookies = true;
            match run_flat_playlist_json(url, max_items, Some(&cand)) {
                Ok(parsed) => {
                    let parsed_entries = extract_playlist_entries_from_json(&parsed);
                    if parsed_entries.len() > entries.len() {
                        browser_cookies::mark_working_browser(cand.name);
                        json_opt = Some(parsed);
                        entries = parsed_entries;
                        if entries.len() > 1 {
                            break;
                        }
                    }
                }
                Err(e) => {
                    if e == streaming::StreamFailureHint::CookieDpapiFailed {
                        browser_cookies::mark_browser_dpapi_failed(cand.name);
                    }
                    last_err = e;
                }
            }
        }
    }

    if entries.len() <= 1 {
        if let Some(fallback_url) = public_radio_mix_fallback_url(url) {
            if fallback_url != url {
                eprintln!(
                    "[KYNEX] playlist/Mix: entries={} en mix personalizado; probando Mix público {}",
                    entries.len(),
                    fallback_url
                );
                if let Ok(parsed) = run_flat_playlist_json(&fallback_url, max_items, None) {
                    let parsed_entries = extract_playlist_entries_from_json(&parsed);
                    if parsed_entries.len() > entries.len() {
                        json_opt = Some(parsed);
                        entries = parsed_entries;
                    }
                }
            }
        }
    }

    if entries.is_empty() {
        let err = match last_err {
            streaming::StreamFailureHint::CookieDpapiFailed => {
                "No se pudieron leer las cookies del navegador (error DPAPI) para la playlist/Mix."
                    .to_string()
            }
            streaming::StreamFailureHint::RequiresAuthOrAge => {
                "La playlist/Mix requiere iniciar sesión en el navegador.".to_string()
            }
            _ if json_opt.is_none() => "No se pudo cargar la playlist/Mix de YouTube".to_string(),
            _ => "La playlist/Mix no contiene videos reproducibles".to_string(),
        };
        (entries, Some(err), Some(last_err), tried_cookies)
    } else {
        (entries, None, None, tried_cookies)
    }
}
