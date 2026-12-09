use crate::browser_cookies;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const SEARCH_PAGE_SIZE: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchPlatform {
    YouTube,
    Twitch,
    Kick,
}

impl SearchPlatform {
    pub const ALL: [SearchPlatform; 3] = [
        SearchPlatform::YouTube,
        SearchPlatform::Twitch,
        SearchPlatform::Kick,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SearchPlatform::YouTube => "YouTube",
            SearchPlatform::Twitch => "Twitch",
            SearchPlatform::Kick => "Kick",
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            SearchPlatform::YouTube => {
                "Buscá en YouTube (@canal o título) o dejá vacío para tu feed…"
            }
            SearchPlatform::Twitch => "Buscá canales en Twitch o dejá vacío para ver en vivo…",
            SearchPlatform::Kick => "Buscá canales en Kick o dejá vacío para ver en vivo…",
        }
    }

    pub fn supports_game_filter(self) -> bool {
        matches!(self, SearchPlatform::Twitch | SearchPlatform::Kick)
    }
}

pub const GAME_FILTER_PRESETS: [(&str, &str); 9] = [
    ("", "Todos"),
    ("Just Chatting", "Just Chatting"),
    ("League of Legends", "LoL"),
    ("Valorant", "Valorant"),
    ("Counter-Strike 2", "CS2"),
    ("Minecraft", "Minecraft"),
    ("Fortnite", "Fortnite"),
    ("Grand Theft Auto V", "GTA V"),
    ("IRL", "IRL"),
];

#[derive(Clone, Debug)]
pub struct SearchResultItem {
    pub id: String,
    pub title: String,
    pub url: String,
    pub channel: String,
    pub category: String,
    pub duration_label: String,
    pub thumb_path: Option<PathBuf>,
    pub is_live: bool,
    pub is_channel: bool,
    pub is_followed: bool,
}

struct SearchWorkerOutcome {
    generation: u64,
    page: usize,
    results: Result<(Vec<SearchResultItem>, bool), String>,
}

pub struct YtSearchManager {
    pub results: Vec<SearchResultItem>,
    pub loading: bool,
    pub error: Option<String>,
    pub current_page: usize,
    pub has_next_page: bool,
    last_query: String,
    last_platform: SearchPlatform,
    last_game_filter: String,
    generation: u64,
    rx: Option<Receiver<SearchWorkerOutcome>>,
    thumb_dir: PathBuf,
    thumb_cache: HashMap<String, PathBuf>,
}

impl Default for YtSearchManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for YtSearchManager {
    fn drop(&mut self) {
        self.cleanup_thumbs();
    }
}

impl YtSearchManager {
    pub fn new() -> Self {
        let thumb_dir = std::env::temp_dir().join(format!("kynex_thumbs_{}", std::process::id()));
        let _ = fs::create_dir_all(&thumb_dir);
        Self {
            results: Vec::new(),
            loading: false,
            error: None,
            current_page: 1,
            has_next_page: false,
            last_query: String::new(),
            last_platform: SearchPlatform::YouTube,
            last_game_filter: String::new(),
            generation: 0,
            rx: None,
            thumb_dir,
            thumb_cache: HashMap::new(),
        }
    }

    pub fn cleanup_thumbs(&mut self) {
        self.thumb_cache.clear();
        if self.thumb_dir.exists() {
            let _ = fs::remove_dir_all(&self.thumb_dir);
        }
    }

    pub fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.loading = false;
        self.rx = None;
    }

    pub fn thumb_for(&self, id: &str) -> Option<&PathBuf> {
        self.thumb_cache.get(id)
    }

    pub fn search(
        &mut self,
        platform: SearchPlatform,
        query: &str,
        page: usize,
        game_filter: &str,
    ) {
        let q = query.trim().to_string();
        let gf = game_filter.trim().to_string();
        let page = page.max(1);
        self.generation = self.generation.wrapping_add(1);
        let gen_id = self.generation;
        self.loading = true;
        self.error = None;
        self.current_page = page;
        self.last_query = q.clone();
        self.last_platform = platform;
        self.last_game_filter = gf.clone();

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let thumb_dir = self.thumb_dir.clone();

        std::thread::spawn(move || {
            let res = run_search_worker(platform, &q, page, &gf, &thumb_dir);
            let _ = tx.send(SearchWorkerOutcome {
                generation: gen_id,
                page,
                results: res,
            });
        });
    }

    pub fn poll(&mut self) -> bool {
        let Some(ref rx) = self.rx else {
            return false;
        };
        let Ok(msg) = rx.try_recv() else {
            return false;
        };
        if msg.generation != self.generation {
            return false;
        }
        self.loading = false;
        self.rx = None;
        self.current_page = msg.page;
        match msg.results {
            Ok((items, has_next)) => {
                self.error = None;
                self.has_next_page = has_next;
                for item in &items {
                    if let Some(ref tp) = item.thumb_path {
                        self.thumb_cache.insert(item.id.clone(), tp.clone());
                    }
                }
                self.results = items;
            }
            Err(err) => {
                self.error = Some(err);
                self.has_next_page = false;
                self.results.clear();
            }
        }
        true
    }
}

