use crate::ad_mitigation;
use crate::browser_cookies;
use crate::config::{CookieBrowser, DecodeMode};
use crate::live_chat;
use crate::mpv_engine::PlaybackState;
use crate::stream_cache;
use crate::stream_quality;
use crate::streaming;
use crate::twitch_proxy;
use crate::ui::temp_download_dialog::TempDownloadDialogAction;
use crate::url_dialog;
use crate::{KynexApp, SharedState};
use gpui::{Context, Window};
use std::time::{Duration, Instant};

fn safe_video_ytdl_format(raw: &str, decode_mode: DecodeMode) -> String {
    let trimmed = raw.trim();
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

impl KynexApp {
    pub(crate) fn is_live_stream(&self) -> bool {
        if !self.has_media {
            return false;
        }
        let Some(ref path) = self.current_media_path else {
            return false;
        };
        if !streaming::is_stream_url(path) {
            return false;
        }
        let cached_is_live = self.stream_cache.is_live_hint(path);
        if cached_is_live == Some(false) {
            return false;
        }
        let eff_duration = self.playback.duration.max(self.known_stream_duration);
        if eff_duration > 1.0 {
            return cached_is_live == Some(true);
        }
        cached_is_live == Some(true)
            || eff_duration <= 0.5
            || streaming::is_likely_live_channel_url(path)
    }

    pub(crate) fn is_playing_ready_temp(&self) -> bool {
        self.current_media_path
            .as_deref()
            .is_some_and(|u| self.temp_cache.ready_path(u).is_some())
    }

    pub(crate) fn can_show_live_chat(&self) -> bool {
        self.is_live_stream()
            && self
                .current_media_path
                .as_deref()
                .and_then(live_chat::LivePlatform::from_url)
                .is_some()
    }

    pub(crate) fn toggle_live_chat(&mut self) {
        if !self.can_show_live_chat() {
            self.live_chat_open = false;
            self.live_chat_input_focused = false;
            return;
        }
        self.live_chat_open = !self.live_chat_open;
        if self.live_chat_open {
            if let Some(ref url) = self.current_media_path {
                self.live_chat.start_or_keep(url);
            }
        } else {
            self.live_chat_input_focused = false;
        }
    }

    pub(crate) fn is_active_stream_playing(&self) -> bool {
        if !self.has_media || self.eof_handled {
            return false;
        }
        let Some(ref path) = self.current_media_path else {
            return false;
        };
        if !streaming::is_stream_url(path) {
            return false;
        }
        let eff_duration = self.playback.duration.max(self.known_stream_duration);
        if !self.is_live_stream()
            && eff_duration > 1.0
            && self.playback.paused
            && (eff_duration - self.playback.time_pos).abs() <= 1.2
        {
            return false;
        }
        true
    }

    pub(crate) fn is_stream_currently_loading(&self) -> Option<String> {
        if let Some(ref pending) = self.pending_stream {
            return Some(streaming::stream_display_title(&pending.url));
        }
        if let Some(ref pending) = self.pending_load {
            if self
                .current_media_path
                .as_deref()
                .is_some_and(streaming::is_stream_url)
            {
                return Some(pending.file_name.clone());
            }
        }
        None
    }

    pub(crate) fn apply_stream_ytdl_options(
        &self,
        url: &str,
        candidate: Option<&browser_cookies::BrowserCandidate>,
    ) {
        if let Some(ref p) = self.engine {
            let raw_opts = ad_mitigation::build_ytdl_raw_options(url, candidate);
            let safe_fmt =
                safe_video_ytdl_format(self.stream_quality.ytdl_format(), self.config.decode_mode);
            eprintln!(
                "[KYNEX] apply_stream_ytdl_options url={} fmt={} raw_opts={}",
                url, safe_fmt, raw_opts
            );
            p.set_property_str("ytdl", "yes");
            p.set_property_str("ytdl-raw-options", &raw_opts);
            p.set_ytdl_format(&safe_fmt);
        }
    }

    pub(crate) fn clear_stream_ytdl_options(&self) {
        if let Some(ref p) = self.engine {
            p.set_property_str("ytdl", "no");
            p.set_property_str("ytdl-raw-options", "");
        }
    }

    pub(crate) fn prepare_stream_target(
        &mut self,
        url: &str,
        cookie: Option<&browser_cookies::BrowserCandidate>,
    ) -> (String, Option<String>, bool) {
        if let Some(temp_path) = self.temp_cache.ready_path(url) {
            self.twitch_proxy = None;
            self.clear_stream_ytdl_options();
            let title = self.stream_cache.get_title(url);
            return (temp_path.to_string_lossy().to_string(), title, true);
        }

        if let Some(cached) = self.stream_cache.get_ready(url) {
            if let Some(resolved) = cached.resolved_url {
                if let (Some(p), Some(ua)) = (self.engine.as_ref(), cached.user_agent.as_ref()) {
                    p.set_property_str("user-agent", ua);
                }
                let platform = ad_mitigation::detect_platform(url);
                let is_hls_live = matches!(
                    platform,
                    ad_mitigation::StreamPlatform::Twitch | ad_mitigation::StreamPlatform::Kick
                ) && resolved.to_ascii_lowercase().contains(".m3u8");
                if is_hls_live {
                    if self.twitch_proxy.is_none() {
                        self.twitch_proxy = twitch_proxy::TwitchHlsProxy::start();
                    }
                    if let Some(ref proxy) = self.twitch_proxy {
                        self.clear_stream_ytdl_options();
                        return (proxy.proxied_url(&resolved), cached.title, true);
                    }
                }

                self.clear_stream_ytdl_options();
                if let (Some(p), Some(aurl)) = (self.engine.as_ref(), cached.audio_url.as_ref()) {
                    p.set_property_str("audio-files", aurl);
                }
                eprintln!(
                    "[KYNEX] prepare_stream_target CACHE HIT url={} has_audio={}",
                    url,
                    cached.audio_url.is_some()
                );
                return (resolved, cached.title, true);
            }
        }

        if let Some(channel) = stream_cache::twitch_channel_from_url(url) {
            if self.twitch_proxy.is_none() {
                self.twitch_proxy = twitch_proxy::TwitchHlsProxy::start();
            }
            if let Some(ref proxy) = self.twitch_proxy {
                self.clear_stream_ytdl_options();
                self.stream_cache.prefetch_in_background(
                    url,
                    self.stream_quality.ytdl_format(),
                    self.config.decode_mode,
                );
                return (proxy.twitch_channel_url(&channel), Some(channel), false);
            }
        }

        self.twitch_proxy = None;
        self.apply_stream_ytdl_options(url, cookie);
        self.stream_cache.prefetch_in_background(
            url,
            self.stream_quality.ytdl_format(),
            self.config.decode_mode,
        );
        (url.to_string(), None, false)
    }

    pub(crate) fn apply_quality_change(
        &mut self,
        new_tier: stream_quality::StreamQuality,
        is_auto: bool,
    ) {
        if self.is_playing_ready_temp() {
            return;
        }
        let Some(ref url) = self.current_media_path.clone() else {
            return;
        };
        if !streaming::is_stream_url(url) {
            return;
        }
        let Some(p) = self.engine.clone() else {
            return;
        };

        let safe_fmt = safe_video_ytdl_format(new_tier.ytdl_format(), self.config.decode_mode);
        p.set_ytdl_format(&safe_fmt);

        let target_h = new_tier.target_height();
        let vtracks = p.get_video_tracks();
        if vtracks.len() > 1 {
            let best = vtracks
                .iter()
                .filter(|&&(_, h)| h <= target_h)
                .max_by_key(|&&(_, h)| h)
                .or_else(|| vtracks.iter().min_by_key(|&&(_, h)| h));
            if let Some(&(vid, _)) = best {
                p.set_video_track(vid);
                let msg = if is_auto {
                    format!("Calidad automática: {}", new_tier.label())
                } else {
                    format!("Calidad: {}", new_tier.label())
                };
                p.show_osd_text(&msg);
                return;
            }
        }

        self.stream_cache.invalidate(url);
        let live_state = p.get_state();
        let cur_pos = live_state.time_pos.max(self.playback.time_pos);
        let eff_duration = live_state
            .duration
            .max(self.playback.duration)
            .max(self.known_stream_duration);
        let was_paused = live_state.paused || self.playback.paused;
        let resume_at = if !self.is_live_stream() && eff_duration > 5.0 && cur_pos > 0.5 {
            Some(cur_pos)
        } else {
            None
        };

        if let Ok(mut guard) = self.shared.lock() {
            guard.playback = PlaybackState::default();
            guard.stream_metrics = streaming::StreamMetrics::default();
            guard.mpv_path.clear();
        }

        let chosen_cookie = if !matches!(
            self.config.cookie_browser,
            CookieBrowser::None | CookieBrowser::Auto
        ) {
            match browser_cookies::get_cached_cookie_candidates(self.config.cookie_browser) {
                Some(list) => list.into_iter().next(),
                None => {
                    browser_cookies::prewarm_in_background(self.config.cookie_browser);
                    None
                }
            }
        } else {
            None
        };
        self.apply_stream_ytdl_options(url, chosen_cookie.as_ref());
        p.set_property_str("audio-files", "");
        if let Some(pos) = resume_at {
            p.set_property_str("start", &format!("{pos:.3}"));
            self.pending_quality_seek = Some((pos, was_paused, Instant::now()));
            self.playback.time_pos = pos;
            self.last_seek_at = Instant::now();
            self.lock_worker_sync_ms(1600);
        } else {
            p.set_property_str("start", "none");
            self.pending_quality_seek = None;
        }
        self.expected_mpv_path = Some(url.clone());
        p.load_file(url);
        p.set_property_str("pause", if was_paused { "yes" } else { "no" });

        let msg = if is_auto {
            format!("Calidad automática: {}", new_tier.label())
        } else {
            format!("Calidad: {}", new_tier.label())
        };
        p.show_osd_text(&msg);
    }

    pub(crate) fn resolve_and_update_stream_title(
        &mut self,
        raw_media_title: &str,
        window: &mut Window,
    ) -> bool {
        let Some(ref path) = self.current_media_path else {
            return false;
        };
        if !streaming::is_stream_url(path) {
            return false;
        }
        if let Some(cached_title) = self.stream_cache.get_title(path) {
            if self.current_stream_title.as_deref() != Some(cached_title.as_str()) {
                self.current_stream_title = Some(cached_title.clone());
                window.set_window_title(&cached_title);
                self.status = format!("Reproduciendo: {}", cached_title);
                self.playlist.update_stream_title(path, cached_title);
                return true;
            }
            return false;
        }
        if !streaming::is_meaningful_media_title(raw_media_title, path) {
            return false;
        }
        let clean = raw_media_title.trim().to_string();
        if self.current_stream_title.as_deref() == Some(clean.as_str()) {
            return false;
        }
        self.current_stream_title = Some(clean.clone());
        window.set_window_title(&clean);
        self.status = format!("Reproduciendo: {}", clean);
        self.playlist.update_stream_title(path, clean);
        true
    }

    pub(crate) fn open_url_dialog(&mut self) {
        if self.url_dialog.open && self.url_dialog.phase == url_dialog::UrlDialogPhase::Connecting {
            self.url_dialog.already_loading_notice =
                Some("Ya hay una URL conectándose. Podés esperar o cancelar.".to_string());
            return;
        }
        self.close_all_menus();
        self.wake_controls();
        if let Some(loading_name) = self.is_stream_currently_loading() {
            self.url_dialog.open_with_loading_notice(format!(
                "Ya se está cargando «{loading_name}». Si enviás otra URL, se cambiará a la nueva conexión."
            ));
        } else {
            self.url_dialog.open_empty();
            if self.url_dialog.mode == url_dialog::UrlDialogMode::Search
                && self.url_dialog.search_results.is_empty()
                && !self.url_dialog.search_loading
            {
                self.trigger_search(self.url_dialog.input.clone(), 1);
            }
        }
    }

    fn trigger_search(&mut self, query: String, page: usize) {
        let target = page.max(1);
        self.url_dialog.mode = url_dialog::UrlDialogMode::Search;
        self.url_dialog.search_loading = true;
        self.url_dialog.search_error = None;
        self.url_dialog.search_results.clear();
        self.url_dialog.search_page = target;
        self.url_dialog.search_has_next = false;

        let game_filter = self.url_dialog.search_game_filter.clone();
        self.yt_search.search(
            self.url_dialog.search_platform,
            &query,
            target,
            &game_filter,
        );
        self.url_dialog.search_loading = self.yt_search.loading;
        self.url_dialog.search_error = self.yt_search.error.clone();
        self.url_dialog.search_results = self.yt_search.results.clone();
        self.url_dialog.search_has_next = self.yt_search.has_next_page;
    }

    pub(crate) fn begin_stream_connect(
        &mut self,
        url: String,
        connecting_notice: Option<String>,
        window: &mut Window,
    ) {
        self.save_current_playback_progress(false);
        self.pending_session_prompt = None;
        self.pending_load = None;
        self.pending_quality_seek = None;
        self.yt_search.cancel();

        let same_channel = self
            .current_media_path
            .as_deref()
            .and_then(live_chat::canonical_channel_key)
            .zip(live_chat::canonical_channel_key(&url))
            .is_some_and(|(a, b)| a == b);
        if !same_channel {
            self.live_chat_open = false;
            self.live_chat_input_focused = false;
            self.live_chat.stop();
        }
        self.ad_mitigation.reset();
        self.stream_quality.reset_for_new_stream();
        self.known_stream_duration = 0.0;
        self.url_dialog.input = url.clone();
        self.url_dialog.cursor_byte = url.len();
        self.url_dialog.set_connecting(connecting_notice.clone());

        let candidates =
            match browser_cookies::get_cached_cookie_candidates(self.config.cookie_browser) {
                Some(list) => list,
                None => {
                    browser_cookies::prewarm_in_background(self.config.cookie_browser);
                    Vec::new()
                }
            };
        let mut pending = streaming::PendingStreamConnect::new(url.clone(), candidates);
        if !matches!(
            self.config.cookie_browser,
            CookieBrowser::None | CookieBrowser::Auto
        ) && !pending.cookie_candidates.is_empty()
        {
            let _ = pending.advance_cookie();
        }
        let first_cookie = pending.current_cookie().cloned();
        self.pending_stream = Some(pending);

        if let Some(p) = self.engine.clone() {
            if let Ok(mut guard) = self.shared.lock() {
                *guard = SharedState::default();
            }

            p.set_property_str("start", "none");
            p.set_property_str("audio-files", "");
            let (play_target, cached_title, _) =
                self.prepare_stream_target(&url, first_cookie.as_ref());
            self.expected_mpv_path = Some(play_target.clone());

            p.reset_subtitle_auto();
            p.apply_subtitle_style(&self.config.sub_style);
            crate::subtitle_presets::apply_color_to_engine(
                &p,
                &self.sub_color_hex,
                self.config.sub_style.text_opacity,
            );
            p.load_file(&play_target);
            p.set_property_str("pause", "no");
            p.set_property_str("sub-delay", "0.0");
            p.set_property_str("audio-delay", "0.0");

            let provisional = cached_title
                .clone()
                .unwrap_or_else(|| streaming::stream_display_title(&url));
            window.set_window_title(&provisional);
            self.status = if let Some(ref msg) = connecting_notice {
                format!("{msg} ({provisional})")
            } else {
                format!("Buscando y conectando ({})…", provisional)
            };
            self.has_media = false;
            self.current_media_path = Some(url);
            self.current_stream_title = cached_title;
            self.eof_handled = false;
            self.playlist_switch_prompt = false;
            self.preferred_sub_applied = false;
            self.sub_check_deadline = None;
            self.sub_delay = 0.0;
            self.audio_delay = 0.0;
            self.playback.paused = false;
            self.playback.time_pos = 0.0;
            self.playback.duration = 0.0;
            self.tracks.clear();
            self.stream_metrics = streaming::StreamMetrics::default();
            self.wake_controls();
            self.lock_worker_sync();

            if let Some(ref surface) = self.surface {
                surface.set_visible(false);
            }
        }
    }

    pub(crate) fn open_temp_download_for_url(&mut self, url: String, title: String) {
        self.temp_download_dialog
            .open_probing(url.clone(), title.clone());
        self.temp_download_dialog
            .sync_limit_input(self.config.temp_download_limit_mbps);

        let known_dur =
            if self.has_media && self.current_media_path.as_deref() == Some(url.as_str()) {
                self.playback.duration.max(self.known_stream_duration)
            } else {
                0.0
            };
        self.temp_cache.probe_options(&url, &title, known_dur);
    }

    pub(crate) fn handle_url_dialog_action(
        &mut self,
        action: url_dialog::UrlDialogAction,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        match action {
            url_dialog::UrlDialogAction::SwitchMode(mode) => {
                if self.url_dialog.mode != mode {
                    self.url_dialog.mode = mode;
                    self.url_dialog.input.clear();
                    self.url_dialog.cursor_byte = 0;
                    self.url_dialog.phase = url_dialog::UrlDialogPhase::Editing;
                    if mode == url_dialog::UrlDialogMode::Search {
                        self.trigger_search(String::new(), 1);
                    } else {
                        self.yt_search.cancel();
                        self.url_dialog.search_loading = false;
                    }
                }
            }
            url_dialog::UrlDialogAction::SetSearchPlatform(plat) => {
                self.url_dialog.search_platform = plat;
                let q = self.url_dialog.input.trim().to_string();
                self.trigger_search(q, 1);
            }
            url_dialog::UrlDialogAction::SetGameFilter(game_filter) => {
                self.url_dialog.search_game_filter = game_filter;
                let q = self.url_dialog.input.trim().to_string();
                self.trigger_search(q, 1);
            }
            url_dialog::UrlDialogAction::Search(query) => {
                self.trigger_search(query, 1);
            }
            url_dialog::UrlDialogAction::SearchPage(page) => {
                let q = self.url_dialog.input.trim().to_string();
                self.trigger_search(q, page);
            }
            url_dialog::UrlDialogAction::PlayTempUrl(url) => {
                self.top_alert = Some((
                    "Reproduciendo desde descarga temporal lista en caché.".to_string(),
                    Instant::now() + Duration::from_secs(5),
                ));
                self.url_dialog.close();
                self.begin_stream_connect(
                    url,
                    Some("Cargando desde descarga temporal…".to_string()),
                    window,
                );
            }
            url_dialog::UrlDialogAction::Cancel => {
                self.yt_search.cancel();
                self.url_dialog.search_loading = false;
                if self.pending_stream.take().is_some() && !self.has_media {
                    if let Some(ref p) = self.engine {
                        p.stop();
                    }
                    self.twitch_proxy = None;
                    self.current_media_path = None;
                    self.expected_mpv_path = None;
                    self.current_stream_title = None;
                    self.status = "Arrastra un video (.mkv, .mp4) aqui".into();
                    window.set_window_title("Kynex");
                }
                self.url_dialog.close();
            }
            url_dialog::UrlDialogAction::Submit(url) => {
                if streaming::is_youtube_playlist_url(&url) {
                    if self.is_active_stream_playing() {
                        self.url_dialog.phase =
                            url_dialog::UrlDialogPhase::ConfirmReplaceOrQueue(url);
                        return;
                    }
                    self.stream_cache.fetch_playlist_in_background(&url, true);
                    if let Some(single_url) = streaming::youtube_single_video_url(&url) {
                        self.begin_stream_connect(
                            single_url,
                            Some("Cargando video y expandiendo Mix/playlist…".to_string()),
                            window,
                        );
                    } else {
                        self.url_dialog
                            .set_connecting(Some("Cargando playlist/Mix de YouTube…".to_string()));
                    }
                    return;
                }
                if self.temp_cache.ready_path(&url).is_some() {
                    self.top_alert = Some((
                        "Esta URL ya tiene una descarga temporal lista en esta sesión.".to_string(),
                        Instant::now() + Duration::from_secs(5),
                    ));
                }
                if self.is_active_stream_playing() {
                    self.url_dialog.phase = url_dialog::UrlDialogPhase::ConfirmReplaceOrQueue(url);
                    return;
                }
                let switching_notice = if self.is_stream_currently_loading().is_some() {
                    Some("Ya había una URL cargándose. Cambiando a la nueva URL…".to_string())
                } else {
                    None
                };
                self.begin_stream_connect(url, switching_notice, window);
            }
            url_dialog::UrlDialogAction::PlayNow(url) => {
                if streaming::is_youtube_playlist_url(&url) {
                    self.stream_cache.fetch_playlist_in_background(&url, true);
                    if let Some(single_url) = streaming::youtube_single_video_url(&url) {
                        self.begin_stream_connect(
                            single_url,
                            Some("Cargando video y expandiendo Mix/playlist…".to_string()),
                            window,
                        );
                    } else {
                        self.url_dialog
                            .set_connecting(Some("Cargando playlist/Mix de YouTube…".to_string()));
                    }
                    return;
                }
                if self.temp_cache.ready_path(&url).is_some() {
                    self.top_alert = Some((
                        "Reproduciendo desde descarga temporal lista en caché.".to_string(),
                        Instant::now() + Duration::from_secs(5),
                    ));
                }
                self.begin_stream_connect(
                    url,
                    Some("Buscando y conectando a la nueva URL…".to_string()),
                    window,
                );
            }
            url_dialog::UrlDialogAction::QueueInPlaylist { url, title } => {
                if streaming::is_youtube_playlist_url(&url) {
                    self.stream_cache.fetch_playlist_in_background(&url, false);
                    if self.url_dialog.mode != url_dialog::UrlDialogMode::Search {
                        self.url_dialog.close();
                    }
                    self.resume_toast = Some((
                        "Importando Mix/playlist a la lista en segundo plano…".to_string(),
                        Instant::now() + Duration::from_secs(4),
                    ));
                    return;
                }
                let resolved_title = title
                    .filter(|t| !t.trim().is_empty())
                    .or_else(|| self.stream_cache.get_title(&url))
                    .unwrap_or_else(|| streaming::stream_display_title(&url));
                let added = self
                    .playlist
                    .enqueue_stream_without_selecting(&url, resolved_title.clone());
                self.stream_cache.prefetch_in_background(
                    &url,
                    self.stream_quality.ytdl_format(),
                    self.config.decode_mode,
                );
                if self.url_dialog.mode != url_dialog::UrlDialogMode::Search {
                    self.url_dialog.close();
                }
                self.resume_toast = Some((
                    if added {
                        format!("Añadido a la lista (cargando en segundo plano): {resolved_title}")
                    } else {
                        format!("Ya estaba en la lista: {resolved_title}")
                    },
                    Instant::now() + Duration::from_secs(4),
                ));
                if let Some(ref p) = self.engine {
                    p.show_osd_text(if added {
                        "Añadido a la lista en segundo plano"
                    } else {
                        "La URL ya está en la lista"
                    });
                }
            }
        }
    }

    pub(crate) fn handle_temp_download_dialog_action(&mut self, action: TempDownloadDialogAction) {
        match action {
            TempDownloadDialogAction::Close => {
                self.temp_download_dialog.close();
            }
            TempDownloadDialogAction::SelectOption(idx) => {
                if idx < self.temp_download_dialog.options.len() {
                    self.temp_download_dialog.selected_idx = idx;
                }
            }
            TempDownloadDialogAction::SetLimitMbps(mbps) => {
                self.config.temp_download_limit_mbps = mbps.clamp(0.0, 500.0);
                self.temp_download_dialog
                    .sync_limit_input(self.config.temp_download_limit_mbps);
                self.config.save();
            }
            TempDownloadDialogAction::ToggleHalfLimit => {
                self.config.temp_download_use_half = !self.config.temp_download_use_half;
                self.config.save();
            }
            TempDownloadDialogAction::FocusMbpsInput(focused) => {
                self.temp_download_dialog.mbps_focused = focused;
            }
            TempDownloadDialogAction::ConfirmDownload => {
                let idx = self.temp_download_dialog.selected_idx;
                let Some(opt) = self.temp_download_dialog.options.get(idx).cloned() else {
                    return;
                };
                let url = self.temp_download_dialog.url.clone();
                let title = self.temp_download_dialog.title.clone();
                let cached = self.stream_cache.get_ready(&url);
                self.temp_cache.start_download_with_cached(
                    &url,
                    &title,
                    &opt.id,
                    &opt.ytdl_format,
                    &opt.label,
                    self.config.temp_download_limit_mbps,
                    self.config.temp_download_use_half,
                    cached,
                );
                self.temp_download_dialog.close();
                self.temp_toast = Some((
                    format!(
                        "Descarga temporal iniciada ({} · {}): {title}",
                        opt.label, opt.size_label
                    ),
                    Instant::now() + Duration::from_secs(5),
                ));
            }
        }
    }
}
