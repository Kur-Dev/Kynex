use crate::browser_cookies::BrowserCandidate;
use std::process::Command;
use std::time::Instant;

/// Indica si una ruta o enlace corresponde a un stream HTTP/HTTPS.
pub fn is_stream_url(path: &str) -> bool {
    let lower = path.trim_start().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

pub fn is_youtube_url(url: &str) -> bool {
    let host = stream_host_label(url).to_ascii_lowercase();
    host.contains("youtube.com") || host == "youtu.be" || host.ends_with(".youtu.be")
}

/// Plataformas donde yt-dlp puede requerir cookies del navegador para +18, login o clips privados.
pub fn needs_browser_cookies_fallback(url: &str) -> bool {
    let host = stream_host_label(url)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    is_youtube_url(url)
        || host.contains("tiktok.com")
        || host.contains("instagram.com")
        || host == "x.com"
        || host.ends_with(".x.com")
        || host.contains("twitter.com")
        || host.contains("reddit.com")
        || host == "redd.it"
}

/// Detecta si la URL apunta a un canal en directo probable (Twitch/Kick/YouTube Live)
/// evitando falsos positivos en VODs o clips.
pub fn is_likely_live_channel_url(url: &str) -> bool {
    let trimmed = url.trim();
    let host = stream_host_label(trimmed)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &lower[8..]
    } else if lower.starts_with("http://") {
        &lower[7..]
    } else {
        &lower
    };
    let path_only = rest.split(['?', '#']).next().unwrap_or(rest);
    let segments: Vec<&str> = path_only
        .split('/')
        .skip(1)
        .filter(|s| !s.is_empty())
        .collect();

    if host.contains("twitch.tv") {
        let Some(&first) = segments.first() else {
            return false;
        };
        if matches!(
            first,
            "videos" | "directory" | "downloads" | "jobs" | "turbo" | "settings"
        ) {
            return false;
        }
        if segments
            .iter()
            .any(|&s| s == "clip" || s == "clips" || s == "videos")
        {
            return false;
        }
        return true;
    }

    if host.contains("kick.com") {
        let Some(&first) = segments.first() else {
            return false;
        };
        if matches!(
            first,
            "categories" | "browse" | "following" | "transactions"
        ) {
            return false;
        }
        if segments
            .iter()
            .any(|&s| s == "video" || s == "videos" || s == "clip" || s == "clips")
        {
            return false;
        }
        return true;
    }

    if is_youtube_url(trimmed) {
        return segments.contains(&"live");
    }

    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlValidationError {
    Empty,
    InvalidScheme,
    MalformedUrl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamFailureHint {
    RequiresAuthOrAge,
    BotCheck,
    CookieDpapiFailed,
    HttpForbiddenOrRateLimit,
    MissingDependency,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlDialogError {
    ConnectionFailed,
    InvalidAddress,
    UnsupportedFormat,
    RequiresAgeVerification,
    BotVerificationRequired,
    CookieDecryptionFailed,
    HttpForbiddenOrRateLimit,
    MissingDependency,
    MissingYtDlp,
    PlaylistLoadFailed,
}

impl UrlDialogError {
    pub fn message(self) -> &'static str {
        match self {
            UrlDialogError::ConnectionFailed => {
                "No se pudo conectar o resolver el video. Revisa tu conexión o actualiza yt-dlp"
            }
            UrlDialogError::InvalidAddress => {
                "Dirección no válida. Revisa que el enlace esté completo"
            }
            UrlDialogError::UnsupportedFormat => "Formato no compatible",
            UrlDialogError::RequiresAgeVerification => {
                "Contenido restringido (+18) o con inicio de sesión. Elige un navegador en Clic derecho → Cookies de navegador"
            }
            UrlDialogError::BotVerificationRequired => {
                "YouTube pidió verificación antibot. Elige un navegador en Clic derecho → Cookies de navegador o actualiza yt-dlp"
            }
            UrlDialogError::CookieDecryptionFailed => {
                "El navegador tiene bloqueada o cifrada (v20) la base de cookies. Cierra el navegador, usa Firefox o vuelve a Ninguno"
            }
            UrlDialogError::HttpForbiddenOrRateLimit => {
                "El servidor rechazó la solicitud (HTTP 403/429). Prueba actualizar yt-dlp o usar cookies de navegador"
            }
            UrlDialogError::MissingDependency => {
                "Falta una dependencia para resolver YouTube (ffmpeg o runtime JS/Deno). Revisa la consola"
            }
            UrlDialogError::MissingYtDlp => {
                "No se encontró yt-dlp.exe junto a Kynex.exe ni en el PATH del sistema"
            }
            UrlDialogError::PlaylistLoadFailed => {
                "No se pudo cargar la playlist o Mix de YouTube. Revisa tu conexión o que el enlace sea público"
            }
        }
    }
}

/// Valida y normaliza una URL pegada o escrita por el usuario sin recortar parámetros ni rutas válidas.
pub fn validate_stream_url(raw: &str) -> Result<String, UrlValidationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(UrlValidationError::Empty);
    }

    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &trimmed[8..]
    } else if lower.starts_with("http://") {
        &trimmed[7..]
    } else {
        return Err(UrlValidationError::InvalidScheme);
    };

    if trimmed.chars().any(char::is_whitespace) {
        return Err(UrlValidationError::MalformedUrl);
    }

    let host_and_port = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host_and_port
        .split('@')
        .next_back()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");

    let valid_host = !host.is_empty()
        && !host.starts_with('.')
        && !host.ends_with('.')
        && (host.eq_ignore_ascii_case("localhost") || host.contains('.'));

    if !valid_host {
        return Err(UrlValidationError::MalformedUrl);
    }

    Ok(trimmed.to_string())
}