fn format_duration_secs(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return String::new();
    }
    let total = secs as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn curl_get_json(url: &str, cookie_header: Option<&str>) -> Option<Value> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sL",
        "--max-time",
        "5",
        "-H",
        "Accept: application/json",
        "-H",
        "Referer: https://kick.com/",
        "-A",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36",
    ]);
    if let Some(ck) = cookie_header {
        cmd.args(["-H", &format!("Cookie: {ck}")]);
    }
    cmd.arg(url);
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    serde_json::from_slice::<Value>(&out.stdout).ok()
}

fn download_thumb(id: &str, url: &str, dir: &PathBuf) -> Option<PathBuf> {
    if url.trim().is_empty() {
        return None;
    }
    let safe_id: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let path = dir.join(format!("{safe_id}.jpg"));
    if path.is_file() {
        return Some(path);
    }
    let mut bytes = Vec::new();
    if url.contains("kick.com") || url.contains("kick") {
        let mut cmd = Command::new("curl");
        cmd.args([
            "-sL",
            "--max-time",
            "3",
            "-H",
            "Referer: https://kick.com/",
            "-A",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
            url,
        ]);
        cmd.stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                bytes = out.stdout;
            }
        }
    } else if let Ok(resp) = ureq::get(url)
        .set("User-Agent", "Mozilla/5.0")
        .timeout(Duration::from_secs(4))
        .call()
    {
        let _ = std::io::Read::read_to_end(&mut resp.into_reader(), &mut bytes);
    }
    if bytes.is_empty() || bytes.starts_with(b"<") {
        return None;
    }
    let _ = fs::create_dir_all(dir);
    fs::write(&path, bytes).ok()?;
    Some(path)
}

fn hydrate_thumbs_parallel(items: &mut [SearchResultItem], thumb_urls: &[String], dir: &PathBuf) {
    let pairs: Vec<(usize, &str, &str)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| {
            let u = thumb_urls.get(i).map(|s| s.trim()).unwrap_or("");
            if it.thumb_path.is_none() && !u.is_empty() {
                Some((i, it.id.as_str(), u))
            } else {
                None
            }
        })
        .collect();

    if pairs.is_empty() {
        return;
    }

    let mut results: Vec<(usize, Option<PathBuf>)> = Vec::with_capacity(pairs.len());
    for chunk in pairs.chunks(6) {
        std::thread::scope(|s| {
            let handles: Vec<_> = chunk
                .iter()
                .map(|&(idx, id, url)| s.spawn(move || (idx, download_thumb(id, url, dir))))
                .collect();
            for h in handles {
                if let Ok(res) = h.join() {
                    results.push(res);
                }
            }
        });
    }
    for (idx, path) in results {
        if let Some(p) = path {
            if let Some(item) = items.get_mut(idx) {
                item.thumb_path = Some(p);
            }
        }
    }
}

fn run_search_worker(
    platform: SearchPlatform,
    query: &str,
    page: usize,
    game_filter: &str,
    thumb_dir: &PathBuf,
) -> Result<(Vec<SearchResultItem>, bool), String> {
    match platform {
        SearchPlatform::YouTube => search_youtube(query, page, thumb_dir),
        SearchPlatform::Twitch => search_twitch(query, page, game_filter, thumb_dir),
        SearchPlatform::Kick => search_kick(query, page, game_filter, thumb_dir),
    }
}

