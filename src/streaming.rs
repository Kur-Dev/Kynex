use crate::browser_cookies::BrowserCandidate;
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
pub enum UrlDialogError {
    ConnectionFailed,
    InvalidAddress,
    UnsupportedFormat,
    RequiresAgeVerification,
}

impl UrlDialogError {
    pub fn message(self) -> &'static str {
        match self {
            UrlDialogError::ConnectionFailed => "No se pudo conectar. Revisa tu conexión",
            UrlDialogError::InvalidAddress => {
                "Dirección no válida. Revisa que el enlace esté completo"
            }
            UrlDialogError::UnsupportedFormat => "Formato no compatible",
            UrlDialogError::RequiresAgeVerification => {
                "Contenido restringido (+18) o privado. Inicia sesión en tu navegador e inténtalo de nuevo"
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
#[derive(Clone, Debug)]
pub struct PendingStreamConnect {
    pub url: String,
    pub started_at: Instant,
    pub saw_active_load: bool,
    pub cookie_candidates: Vec<BrowserCandidate>,
    pub cookie_index: usize,
}

impl PendingStreamConnect {
    pub fn new(url: String, cookie_candidates: Vec<BrowserCandidate>) -> Self {
        Self {
            url,
            started_at: Instant::now(),
            saw_active_load: false,
            cookie_candidates,
            cookie_index: 0,
        }
    }

    pub fn current_cookie(&self) -> Option<&BrowserCandidate> {
        self.cookie_candidates.get(self.cookie_index)
    }

    pub fn advance_cookie(&mut self) -> Option<&BrowserCandidate> {
        if self.cookie_index + 1 < self.cookie_candidates.len() {
            self.cookie_index += 1;
            self.started_at = Instant::now();
            self.saw_active_load = false;
            self.cookie_candidates.get(self.cookie_index)
        } else {
            None
        }
    }
}

/// Clasifica un fallo de carga de URL en uno de los errores propios del diálogo.
pub fn classify_stream_failure(url: &str) -> UrlDialogError {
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
        return UrlDialogError::RequiresAgeVerification;
    }

    UrlDialogError::ConnectionFailed
}