/// Extrae el host legible (ej. `cdn.ejemplo.org`) para mostrar en la lista mixta.
pub fn stream_host_label(url: &str) -> String {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &trimmed[8..]
    } else if lower.starts_with("http://") {
        &trimmed[7..]
    } else {
        trimmed
    };

    let host_port = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host_port.split('@').next_back().unwrap_or(host_port);
    if host.is_empty() {
        "Transmisión en red".to_string()
    } else {
        host.to_string()
    }
}

/// Extrae un título provisional legible a partir de la URL mientras se resuelve `media-title`.
pub fn stream_display_title(url: &str) -> String {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &trimmed[8..]
    } else if lower.starts_with("http://") {
        &trimmed[7..]
    } else {
        trimmed
    };

    let without_query = rest.split(['?', '#']).next().unwrap_or(rest);
    if let Some(slash_idx) = without_query.find('/') {
        let path = &without_query[slash_idx + 1..];
        if let Some(last) = path.rsplit('/').find(|seg| !seg.trim().is_empty()) {
            let seg_lower = last.to_ascii_lowercase();
            let is_generic = matches!(
                seg_lower.as_str(),
                "watch"
                    | "embed"
                    | "shorts"
                    | "live"
                    | "playlist"
                    | "playlist.m3u8"
                    | "index.m3u8"
                    | "master.m3u8"
                    | "videoplayback"
                    | "v"
                    | "video"
                    | "reel"
                    | "reels"
            );
            if !is_generic && !seg_lower.contains('=') && !seg_lower.contains('&') {
                return last.to_string();
            }
        }
    }

    stream_host_label(url)
}