fn search_youtube(
    query: &str,
    page: usize,
    thumb_dir: &PathBuf,
) -> Result<(Vec<SearchResultItem>, bool), String> {
    let trimmed = query.trim();
    let start_idx = (page - 1) * SEARCH_PAGE_SIZE;
    let end = page * SEARCH_PAGE_SIZE + 1;

    if trimmed.is_empty() {
        let candidates = browser_cookies::detect_browser_candidates();
        for cand in candidates.iter().take(2) {
            if let Ok(mut feed) = run_ytdlp_flat_with_cookies(
                "https://www.youtube.com/",
                start_idx + 1,
                end,
                SearchPlatform::YouTube,
                thumb_dir,
                Some(cand.ytdl_spec.as_str()),
            ) {
                if !feed.is_empty() {
                    let has_next = feed.len() > SEARCH_PAGE_SIZE;
                    if feed.len() > SEARCH_PAGE_SIZE {
                        feed.truncate(SEARCH_PAGE_SIZE);
                    }
                    return Ok((feed, has_next));
                }
            }
        }

        if let Ok(mut trending) = run_ytdlp_flat(
            "https://www.youtube.com/feed/trending",
            start_idx + 1,
            end,
            SearchPlatform::YouTube,
            thumb_dir,
        ) {
            if !trending.is_empty() {
                let has_next = trending.len() > SEARCH_PAGE_SIZE;
                if trending.len() > SEARCH_PAGE_SIZE {
                    trending.truncate(SEARCH_PAGE_SIZE);
                }
                return Ok((trending, has_next));
            }
        }

        let fallback_spec = format!("ytsearch{end}:en vivo OR musica OR gaming");
        let mut fallback = run_ytdlp_flat(
            &fallback_spec,
            start_idx + 1,
            end,
            SearchPlatform::YouTube,
            thumb_dir,
        )?;
        let has_next = fallback.len() > SEARCH_PAGE_SIZE;
        if fallback.len() > SEARCH_PAGE_SIZE {
            fallback.truncate(SEARCH_PAGE_SIZE);
        }
        if fallback.is_empty() {
            return Err("No se pudo cargar el feed de YouTube.".to_string());
        }
        return Ok((fallback, has_next));
    }

    let mut items = Vec::new();

    if page == 1 && trimmed.starts_with('@') && !trimmed.contains(' ') {
        let handle = trimmed.trim_start_matches('@');
        let channel_url = format!("https://www.youtube.com/@{handle}/videos");
        if let Ok(mut ch_items) =
            run_ytdlp_flat(&channel_url, 1, 12, SearchPlatform::YouTube, thumb_dir)
        {
            for it in &mut ch_items {
                it.is_channel = true;
            }
            items.extend(ch_items);
        }
    }

    let search_spec = format!("ytsearch{end}:{trimmed}");
    let mut fetched = run_ytdlp_flat(
        &search_spec,
        start_idx + 1,
        end,
        SearchPlatform::YouTube,
        thumb_dir,
    )?;
    let has_next = fetched.len() > SEARCH_PAGE_SIZE;
    if fetched.len() > SEARCH_PAGE_SIZE {
        fetched.truncate(SEARCH_PAGE_SIZE);
    }

    for it in fetched {
        if !items.iter().any(|x| x.url == it.url) {
            items.push(it);
        }
    }

    if items.is_empty() {
        return Err("No se encontraron resultados en YouTube.".to_string());
    }
    Ok((items, has_next))
}

fn matches_game_filter(category: &str, game_filter: &str) -> bool {
    let gf = game_filter.trim();
    if gf.is_empty() {
        return true;
    }
    let cat_low = category.to_ascii_lowercase();
    let gf_low = gf.to_ascii_lowercase();
    cat_low == gf_low || cat_low.contains(&gf_low) || gf_low.contains(&cat_low)
}

fn read_firefox_cookie_token(host_hint: &str, cookie_name: &str) -> Option<String> {
    let appdata = env::var_os("APPDATA").map(PathBuf::from)?;
    let profiles_dir = appdata.join("Mozilla").join("Firefox").join("Profiles");
    let entries = fs::read_dir(profiles_dir).ok()?;
    for entry in entries.flatten() {
        let db = entry.path().join("cookies.sqlite");
        if !db.is_file() {
            continue;
        }
        let Ok(bytes) = fs::read(&db) else {
            continue;
        };
        let hay = String::from_utf8_lossy(&bytes);
        if !hay.contains(host_hint) {
            continue;
        }
        let mut search_from = 0usize;
        while let Some(pos) = hay[search_from..].find(cookie_name) {
            let abs = search_from + pos + cookie_name.len();
            let window = &hay[abs..(abs + 160).min(hay.len())];
            let mut best = String::new();
            let mut cur = String::new();
            for ch in window.chars() {
                if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '%' || ch == '=' {
                    cur.push(ch);
                } else {
                    if cur.len() >= 20 && best.is_empty() {
                        best = cur.clone();
                        break;
                    }
                    cur.clear();
                }
            }
            if best.is_empty() && cur.len() >= 20 {
                best = cur;
            }
            if !best.is_empty() {
                return Some(best);
            }
            search_from = abs;
        }
    }
    None
}

