use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleStyleConfig {
    pub font_family: String,
    pub font_size: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub text_opacity: u8,
    pub border_size: f64,
    pub shadow_offset: f64,
    pub back_opacity: u8,
    pub margin_x: i32,
    pub max_chars_per_line: usize,
}

impl Default for SubtitleStyleConfig {
    fn default() -> Self {
        Self {
            font_family: "Open Sans".to_string(),
            font_size: 48.0,
            bold: false,
            italic: false,
            underline: false,
            text_opacity: 100,
            border_size: 2.0,
            shadow_offset: 3.5,
            back_opacity: 0,
            margin_x: 120,
            max_chars_per_line: 44,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecodeMode {
    AutoSafe,
    Hardware,
    SoftwareCpu,
    PreferH264,
}

impl Default for DecodeMode {
    fn default() -> Self {
        Self::AutoSafe
    }
}

impl DecodeMode {
    pub const fn all() -> [DecodeMode; 4] {
        [
            DecodeMode::AutoSafe,
            DecodeMode::Hardware,
            DecodeMode::SoftwareCpu,
            DecodeMode::PreferH264,
        ]
    }

    pub const fn label(self) -> &'static str {
        match self {
            DecodeMode::AutoSafe => "Automático (recomendado)",
            DecodeMode::Hardware => "Hardware (D3D11 / DXVA2)",
            DecodeMode::SoftwareCpu => "Software / CPU (hwdec=no)",
            DecodeMode::PreferH264 => "Preferir H.264 (avc1) en streams",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            DecodeMode::AutoSafe => {
                "Usa aceleración segura (sin AV1/VP9 en GPU) y cae a respaldo por software si falla. Ideal para la mayoría de PCs."
            }
            DecodeMode::Hardware => {
                "Usa la GPU (D3D11/DXVA2) para decodificar y bajar el uso de CPU. Recomendado para GPUs con soporte VP9/AV1 y drivers al día."
            }
            DecodeMode::SoftwareCpu => {
                "Decodifica el video en el procesador sin depender de D3D11/DXVA2. Recomendado para GPUs antiguas, híbridas o pantallas negras."
            }
            DecodeMode::PreferH264 => {
                "Prioriza flujos H.264 (avc1) en YouTube evitando AV1 y VP9 problemáticos. Recomendado para placas de video más antiguas."
            }
        }
    }

    pub const fn mpv_hwdec(self) -> &'static str {
        match self {
            DecodeMode::AutoSafe => "auto-safe",
            DecodeMode::Hardware => "auto",
            DecodeMode::SoftwareCpu => "no",
            DecodeMode::PreferH264 => "auto-safe",
        }
    }

    pub const fn mpv_hwdec_codecs(self) -> &'static str {
        match self {
            DecodeMode::AutoSafe => "h264,vc1,hevc,vp8",
            DecodeMode::Hardware => "all",
            DecodeMode::SoftwareCpu => "",
            DecodeMode::PreferH264 => "h264,vc1,hevc",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CookieBrowser {
    None,
    Auto,
    Chrome,
    Edge,
    Firefox,
    Brave,
    Opera,
    Vivaldi,
}

impl Default for CookieBrowser {
    fn default() -> Self {
        Self::None
    }
}

impl CookieBrowser {
    pub const fn all() -> [CookieBrowser; 8] {
        [
            CookieBrowser::None,
            CookieBrowser::Auto,
            CookieBrowser::Chrome,
            CookieBrowser::Edge,
            CookieBrowser::Firefox,
            CookieBrowser::Brave,
            CookieBrowser::Opera,
            CookieBrowser::Vivaldi,
        ]
    }

    pub const fn label(self) -> &'static str {
        match self {
            CookieBrowser::None => "Ninguno (sin cookies)",
            CookieBrowser::Auto => "Automático (detectar navegador)",
            CookieBrowser::Chrome => "Google Chrome",
            CookieBrowser::Edge => "Microsoft Edge",
            CookieBrowser::Firefox => "Mozilla Firefox",
            CookieBrowser::Brave => "Brave",
            CookieBrowser::Opera => "Opera",
            CookieBrowser::Vivaldi => "Vivaldi",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            CookieBrowser::None => {
                "Recomendado al iniciar: no lee cookies ni dispara errores DPAPI en Windows."
            }
            CookieBrowser::Auto => {
                "Si un video pide +18, login o verificación antibot, prueba navegadores instalados."
            }
            CookieBrowser::Chrome => {
                "Usa cookies de Google Chrome cuando se requiera sesión o +18."
            }
            CookieBrowser::Edge => "Usa cookies de Microsoft Edge cuando se requiera sesión o +18.",
            CookieBrowser::Firefox => {
                "Usa cookies de Mozilla Firefox (suele evitar errores DPAPI)."
            }
            CookieBrowser::Brave => "Usa cookies de Brave cuando se requiera sesión o +18.",
            CookieBrowser::Opera => "Usa cookies de Opera cuando se requiera sesión o +18.",
            CookieBrowser::Vivaldi => "Usa cookies de Vivaldi cuando se requiera sesión o +18.",
        }
    }

    pub const fn browser_id(self) -> Option<&'static str> {
        match self {
            CookieBrowser::None | CookieBrowser::Auto => None,
            CookieBrowser::Chrome => Some("chrome"),
            CookieBrowser::Edge => Some("edge"),
            CookieBrowser::Firefox => Some("firefox"),
            CookieBrowser::Brave => Some("brave"),
            CookieBrowser::Opera => Some("opera"),
            CookieBrowser::Vivaldi => Some("vivaldi"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme_id: String,
    pub volume: f64,
    pub preferred_sub_lang: Option<String>,
    pub sub_style: SubtitleStyleConfig,
    pub decode_mode: DecodeMode,
    pub cookie_browser: CookieBrowser,
    pub temp_download_limit_mbps: f64,
    pub temp_download_use_half: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme_id: "negro_violeta".to_string(),
            volume: 100.0,
            preferred_sub_lang: Some("spa".to_string()),
            sub_style: SubtitleStyleConfig::default(),
            decode_mode: DecodeMode::default(),
            cookie_browser: CookieBrowser::None,
            temp_download_limit_mbps: 0.0,
            temp_download_use_half: false,
        }
    }
}

impl AppConfig {
    pub fn app_dir() -> PathBuf {
        match std::env::var_os("APPDATA") {
            Some(appdata) if !appdata.is_empty() => PathBuf::from(appdata).join("Nymex"),
            _ => PathBuf::from(".").join("Nymex"),
        }
    }

    fn config_path() -> PathBuf {
        Self::app_dir().join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let Ok(content) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut cfg: Self = serde_json::from_str(&content).unwrap_or_default();
        cfg.volume = cfg.volume.clamp(0.0, 200.0);
        cfg.sub_style.font_size = cfg.sub_style.font_size.clamp(28.0, 84.0);
        cfg.sub_style.border_size = cfg.sub_style.border_size.clamp(0.0, 5.0);
        cfg.sub_style.shadow_offset = cfg.sub_style.shadow_offset.clamp(0.0, 8.0);
        cfg.temp_download_limit_mbps = cfg.temp_download_limit_mbps.clamp(0.0, 500.0);
        cfg
    }

    pub fn save(&self) {
        let dir = Self::app_dir();
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(Self::config_path(), json);
        }
    }
}