/// Comprueba si el `media-title` devuelto por libmpv es un título real (no parámetros CDN, URL cruda ni `watch`).
pub fn is_meaningful_media_title(title: &str, url: &str) -> bool {
    let t = title.trim();
    if t.is_empty() || is_stream_url(t) || t == url.trim() {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    if lower == "watch"
        || lower.starts_with("watch?")
        || lower.starts_with("videoplayback")
        || lower.starts_with("playlist.m3u8")
        || lower.starts_with("index.m3u8")
        || lower.starts_with("master.m3u8")
        || lower.starts_with("mp4&")
        || lower.starts_with("webm&")
        || lower.ends_with(".m3u8")
        || lower.ends_with(".mpd")
        || lower.contains(".m3u8?")
        || lower.contains(".mp4?")
        || lower.contains("%2f")
        || lower.contains("%3f")
        || lower.contains("%3d")
    {
        return false;
    }
    if t.contains('=') && (t.contains('&') || t.contains('?')) {
        return false;
    }
    true
}

/// Métricas de caché/red y estado de video consultadas a `MpvEngine`.
#[derive(Clone, Copy, Debug, Default)]
pub struct StreamMetrics {
    pub paused_for_cache: bool,
    pub demuxer_cache_duration: f64,
    pub idle_active: bool,
    pub has_video_or_audio: bool,
    pub vo_configured: bool,
    pub has_video_track: bool,
    pub has_audio_track: bool,
}

impl StreamMetrics {
    pub fn is_frame_ready(&self, time_pos: f64, duration: f64) -> bool {
        if self.has_video_track {
            self.vo_configured
        } else if self.has_audio_track {
            duration > 0.0 || time_pos > 0.0
        } else {
            false
        }
    }
}

/// Estado calculado para la barra de progreso y la etiqueta EN DIRECTO.
#[derive(Clone, Copy, Debug, Default)]
pub struct StreamPlaybackInfo {
    pub is_streaming: bool,
    pub is_live: bool,
    pub is_buffering: bool,
    pub buffered_ratio: f64,
}

impl StreamPlaybackInfo {
    pub fn compute(
        current_path: Option<&str>,
        time_pos: f64,
        duration: f64,
        has_media: bool,
        metrics: StreamMetrics,
        cached_is_live: Option<bool>,
    ) -> Self {
        let is_streaming = current_path.map(is_stream_url).unwrap_or(false);
        if !is_streaming {
            return Self::default();
        }

        let is_live = has_media
            && (duration <= 0.5
                || cached_is_live == Some(true)
                || (cached_is_live.is_none()
                    && current_path.is_some_and(is_likely_live_channel_url)));
        let is_buffering = metrics.paused_for_cache;

        let buffered_ratio = if is_live || duration <= 0.0 {
            0.0
        } else {
            let progress_ratio = (time_pos / duration).clamp(0.0, 1.0);
            let cached_end = (time_pos + metrics.demuxer_cache_duration.max(0.0)) / duration;
            cached_end.clamp(progress_ratio, 1.0)
        };

        Self {
            is_streaming,
            is_live,
            is_buffering,
            buffered_ratio,
        }
    }
}

/// Seguimiento no bloqueante de una conexión URL recién iniciada.
/// `cookie_step == 0` prueba siempre SIN cookies; `1..=N` prueba los navegadores detectados.
#[derive(Clone, Debug)]
pub struct PendingStreamConnect {
    pub url: String,
    pub started_at: Instant,
    pub saw_active_load: bool,
    pub cookie_candidates: Vec<BrowserCandidate>,
    pub cookie_step: usize,
    pub tried_no_cookie_fallback: bool,
}

impl PendingStreamConnect {
    pub fn new(url: String, cookie_candidates: Vec<BrowserCandidate>) -> Self {
        Self {
            url,
            started_at: Instant::now(),
            saw_active_load: false,
            cookie_candidates,
            cookie_step: 0,
            tried_no_cookie_fallback: false,
        }
    }

    pub fn reset_to_no_cookie(&mut self) {
        self.cookie_step = 0;
        self.tried_no_cookie_fallback = true;
        self.started_at = Instant::now();
        self.saw_active_load = false;
    }

    pub fn current_cookie(&self) -> Option<&BrowserCandidate> {
        self.cookie_step
            .checked_sub(1)
            .and_then(|idx| self.cookie_candidates.get(idx))
    }

    pub fn advance_cookie(&mut self) -> Option<&BrowserCandidate> {
        let next_step = self.cookie_step + 1;
        if let Some(cand) = next_step
            .checked_sub(1)
            .and_then(|idx| self.cookie_candidates.get(idx))
        {
            self.cookie_step = next_step;
            self.started_at = Instant::now();
            self.saw_active_load = false;
            Some(cand)
        } else {
            None
        }
    }
}

pub fn ytdlp_command() -> Command {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let exe_win = dir.join("yt-dlp.exe");
            if exe_win.is_file() {
                return Command::new(exe_win);
            }
            let exe_unix = dir.join("yt-dlp");
            if exe_unix.is_file() {
                return Command::new(exe_unix);
            }
        }
    }
    Command::new("yt-dlp")
}

