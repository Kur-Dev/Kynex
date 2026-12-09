use crate::browser_cookies;
use crate::stream_cache::CachedStreamEntry;
use crate::streaming;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, PartialEq)]
pub enum TempDownloadStatus {
    Idle,
    Downloading { progress: f32, quality: String },
    Ready(PathBuf),
    Error(String),
}

#[derive(Clone, Debug)]
pub struct TempQualityOption {
    pub id: String,
    pub label: String,
    pub ytdl_format: String,
    pub size_label: String,
}

#[derive(Clone, Debug)]
pub struct TempReadyEntry {
    pub url: String,
    pub title: String,
    pub quality: String,
    pub size_label: String,
}

#[derive(Clone, Debug)]
pub struct TempProbeResult {
    pub url: String,
    pub title: String,
    pub options: Vec<TempQualityOption>,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub enum TempDownloadEvent {
    ProbeReady(TempProbeResult),
    Completed {
        url: String,
        title: String,
        path: PathBuf,
    },
    Failed {
        error: String,
    },
}

struct ActiveJob {
    title: String,
    quality: String,
    progress: f32,
    cancel_flag: Arc<AtomicBool>,
}

struct ReadyRecord {
    title: String,
    quality: String,
    path: PathBuf,
    size_bytes: u64,
}

struct TempInner {
    ready: HashMap<String, ReadyRecord>,
    active: HashMap<String, ActiveJob>,
    errors: HashMap<String, String>,
    events: Vec<TempDownloadEvent>,
}

pub struct TempVideoCache {
    dir: PathBuf,
    inner: Arc<Mutex<TempInner>>,
}

impl Default for TempVideoCache {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TempVideoCache {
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

pub fn format_bytes_label(bytes: u64, approx: bool) -> String {
    let prefix = if approx { "~" } else { "" };
    if bytes >= 1_073_741_824 {
        format!("{prefix}{:.2} GB", bytes as f64 / 1_073_741_824.0)
    } else {
        let mb = (bytes as f64 / 1_048_576.0).max(1.0);
        format!("{prefix}{mb:.0} MB")
    }
}

fn format_size_bytes(fmt: &Value, duration_secs: f64, is_audio_only: bool) -> Option<(u64, bool)> {
    if let Some(exact) = fmt.get("filesize").and_then(|v| v.as_u64()) {
        if exact > 0 {
            return Some((exact, false));
        }
    }
    if let Some(approx) = fmt.get("filesize_approx").and_then(|v| v.as_u64()) {
        if approx > 0 {
            return Some((approx, true));
        }
    }
    if duration_secs > 1.0 {
        let kbps = if is_audio_only {
            fmt.get("abr")
                .or_else(|| fmt.get("tbr"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
        } else {
            fmt.get("vbr")
                .or_else(|| fmt.get("tbr"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
        };
        if kbps > 0.0 {
            let est = ((kbps * 1000.0 / 8.0) * duration_secs).round() as u64;
            if est > 0 {
                return Some((est, true));
            }
        }
    }
    None
}

fn fallback_kbps_for_tier(id: &str) -> f64 {
    match id {
        "best" => 4500.0,
        "1080" => 4000.0,
        "720" => 2200.0,
        "480" => 1100.0,
        "360" => 650.0,
        _ => 1800.0,
    }
}

pub fn build_quality_options_from_json(json: &Value) -> Vec<TempQualityOption> {
    let duration = json.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let formats = json
        .get("formats")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let best_audio_bytes = formats
        .iter()
        .filter(|f| {
            let vcodec = f.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none");
            let acodec = f.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");
            vcodec == "none" && acodec != "none"
        })
        .max_by_key(|f| {
            f.get("abr")
                .or_else(|| f.get("tbr"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as u64
        })
        .and_then(|f| format_size_bytes(f, duration, true));

    let tiers: [(&str, &str, Option<i64>, &str); 5] = [
        ("best", "Mejor disponible", None, "bestvideo+bestaudio/best"),
        (
            "1080",
            "1080p (Full HD)",
            Some(1080),
            "bestvideo[height<=1080]+bestaudio/best[height<=1080]",
        ),
        (
            "720",
            "720p (HD)",
            Some(720),
            "bestvideo[height<=720]+bestaudio/best[height<=720]",
        ),
        (
            "480",
            "480p",
            Some(480),
            "bestvideo[height<=480]+bestaudio/best[height<=480]",
        ),
        (
            "360",
            "360p (Liviano)",
            Some(360),
            "bestvideo[height<=360]+bestaudio/best[height<=360]",
        ),
    ];

    let mut out = Vec::with_capacity(tiers.len());
    for (id, base_label, max_h, ytdl_fmt) in tiers {
        let matched_video = formats
            .iter()
            .filter(|f| {
                let vcodec = f.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none");
                if vcodec == "none" {
                    return false;
                }
                let h = f.get("height").and_then(|v| v.as_i64()).unwrap_or(0);
                match max_h {
                    Some(limit) => h > 0 && h <= limit,
                    None => true,
                }
            })
            .max_by_key(|f| {
                let h = f.get("height").and_then(|v| v.as_i64()).unwrap_or(0);
                let fps = f.get("fps").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
                let br = f
                    .get("vbr")
                    .or_else(|| f.get("tbr"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as i64;
                (h, fps, br)
            });

        let label = if id == "best" {
            if let Some(vf) = matched_video {
                let h = vf.get("height").and_then(|v| v.as_i64()).unwrap_or(0);
                let fps = vf
                    .get("fps")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
                    .round() as i64;
                if h > 0 && fps >= 48 {
                    format!("Mejor disponible ({h}p · {fps}fps)")
                } else if h > 0 {
                    format!("Mejor disponible ({h}p)")
                } else {
                    base_label.to_string()
                }
            } else {
                base_label.to_string()
            }
        } else {
            base_label.to_string()
        };

        let size_label = if let Some(vf) = matched_video {
            let acodec = vf.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");
            let has_muxed_audio = acodec != "none";
            let v_sz = format_size_bytes(vf, duration, false);
            match (v_sz, has_muxed_audio, best_audio_bytes) {
                (Some((vb, va)), true, _) => format_bytes_label(vb, va),
                (Some((vb, va)), false, Some((ab, aa))) => {
                    let total = vb.saturating_add(ab);
                    format_bytes_label(total, va || aa)
                }
                (Some((vb, va)), false, None) => format_bytes_label(vb, va),
                _ => estimate_by_duration(id, duration),
            }
        } else {
            estimate_by_duration(id, duration)
        };

        out.push(TempQualityOption {
            id: id.to_string(),
            label,
            ytdl_format: ytdl_fmt.to_string(),
            size_label,
        });
    }

    out
}

fn estimate_by_duration(tier_id: &str, duration: f64) -> String {
    if duration > 1.0 {
        let kbps = fallback_kbps_for_tier(tier_id);
        let est = ((kbps * 1000.0 / 8.0) * duration).round() as u64;
        if est > 0 {
            return format_bytes_label(est, true);
        }
    }
    "Peso variable".to_string()
}

pub fn default_options_for_duration(duration: f64) -> Vec<TempQualityOption> {
    let tiers = [
        ("best", "Mejor disponible", "bestvideo+bestaudio/best"),
        (
            "1080",
            "1080p (Full HD)",
            "bestvideo[height<=1080]+bestaudio/best[height<=1080]",
        ),
        (
            "720",
            "720p (HD)",
            "bestvideo[height<=720]+bestaudio/best[height<=720]",
        ),
        (
            "480",
            "480p",
            "bestvideo[height<=480]+bestaudio/best[height<=480]",
        ),
        (
            "360",
            "360p (Liviano)",
            "bestvideo[height<=360]+bestaudio/best[height<=360]",
        ),
    ];
    tiers
        .into_iter()
        .map(|(id, label, fmt)| {
            let size_label = estimate_by_duration(id, duration);
            TempQualityOption {
                id: id.to_string(),
                label: label.to_string(),
                ytdl_format: fmt.to_string(),
                size_label,
            }
        })
        .collect()
}

fn parse_progress_percent(line: &str) -> Option<f32> {
    let idx = line.find('%')?;
    let before = &line[..idx];
    let num_str = before.split_whitespace().next_back()?;
    let pct: f32 = num_str.parse().ok()?;
    Some((pct / 100.0).clamp(0.0, 1.0))
}

fn probe_ytdlp_json(
    url: &str,
    cookie_arg: Option<&str>,
) -> Result<Value, streaming::StreamFailureHint> {
    let mut cmd = Command::new("yt-dlp");
    cmd.args([
        "-J",
        "--no-playlist",
        "--no-warnings",
        "--socket-timeout",
        "10",
    ]);
    if let Some(cookie) = cookie_arg {
        cmd.args(["--cookies-from-browser", cookie]);
    }
    cmd.arg(url);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd
        .output()
        .map_err(|_| streaming::StreamFailureHint::Other)?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        if browser_cookies::is_dpapi_error(&stderr) {
            return Err(streaming::StreamFailureHint::CookieDpapiFailed);
        }
        if browser_cookies::is_auth_or_age_error(&stderr) {
            return Err(streaming::StreamFailureHint::RequiresAuthOrAge);
        }
        return Err(streaming::StreamFailureHint::Other);
    }
    serde_json::from_slice::<Value>(&out.stdout).map_err(|_| streaming::StreamFailureHint::Other)
}

pub fn effective_limit_mbps(limit_mbps: f64, use_half: bool) -> f64 {
    if !limit_mbps.is_finite() || limit_mbps <= 0.0 {
        return 0.0;
    }
    if use_half {
        (limit_mbps * 0.5).max(1.0)
    } else {
        limit_mbps
    }
}

fn remove_files_with_stem(dir: &PathBuf, stem: &str) {
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(stem))
            {
                let _ = fs::remove_file(path);
            }
        }
    }
}

impl TempVideoCache {
    pub fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("kynex_temp_videos_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        Self {
            dir,
            inner: Arc::new(Mutex::new(TempInner {
                ready: HashMap::new(),
                active: HashMap::new(),
                errors: HashMap::new(),
                events: Vec::new(),
            })),
        }
    }

    pub fn ready_path(&self, url: &str) -> Option<PathBuf> {
        let guard = self.inner.lock().ok()?;
        guard
            .ready
            .get(url)
            .map(|r| &r.path)
            .filter(|p| p.is_file())
            .cloned()
    }

    pub fn list_ready(&self) -> Vec<TempReadyEntry> {
        let Ok(guard) = self.inner.lock() else {
            return Vec::new();
        };
        guard
            .ready
            .iter()
            .filter(|(_, r)| r.path.is_file())
            .map(|(url, r)| TempReadyEntry {
                url: url.clone(),
                title: r.title.clone(),
                quality: r.quality.clone(),
                size_label: format_bytes_label(r.size_bytes, false),
            })
            .collect()
    }

    pub fn status_for(&self, url: &str) -> TempDownloadStatus {
        let Ok(guard) = self.inner.lock() else {
            return TempDownloadStatus::Idle;
        };
        if let Some(rec) = guard.ready.get(url) {
            if rec.path.is_file() {
                return TempDownloadStatus::Ready(rec.path.clone());
            }
        }
        if let Some(job) = guard.active.get(url) {
            return TempDownloadStatus::Downloading {
                progress: job.progress,
                quality: job.quality.clone(),
            };
        }
        if let Some(err) = guard.errors.get(url) {
            return TempDownloadStatus::Error(err.clone());
        }
        TempDownloadStatus::Idle
    }

    pub fn active_count(&self) -> usize {
        self.inner.lock().map(|g| g.active.len()).unwrap_or(0)
    }

    pub fn poll_events(&self) -> Vec<TempDownloadEvent> {
        let Ok(mut guard) = self.inner.lock() else {
            return Vec::new();
        };
        std::mem::take(&mut guard.events)
    }

    pub fn probe_options(&self, url: &str, fallback_title: &str, known_duration: f64) {
        let url_owned = url.to_string();
        let fallback_owned = fallback_title.to_string();
        let inner = Arc::clone(&self.inner);

        std::thread::spawn(move || {
            let mut json_opt = None;
            match probe_ytdlp_json(&url_owned, None) {
                Ok(v) => json_opt = Some(v),
                Err(streaming::StreamFailureHint::RequiresAuthOrAge)
                    if streaming::needs_browser_cookies_fallback(&url_owned) =>
                {
                    for cand in browser_cookies::detect_browser_candidates() {
                        match probe_ytdlp_json(&url_owned, Some(&cand.ytdl_spec)) {
                            Ok(v) => {
                                browser_cookies::mark_working_browser(cand.name);
                                json_opt = Some(v);
                                break;
                            }
                            Err(streaming::StreamFailureHint::CookieDpapiFailed) => {
                                browser_cookies::mark_browser_dpapi_failed(cand.name);
                            }
                            Err(_) => {}
                        }
                    }
                }
                Err(_) => {}
            }

            let res = match json_opt {
                Some(json) => {
                    let title = json
                        .get("title")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&fallback_owned)
                        .to_string();
                    let options = build_quality_options_from_json(&json);
                    TempProbeResult {
                        url: url_owned,
                        title,
                        options,
                        error: None,
                    }
                }
                None => TempProbeResult {
                    url: url_owned,
                    title: fallback_owned,
                    options: default_options_for_duration(known_duration),
                    error: if known_duration > 1.0 {
                        None
                    } else {
                        Some(
                            "No se pudo estimar el peso exacto; podés elegir calidad igual.".into(),
                        )
                    },
                },
            };

            if let Ok(mut guard) = inner.lock() {
                guard.events.push(TempDownloadEvent::ProbeReady(res));
            }
        });
    }

    pub fn start_download_with_cached(
        &self,
        url: &str,
        title: &str,
        _opt_id: &str,
        ytdl_format: &str,
        quality_label: &str,
        limit_mbps: f64,
        use_half: bool,
        _cached: Option<CachedStreamEntry>,
    ) {
        if !streaming::is_stream_url(url) {
            return;
        }
        let cancel_flag = Arc::new(AtomicBool::new(false));
        {
            let Ok(mut guard) = self.inner.lock() else {
                return;
            };
            if guard.ready.get(url).is_some_and(|r| r.path.is_file()) {
                return;
            }
            if guard.active.contains_key(url) {
                return;
            }
            guard.errors.remove(url);
            guard.active.insert(
                url.to_string(),
                ActiveJob {
                    title: title.to_string(),
                    quality: quality_label.to_string(),
                    progress: 0.0,
                    cancel_flag: Arc::clone(&cancel_flag),
                },
            );
        }

        let url_owned = url.to_string();
        let title_owned = title.to_string();
        let quality_owned = quality_label.to_string();
        let fmt_owned = ytdl_format.to_string();
        let dir = self.dir.clone();
        let inner = Arc::clone(&self.inner);
        let eff_mbps = effective_limit_mbps(limit_mbps, use_half);

        std::thread::spawn(move || {
            let _ = fs::create_dir_all(&dir);
            let stem = hash_url(&url_owned);
            remove_files_with_stem(&dir, &stem);
            let out_tpl = dir.join(format!("{stem}.%(ext)s"));
            let final_mp4 = dir.join(format!("{stem}.mp4"));

            let mut cmd = Command::new("yt-dlp");
            cmd.args([
                "--no-playlist",
                "--no-warnings",
                "--newline",
                "--merge-output-format",
                "mp4",
                "--audio-multistreams",
                "-f",
                &fmt_owned,
                "-o",
                &out_tpl.to_string_lossy(),
            ]);
            if eff_mbps > 0.0 {
                let kbps = ((eff_mbps * 125_000.0) / 1024.0).round().max(64.0) as u64;
                cmd.args(["--limit-rate", &format!("{kbps}K")]);
            }
            // Intentamos siempre primero sin --cookies-from-browser para evitar fallos DPAPI innecesarios.
            cmd.arg(&url_owned);
            cmd.stdout(Stdio::piped()).stderr(Stdio::null());
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);

            let Ok(mut child) = cmd.spawn() else {
                if let Ok(mut guard) = inner.lock() {
                    guard.active.remove(&url_owned);
                    let err = "No se encontró yt-dlp para descargar".to_string();
                    guard.errors.insert(url_owned.clone(), err.clone());
                    guard.events.push(TempDownloadEvent::Failed { error: err });
                }
                return;
            };

            if let Some(stdout) = child.stdout.take() {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    if cancel_flag.load(Ordering::Relaxed) {
                        let _ = child.kill();
                        break;
                    }
                    if let Some(p) = parse_progress_percent(&line) {
                        if let Ok(mut guard) = inner.lock() {
                            if let Some(job) = guard.active.get_mut(&url_owned) {
                                // Reservamos el 100% para cuando termine el merge video+audio
                                job.progress = (p * 0.98).min(0.98);
                            }
                        }
                    }
                }
            }

            let status = child.wait();
            if cancel_flag.load(Ordering::Relaxed) {
                remove_files_with_stem(&dir, &stem);
                if let Ok(mut guard) = inner.lock() {
                    guard.active.remove(&url_owned);
                }
                return;
            }

            let ok = status.map(|s| s.success()).unwrap_or(false);
            let found_file = if final_mp4.is_file() {
                Some(final_mp4)
            } else {
                fs::read_dir(&dir).ok().and_then(|rd| {
                    rd.flatten().map(|e| e.path()).find(|p| {
                        p.is_file()
                            && p.file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|n| n.starts_with(&stem) && !n.ends_with(".part"))
                    })
                })
            };

            if let Ok(mut guard) = inner.lock() {
                let job_title = guard
                    .active
                    .remove(&url_owned)
                    .map(|j| j.title)
                    .unwrap_or_else(|| title_owned.clone());

                if ok {
                    if let Some(path) = found_file {
                        let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                        guard.ready.insert(
                            url_owned.clone(),
                            ReadyRecord {
                                title: job_title.clone(),
                                quality: quality_owned,
                                path: path.clone(),
                                size_bytes,
                            },
                        );
                        guard.events.push(TempDownloadEvent::Completed {
                            url: url_owned,
                            title: job_title,
                            path,
                        });
                        return;
                    }
                }
                remove_files_with_stem(&dir, &stem);
                let err = "No se pudo completar la descarga temporal (video + audio).".to_string();
                guard.errors.insert(url_owned.clone(), err.clone());
                guard.events.push(TempDownloadEvent::Failed { error: err });
            }
        });
    }

    pub fn cancel_url(&self, url: &str) {
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(job) = guard.active.remove(url) {
                job.cancel_flag.store(true, Ordering::Relaxed);
            }
            guard.errors.remove(url);
        }
        let stem = hash_url(url);
        remove_files_with_stem(&self.dir, &stem);
    }

    pub fn cleanup_all(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            for (_, job) in guard.active.drain() {
                job.cancel_flag.store(true, Ordering::Relaxed);
            }
            guard.ready.clear();
            guard.errors.clear();
            guard.events.clear();
        }
        if self.dir.exists() {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}
