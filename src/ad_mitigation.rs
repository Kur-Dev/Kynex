use crate::browser_cookies::{self, BrowserCandidate};
use crate::mpv_engine::MpvEngine;
use crate::streaming;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamPlatform {
    YouTube,
    Twitch,
    Kick,
    Other,
}

pub fn detect_platform(url: &str) -> StreamPlatform {
    let host = streaming::stream_host_label(url).to_ascii_lowercase();
    if host.contains("youtube.com") || host == "youtu.be" || host.ends_with(".youtu.be") {
        StreamPlatform::YouTube
    } else if host.contains("twitch.tv") {
        StreamPlatform::Twitch
    } else if host.contains("kick.com") {
        StreamPlatform::Kick
    } else {
        StreamPlatform::Other
    }
}

/// Combina cookies del navegador (solo cuando aplican) con opciones rápidas y seguras de yt-dlp.
pub fn build_ytdl_raw_options(url: &str, cookie: Option<&BrowserCandidate>) -> String {
    let mut parts: Vec<String> = Vec::new();
    let platform = detect_platform(url);

    if !matches!(platform, StreamPlatform::Twitch | StreamPlatform::Kick) {
        if let Some(cand) = cookie {
            let cookie_opt = browser_cookies::format_ytdl_raw_options(cand);
            if !cookie_opt.trim().is_empty() {
                parts.push(cookie_opt);
            }
        }
    }

    match platform {
        StreamPlatform::YouTube => {
            // Evita expandir Mixes/playlists completas en reproducción directa.
            parts.push("no-playlist=".to_string());
            // Evita descargar subtítulos durante el arranque inicial del video.
            parts.push("no-write-subs=".to_string());
            parts.push("no-write-auto-subs=".to_string());
            parts.push("sub-langs=(es|en).*".to_string());
            if cookie.is_none() {
                parts.push("extractor-args=youtube:player_client=android".to_string());
            }
        }
        StreamPlatform::Twitch | StreamPlatform::Kick => {
            parts.push("no-part=".to_string());
        }
        StreamPlatform::Other => {}
    }

    parts.join(",")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdMitigationEvent {
    None,
    SkippedChapter(String),
    MutedLiveAd,
    RestoredAfterAd,
}

#[derive(Default)]
pub struct AdMitigationState {
    muted_for_ad: bool,
    was_muted_before_ad: bool,
    last_skip_at: Option<Instant>,
}

impl AdMitigationState {
    pub fn reset(&mut self) {
        self.muted_for_ad = false;
        self.was_muted_before_ad = false;
        self.last_skip_at = None;
    }

    fn is_ad_marker(text: &str) -> bool {
        let lower = text.to_ascii_lowercase();
        lower.contains("[sponsorblock]")
            || lower.contains("sponsor")
            || lower.contains("twitch-stitched-ad")
            || lower.contains("stitched-ad")
            || lower.contains("advertisement")
            || lower.contains("commercial break")
            || lower == "ad"
            || lower.starts_with("ad:")
    }

    pub fn tick(
        &mut self,
        engine: &MpvEngine,
        url: &str,
        is_live: bool,
        proxy_ad_active: bool,
        user_muted: bool,
        time_pos: f64,
        duration: f64,
    ) -> AdMitigationEvent {
        if !matches!(
            detect_platform(url),
            StreamPlatform::YouTube | StreamPlatform::Twitch | StreamPlatform::Kick
        ) {
            return AdMitigationEvent::None;
        }

        let current_ch = engine.get_current_chapter();
        let ch_count = engine.get_chapter_count();
        let ch_title = if current_ch >= 0 && current_ch < ch_count {
            engine.get_chapter_info(current_ch).0
        } else {
            String::new()
        };

        let media_title = engine.get_media_title();
        let in_ad =
            proxy_ad_active || Self::is_ad_marker(&ch_title) || Self::is_ad_marker(&media_title);

        if !is_live && duration > 5.0 && current_ch >= 0 && Self::is_ad_marker(&ch_title) {
            let can_skip = self
                .last_skip_at
                .map(|t| t.elapsed() >= Duration::from_secs(3))
                .unwrap_or(true);
            if can_skip {
                let target_pos = if current_ch + 1 < ch_count {
                    engine.get_chapter_info(current_ch + 1).1
                } else {
                    (time_pos + 15.0).min((duration - 0.5).max(0.0))
                };
                if target_pos > time_pos + 0.5 {
                    self.last_skip_at = Some(Instant::now());
                    engine.seek_absolute(target_pos);
                    return AdMitigationEvent::SkippedChapter(ch_title);
                }
            }
        }

        if is_live {
            if in_ad && !self.muted_for_ad {
                self.was_muted_before_ad = user_muted;
                self.muted_for_ad = true;
                if !user_muted {
                    engine.set_property_str("mute", "yes");
                }
                return AdMitigationEvent::MutedLiveAd;
            } else if !in_ad && self.muted_for_ad {
                self.muted_for_ad = false;
                if !self.was_muted_before_ad {
                    engine.set_property_str("mute", "no");
                }
                return AdMitigationEvent::RestoredAfterAd;
            }
        }

        AdMitigationEvent::None
    }
}