pub fn is_ytdlp_available() -> bool {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("yt-dlp.exe").is_file() || dir.join("yt-dlp").is_file() {
                return true;
            }
        }
    }

    let mut cmd = ytdlp_command();
    cmd.arg("--version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

pub fn ytdlp_version() -> Option<String> {
    let mut cmd = ytdlp_command();
    cmd.arg("--version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if ver.is_empty() { None } else { Some(ver) }
}

pub fn check_or_update_ytdlp() -> Result<String, String> {
    if !is_ytdlp_available() {
        return Err("No se encontró yt-dlp.exe junto a Kynex.exe ni en el PATH.".to_string());
    }
    let before = ytdlp_version().unwrap_or_else(|| "desconocida".to_string());
    let mut cmd = ytdlp_command();
    cmd.arg("-U");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            eprintln!(
                "[KYNEX] yt-dlp -U status={} stdout={} stderr={}",
                out.status, stdout, stderr
            );
            if out.status.success() {
                let after = ytdlp_version().unwrap_or(before);
                if stdout.to_ascii_lowercase().contains("up to date") {
                    Ok(format!("yt-dlp ya está al día ({after})."))
                } else {
                    Ok(format!("yt-dlp actualizado ({after})."))
                }
            } else if !stderr.is_empty() {
                Err(format!("No se pudo actualizar yt-dlp: {stderr}"))
            } else {
                Err("No se pudo actualizar yt-dlp.".to_string())
            }
        }
        Err(e) => Err(format!("Error ejecutando yt-dlp -U: {e}")),
    }
}

/// Wrapper compatible para llamadas existentes sin diagnóstico previo de yt-dlp.
pub fn classify_stream_failure(url: &str, tried_cookies: bool) -> UrlDialogError {
    classify_stream_failure_with_hint(url, tried_cookies, None)
}

/// Clasifica un fallo de carga de URL usando el diagnóstico real de yt-dlp cuando está disponible.
pub fn classify_stream_failure_with_hint(
    url: &str,
    tried_cookies: bool,
    hint: Option<StreamFailureHint>,
) -> UrlDialogError {
    let lower = url.to_ascii_lowercase();
    let path_part = lower.split(['?', '#']).next().unwrap_or(&lower);
    let unsupported_exts = [
        ".bin", ".exe", ".zip", ".rar", ".7z", ".pdf", ".txt", ".html", ".htm", ".json", ".xml",
    ];
    if unsupported_exts.iter().any(|ext| path_part.ends_with(ext)) {
        return UrlDialogError::UnsupportedFormat;
    }

    if validate_stream_url(url).is_err() {
        return UrlDialogError::InvalidAddress;
    }

    if needs_browser_cookies_fallback(url) {
        if !is_ytdlp_available() {
            return UrlDialogError::MissingYtDlp;
        }
        match hint {
            Some(StreamFailureHint::RequiresAuthOrAge) => {
                if (tried_cookies && crate::browser_cookies::any_dpapi_failed())
                    || crate::browser_cookies::any_v20_blocked()
                {
                    return UrlDialogError::CookieDecryptionFailed;
                }
                return UrlDialogError::RequiresAgeVerification;
            }
            Some(StreamFailureHint::BotCheck) => {
                if (tried_cookies && crate::browser_cookies::any_dpapi_failed())
                    || crate::browser_cookies::any_v20_blocked()
                {
                    return UrlDialogError::CookieDecryptionFailed;
                }
                return UrlDialogError::BotVerificationRequired;
            }
            Some(StreamFailureHint::CookieDpapiFailed) => {
                return UrlDialogError::CookieDecryptionFailed;
            }
            Some(StreamFailureHint::HttpForbiddenOrRateLimit) => {
                return UrlDialogError::HttpForbiddenOrRateLimit;
            }
            Some(StreamFailureHint::MissingDependency) => {
                return UrlDialogError::MissingDependency;
            }
            Some(StreamFailureHint::Other) => {
                if is_youtube_playlist_url(url) {
                    return UrlDialogError::PlaylistLoadFailed;
                }
                return UrlDialogError::ConnectionFailed;
            }
            None => {
                if tried_cookies && crate::browser_cookies::any_dpapi_failed() {
                    return UrlDialogError::CookieDecryptionFailed;
                }
            }
        }
    }

    UrlDialogError::ConnectionFailed
}