fn fetch_twitch_followed_live(
    auth_token: &str,
    game_filter: &str,
    thumb_dir: &PathBuf,
) -> Vec<SearchResultItem> {
    let mut items = Vec::new();
    let body = serde_json::json!({
        "query": "query { currentUser { followedLiveUsers(first: 24) { nodes { login displayName stream { id title viewersCount previewImageURL(width: 320, height: 180) game { name } } } } } }"
    });
    let Ok(resp) = ureq::post("https://gql.twitch.tv/gql")
        .set("Client-Id", "kimne78kx3ncx6brgo4mv6wki5h1ko")
        .set("Authorization", &format!("OAuth {auth_token}"))
        .set("Content-Type", "application/json")
        .timeout(Duration::from_secs(7))
        .send_json(body)
    else {
        return items;
    };
    let Ok(json) = resp.into_json::<Value>() else {
        return items;
    };
    let Some(nodes) = json
        .pointer("/data/currentUser/followedLiveUsers/nodes")
        .and_then(|v| v.as_array())
    else {
        return items;
    };

    for node in nodes {
        let login = node.get("login").and_then(|v| v.as_str()).unwrap_or("");
        if login.is_empty() {
            continue;
        }
        let Some(stream) = node.get("stream").filter(|s| !s.is_null()) else {
            continue;
        };
        let display = node
            .get("displayName")
            .and_then(|v| v.as_str())
            .unwrap_or(login);
        let category = stream
            .pointer("/game/name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if !matches_game_filter(&category, game_filter) {
            continue;
        }
        let title = stream
            .get("title")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(display)
            .to_string();
        let viewers = stream
            .get("viewersCount")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let thumb_url = stream
            .get("previewImageURL")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let id = format!("twitch_follow_{login}");
        let thumb_path = download_thumb(&id, thumb_url, thumb_dir);
        let dur_label = if viewers > 0 {
            format!("EN VIVO · {viewers} esp.")
        } else {
            "EN VIVO".to_string()
        };

        items.push(SearchResultItem {
            id,
            title,
            url: format!("https://www.twitch.tv/{login}"),
            channel: display.to_string(),
            category,
            duration_label: dur_label,
            thumb_path,
            is_live: true,
            is_channel: true,
            is_followed: true,
        });
    }
    items
}

fn fetch_twitch_public_live(game_filter: &str, thumb_dir: &PathBuf) -> Vec<SearchResultItem> {
    let mut items = Vec::new();
    let gf = game_filter.trim();
    let body = if gf.is_empty() {
        serde_json::json!({
            "query": "query { streams(first: 24) { edges { node { id title viewersCount previewImageURL(width: 320, height: 180) broadcaster { login displayName } game { name } } } } }"
        })
    } else {
        serde_json::json!({
            "query": "query($name: String!) { game(name: $name) { name streams(first: 24) { edges { node { id title viewersCount previewImageURL(width: 320, height: 180) broadcaster { login displayName } game { name } } } } } }",
            "variables": { "name": gf }
        })
    };

    let Ok(resp) = ureq::post("https://gql.twitch.tv/gql")
        .set("Client-Id", "kimne78kx3ncx6brgo4mv6wki5h1ko")
        .set("Content-Type", "application/json")
        .timeout(Duration::from_secs(8))
        .send_json(body)
    else {
        return items;
    };
    let Ok(json) = resp.into_json::<Value>() else {
        return items;
    };

    let edges = if gf.is_empty() {
        json.pointer("/data/streams/edges")
            .and_then(|v| v.as_array())
    } else {
        json.pointer("/data/game/streams/edges")
            .and_then(|v| v.as_array())
    };
    let Some(edges) = edges else {
        return items;
    };

    for edge in edges {
        let Some(node) = edge.get("node") else {
            continue;
        };
        let login = node
            .pointer("/broadcaster/login")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if login.is_empty() {
            continue;
        }
        let display = node
            .pointer("/broadcaster/displayName")
            .and_then(|v| v.as_str())
            .unwrap_or(login);
        let category = node
            .pointer("/game/name")
            .and_then(|v| v.as_str())
            .unwrap_or(gf)
            .to_string();
        let title = node
            .get("title")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(display)
            .to_string();
        let viewers = node
            .get("viewersCount")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let thumb_url = node
            .get("previewImageURL")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let id = format!("twitch_live_{login}");
        let thumb_path = download_thumb(&id, thumb_url, thumb_dir);
        let dur_label = if viewers > 0 {
            format!("EN VIVO · {viewers} esp.")
        } else {
            "EN VIVO".to_string()
        };

        items.push(SearchResultItem {
            id,
            title,
            url: format!("https://www.twitch.tv/{login}"),
            channel: display.to_string(),
            category,
            duration_label: dur_label,
            thumb_path,
            is_live: true,
            is_channel: true,
            is_followed: false,
        });
    }
    items
}

