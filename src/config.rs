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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme_id: String,
    pub volume: f64,
    pub preferred_sub_lang: Option<String>,
    pub sub_style: SubtitleStyleConfig,
    pub chat_emote_size: u32,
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
            chat_emote_size: 32,
            temp_download_limit_mbps: 0.0,
            temp_download_use_half: false,
        }
    }
}

impl AppConfig {
    pub fn app_dir() -> PathBuf {
        match std::env::var_os("APPDATA") {
            Some(appdata) if !appdata.is_empty() => PathBuf::from(appdata).join("Kynex"),
            _ => PathBuf::from(".").join("Kynex"),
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
        cfg.chat_emote_size = cfg.chat_emote_size.clamp(16, 96);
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