pub fn is_youtube_playlist_url(url: &str) -> bool {
    if !is_youtube_url(url) {
        return false;
    }
    let lower = url.trim().to_ascii_lowercase();
    lower.contains("/playlist?") || lower.contains("?list=") || lower.contains("&list=")
}

pub fn normalize_youtube_mix_url(url: &str) -> String {
    let trimmed = url.trim();
    if !is_youtube_url(trimmed) {
        return trimmed.to_string();
    }
    if youtube_single_video_url(trimmed).is_some() {
        return trimmed.to_string();
    }
    if let Some((_, query)) = trimmed.split_once('?') {
        for pair in query.split('&') {
            let pair_clean = pair.split('#').next().unwrap_or(pair);
            if let Some((k, v)) = pair_clean.split_once('=') {
                if k == "list" {
                    let list_id = v.trim();
                    let seed_opt = if list_id.starts_with("RDAMVM") && list_id.len() == 17 {
                        Some(&list_id[6..])
                    } else if (list_id.starts_with("RDMM")
                        || list_id.starts_with("RDQM")
                        || list_id.starts_with("RDEM"))
                        && list_id.len() == 15
                    {
                        Some(&list_id[4..])
                    } else if list_id.starts_with("RD") && list_id.len() == 13 {
                        Some(&list_id[2..])
                    } else {
                        None
                    };
                    if let Some(seed) = seed_opt {
                        return format!(
                            "https://www.youtube.com/watch?v={seed}&list={list_id}&start_radio=1"
                        );
                    }
                }
            }
        }
    }
    trimmed.to_string()
}

pub fn youtube_single_video_url(url: &str) -> Option<String> {
    if !is_youtube_url(url) {
        return None;
    }
    let trimmed = url.trim();
    if let Some((_, query)) = trimmed.split_once('?') {
        for pair in query.split('&') {
            let pair_clean = pair.split('#').next().unwrap_or(pair);
            if let Some((k, v)) = pair_clean.split_once('=') {
                if k == "v" && !v.trim().is_empty() {
                    return Some(format!("https://www.youtube.com/watch?v={}", v.trim()));
                }
            }
        }
    }
    let host = stream_host_label(trimmed).to_ascii_lowercase();
    if host == "youtu.be" || host.ends_with(".youtu.be") {
        let after_scheme = trimmed.split_once("://").map(|(_, r)| r).unwrap_or(trimmed);
        let path_only = after_scheme.split(['?', '#']).next().unwrap_or("");
        if let Some((_, vid)) = path_only.split_once('/') {
            let id = vid.trim();
            if !id.is_empty() {
                return Some(format!("https://www.youtube.com/watch?v={id}"));
            }
        }
    }
    None
}