fn search_twitch(
    query: &str,
    page: usize,
    game_filter: &str,
    thumb_dir: &PathBuf,
) -> Result<(Vec<SearchResultItem>, bool), String> {
    let clean = query.trim().trim_start_matches('@');
    let mut items = Vec::new();
    let mut seen_urls = HashSet::new();

    if page == 1 {
        if let Some(token) = read_firefox_cookie_token("twitch.tv", "auth-token") {
            let followed = fetch_twitch_followed_live(&token, game_filter, thumb_dir);
            for it in followed {
                let matches_q = clean.is_empty()
                    || it
                        .channel
                        .to_ascii_lowercase()
                        .contains(&clean.to_ascii_lowercase())
                    || it
                        .title
                        .to_ascii_lowercase()
                        .contains(&clean.to_ascii_lowercase());
                if matches_q && seen_urls.insert(it.url.clone()) {
                    items.push(it);
                }
            }
        }
    }

    if clean.is_empty() {
        let public_live = fetch_twitch_public_live(game_filter, thumb_dir);
        for it in public_live {
            if seen_urls.insert(it.url.clone()) {
                items.push(it);
            }
        }
        if items.is_empty() {
            return Err(if game_filter.trim().is_empty() {
                "No se pudieron cargar directos en vivo de Twitch.".to_string()
            } else {
                format!(
                    "No se encontraron directos en vivo de «{}» en Twitch.",
                    game_filter.trim()
                )
            });
        }
        return Ok((items, false));
    }

    if page == 1 && !clean.contains(' ') {
        let ch_url = format!("https://www.twitch.tv/{clean}");
        if seen_urls.insert(ch_url.clone()) {
            items.push(SearchResultItem {
                id: format!("twitch_ch_{clean}"),
                title: format!("Canal en vivo / perfil: {clean}"),
                url: ch_url,
                channel: clean.to_string(),
                category: game_filter.trim().to_string(),
                duration_label: "Canal".to_string(),
                thumb_path: None,
                is_live: true,
                is_channel: true,
                is_followed: false,
            });
        }

        let videos_url = format!("https://www.twitch.tv/{clean}/videos");
        if let Ok(vods) = run_ytdlp_flat(&videos_url, 1, 16, SearchPlatform::Twitch, thumb_dir) {
            for it in vods {
                if seen_urls.insert(it.url.clone()) {
                    items.push(it);
                }
            }
        }
    }

    let gql_body = serde_json::json!([{
        "operationName": "SearchResultsPage_SearchResults",
        "variables": {
            "query": clean,
            "options": null
        },
        "extensions": {
            "persistedQuery": {
                "version": 1,
                "sha256Hash": "6ea6e6f66006485e41dbe3ebd69d5674c5b22896ce7b595d7fce6411a3790138"
            }
        }
    }]);

    if let Ok(resp) = ureq::post("https://gql.twitch.tv/gql")
        .set("Client-Id", "kimne78kx3ncx6brgo4mv6wki5h1ko")
        .set("Content-Type", "application/json")
        .timeout(Duration::from_secs(8))
        .send_json(gql_body)
    {
        if let Ok(json) = resp.into_json::<Value>() {
            if let Some(edges) = json
                .get(0)
                .and_then(|v| v.get("data"))
                .and_then(|d| d.get("searchFor"))
                .and_then(|s| s.get("channels"))
                .and_then(|c| c.get("edges"))
                .and_then(|e| e.as_array())
            {
                for edge in edges.iter().take(16) {
                    let Some(node) = edge.get("item") else {
                        continue;
                    };
                    let login = node.get("login").and_then(|v| v.as_str()).unwrap_or("");
                    if login.is_empty() {
                        continue;
                    }
                    let display = node
                        .get("displayName")
                        .and_then(|v| v.as_str())
                        .unwrap_or(login);
                    let is_live = node.get("stream").is_some_and(|s| !s.is_null());
                    let category = node
                        .pointer("/stream/game/name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if !game_filter.trim().is_empty()
                        && !matches_game_filter(&category, game_filter)
                    {
                        continue;
                    }
                    let url = format!("https://www.twitch.tv/{login}");
                    if seen_urls.insert(url.clone()) {
                        items.push(SearchResultItem {
                            id: format!("twitch_gql_{login}"),
                            title: format!(
                                "{display} ({})",
                                if is_live { "EN VIVO" } else { "Canal" }
                            ),
                            url,
                            channel: display.to_string(),
                            category,
                            duration_label: if is_live {
                                "EN VIVO".into()
                            } else {
                                "Canal".into()
                            },
                            thumb_path: None,
                            is_live,
                            is_channel: true,
                            is_followed: false,
                        });
                    }
                }
            }
        }
    }

    if items.is_empty() {
        return Err("No se encontraron canales o VODs en Twitch.".to_string());
    }
    Ok((items, false))
}

fn kick_subcategory_slug(game_filter: &str) -> Option<String> {
    let clean = game_filter.trim();
    if clean.is_empty() {
        return None;
    }
    let slug: String = clean
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let collapsed = slug
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if collapsed.is_empty() {
        None
    } else {
        Some(collapsed)
    }
}

fn fetch_kick_followed_live(
    session_cookie: &str,
    game_filter: &str,
) -> Vec<(SearchResultItem, String)> {
    let mut items = Vec::new();
    let cookie_hdr = format!("kick_session={session_cookie}");
    let Some(json) = curl_get_json(
        "https://kick.com/api/v2/channels/followed",
        Some(&cookie_hdr),
    ) else {
        return items;
    };
    let list = json
        .get("channels")
        .or_else(|| json.get("data"))
        .and_then(|v| v.as_array())
        .or_else(|| json.as_array());
    let Some(arr) = list else {
        return items;
    };

    for ch in arr {
        let is_live = ch.get("is_live").and_then(|v| v.as_bool()).unwrap_or(false)
            || ch.get("livestream").is_some_and(|l| !l.is_null());
        if !is_live {
            continue;
        }
        let slug = ch
            .get("channel_slug")
            .or_else(|| ch.get("slug"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if slug.is_empty() {
            continue;
        }
        let user_name = ch
            .get("user_username")
            .or_else(|| ch.pointer("/user/username"))
            .and_then(|v| v.as_str())
            .unwrap_or(slug);
        let category = ch
            .get("category_name")
            .or_else(|| ch.pointer("/categories/0/name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if !matches_game_filter(&category, game_filter) {
            continue;
        }
        let title = ch
            .get("session_title")
            .or_else(|| ch.pointer("/livestream/session_title"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(user_name)
            .to_string();
        let viewers = ch
            .get("viewer_count")
            .or_else(|| ch.pointer("/livestream/viewer_count"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let thumb_url = ch
            .get("banner_picture")
            .or_else(|| ch.pointer("/livestream/thumbnail/url"))
            .or_else(|| ch.get("profile_picture"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let id = format!("kick_follow_{slug}");
        let dur_label = if viewers > 0 {
            format!("EN VIVO · {viewers} esp.")
        } else {
            "EN VIVO".to_string()
        };

        items.push((
            SearchResultItem {
                id,
                title,
                url: format!("https://kick.com/{slug}"),
                channel: user_name.to_string(),
                category,
                duration_label: dur_label,
                thumb_path: None,
                is_live: true,
                is_channel: true,
                is_followed: true,
            },
            thumb_url,
        ));
    }
    items
}

fn fetch_kick_public_live_raw(
    page: usize,
    game_filter: &str,
) -> (Vec<(SearchResultItem, String)>, bool) {
    let mut urls = Vec::new();
    if let Some(slug) = kick_subcategory_slug(game_filter) {
        urls.push(format!(
            "https://kick.com/stream/livestreams/en?page={page}&limit={SEARCH_PAGE_SIZE}&subcategory={slug}"
        ));
    }
    urls.push(format!(
        "https://kick.com/stream/livestreams/en?page={page}&limit={SEARCH_PAGE_SIZE}"
    ));

    for endpoint in urls {
        let Some(json) = curl_get_json(&endpoint, None) else {
            continue;
        };
        let Some(arr) = json
            .get("data")
            .and_then(|v| v.as_array())
            .or_else(|| json.as_array())
        else {
            continue;
        };
        let has_next = json
            .get("next_page_url")
            .is_some_and(|v| !v.is_null() && v.as_str().is_some_and(|s| !s.is_empty()))
            || arr.len() >= SEARCH_PAGE_SIZE;

        let mut items = Vec::new();
        for entry in arr {
            let slug = entry
                .pointer("/channel/slug")
                .or_else(|| entry.get("slug"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if slug.is_empty() {
                continue;
            }
            let user_name = entry
                .pointer("/channel/user/username")
                .or_else(|| entry.pointer("/channel/slug"))
                .or_else(|| entry.get("slug"))
                .and_then(|v| v.as_str())
                .unwrap_or(slug);
            let category = entry
                .pointer("/categories/0/name")
                .or_else(|| entry.pointer("/subcategory/name"))
                .or_else(|| entry.pointer("/category/name"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if !matches_game_filter(&category, game_filter) {
                continue;
            }
            let title = entry
                .get("session_title")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(user_name)
                .to_string();
            let viewers = entry
                .get("viewer_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let thumb_url = entry
                .pointer("/thumbnail/src")
                .or_else(|| entry.pointer("/thumbnail/url"))
                .or_else(|| entry.pointer("/channel/user/profilepic"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let id = format!("kick_live_{slug}");
            let dur_label = if viewers > 0 {
                format!("EN VIVO · {viewers} esp.")
            } else {
                "EN VIVO".to_string()
            };

            items.push((
                SearchResultItem {
                    id,
                    title,
                    url: format!("https://kick.com/{slug}"),
                    channel: user_name.to_string(),
                    category,
                    duration_label: dur_label,
                    thumb_path: None,
                    is_live: true,
                    is_channel: true,
                    is_followed: false,
                },
                thumb_url,
            ));
        }
        if !items.is_empty() {
            return (items, has_next);
        }
    }
    (Vec::new(), false)
}

fn search_kick_direct_channel(clean: &str) -> Option<(SearchResultItem, String)> {
    let v2_url = format!("https://kick.com/api/v2/channels/{clean}");
    let v1_url = format!("https://kick.com/api/v1/channels/{clean}");
    let json = curl_get_json(&v2_url, None).or_else(|| curl_get_json(&v1_url, None))?;
    if json.get("id").is_none() && json.get("slug").is_none() {
        return None;
    }
    let slug = json.get("slug").and_then(|v| v.as_str()).unwrap_or(clean);
    let user_name = json
        .get("user")
        .and_then(|u| u.get("username"))
        .and_then(|v| v.as_str())
        .unwrap_or(slug);
    let is_live = json.get("livestream").is_some_and(|l| !l.is_null());
    let category = json
        .pointer("/livestream/categories/0/name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let thumb_url = json
        .get("livestream")
        .and_then(|l| l.get("thumbnail"))
        .and_then(|t| t.get("url"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            json.get("user")
                .and_then(|u| u.get("profile_pic"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or("")
        .to_string();

    Some((
        SearchResultItem {
            id: format!("kick_ch_{slug}"),
            title: if is_live {
                json.get("livestream")
                    .and_then(|l| l.get("session_title"))
                    .and_then(|v| v.as_str())
                    .unwrap_or(user_name)
                    .to_string()
            } else {
                format!("Canal de Kick: {user_name}")
            },
            url: format!("https://kick.com/{slug}"),
            channel: user_name.to_string(),
            category,
            duration_label: if is_live {
                "EN VIVO".into()
            } else {
                "Canal".into()
            },
            thumb_path: None,
            is_live,
            is_channel: true,
            is_followed: false,
        },
        thumb_url,
    ))
}

fn search_kick(
    query: &str,
    page: usize,
    game_filter: &str,
    thumb_dir: &PathBuf,
) -> Result<(Vec<SearchResultItem>, bool), String> {
    let clean = query.trim().trim_start_matches('@');
    let mut items = Vec::new();
    let mut thumb_urls = Vec::new();
    let mut seen_urls = HashSet::new();

    let cookie_opt = if page == 1 {
        read_firefox_cookie_token("kick.com", "kick_session")
    } else {
        None
    };

    if clean.is_empty() {
        let (followed_raw, (public_raw, has_next)) = std::thread::scope(|s| {
            let f_handle = cookie_opt
                .as_deref()
                .map(|ck| s.spawn(move || fetch_kick_followed_live(ck, game_filter)));
            let p_handle = s.spawn(|| fetch_kick_public_live_raw(page, game_filter));
            let f = f_handle.and_then(|h| h.join().ok()).unwrap_or_default();
            let p = p_handle.join().unwrap_or_default();
            (f, p)
        });

        for (it, turl) in followed_raw {
            if seen_urls.insert(it.url.clone()) {
                items.push(it);
                thumb_urls.push(turl);
            }
        }
        for (it, turl) in public_raw {
            if seen_urls.insert(it.url.clone()) {
                items.push(it);
                thumb_urls.push(turl);
            }
        }
        if items.is_empty() {
            return Err(if game_filter.trim().is_empty() {
                "No se pudieron cargar directos en vivo de Kick.".to_string()
            } else {
                format!(
                    "No se encontraron directos en vivo de «{}» en Kick.",
                    game_filter.trim()
                )
            });
        }
        hydrate_thumbs_parallel(&mut items, &thumb_urls, thumb_dir);
        return Ok((items, has_next));
    }

    let (followed_raw, direct_raw, (public_raw, _)) = std::thread::scope(|s| {
        let f_handle = cookie_opt
            .as_deref()
            .map(|ck| s.spawn(move || fetch_kick_followed_live(ck, game_filter)));
        let d_handle = if page == 1 && !clean.contains(' ') {
            Some(s.spawn(|| search_kick_direct_channel(clean)))
        } else {
            None
        };
        let p_handle = s.spawn(|| fetch_kick_public_live_raw(1, game_filter));

        let f = f_handle.and_then(|h| h.join().ok()).unwrap_or_default();
        let d = d_handle.and_then(|h| h.join().ok()).flatten();
        let p = p_handle.join().unwrap_or_default();
        (f, d, p)
    });

    let q_low = clean.to_ascii_lowercase();
    for (it, turl) in followed_raw {
        let matches_q = it.channel.to_ascii_lowercase().contains(&q_low)
            || it.title.to_ascii_lowercase().contains(&q_low);
        if matches_q && seen_urls.insert(it.url.clone()) {
            items.push(it);
            thumb_urls.push(turl);
        }
    }

    if let Some((it, turl)) = direct_raw {
        if seen_urls.insert(it.url.clone()) {
            items.push(it);
            thumb_urls.push(turl);
        }
    }

    for (it, turl) in public_raw {
        if (it.channel.to_ascii_lowercase().contains(&q_low)
            || it.title.to_ascii_lowercase().contains(&q_low)
            || it.category.to_ascii_lowercase().contains(&q_low))
            && seen_urls.insert(it.url.clone())
        {
            items.push(it);
            thumb_urls.push(turl);
        }
    }

    if items.is_empty() {
        let direct_url = format!("https://kick.com/{clean}");
        items.push(SearchResultItem {
            id: format!("kick_direct_{clean}"),
            title: format!("Abrir canal Kick: {clean}"),
            url: direct_url,
            channel: clean.to_string(),
            category: String::new(),
            duration_label: "Canal".into(),
            thumb_path: None,
            is_live: false,
            is_channel: true,
            is_followed: false,
        });
        thumb_urls.push(String::new());
    }

    hydrate_thumbs_parallel(&mut items, &thumb_urls, thumb_dir);
    Ok((items, false))
}

fn run_ytdlp_flat(
    target: &str,
    start: usize,
    end: usize,
    platform: SearchPlatform,
    thumb_dir: &PathBuf,
) -> Result<Vec<SearchResultItem>, String> {
    run_ytdlp_flat_with_cookies(target, start, end, platform, thumb_dir, None)
}

fn run_ytdlp_flat_with_cookies(
    target: &str,
    start: usize,
    end: usize,
    platform: SearchPlatform,
    thumb_dir: &PathBuf,
    cookies_spec: Option<&str>,
) -> Result<Vec<SearchResultItem>, String> {
    let mut cmd = crate::streaming::ytdlp_command();
    if let Some(spec) = cookies_spec {
        cmd.args(["--cookies-from-browser", spec]);
    }
    cmd.args([
        "--flat-playlist",
        "--dump-json",
        "--no-warnings",
        "--skip-download",
        "--playlist-start",
        &start.to_string(),
        "--playlist-end",
        &end.to_string(),
        target,
    ]);
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd
        .output()
        .map_err(|e| format!("No se pudo ejecutar yt-dlp: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut items = Vec::new();

    for line in stdout.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let id = v
            .get("id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let playlist_id = v
            .get("playlist_id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim();
        let ie_key = v
            .get("ie_key")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim();
        let title = v
            .get("title")
            .and_then(|x| x.as_str())
            .unwrap_or("Sin título")
            .to_string();
        let raw_url = v
            .get("webpage_url")
            .or_else(|| v.get("url"))
            .and_then(|x| x.as_str())
            .map(str::trim)
            .unwrap_or("");
        let is_playlist_id = |s: &str| {
            s.starts_with("RD")
                || s.starts_with("PL")
                || s.starts_with("OLAK")
                || s.starts_with("UU")
                || s.starts_with("LL")
                || s.starts_with("FL")
                || s.starts_with("UL")
        };
        let mut url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
            raw_url.to_string()
        } else if platform == SearchPlatform::YouTube && raw_url.starts_with('/') {
            format!("https://www.youtube.com{raw_url}")
        } else if platform == SearchPlatform::YouTube
            && !raw_url.is_empty()
            && (is_playlist_id(raw_url)
                || ie_key.eq_ignore_ascii_case("YoutubeTab")
                || ie_key.eq_ignore_ascii_case("YoutubePlaylist"))
        {
            format!("https://www.youtube.com/playlist?list={raw_url}")
        } else if platform == SearchPlatform::YouTube
            && !raw_url.is_empty()
            && !raw_url.contains('/')
        {
            format!("https://www.youtube.com/watch?v={raw_url}")
        } else if platform == SearchPlatform::YouTube && !playlist_id.is_empty() && !id.is_empty() {
            if playlist_id.starts_with("RD") {
                format!("https://www.youtube.com/watch?v={id}&list={playlist_id}&start_radio=1")
            } else {
                format!("https://www.youtube.com/watch?v={id}&list={playlist_id}")
            }
        } else if platform == SearchPlatform::YouTube && !id.is_empty() {
            if is_playlist_id(&id)
                || ie_key.eq_ignore_ascii_case("YoutubeTab")
                || ie_key.eq_ignore_ascii_case("YoutubePlaylist")
            {
                format!("https://www.youtube.com/playlist?list={id}")
            } else {
                format!("https://www.youtube.com/watch?v={id}")
            }
        } else {
            String::new()
        };
        if platform == SearchPlatform::YouTube && !url.is_empty() {
            url = crate::streaming::normalize_youtube_mix_url(&url);
            if crate::streaming::is_youtube_playlist_url(&url) {
                eprintln!(
                    "[KYNEX] yt_search Mix/playlist: title={:?} url={}",
                    title, url
                );
            }
        }
        if url.is_empty() {
            continue;
        }
        let channel = v
            .get("channel")
            .or_else(|| v.get("uploader"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let is_live = v.get("live_status").and_then(|x| x.as_str()) == Some("is_live");
        let dur = v.get("duration").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let duration_label = if is_live {
            "EN VIVO".to_string()
        } else {
            format_duration_secs(dur)
        };
        let thumb_url = v
            .get("thumbnails")
            .and_then(|t| t.as_array())
            .and_then(|arr| arr.first())
            .and_then(|t| t.get("url"))
            .and_then(|u| u.as_str())
            .or_else(|| v.get("thumbnail").and_then(|u| u.as_str()))
            .unwrap_or("");
        let item_id = if id.is_empty() { url.clone() } else { id };
        let thumb_path = download_thumb(&item_id, thumb_url, thumb_dir);

        items.push(SearchResultItem {
            id: item_id,
            title,
            url,
            channel,
            category: String::new(),
            duration_label,
            thumb_path,
            is_live,
            is_channel: false,
            is_followed: false,
        });
    }

    Ok(items)
}
