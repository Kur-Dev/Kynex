#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // Consola visible para diagnóstico

mod ad_mitigation;
mod browser_cookies;
mod config;
mod font_manager;
mod live_chat;
mod live_monitor;
mod mpv_engine;
mod palette;
mod playback_store;
mod player_commands;
mod playlist;
mod stream_cache;
mod stream_controller;
mod stream_quality;
mod streaming;
mod subtitle_presets;
mod temp_video_cache;
mod twitch_proxy;
mod ui;
mod url_dialog;
mod win_surface;
mod yt_search;

use config::AppConfig;
use gpui::{
    App, Application, Bounds, Context, ExternalPaths, FocusHandle, FontWeight, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollWheelEvent, Window,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, div, prelude::*, px, rgb, rgba, size,
};
use live_monitor::{LiveMonitor, LiveNotification};
use mpv_engine::{MpvEngine, PlaybackState, TrackInfo};
use palette::{
    ERROR, Theme, is_builtin_theme_id, load_all_themes_with_warnings, save_custom_theme, with_alpha,
};
use playback_store::{LastSession, PlaybackStore};
use playlist::{PlaylistItem, PlaylistState, is_video_extension};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use temp_video_cache::{TempDownloadEvent, TempDownloadStatus};
use ui::context_menu::{
    ContextMenuAction, ContextMenuProps, ContextSubmenu, PlaylistContextTarget, render_context_menu,
};
use ui::controls_bar::{CONTROLS_HEIGHT, ControlsBarProps, render_controls_bar};
use ui::folder_progress_modal::{
    FolderProgressAction, FolderProgressPrompt, render_folder_progress_modal,
};
use ui::history_library_modal::{
    HistoryLibraryAction, HistoryLibraryModalState, HistoryLibraryStore, HistoryLibraryTab,
    render_history_library_modal,
};
use ui::icons::{LucideIcon, lucide_icon};
use ui::live_chat_panel::{
    LiveChatPanelAction, LiveChatPanelProps, handle_chat_input_key_down, render_live_chat_panel,
};
use ui::overlays::{TempCancelAction, render_temp_cancel_confirm_modal, render_top_alert_banner};
use ui::playlist_panel::{
    PlaylistPanelAction, PlaylistPanelProps, PlaylistPanelTab, render_playlist_panel,
};
use ui::quality_menu::{QualityMenuAction, QualityMenuProps, render_quality_menu};
use ui::shortcuts_modal::{
    ShortcutId, ShortcutsConfig, ShortcutsModalAction, ShortcutsModalState, render_shortcuts_modal,
};
use ui::temp_download_dialog::{TempDownloadDialogState, render_temp_download_dialog};
use ui::theme_editor::{
    ThemeEditorAction, ThemeEditorState, read_clipboard_hex, render_theme_editor,
    write_clipboard_hex,
};
use ui::theme_selector::render_theme_selector;
use ui::tracks_menu::{TracksMenuProps, TracksMenuTab, render_tracks_menu};
use win_surface::WinSurface;

pub(crate) fn format_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "00:00".into();
    }
    let total_secs = seconds as u64;
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{:02}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}", m, s)
    }
}

pub(crate) fn extract_file_name(path: &str) -> String {
    if streaming::is_stream_url(path) {
        return streaming::stream_display_title(path);
    }
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .map(|name| name.to_string())
        .unwrap_or_else(|| "Kynex".to_string())
}

pub(crate) fn extract_clean_title(path: &str) -> String {
    if streaming::is_stream_url(path) {
        return streaming::stream_display_title(path);
    }
    Path::new(path)
        .file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .map(|name| name.to_string())
        .unwrap_or_else(|| extract_file_name(path))
}

pub(crate) fn is_subtitle_file(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "srt" | "ass" | "ssa" | "vtt" | "sub" | "idx" | "lrc"
            )
        })
        .unwrap_or(false)
}

pub(crate) fn normalize_lang(lang: &str) -> String {
    let l = lang.trim().to_ascii_lowercase();
    match l.as_str() {
        "es" | "spa" | "es-419" | "es-es" | "es-mx" | "lat" | "espanol" | "español" => {
            "spa".to_string()
        }
        "en" | "eng" | "en-us" | "en-gb" | "english" | "ingles" | "inglés" => "eng".to_string(),
        _ => l,
    }
}

#[derive(Default, Clone)]
pub(crate) struct SharedState {
    pub(crate) playback: PlaybackState,
    pub(crate) tracks: Vec<TrackInfo>,
    pub(crate) stream_metrics: streaming::StreamMetrics,
    pub(crate) media_title: String,
    pub(crate) mpv_path: String,
}

pub(crate) struct PendingLoad {
    pub(crate) file_name: String,
    pub(crate) started_at: Instant,
    pub(crate) fast_cached: bool,
    pub(crate) saw_active_load: bool,
}

pub struct KynexApp {
    pub(crate) surface: Option<Arc<WinSurface>>,
    pub(crate) engine: Option<Arc<MpvEngine>>,
    pub(crate) shared: Arc<Mutex<SharedState>>,
    pub(crate) has_media: bool,
    pub(crate) current_media_path: Option<String>,
    pub(crate) expected_mpv_path: Option<String>,
    pub(crate) current_stream_title: Option<String>,
    pub(crate) known_stream_duration: f64,
    pub(crate) pending_load: Option<PendingLoad>,
    pub(crate) pending_stream: Option<streaming::PendingStreamConnect>,
    pub(crate) pending_quality_seek: Option<(f64, bool, Instant)>,
    pub(crate) stream_metrics: streaming::StreamMetrics,
    pub(crate) stream_quality: stream_quality::StreamQualityState,
    pub(crate) stream_cache: stream_cache::StreamCache,
    pub(crate) temp_cache: temp_video_cache::TempVideoCache,
    pub(crate) temp_download_dialog: TempDownloadDialogState,
    pub(crate) pending_temp_cancel: Option<(String, String)>,
    pub(crate) pending_folder_progress: Option<FolderProgressPrompt>,
    pub(crate) top_alert: Option<(String, Instant)>,
    pub(crate) temp_toast: Option<(String, Instant)>,
    pub(crate) twitch_proxy: Option<twitch_proxy::TwitchHlsProxy>,
    pub(crate) quality_menu_open: bool,
    pub(crate) ad_mitigation: ad_mitigation::AdMitigationState,
    pub(crate) live_chat: live_chat::LiveChatManager,
    pub(crate) live_chat_open: bool,
    pub(crate) live_chat_input: String,
    pub(crate) live_chat_input_focused: bool,
    pub(crate) live_chat_emote_size: u32,
    pub(crate) live_monitor: LiveMonitor,
    pub(crate) live_notify_banners: Vec<LiveNotification>,
    pub(crate) url_dialog: url_dialog::UrlDialogState,
    pub(crate) yt_search: yt_search::YtSearchManager,
    pub(crate) shortcuts_modal: ShortcutsModalState,
    pub(crate) shortcuts_config: ShortcutsConfig,
    pub(crate) history_modal: HistoryLibraryModalState,
    pub(crate) history_store: HistoryLibraryStore,
    pub(crate) pending_session_prompt: Option<LastSession>,
    pub(crate) status: String,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) playback: PlaybackState,
    pub(crate) tracks: Vec<TrackInfo>,
    pub(crate) tracks_menu_open: bool,
    pub(crate) tracks_menu_tab: TracksMenuTab,
    pub(crate) theme_selector_open: bool,
    pub(crate) theme_editor: ThemeEditorState,
    pub(crate) playlist_panel_open: bool,
    pub(crate) playlist_tab: PlaylistPanelTab,
    pub(crate) playlist_scroll: usize,
    pub(crate) playlist_switch_prompt: bool,
    pub(crate) playlist: PlaylistState,
    pub(crate) playback_store: PlaybackStore,
    pub(crate) resume_toast: Option<(String, Instant)>,
    pub(crate) eof_handled: bool,
    pub(crate) context_menu_open: bool,
    pub(crate) context_menu_pos: (f32, f32),
    pub(crate) context_submenu: Option<ContextSubmenu>,
    pub(crate) context_menu_playlist_target: Option<usize>,
    pub(crate) controls_visible: bool,
    pub(crate) last_mouse_move: Instant,
    pub(crate) last_sub_margin: i32,
    pub(crate) is_seeking: bool,
    pub(crate) last_seek_cmd: Instant,
    pub(crate) last_seek_at: Instant,
    pub(crate) volume_popover_open: bool,
    pub(crate) is_dragging_volume: bool,
    pub(crate) sub_delay: f64,
    pub(crate) audio_delay: f64,
    pub(crate) sub_color_hex: String,
    pub(crate) font_status: font_manager::FontInstallHandle,
    pub(crate) preferred_sub_applied: bool,
    pub(crate) sub_check_deadline: Option<Instant>,
    pub(crate) ignore_worker_until: Instant,
    pub(crate) last_progress_save: Instant,
    pub(crate) last_size: (i32, i32),

    pub(crate) config: AppConfig,
    pub(crate) themes: Vec<Theme>,
    pub(crate) preview_theme_id: Option<String>,
    pub(crate) theme_focus_idx: usize,
    pub(crate) theme_error: Option<String>,
    pub(crate) startup_theme_warnings: Vec<String>,
    pub(crate) error_notice: Option<(String, Instant)>,
    pub(crate) suppress_outside_close: bool,
}

impl Drop for KynexApp {
    fn drop(&mut self) {
        self.live_chat.stop();
        self.twitch_proxy = None;
        self.stream_cache.cleanup_all();
        self.temp_cache.cleanup_all();
        self.yt_search.cleanup_thumbs();
        self.save_current_playback_progress(false);
        self.history_store.save();
        self.config.save();
    }
}

impl KynexApp {
    pub(crate) fn active_theme(&self) -> &Theme {
        if self.theme_editor.open {
            return &self.theme_editor.draft;
        }
        let target_id = self
            .preview_theme_id
            .as_deref()
            .unwrap_or(&self.config.theme_id);
        self.themes
            .iter()
            .find(|t| t.id == target_id)
            .or_else(|| self.themes.first())
            .expect("Debe existir al menos un tema")
    }

    pub fn preview_theme(&mut self, theme_id: &str) {
        if self.themes.iter().any(|t| t.id == theme_id) {
            self.preview_theme_id = Some(theme_id.to_string());
        }
    }

    pub fn clear_preview_if(&mut self, theme_id: &str) {
        if self.preview_theme_id.as_deref() == Some(theme_id) {
            self.preview_theme_id = None;
        }
    }

    pub fn apply_theme(&mut self, theme_id: &str) {
        if let Some(idx) = self.themes.iter().position(|t| t.id == theme_id) {
            self.config.theme_id = theme_id.to_string();
            self.theme_focus_idx = idx;
            self.preview_theme_id = None;
            self.theme_error = None;
            self.config.save();
        }
    }

    pub fn close_theme_selector(&mut self) {
        self.theme_selector_open = false;
        self.preview_theme_id = None;
        self.theme_error = None;
        self.startup_theme_warnings.clear();
    }

    pub fn open_theme_editor(&mut self) {
        let current = self.active_theme().clone();
        let custom_list: Vec<Theme> = self
            .themes
            .iter()
            .filter(|t| !is_builtin_theme_id(&t.id))
            .cloned()
            .collect();
        self.close_all_menus();
        self.theme_editor.open_with(&current, custom_list);
    }

    pub(crate) fn any_menu_open(&self) -> bool {
        self.tracks_menu_open
            || self.theme_selector_open
            || self.context_menu_open
            || self.volume_popover_open
            || self.quality_menu_open
    }

    pub(crate) fn close_all_menus(&mut self) {
        self.tracks_menu_open = false;
        self.theme_selector_open = false;
        self.playlist_panel_open = false;
        self.context_menu_open = false;
        self.context_menu_playlist_target = None;
        self.volume_popover_open = false;
        self.quality_menu_open = false;
        self.is_dragging_volume = false;
        self.context_submenu = None;
        self.preview_theme_id = None;
        self.theme_error = None;
        self.startup_theme_warnings.clear();
    }

    pub(crate) fn show_error_notice(&mut self, msg: String) {
        self.error_notice = Some((msg, Instant::now() + Duration::from_secs(4)));
    }

    pub(crate) fn lock_worker_sync(&mut self) {
        self.lock_worker_sync_ms(350);
    }

    pub(crate) fn lock_worker_sync_ms(&mut self, ms: u64) {
        self.ignore_worker_until = Instant::now() + Duration::from_millis(ms);
    }

    pub fn wake_controls(&mut self) {
        self.last_mouse_move = Instant::now();
        self.controls_visible = true;
    }

    fn handle_live_chat_key_down(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        handle_chat_input_key_down(
            &mut self.live_chat_input,
            &mut self.live_chat_input_focused,
            &mut self.live_chat,
            ev,
            cx,
        );
    }

    fn sync_from_worker(&mut self, window: &mut Window) -> bool {
        let mut updated = false;

        let (mon_updated, new_notifs) = self.live_monitor.poll(
            &self.history_store.library,
            self.current_media_path.as_deref(),
        );
        if mon_updated {
            updated = true;
        }
        if !new_notifs.is_empty() {
            for notif in new_notifs {
                if !self
                    .live_notify_banners
                    .iter()
                    .any(|n| n.target == notif.target)
                {
                    self.live_notify_banners.push(notif);
                }
            }
            updated = true;
        }
        let now = Instant::now();
        let before_notifs = self.live_notify_banners.len();
        self.live_notify_banners.retain(|n| now < n.expires_at);
        if self.live_notify_banners.len() != before_notifs {
            updated = true;
        }

        if self.yt_search.poll() {
            self.url_dialog.search_loading = self.yt_search.loading;
            self.url_dialog.search_error = self.yt_search.error.clone();
            self.url_dialog.search_results = self.yt_search.results.clone();
            self.url_dialog.search_page = self.yt_search.current_page;
            self.url_dialog.search_has_next = self.yt_search.has_next_page;
            updated = true;
        }

        for ev in self.temp_cache.poll_events() {
            match ev {
                TempDownloadEvent::ProbeReady(res) => {
                    if self.temp_download_dialog.open && self.temp_download_dialog.url == res.url {
                        self.temp_download_dialog.probing = false;
                        self.temp_download_dialog.title = res.title;
                        self.temp_download_dialog.options = res.options;
                        self.temp_download_dialog.probe_error = res.error;
                        self.temp_download_dialog.selected_idx = 0;
                        updated = true;
                    }
                }
                TempDownloadEvent::Completed { url, title, path } => {
                    self.pending_temp_cancel = None;
                    self.top_alert = Some((
                        format!("Descarga temporal lista (100%): {title} — Se borrará al cerrar"),
                        Instant::now() + Duration::from_secs(7),
                    ));
                    if self.current_media_path.as_deref() == Some(url.as_str()) {
                        self.quality_menu_open = false;
                        if let Some(ref p) = self.engine {
                            let cur_pos = self.playback.time_pos;
                            let was_paused = self.playback.paused;
                            let local_str = path.to_string_lossy().to_string();
                            self.clear_stream_ytdl_options();
                            self.expected_mpv_path = Some(local_str.clone());
                            if cur_pos > 1.0 {
                                p.set_property_str("start", &format!("{cur_pos:.3}"));
                                self.pending_quality_seek =
                                    Some((cur_pos, was_paused, Instant::now()));
                            }
                            p.load_file(&local_str);
                            p.set_property_str("pause", if was_paused { "yes" } else { "no" });
                            p.show_osd_text("Reproduciendo desde archivo temporal");
                        }
                    }
                    updated = true;
                }
                TempDownloadEvent::Failed { error, .. } => {
                    self.pending_temp_cancel = None;
                    self.temp_toast = Some((error, Instant::now() + Duration::from_secs(4)));
                    updated = true;
                }
            }
        }

        if self.temp_cache.active_count() > 0 {
            updated = true;
        }

        for bg in self.stream_cache.poll_updates() {
            if let Some(ref title) = bg.title {
                if self.playlist.update_stream_title(&bg.url, title.clone()) {
                    updated = true;
                }
                if self.current_media_path.as_deref() == Some(bg.url.as_str())
                    && self.current_stream_title.as_deref() != Some(title.as_str())
                {
                    self.current_stream_title = Some(title.clone());
                    window.set_window_title(title);
                    if self.has_media {
                        self.status = format!("Reproduciendo: {title}");
                    }
                    updated = true;
                }
            }
            if bg.is_live.is_some() && self.current_media_path.as_deref() == Some(bg.url.as_str()) {
                updated = true;
            }
        }

        for pl in self.stream_cache.poll_playlist_imports() {
            if pl.entries.is_empty() {
                eprintln!(
                    "[KYNEX] poll_playlist_imports vacío: play_first={} hint={:?} error={:?} url={}",
                    pl.play_first, pl.hint, pl.error, pl.source_url
                );
                if let Some(seed_url) = streaming::youtube_single_video_url(&pl.source_url) {
                    if !pl.play_first {
                        let seed_title = self
                            .stream_cache
                            .get_title(&seed_url)
                            .unwrap_or_else(|| streaming::stream_display_title(&seed_url));
                        if self
                            .playlist
                            .enqueue_stream_without_selecting(&seed_url, seed_title)
                        {
                            self.stream_cache.prefetch_in_background(
                                &seed_url,
                                self.stream_quality.ytdl_format(),
                                self.config.decode_mode,
                            );
                        }
                        self.resume_toast = Some((
                            "Mix no expandido por YouTube; se añadió el video semilla a la lista."
                                .to_string(),
                            Instant::now() + Duration::from_secs(4),
                        ));
                    }
                    updated = true;
                    continue;
                }
                if pl.play_first
                    && self.url_dialog.open
                    && self.url_dialog.phase == url_dialog::UrlDialogPhase::Connecting
                {
                    self.url_dialog
                        .set_error(streaming::classify_stream_failure_with_hint(
                            &pl.source_url,
                            pl.tried_cookies,
                            pl.hint,
                        ));
                } else if let Some(err) = pl.error {
                    self.resume_toast = Some((err, Instant::now() + Duration::from_secs(4)));
                }
                updated = true;
                continue;
            }
            let mut added_count = 0usize;
            let mut first_url: Option<String> = None;
            for (entry_url, entry_title) in pl.entries {
                if first_url.is_none() {
                    first_url = Some(entry_url.clone());
                }
                if self
                    .playlist
                    .enqueue_stream_without_selecting(&entry_url, entry_title)
                {
                    added_count += 1;
                }
            }
            if pl.play_first && streaming::youtube_single_video_url(&pl.source_url).is_none() {
                if let Some(first) = first_url {
                    if let Some(idx) = self.playlist.items.iter().position(|it| it.path == first) {
                        self.playlist.current_index = Some(idx);
                    }
                    self.begin_stream_connect(first, None, window);
                }
            }
            if added_count > 0 {
                self.resume_toast = Some((
                    format!("Se añadieron {added_count} videos de la playlist/Mix a la lista"),
                    Instant::now() + Duration::from_secs(4),
                ));
            }
            updated = true;
        }

        if let Some((_msg, until)) = &self.error_notice {
            if Instant::now() >= *until {
                self.error_notice = None;
                updated = true;
            }
        }

        if let Some((_msg, until)) = &self.resume_toast {
            if Instant::now() >= *until {
                self.resume_toast = None;
                updated = true;
            }
        }

        if let Some((_msg, until)) = &self.temp_toast {
            if Instant::now() >= *until {
                self.temp_toast = None;
                updated = true;
            }
        }

        if let Some((_msg, until)) = &self.top_alert {
            if Instant::now() >= *until {
                self.top_alert = None;
                updated = true;
            }
        }

        if let Some(deadline) = self.sub_check_deadline {
            if Instant::now() >= deadline {
                self.sub_check_deadline = None;
                if let Some(selected_sub) = self
                    .tracks
                    .iter()
                    .find(|t| t.track_type == "sub" && t.selected)
                {
                    if let Some(ref p) = self.engine {
                        let sub_text = p.get_string_prop("sub-text");
                        if sub_text.trim().is_empty() && selected_sub.is_bitmap_subtitle() {
                            self.show_error_notice(
                                "La pista de subtítulos seleccionada es de imagen (PGS/VobSub) o no tiene texto visible."
                                    .to_string(),
                            );
                            updated = true;
                        }
                    }
                }
            }
        }

        if !self.has_media && self.pending_load.is_none() && self.pending_stream.is_none() {
            return updated;
        }

        if self.has_media
            && self.controls_visible
            && !self.any_menu_open()
            && !self.playlist_panel_open
            && !self.live_chat_open
            && !self.theme_editor.open
            && !self.is_seeking
            && self.last_mouse_move.elapsed() > Duration::from_secs(3)
        {
            self.controls_visible = false;
            updated = true;
        }

        let (mut new_state, new_tracks, new_metrics, new_media_title, new_mpv_path) = {
            let Ok(guard) = self.shared.lock() else {
                return updated;
            };
            (
                guard.playback,
                guard.tracks.clone(),
                guard.stream_metrics,
                guard.media_title.clone(),
                guard.mpv_path.clone(),
            )
        };

        if let Some((target_pos, was_paused, started_at)) = self.pending_quality_seek {
            if started_at.elapsed() >= Duration::from_millis(400)
                && new_metrics.is_frame_ready(new_state.time_pos, new_state.duration)
                && new_state.duration > 1.0
                && !new_metrics.idle_active
            {
                if let Some(ref p) = self.engine {
                    p.set_property_str("start", "none");
                    if (new_state.time_pos - target_pos).abs() > 1.5 {
                        p.seek_absolute(target_pos);
                    }
                    p.set_property_str("pause", if was_paused { "yes" } else { "no" });
                }
                self.pending_quality_seek = None;
                self.playback.time_pos = target_pos;
                self.playback.paused = was_paused;
                self.last_seek_at = Instant::now();
                self.lock_worker_sync_ms(900);
                updated = true;
            } else if started_at.elapsed() >= Duration::from_secs(12) {
                self.pending_quality_seek = None;
            }
        }

        if let Some(mut pending) = self.pending_stream.take() {
            let path_matches = new_mpv_path == pending.url
                || self.expected_mpv_path.as_deref() == Some(new_mpv_path.as_str());
            if !new_metrics.idle_active && path_matches {
                pending.saw_active_load = true;
            }

            let frame_ready = path_matches
                && (new_metrics.is_frame_ready(new_state.time_pos, new_state.duration)
                    || (pending.started_at.elapsed() >= Duration::from_secs(2)
                        && new_state.time_pos > 0.1
                        && !new_metrics.idle_active));

            if pending.started_at.elapsed() >= Duration::from_millis(120) && frame_ready {
                eprintln!(
                    "[KYNEX] frame_ready: has_video={} has_audio={} vo_configured={} pos={:.2} dur={:.2} url={}",
                    new_metrics.has_video_track,
                    new_metrics.has_audio_track,
                    new_metrics.vo_configured,
                    new_state.time_pos,
                    new_state.duration,
                    pending.url
                );
                let initial_title = self
                    .stream_cache
                    .get_title(&pending.url)
                    .or_else(|| self.current_stream_title.clone())
                    .or_else(|| {
                        if streaming::is_meaningful_media_title(&new_media_title, &pending.url) {
                            Some(new_media_title.trim().to_string())
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(|| streaming::stream_display_title(&pending.url));

                self.playlist
                    .add_or_select_stream(&pending.url, initial_title.clone());
                self.history_store.record_play(
                    &pending.url,
                    &initial_title,
                    new_state.time_pos,
                    new_state.duration,
                );
                self.has_media = true;
                self.current_media_path = Some(pending.url.clone());
                self.current_stream_title = Some(initial_title.clone());
                if new_state.duration > 1.0 {
                    self.known_stream_duration = new_state.duration;
                }
                self.status = format!("Reproduciendo: {}", initial_title);
                window.set_window_title(&initial_title);
                self.playback = new_state;
                self.tracks = new_tracks;
                self.stream_metrics = new_metrics;
                self.apply_preferred_subtitle_if_needed();
                self.url_dialog.close();

                if self.can_show_live_chat() {
                    self.live_chat.start_or_keep(&pending.url);
                }

                if let Some(ref surface) = self.surface {
                    surface.set_visible(true);
                }
                return true;
            }

            if self.expected_mpv_path.as_deref() == Some(pending.url.as_str())
                && (new_metrics.idle_active
                    || pending.started_at.elapsed() >= Duration::from_secs(2))
                && self
                    .stream_cache
                    .get_ready(&pending.url)
                    .is_some_and(|c| c.resolved_url.is_some())
            {
                let (play_target, cached_title, is_cached) =
                    self.prepare_stream_target(&pending.url, None);
                if is_cached && play_target != pending.url {
                    eprintln!(
                        "[KYNEX] stream_cache listo durante espera; cambiando a URL resuelta: {}",
                        pending.url
                    );
                    if let Some(t) = cached_title {
                        self.current_stream_title = Some(t);
                    }
                    self.expected_mpv_path = Some(play_target.clone());
                    if let Some(ref p) = self.engine {
                        p.load_file(&play_target);
                        p.set_property_str("pause", "no");
                    }
                    pending.started_at = Instant::now();
                    pending.saw_active_load = false;
                    self.pending_stream = Some(pending);
                    return true;
                }
            }

            let cache_in_flight = self.stream_cache.is_in_flight(&pending.url);
            let failed_early = !cache_in_flight
                && pending.started_at.elapsed() >= Duration::from_millis(700)
                && pending.saw_active_load
                && new_metrics.idle_active;
            let idle_too_long = !cache_in_flight
                && pending.started_at.elapsed() >= Duration::from_secs(12)
                && new_metrics.idle_active;
            let timed_out = pending.started_at.elapsed() >= Duration::from_secs(30);

            if failed_early || idle_too_long || timed_out {
                if self.expected_mpv_path.as_deref() != Some(pending.url.as_str()) {
                    self.stream_cache.invalidate(&pending.url);
                    self.twitch_proxy = None;
                    self.apply_stream_ytdl_options(&pending.url, pending.current_cookie());
                    if let Some(ref p) = self.engine {
                        p.set_property_str("audio-files", "");
                        self.expected_mpv_path = Some(pending.url.clone());
                        p.load_file(&pending.url);
                        p.set_property_str("pause", "no");
                    }
                    pending.started_at = Instant::now();
                    pending.saw_active_load = false;
                    self.pending_stream = Some(pending);
                    return true;
                }

                let cache_hint = self.stream_cache.failure_hint(&pending.url);
                let allow_cookies = matches!(
                    cache_hint,
                    None | Some(streaming::StreamFailureHint::RequiresAuthOrAge)
                        | Some(streaming::StreamFailureHint::BotCheck)
                );

                if allow_cookies && streaming::needs_browser_cookies_fallback(&pending.url) {
                    while let Some(next_cand) = pending.advance_cookie().cloned() {
                        if browser_cookies::is_browser_dpapi_failed(next_cand.name) {
                            continue;
                        }
                        self.apply_stream_ytdl_options(&pending.url, Some(&next_cand));
                        if let Some(ref p) = self.engine {
                            p.load_file(&pending.url);
                            p.set_property_str("pause", "no");
                        }
                        self.pending_stream = Some(pending);
                        return true;
                    }
                }

                // Si empezó con cookies de navegador y falló, reintentar automáticamente SIN cookies
                if pending.cookie_step > 0 && !pending.tried_no_cookie_fallback {
                    eprintln!(
                        "[KYNEX] Reintentando stream sin cookies tras fallo con navegador: {}",
                        pending.url
                    );
                    pending.reset_to_no_cookie();
                    self.stream_cache.invalidate(&pending.url);
                    self.apply_stream_ytdl_options(&pending.url, None);
                    if let Some(ref p) = self.engine {
                        p.load_file(&pending.url);
                        p.set_property_str("pause", "no");
                    }
                    self.pending_stream = Some(pending);
                    return true;
                }

                eprintln!(
                    "[KYNEX] stream connect failed: early={} idle={} timeout={} step={} hint={:?} url={}",
                    failed_early,
                    idle_too_long,
                    timed_out,
                    pending.cookie_step,
                    cache_hint,
                    pending.url
                );
                let err = streaming::classify_stream_failure_with_hint(
                    &pending.url,
                    pending.cookie_step > 0,
                    cache_hint,
                );
                if !self.has_media {
                    self.twitch_proxy = None;
                    self.current_media_path = None;
                    self.expected_mpv_path = None;
                    self.current_stream_title = None;
                    self.known_stream_duration = 0.0;
                    self.status = err.message().to_string();
                    window.set_window_title("Kynex");
                    if let Some(ref surface) = self.surface {
                        surface.set_visible(false);
                    }
                } else {
                    self.status = err.message().to_string();
                    if let Some(ref surface) = self.surface {
                        surface.set_visible(true);
                    }
                }
                self.url_dialog.set_error(err);
                return true;
            }

            self.pending_stream = Some(pending);
            return updated;
        }

        if let Some(mut pending) = self.pending_load.take() {
            let is_url = self
                .current_media_path
                .as_deref()
                .is_some_and(streaming::is_stream_url);
            let path_matches = !is_url
                || new_mpv_path.is_empty()
                || Some(new_mpv_path.as_str()) == self.current_media_path.as_deref()
                || Some(new_mpv_path.as_str()) == self.expected_mpv_path.as_deref();
            if !new_metrics.idle_active && path_matches {
                pending.saw_active_load = true;
            }

            let min_wait = if pending.fast_cached {
                Duration::from_millis(30)
            } else {
                Duration::from_millis(200)
            };
            if pending.started_at.elapsed() >= min_wait {
                let media_ready = if is_url {
                    path_matches
                        && new_metrics.is_frame_ready(new_state.time_pos, new_state.duration)
                } else {
                    new_state.duration > 0.0
                        || !new_tracks.is_empty()
                        || new_state.time_pos > 0.0
                        || new_metrics.has_video_or_audio
                };
                if media_ready {
                    let mut name = pending.file_name.clone();
                    if is_url {
                        if let Some(ref path) = self.current_media_path {
                            if let Some(cached_t) = self.stream_cache.get_title(path) {
                                name = cached_t.clone();
                                self.current_stream_title = Some(name.clone());
                                self.playlist.update_stream_title(path, name.clone());
                                window.set_window_title(&name);
                            } else if let Some(ref cached_t) = self.current_stream_title {
                                name = cached_t.clone();
                                self.playlist.update_stream_title(path, name.clone());
                                window.set_window_title(&name);
                            } else if streaming::is_meaningful_media_title(&new_media_title, path) {
                                name = new_media_title.trim().to_string();
                                self.current_stream_title = Some(name.clone());
                                self.playlist.update_stream_title(path, name.clone());
                                window.set_window_title(&name);
                            }
                        }
                        if new_state.duration > 1.0 {
                            self.known_stream_duration = new_state.duration;
                        }
                    }

                    if let Some(ref path) = self.current_media_path {
                        self.history_store.record_play(
                            path,
                            &name,
                            new_state.time_pos,
                            new_state.duration,
                        );
                    }

                    self.has_media = true;
                    self.status = format!("Reproduciendo: {}", name);
                    self.playback = new_state;
                    self.tracks = new_tracks;
                    self.stream_metrics = new_metrics;
                    self.apply_preferred_subtitle_if_needed();

                    if is_url && self.can_show_live_chat() {
                        if let Some(ref path) = self.current_media_path {
                            self.live_chat.start_or_keep(path);
                        }
                    }

                    if !is_url {
                        if let Some(ref path) = self.current_media_path {
                            if let Some(resume_pos) = self.playback_store.resume_position(path) {
                                if let Some(ref p) = self.engine {
                                    p.command_str(&format!(
                                        "seek {:.2} absolute+exact",
                                        resume_pos
                                    ));
                                }
                                self.playback.time_pos = resume_pos;
                                self.lock_worker_sync_ms(800);
                                self.resume_toast = Some((
                                    format!("Retomado en {}", format_time(resume_pos)),
                                    Instant::now() + Duration::from_secs(6),
                                ));
                            }
                        }
                    }

                    if let Some(ref surface) = self.surface {
                        surface.set_visible(true);
                    }
                    return true;
                } else {
                    let timeout_secs = if is_url { 25 } else { 3 };
                    let failed_cached = pending.fast_cached
                        && ((pending.saw_active_load
                            && pending.started_at.elapsed() >= Duration::from_millis(600)
                            && new_state.idle_active)
                            || pending.started_at.elapsed() >= Duration::from_secs(5));
                    let failed_normal = !pending.fast_cached
                        && pending.started_at.elapsed() >= Duration::from_millis(600)
                        && (new_state.idle_active
                            || pending.started_at.elapsed() >= Duration::from_secs(timeout_secs));
                    if failed_cached || failed_normal {
                        if is_url {
                            if let Some(orig_url) = self.current_media_path.clone() {
                                if self.expected_mpv_path.as_deref() != Some(orig_url.as_str()) {
                                    self.stream_cache.invalidate(&orig_url);
                                    self.twitch_proxy = None;
                                    self.apply_stream_ytdl_options(&orig_url, None);
                                    if let Some(ref p) = self.engine {
                                        p.set_property_str("audio-files", "");
                                        self.expected_mpv_path = Some(orig_url.clone());
                                        p.load_file(&orig_url);
                                        p.set_property_str("pause", "no");
                                    }
                                    self.pending_load = Some(PendingLoad {
                                        file_name: pending.file_name.clone(),
                                        started_at: Instant::now(),
                                        fast_cached: false,
                                        saw_active_load: false,
                                    });
                                    return true;
                                }
                            }
                        }

                        let failed_name = pending.file_name.clone();
                        self.has_media = false;
                        self.twitch_proxy = None;
                        self.current_media_path = None;
                        self.expected_mpv_path = None;
                        self.current_stream_title = None;
                        self.known_stream_duration = 0.0;
                        self.status = "Arrastra un video (.mkv, .mp4) aqui".into();
                        window.set_window_title("Kynex");
                        if let Some(ref surface) = self.surface {
                            surface.set_visible(false);
                        }
                        self.show_error_notice(format!("No se pudo reproducir «{}»", failed_name));
                        return true;
                    }
                }
            }
            self.pending_load = Some(pending);
            return updated;
        }

        if self.has_media && self.resolve_and_update_stream_title(&new_media_title, window) {
            if let (Some(path), Some(title)) = (
                self.current_media_path.as_deref(),
                self.current_stream_title.as_deref(),
            ) {
                self.history_store.record_play(
                    path,
                    title,
                    new_state.time_pos,
                    new_state.duration.max(self.known_stream_duration),
                );
            }
            updated = true;
        }

        let is_current_stream = self
            .current_media_path
            .as_deref()
            .is_some_and(streaming::is_stream_url);

        if self.has_media && is_current_stream && new_state.duration > 1.0 {
            self.known_stream_duration = new_state.duration;
        }

        let recently_seeked = self.is_seeking
            || self.pending_quality_seek.is_some()
            || self.last_seek_at.elapsed() < Duration::from_secs(6);

        if self.has_media
            && is_current_stream
            && !self.eof_handled
            && !recently_seeked
            && new_metrics.idle_active
            && !new_metrics.vo_configured
            && self.playback.time_pos <= 0.1
        {
            self.has_media = false;
            self.twitch_proxy = None;
            self.current_media_path = None;
            self.expected_mpv_path = None;
            self.current_stream_title = None;
            self.known_stream_duration = 0.0;
            self.live_chat_open = false;
            self.live_chat_input_focused = false;
            self.live_chat.stop();
            self.status = "Arrastra un video (.mkv, .mp4) aqui".into();
            window.set_window_title("Kynex");
            if let Some(ref surface) = self.surface {
                surface.set_visible(false);
            }
            self.show_error_notice("La transmisión se detuvo o no pudo cargarse".into());
            return true;
        }

        if self.has_media && is_current_stream && !self.eof_handled {
            let is_live = self.is_live_stream();
            if !recently_seeked && !self.is_playing_ready_temp() {
                if let Some(new_auto_tier) =
                    self.stream_quality
                        .on_metrics_tick(new_metrics, !new_state.paused, is_live)
                {
                    self.apply_quality_change(new_auto_tier, true);
                    updated = true;
                }
            }
            let proxy_ad_active = self.twitch_proxy.as_ref().is_some_and(|p| p.is_ad_active());
            if let (Some(eng), Some(url)) = (self.engine.clone(), self.current_media_path.clone()) {
                match self.ad_mitigation.tick(
                    &eng,
                    &url,
                    is_live,
                    proxy_ad_active,
                    new_state.muted,
                    new_state.time_pos,
                    new_state.duration.max(self.known_stream_duration),
                ) {
                    ad_mitigation::AdMitigationEvent::SkippedChapter(_) => {
                        eng.show_osd_text("Anuncio/patrocinio omitido");
                    }
                    ad_mitigation::AdMitigationEvent::MutedLiveAd => {
                        eng.show_osd_text("Corte publicitario silenciado");
                    }
                    ad_mitigation::AdMitigationEvent::RestoredAfterAd => {
                        eng.show_osd_text("Audio restaurado");
                    }
                    ad_mitigation::AdMitigationEvent::None => {}
                }
            }
        }

        if self.live_chat_open {
            updated = true;
        }

        if new_tracks != self.tracks {
            self.tracks = new_tracks;
            self.apply_preferred_subtitle_if_needed();
            updated = true;
        }

        if new_metrics.paused_for_cache != self.stream_metrics.paused_for_cache
            || new_metrics.idle_active != self.stream_metrics.idle_active
            || new_metrics.has_video_or_audio != self.stream_metrics.has_video_or_audio
            || new_metrics.vo_configured != self.stream_metrics.vo_configured
            || new_metrics.has_video_track != self.stream_metrics.has_video_track
            || new_metrics.has_audio_track != self.stream_metrics.has_audio_track
            || (new_metrics.demuxer_cache_duration - self.stream_metrics.demuxer_cache_duration)
                .abs()
                >= 0.25
        {
            self.stream_metrics = new_metrics;
            updated = true;
        }

        if self.is_seeking || Instant::now() < self.ignore_worker_until {
            return updated;
        }

        if self.known_stream_duration > 1.0 && new_state.duration <= 0.5 {
            new_state.duration = self.known_stream_duration;
        }

        if self.has_media
            && !self.eof_handled
            && !recently_seeked
            && new_state.duration > 1.0
            && new_state.paused
        {
            let near_end = (new_state.duration - new_state.time_pos).abs() <= 0.8;
            let eof_reached = (new_state.duration - new_state.time_pos).abs() <= 2.5
                && self
                    .engine
                    .as_ref()
                    .is_some_and(|e| e.get_bool_prop("eof-reached"));
            if near_end || eof_reached {
                self.eof_handled = true;
                self.save_current_playback_progress(true);
                if let Some(next_idx) = self.playlist.next_index(true) {
                    self.play_playlist_index(next_idx, window);
                    return true;
                }
            }
        }

        if (new_state.time_pos - self.playback.time_pos).abs() >= 0.15
            || new_state.paused != self.playback.paused
            || new_state.muted != self.playback.muted
            || (new_state.volume - self.playback.volume).abs() >= 0.5
            || (new_state.duration - self.playback.duration).abs() >= 0.5
        {
            self.playback = new_state;
            if self.has_media && new_state.duration > 5.0 {
                if let Some(ref path) = self.current_media_path {
                    self.history_store.update_progress(
                        path,
                        new_state.time_pos,
                        new_state.duration,
                    );
                    if !streaming::is_stream_url(path) {
                        self.playback_store.record_progress(
                            path,
                            new_state.time_pos,
                            new_state.duration,
                        );
                        if self.last_progress_save.elapsed() >= Duration::from_secs(5) {
                            self.last_progress_save = Instant::now();
                            self.save_last_session_snapshot();
                            self.playback_store.save();
                            self.history_store.save();
                        }
                    }
                }
            }
            updated = true;
        }

        updated
    }
}

impl Render for KynexApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = window.scale_factor();
        let vp = window.viewport_size();
        let win_w = f32::from(vp.width);
        let win_h = f32::from(vp.height);
        let show_bar = self.controls_visible
            || self.any_menu_open()
            || self.playlist_panel_open
            || self.live_chat_open
            || self.theme_editor.open;
        let theme = self.active_theme().clone();
        let font_state = font_manager::read_status(&self.font_status);

        if let Some(ref p) = self.engine {
            p.sync_subtitle_position(
                self.has_media,
                show_bar,
                CONTROLS_HEIGHT,
                win_h,
                scale,
                &mut self.last_sub_margin,
            );
        }

        let phys_w = (win_w * scale) as i32;
        let phys_h = (win_h * scale) as i32;
        if (phys_w, phys_h) != self.last_size {
            self.last_size = (phys_w, phys_h);
        }

        let eff_duration = self.playback.duration.max(self.known_stream_duration);
        let cached_is_live = self
            .current_media_path
            .as_deref()
            .and_then(|u| self.stream_cache.is_live_hint(u));
        let mut stream_info = streaming::StreamPlaybackInfo::compute(
            self.current_media_path.as_deref(),
            self.playback.time_pos,
            eff_duration,
            self.has_media,
            self.stream_metrics,
            cached_is_live,
        );

        let playing_ready_temp = self.is_playing_ready_temp();
        if playing_ready_temp {
            self.quality_menu_open = false;
            stream_info.is_streaming = false;
        }

        let is_fast_cached = self.pending_load.as_ref().is_some_and(|p| p.fast_cached);
        let waiting_for_video_frame = self.pending_stream.is_some()
            || (self.pending_load.is_some() && !is_fast_cached)
            || (self.has_media
                && stream_info.is_streaming
                && self.stream_metrics.has_video_track
                && !self.stream_metrics.vo_configured
                && !is_fast_cached);

        let show_native_surface = self.has_media && !waiting_for_video_frame;
        if let Some(ref surface) = self.surface {
            surface.set_visible(show_native_surface);
        }

        let root_bg = if show_native_surface {
            rgba(0x00000000)
        } else {
            rgba(with_alpha(theme.bg_root, 0xff))
        };

        let can_show_chat = self.can_show_live_chat();
        if !can_show_chat && self.live_chat_open {
            self.live_chat_open = false;
            self.live_chat_input_focused = false;
        }

        let mut root = div()
            .id("kynex-root")
            .track_focus(&self.focus_handle)
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .size_full()
            .bg(root_bg)
            .text_color(rgb(theme.text))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.last_mouse_move = Instant::now();
                let mut need_notify = false;
                if !this.controls_visible {
                    this.controls_visible = true;
                    need_notify = true;
                }
                if this.is_seeking {
                    let win_width = f32::from(window.viewport_size().width);
                    let x = f32::from(event.position.x);
                    this.apply_seek_from_x(x, win_width, false);
                    need_notify = true;
                }
                if this.is_dragging_volume {
                    let win_width = f32::from(window.viewport_size().width);
                    let x = f32::from(event.position.x);
                    this.apply_volume_from_x(x, win_width);
                    need_notify = true;
                }
                if need_notify {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    this.live_chat_input_focused = false;
                    if this.any_menu_open() || this.playlist_panel_open {
                        if this.suppress_outside_close {
                            this.suppress_outside_close = false;
                        } else {
                            this.close_all_menus();
                            cx.notify();
                        }
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    if this.is_seeking {
                        this.is_seeking = false;
                        let win_width = f32::from(window.viewport_size().width);
                        let x = f32::from(event.position.x);
                        this.apply_seek_from_x(x, win_width, true);
                        cx.notify();
                    }
                    if this.is_dragging_volume {
                        this.is_dragging_volume = false;
                        this.config.save();
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    if this.is_seeking {
                        this.is_seeking = false;
                        let win_width = f32::from(window.viewport_size().width);
                        let x = f32::from(event.position.x);
                        this.apply_seek_from_x(x, win_width, true);
                        cx.notify();
                    }
                    if this.is_dragging_volume {
                        this.is_dragging_volume = false;
                        this.config.save();
                        cx.notify();
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                    if this.url_dialog.open
                        || this.shortcuts_modal.open
                        || this.history_modal.open
                        || this.temp_download_dialog.open
                        || this.pending_temp_cancel.is_some()
                        || this.pending_folder_progress.is_some()
                        || this.theme_editor.open
                    {
                        return;
                    }
                    let x = f32::from(event.position.x);
                    let y = f32::from(event.position.y);
                    this.close_all_menus();
                    this.context_menu_pos = (x, y);
                    this.context_menu_open = true;
                    this.wake_controls();
                    cx.notify();
                }),
            )
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _window, cx| {
                if this.playlist_panel_open
                    || this.url_dialog.open
                    || this.shortcuts_modal.open
                    || this.history_modal.open
                    || this.temp_download_dialog.open
                    || this.pending_temp_cancel.is_some()
                    || this.pending_folder_progress.is_some()
                    || this.theme_editor.open
                {
                    return;
                }
                let delta_y = f32::from(event.delta.pixel_delta(px(20.0)).y);
                if delta_y > 0.0 {
                    this.adjust_volume(5.0);
                    cx.notify();
                } else if delta_y < 0.0 {
                    this.adjust_volume(-5.0);
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.wake_controls();
                if this.pending_temp_cancel.is_some() {
                    if event.keystroke.key.as_str() == "escape" {
                        this.pending_temp_cancel = None;
                        cx.notify();
                    }
                    return;
                }

                if this.pending_folder_progress.is_some() {
                    if event.keystroke.key.as_str() == "escape" {
                        this.pending_folder_progress = None;
                        cx.notify();
                    }
                    return;
                }

                if this.temp_download_dialog.open {
                    if let Some(act) = this.temp_download_dialog.handle_key_down(event) {
                        this.handle_temp_download_dialog_action(act);
                    }
                    cx.notify();
                    return;
                }

                if this.url_dialog.open {
                    if let Some(action) = this.url_dialog.handle_key_down(event, cx) {
                        this.handle_url_dialog_action(action, window, cx);
                    }
                    cx.notify();
                    return;
                }

                if this.shortcuts_modal.open {
                    this.shortcuts_modal
                        .handle_key_down(event, &mut this.shortcuts_config);
                    cx.notify();
                    return;
                }

                if this.history_modal.open {
                    if event.keystroke.key.as_str() == "escape" {
                        this.history_modal.close();
                        cx.notify();
                    }
                    return;
                }

                if this.theme_editor.open {
                    if this.theme_editor.handle_key_down(event) {
                        cx.notify();
                        return;
                    }
                    if event.keystroke.key.as_str() == "escape" {
                        this.theme_editor.close();
                        cx.notify();
                        return;
                    }
                }

                if this.live_chat_open && this.live_chat_input_focused {
                    this.handle_live_chat_key_down(event, cx);
                    cx.notify();
                    return;
                }

                let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
                if ctrl && event.keystroke.key.eq_ignore_ascii_case("u") {
                    this.open_url_dialog();
                    cx.notify();
                    return;
                }

                if this.theme_selector_open && !this.themes.is_empty() {
                    match event.keystroke.key.as_str() {
                        "up" => {
                            let len = this.themes.len();
                            this.theme_focus_idx = if this.theme_focus_idx == 0 {
                                len - 1
                            } else {
                                this.theme_focus_idx - 1
                            };
                            let id = this.themes[this.theme_focus_idx].id.to_string();
                            this.preview_theme(&id);
                            cx.notify();
                            return;
                        }
                        "down" => {
                            let len = this.themes.len();
                            this.theme_focus_idx = (this.theme_focus_idx + 1) % len;
                            let id = this.themes[this.theme_focus_idx].id.to_string();
                            this.preview_theme(&id);
                            cx.notify();
                            return;
                        }
                        "enter" => {
                            if let Some(t) = this.themes.get(this.theme_focus_idx) {
                                let id = t.id.to_string();
                                this.apply_theme(&id);
                            }
                            cx.notify();
                            return;
                        }
                        "escape" => {
                            this.close_theme_selector();
                            cx.notify();
                            return;
                        }
                        _ => {}
                    }
                }

                if event.keystroke.key.as_str() == "escape" {
                    if this.any_menu_open() || this.playlist_panel_open {
                        this.close_all_menus();
                    } else if window.is_fullscreen() {
                        window.toggle_fullscreen();
                    }
                } else if let Some(shortcut) = this
                    .shortcuts_config
                    .action_for_key(event.keystroke.key.as_str())
                {
                    match shortcut {
                        ShortcutId::PlayPause => {
                            if this.has_media {
                                if let Some(p) = this.engine.clone() {
                                    p.toggle_pause();
                                    this.playback.paused = !this.playback.paused;
                                    this.lock_worker_sync();
                                }
                            }
                        }
                        ShortcutId::SeekForward => {
                            if this.has_media && !this.is_live_stream() {
                                if let Some(p) = this.engine.clone() {
                                    let eff_d =
                                        this.playback.duration.max(this.known_stream_duration);
                                    p.command_str("seek 10 exact");
                                    let target = (this.playback.time_pos + 10.0).min(eff_d);
                                    this.playback.time_pos = target;
                                    this.playback.duration = eff_d;
                                    this.last_seek_at = Instant::now();
                                    this.lock_worker_sync_ms(600);
                                    p.show_osd_text(&format!(
                                        "{} / {}",
                                        format_time(target),
                                        format_time(eff_d)
                                    ));
                                }
                            }
                        }
                        ShortcutId::SeekBack => {
                            if this.has_media && !this.is_live_stream() {
                                if let Some(p) = this.engine.clone() {
                                    let eff_d =
                                        this.playback.duration.max(this.known_stream_duration);
                                    p.command_str("seek -10 exact");
                                    let target = (this.playback.time_pos - 10.0).max(0.0);
                                    this.playback.time_pos = target;
                                    this.playback.duration = eff_d;
                                    this.last_seek_at = Instant::now();
                                    this.lock_worker_sync_ms(600);
                                    p.show_osd_text(&format!(
                                        "{} / {}",
                                        format_time(target),
                                        format_time(eff_d)
                                    ));
                                }
                            }
                        }
                        ShortcutId::VolumeUp => {
                            this.adjust_volume(5.0);
                        }
                        ShortcutId::VolumeDown => {
                            this.adjust_volume(-5.0);
                        }
                        ShortcutId::NextTrack => {
                            this.play_next(false, window);
                        }
                        ShortcutId::PrevTrack => {
                            this.play_prev(window);
                        }
                        ShortcutId::Mute => {
                            if this.has_media {
                                if let Some(p) = this.engine.clone() {
                                    p.command_str("cycle mute");
                                    this.playback.muted = !this.playback.muted;
                                    this.lock_worker_sync();
                                    if this.playback.muted {
                                        p.show_osd_text("Volumen: Silenciado");
                                    } else {
                                        p.show_osd_text(&format!(
                                            "Volumen: {:.0}%",
                                            this.playback.volume
                                        ));
                                    }
                                }
                            }
                        }
                        ShortcutId::Fullscreen => {
                            window.toggle_fullscreen();
                        }
                    }
                }
                cx.notify();
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                let strs: Vec<String> = paths
                    .paths()
                    .iter()
                    .map(|p| p.to_string_lossy().to_string())
                    .collect();
                if strs.len() == 1 {
                    let first = &strs[0];
                    if this.has_media && is_subtitle_file(first) {
                        this.load_external_subtitle(first);
                        cx.notify();
                        return;
                    }
                    let p_ref = Path::new(first);
                    if p_ref.is_file() && is_video_extension(p_ref) {
                        this.open_media(first, window);
                        cx.notify();
                        return;
                    }
                }
                this.handle_added_playlist_paths(&strs, window);
                cx.notify();
            }))
            .child(
                div()
                    .id("video-click-area")
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom(if self.has_media && show_bar {
                        px(CONTROLS_HEIGHT)
                    } else {
                        px(0.0)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.live_chat_input_focused = false;
                            if this.any_menu_open() || this.playlist_panel_open {
                                if this.suppress_outside_close {
                                    this.suppress_outside_close = false;
                                } else {
                                    this.close_all_menus();
                                }
                                this.wake_controls();
                                cx.notify();
                                return;
                            }
                            if event.click_count == 2 && this.has_media {
                                window.toggle_fullscreen();
                            } else if this.has_media {
                                this.wake_controls();
                            }
                            cx.notify();
                        }),
                    ),
            );

        if !self.has_media {
            let mut empty_view = div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(theme.text))
                        .child("Kynex"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme.text_secondary))
                        .child(self.status.clone()),
                )
                .child(
                    div()
                        .mt_2()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .justify_center()
                        .gap_2()
                        .child(
                            div()
                                .id("btn-open-home")
                                .px_4()
                                .py_2()
                                .bg(rgb(theme.bg_play))
                                .hover(|s| s.bg(rgb(theme.bg_play_hover)))
                                .rounded_md()
                                .cursor_pointer()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme.text))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        this.pick_media_dialog(win, cx);
                                    }),
                                )
                                .child("Abrir video"),
                        )
                        .child(
                            div()
                                .id("btn-url-home")
                                .px_4()
                                .py_2()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .rounded_md()
                                .cursor_pointer()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .text_sm()
                                .text_color(rgb(theme.text))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.open_url_dialog();
                                        cx.notify();
                                    }),
                                )
                                .child(lucide_icon(LucideIcon::Link, 14.0, theme.accent))
                                .child("Abrir URL / Stream"),
                        )
                        .child(
                            div()
                                .id("btn-playlist-home")
                                .px_4()
                                .py_2()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .rounded_md()
                                .cursor_pointer()
                                .text_sm()
                                .text_color(rgb(theme.text))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        let was_open = this.playlist_panel_open;
                                        this.close_all_menus();
                                        this.playlist_panel_open = !was_open;
                                        if this.playlist_panel_open
                                            && this.playlist_tab == PlaylistPanelTab::Library
                                        {
                                            this.live_monitor
                                                .request_refresh(&this.history_store.library);
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child("Lista de reproducción"),
                        )
                        .child(
                            div()
                                .id("btn-theme-home")
                                .px_4()
                                .py_2()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .rounded_md()
                                .cursor_pointer()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .text_sm()
                                .text_color(rgb(theme.text))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        let was_open = this.theme_selector_open;
                                        this.close_all_menus();
                                        this.theme_selector_open = !was_open;
                                        cx.notify();
                                    }),
                                )
                                .child(lucide_icon(LucideIcon::Palette, 14.0, theme.text))
                                .child(format!("Tema: {}", theme.name)),
                        ),
                );

            if let Some(ref session) = self.pending_session_prompt {
                let clean_name = extract_clean_title(&session.media_path);
                let resume_hint = self
                    .playback_store
                    .resume_position(&session.media_path)
                    .map(|pos| format!(" (en {})", format_time(pos)))
                    .unwrap_or_default();

                empty_view = empty_view.child(
                    div()
                        .id("session-resume-prompt")
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_this, _ev, _win, cx| {
                                cx.stop_propagation();
                            }),
                        )
                        .mt_2()
                        .w(px(460.0))
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .bg(rgb(theme.bg_panel))
                        .border_1()
                        .border_color(rgb(theme.line_menu))
                        .rounded_md()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme.accent))
                                .child("¿Continuar viendo donde lo dejaste?"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(theme.text))
                                .child(format!("{clean_name}{resume_hint}")),
                        )
                        .child(
                            div()
                                .pt_1()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_end()
                                .gap_2()
                                .child(
                                    div()
                                        .id("btn-session-dismiss")
                                        .px_3()
                                        .py_1p5()
                                        .rounded_sm()
                                        .bg(rgb(theme.bg_button))
                                        .hover(|s| s.bg(rgb(theme.bg_hover)))
                                        .cursor_pointer()
                                        .text_xs()
                                        .text_color(rgb(theme.text_secondary))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.pending_session_prompt = None;
                                                cx.notify();
                                            }),
                                        )
                                        .child("Ahora no"),
                                )
                                .child(
                                    div()
                                        .id("btn-session-continue")
                                        .px_3()
                                        .py_1p5()
                                        .rounded_sm()
                                        .bg(rgb(theme.bg_play))
                                        .hover(|s| s.bg(rgb(theme.bg_play_hover)))
                                        .cursor_pointer()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(theme.text))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, win, cx| {
                                                cx.stop_propagation();
                                                this.resume_last_session(win);
                                                cx.notify();
                                            }),
                                        )
                                        .child("Continuar"),
                                ),
                        ),
                );
            }

            if font_state.installing {
                let font_msg = if let Some(ref fname) = font_state.current_font {
                    format!("Instalando fuentes de subtítulos ({fname})...")
                } else {
                    "Instalando fuentes de subtítulos...".to_string()
                };
                empty_view = empty_view.child(
                    div()
                        .px_3()
                        .py_1p5()
                        .rounded_md()
                        .bg(rgb(theme.bg_panel))
                        .border_1()
                        .border_color(rgb(theme.line_menu))
                        .text_xs()
                        .text_color(rgb(theme.text_secondary))
                        .child(font_msg),
                );
            }

            root = root.child(empty_view);
        } else if waiting_for_video_frame && !self.url_dialog.open {
            root = root.child(
                div()
                    .px_4()
                    .py_2p5()
                    .rounded_md()
                    .bg(rgb(theme.bg_panel))
                    .border_1()
                    .border_color(rgb(theme.accent))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(8.0))
                            .h(px(8.0))
                            .rounded_full()
                            .bg(rgb(theme.accent)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(theme.text))
                            .child("Buscando y conectando video…"),
                    ),
            );
        }

        if self.playlist_panel_open {
            let panel = render_playlist_panel(
                PlaylistPanelProps {
                    active_tab: self.playlist_tab,
                    items: &self.playlist.items,
                    history: &self.history_store.history,
                    library: &self.history_store.library,
                    live_statuses: &self.live_monitor.statuses,
                    current_index: self.playlist.current_index,
                    loop_mode: self.playlist.loop_mode,
                    shuffle: self.playlist.shuffle,
                    scroll_offset: self.playlist_scroll,
                    confirm_switch_prompt: self.playlist_switch_prompt,
                    progress: &self.playback_store,
                    temp_cache: &self.temp_cache,
                    current_time_pos: self.playback.time_pos,
                    current_duration: eff_duration,
                    has_media: self.has_media,
                    show_bar,
                    win_width: win_w,
                    win_height: win_h,
                    theme: &theme,
                },
                cx,
                |this, action, win, cx| {
                    this.wake_controls();
                    if !matches!(
                        action,
                        PlaylistPanelAction::OpenContextMenu { .. }
                            | PlaylistPanelAction::ScrollDelta(_)
                    ) {
                        this.context_menu_open = false;
                        this.context_menu_playlist_target = None;
                        this.context_submenu = None;
                    }
                    match action {
                        PlaylistPanelAction::SwitchTab(tab) => {
                            this.playlist_tab = tab;
                            this.playlist_scroll = 0;
                            if tab == PlaylistPanelTab::Library {
                                this.live_monitor
                                    .request_refresh(&this.history_store.library);
                            }
                        }
                        PlaylistPanelAction::PlayIndex(idx) => {
                            this.play_playlist_index(idx, win);
                        }
                        PlaylistPanelAction::RemoveIndex(idx) => {
                            this.playlist.remove_at(idx);
                            this.save_last_session_snapshot();
                            this.playback_store.save();
                        }
                        PlaylistPanelAction::OpenTarget { target, is_stream } => {
                            if is_stream {
                                this.begin_stream_connect(target, None, win);
                            } else if Path::new(&target).exists() {
                                this.open_media(&target, win);
                            } else {
                                this.show_error_notice(
                                    "El archivo local ya no existe en esa ruta.".to_string(),
                                );
                            }
                        }
                        PlaylistPanelAction::AddToPlaylist {
                            target,
                            title,
                            is_stream,
                        } => {
                            if !is_stream && !Path::new(&target).exists() {
                                this.show_error_notice(
                                    "El archivo local ya no existe en esa ruta.".to_string(),
                                );
                            } else if !this.playlist.items.iter().any(|it| it.path == target) {
                                this.playlist.items.push(PlaylistItem {
                                    path: target,
                                    title,
                                    ephemeral: false,
                                });
                                this.save_last_session_snapshot();
                                this.playback_store.save();
                            }
                        }
                        PlaylistPanelAction::ToggleLibrary { target, title } => {
                            let added = this.history_store.toggle_library(&target, &title);
                            if added {
                                this.live_monitor
                                    .request_refresh(&this.history_store.library);
                            }
                            this.top_alert = Some((
                                if added {
                                    format!("Guardado en Biblioteca: {title}")
                                } else {
                                    format!("Quitado de Biblioteca: {title}")
                                },
                                Instant::now() + Duration::from_secs(3),
                            ));
                        }
                        PlaylistPanelAction::ToggleNotifyLive(key) => {
                            if let Some(enabled) = this.history_store.toggle_notify_live(&key) {
                                this.history_store.save();
                                if enabled {
                                    this.live_monitor
                                        .request_refresh(&this.history_store.library);
                                }
                                this.top_alert = Some((
                                    if enabled {
                                        "Aviso en vivo activado para este canal.".to_string()
                                    } else {
                                        "Aviso en vivo desactivado.".to_string()
                                    },
                                    Instant::now() + Duration::from_secs(3),
                                ));
                            }
                        }
                        PlaylistPanelAction::AddFiles => {
                            this.pick_playlist_files_dialog(win, cx);
                        }
                        PlaylistPanelAction::AddFolder => {
                            this.pick_playlist_folder_dialog(win, cx);
                        }
                        PlaylistPanelAction::ClearAll => {
                            this.playlist.clear();
                            this.playlist_scroll = 0;
                            this.playlist_switch_prompt = false;
                            this.save_last_session_snapshot();
                            this.playback_store.save();
                        }
                        PlaylistPanelAction::ToggleShuffle => {
                            this.playlist.shuffle = !this.playlist.shuffle;
                        }
                        PlaylistPanelAction::CycleLoop => {
                            this.playlist.loop_mode = this.playlist.loop_mode.next();
                        }
                        PlaylistPanelAction::ConfirmSwitchToNewList => {
                            this.playlist_switch_prompt = false;
                            if !this.playlist.items.is_empty() {
                                this.play_playlist_index(0, win);
                            }
                        }
                        PlaylistPanelAction::DismissSwitchPrompt => {
                            this.playlist_switch_prompt = false;
                            if this.has_media {
                                if let Some(cur_path) = this.current_media_path.clone() {
                                    this.playlist.prepend_ephemeral(&cur_path);
                                    this.playlist_scroll = 0;
                                }
                            }
                        }
                        PlaylistPanelAction::Close => {
                            this.playlist_panel_open = false;
                        }
                        PlaylistPanelAction::ScrollDelta(delta) => {
                            if delta > 0 {
                                this.playlist_scroll =
                                    this.playlist_scroll.saturating_add(delta as usize);
                            } else {
                                this.playlist_scroll =
                                    this.playlist_scroll.saturating_sub((-delta) as usize);
                            }
                        }
                        PlaylistPanelAction::OpenContextMenu { x, y, queue_index } => {
                            this.tracks_menu_open = false;
                            this.theme_selector_open = false;
                            this.volume_popover_open = false;
                            this.quality_menu_open = false;
                            this.context_submenu = None;
                            this.context_menu_pos = (x, y);
                            this.context_menu_playlist_target = queue_index;
                            this.context_menu_open = true;
                            this.wake_controls();
                        }
                        PlaylistPanelAction::DismissContextMenu => {
                            this.context_menu_open = false;
                            this.context_menu_playlist_target = None;
                            this.context_submenu = None;
                        }
                    }
                    cx.notify();
                },
            );
            root = root.child(panel);
        }

        if self.has_media && self.live_chat_open && can_show_chat {
            let chat_snapshot = self.live_chat.snapshot();
            let chat_panel = render_live_chat_panel(
                LiveChatPanelProps {
                    snapshot: &chat_snapshot,
                    input_text: &self.live_chat_input,
                    input_focused: self.live_chat_input_focused,
                    emote_size: self.live_chat_emote_size,
                    show_bar,
                    theme: &theme,
                },
                cx,
                |this, action, _win, cx| {
                    match action {
                        LiveChatPanelAction::Close => {
                            this.live_chat_open = false;
                            this.live_chat_input_focused = false;
                        }
                        LiveChatPanelAction::Reconnect => {
                            if let Some(ref url) = this.current_media_path {
                                this.live_chat.start_or_keep(url);
                            }
                        }
                        LiveChatPanelAction::FocusInput => {
                            this.live_chat_input_focused = true;
                        }
                        LiveChatPanelAction::SendMessage => {
                            let text = this.live_chat_input.trim().to_string();
                            if !text.is_empty() && this.live_chat.send_message(&text) {
                                this.live_chat_input.clear();
                            }
                        }
                        LiveChatPanelAction::SetEmoteSize(size) => {
                            this.live_chat_emote_size = size;
                        }
                    }
                    cx.notify();
                },
            );
            root = root.child(chat_panel);
        }

        if self.has_media && show_bar {
            let quality_label = self.stream_quality.button_label();
            let temp_status = self
                .current_media_path
                .as_deref()
                .map(|u| self.temp_cache.status_for(u))
                .unwrap_or(TempDownloadStatus::Idle);
            let controls_ui = render_controls_bar(
                ControlsBarProps {
                    time_pos: self.playback.time_pos,
                    duration: eff_duration,
                    paused: self.playback.paused,
                    muted: self.playback.muted,
                    volume: self.playback.volume,
                    is_fullscreen: window.is_fullscreen(),
                    has_prev: self.playlist.prev_index().is_some(),
                    has_next: self.playlist.next_index(false).is_some(),
                    is_seeking: self.is_seeking,
                    is_dragging_volume: self.is_dragging_volume,
                    volume_popover_open: self.volume_popover_open,
                    playlist_panel_open: self.playlist_panel_open,
                    theme_selector_open: self.theme_selector_open,
                    tracks_menu_open: self.tracks_menu_open,
                    quality_menu_open: self.quality_menu_open,
                    quality_label: &quality_label,
                    temp_download_status: temp_status,
                    can_show_live_chat: can_show_chat,
                    live_chat_open: self.live_chat_open,
                    stream_info,
                    theme: &theme,
                },
                cx,
                |this, action, win, cx| {
                    this.handle_controls_bar_action(action, win, cx);
                    cx.notify();
                },
            );
            root = root.child(controls_ui);
        }

        if let Some((ref msg, _until)) = self.top_alert {
            root = root.child(render_top_alert_banner(msg, &theme));
        }

        if !self.live_notify_banners.is_empty() {
            let mut stack = div()
                .id("live-notify-stack")
                .absolute()
                .top_4()
                .left_4()
                .flex()
                .flex_col()
                .gap_2();

            for (idx, notif) in self.live_notify_banners.iter().enumerate() {
                let notif_target = notif.target.clone();
                let dismiss_target = notif.target.clone();
                let header_line = format!(
                    "{} · EN VIVO ({})",
                    notif.channel_name, notif.platform_label
                );
                let has_sub = !notif.title.trim().is_empty()
                    && !notif.title.trim().eq_ignore_ascii_case(&notif.channel_name);
                let title_line = notif.title.clone();

                stack = stack.child(
                    div()
                        .id(("live-notify-banner", idx))
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()),
                        )
                        .w(px(440.0))
                        .px_3p5()
                        .py_2()
                        .bg(rgb(theme.bg_panel))
                        .border_1()
                        .border_color(rgb(0x22c55e))
                        .rounded_md()
                        .shadow_lg()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2p5()
                        .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(rgb(0x22c55e)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(theme.text))
                                        .truncate()
                                        .child(header_line),
                                )
                                .when(has_sub, |d| {
                                    d.child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(theme.text_secondary))
                                            .truncate()
                                            .child(title_line),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .id(("btn-live-notify-open", idx))
                                .px_2p5()
                                .py_1()
                                .rounded_sm()
                                .cursor_pointer()
                                .bg(rgb(theme.bg_play))
                                .hover(|s| s.bg(rgb(theme.bg_play_hover)))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme.text))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        this.live_notify_banners
                                            .retain(|n| n.target != notif_target);
                                        this.begin_stream_connect(notif_target.clone(), None, win);
                                        cx.notify();
                                    }),
                                )
                                .child("Ver directo"),
                        )
                        .child(
                            div()
                                .id(("btn-live-notify-dismiss", idx))
                                .w(px(22.0))
                                .h(px(22.0))
                                .rounded_sm()
                                .cursor_pointer()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(rgb(theme.text_secondary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.live_notify_banners
                                            .retain(|n| n.target != dismiss_target);
                                        cx.notify();
                                    }),
                                )
                                .child("✕"),
                        ),
                );
            }
            root = root.child(stack);
        }

        if let Some((ref msg, _until)) = self.error_notice {
            root = root.child(
                div()
                    .absolute()
                    .top_4()
                    .px_4()
                    .py_2()
                    .bg(rgb(theme.bg_panel))
                    .border_1()
                    .border_color(rgb(ERROR))
                    .rounded_md()
                    .text_xs()
                    .text_color(rgb(theme.text))
                    .child(msg.clone()),
            );
        }

        if let Some((ref msg, _until)) = self.temp_toast {
            root = root.child(
                div()
                    .absolute()
                    .top_4()
                    .left_4()
                    .px_3p5()
                    .py_2()
                    .bg(rgb(theme.bg_panel))
                    .border_1()
                    .border_color(rgb(theme.accent))
                    .rounded_md()
                    .text_xs()
                    .text_color(rgb(theme.text))
                    .child(msg.clone()),
            );
        }

        if let Some((ref msg, _until)) = self.resume_toast {
            root = root.child(
                div()
                    .id("resume-toast")
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_this, _ev, _win, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .absolute()
                    .top_4()
                    .right_4()
                    .px_3()
                    .py_2()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .bg(rgb(theme.bg_panel))
                    .border_1()
                    .border_color(rgb(theme.line_menu))
                    .rounded_md()
                    .text_xs()
                    .text_color(rgb(theme.text))
                    .child(msg.clone())
                    .child(
                        div()
                            .id("btn-resume-restart")
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(rgb(theme.bg_button))
                            .hover(|s| s.bg(rgb(theme.bg_hover)))
                            .cursor_pointer()
                            .text_color(rgb(theme.accent))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    if let Some(p) = this.engine.clone() {
                                        p.command_str("seek 0 absolute+exact");
                                    }
                                    if let Some(ref path) = this.current_media_path {
                                        this.playback_store
                                            .reset_progress(path, this.playback.duration);
                                        this.playback_store.save();
                                    }
                                    this.playback.time_pos = 0.0;
                                    this.resume_toast = None;
                                    this.lock_worker_sync();
                                    cx.notify();
                                }),
                            )
                            .child("Empezar de nuevo"),
                    ),
            );
        }

        if self.has_media
            && !playing_ready_temp
            && stream_info.is_streaming
            && self.quality_menu_open
        {
            let q_menu = render_quality_menu(
                QualityMenuProps {
                    state: &self.stream_quality,
                    theme: &theme,
                },
                cx,
                |this, action, _win, cx| {
                    match action {
                        QualityMenuAction::Close => {
                            this.quality_menu_open = false;
                        }
                        QualityMenuAction::Select(q) => {
                            this.stream_quality.set_mode(q);
                            let tier = this.stream_quality.effective_tier();
                            this.apply_quality_change(
                                tier,
                                q == stream_quality::StreamQuality::Auto,
                            );
                            this.quality_menu_open = false;
                        }
                    }
                    cx.notify();
                },
            );
            root = root.child(q_menu);
        }

        if self.has_media && self.tracks_menu_open {
            let popup_menu = render_tracks_menu(
                TracksMenuProps {
                    active_tab: self.tracks_menu_tab,
                    tracks: &self.tracks,
                    sub_delay: self.sub_delay,
                    audio_delay: self.audio_delay,
                    sub_style: &self.config.sub_style,
                    sub_color_hex: &self.sub_color_hex,
                    font_installing: font_state.installing,
                    current_installing_font: font_state.current_font.as_deref(),
                    theme: &theme,
                },
                cx,
                |this, action, _win, cx| {
                    this.handle_tracks_menu_action(action, cx);
                    cx.notify();
                },
            );
            root = root.child(popup_menu);
        }

        if self.theme_selector_open {
            let selector = render_theme_selector(
                &self.themes,
                &self.config.theme_id,
                self.theme_focus_idx,
                self.theme_error.as_deref(),
                &self.startup_theme_warnings,
                &theme,
                cx,
            );
            root = root.child(selector);
        }

        if self.theme_editor.open {
            let editor = render_theme_editor(
                &self.theme_editor,
                self.has_media && show_bar,
                &theme,
                cx,
                |this, action, _win, cx| {
                    match action {
                        ThemeEditorAction::Close => {
                            this.theme_editor.close();
                        }
                        ThemeEditorAction::NewTheme => {
                            this.theme_editor.start_new_theme();
                        }
                        ThemeEditorAction::SelectRole(role) => {
                            this.theme_editor.selected_role = role;
                            this.theme_editor.name_focused = false;
                            this.theme_editor.status_msg = None;
                        }
                        ThemeEditorAction::FocusName => {
                            this.theme_editor.name_focused = true;
                            this.theme_editor.status_msg = None;
                        }
                        ThemeEditorAction::SetPickerMode(mode) => {
                            this.theme_editor.picker_mode = mode;
                            this.theme_editor.name_focused = false;
                        }
                        ThemeEditorAction::SetHarmony(harmony) => {
                            this.theme_editor.harmony = harmony;
                        }
                        ThemeEditorAction::Randomize => {
                            this.theme_editor.randomize_palette();
                        }
                        ThemeEditorAction::LoadCustom(id) => {
                            this.edit_custom_theme(&id);
                        }
                        ThemeEditorAction::DeleteCustom(id) => {
                            this.delete_custom_theme_and_reload(&id);
                        }
                        ThemeEditorAction::SetChannel { channel, value } => {
                            let cur = this
                                .theme_editor
                                .selected_role
                                .get(&this.theme_editor.draft);
                            let mut r = ((cur >> 16) & 0xFF) as u8;
                            let mut g = ((cur >> 8) & 0xFF) as u8;
                            let mut b = (cur & 0xFF) as u8;
                            match channel {
                                0 => r = value,
                                1 => g = value,
                                _ => b = value,
                            }
                            let next = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
                            this.theme_editor
                                .selected_role
                                .set(&mut this.theme_editor.draft, next);
                            this.theme_editor.status_msg = None;
                        }
                        ThemeEditorAction::AdjustChannel { channel, delta } => {
                            let cur = this
                                .theme_editor
                                .selected_role
                                .get(&this.theme_editor.draft);
                            let mut r = ((cur >> 16) & 0xFF) as i16;
                            let mut g = ((cur >> 8) & 0xFF) as i16;
                            let mut b = (cur & 0xFF) as i16;
                            match channel {
                                0 => r = (r + delta).clamp(0, 255),
                                1 => g = (g + delta).clamp(0, 255),
                                _ => b = (b + delta).clamp(0, 255),
                            }
                            let next = (((r as u8) as u32) << 16)
                                | (((g as u8) as u32) << 8)
                                | ((b as u8) as u32);
                            this.theme_editor
                                .selected_role
                                .set(&mut this.theme_editor.draft, next);
                            this.theme_editor.status_msg = None;
                        }
                        ThemeEditorAction::ApplyColor(color) => {
                            this.theme_editor
                                .selected_role
                                .set(&mut this.theme_editor.draft, color);
                            this.theme_editor.status_msg = None;
                        }
                        ThemeEditorAction::PasteHex => {
                            if let Some(c) = read_clipboard_hex(cx) {
                                this.theme_editor
                                    .selected_role
                                    .set(&mut this.theme_editor.draft, c);
                                this.theme_editor.status_msg = Some(format!(
                                    "Color pegado: {}",
                                    crate::palette::format_hex(c)
                                ));
                            } else {
                                this.theme_editor.status_msg =
                                    Some("Portapapeles sin HEX válido (#RRGGBB)".to_string());
                            }
                        }
                        ThemeEditorAction::CopyHex => {
                            let c = this
                                .theme_editor
                                .selected_role
                                .get(&this.theme_editor.draft);
                            write_clipboard_hex(c, cx);
                            this.theme_editor.status_msg =
                                Some(format!("Copiado {}", crate::palette::format_hex(c)));
                        }
                        ThemeEditorAction::Reset => {
                            this.theme_editor.reset_draft();
                        }
                        ThemeEditorAction::SaveAndApply => {
                            let saved_theme = this.theme_editor.build_save_theme(&this.themes);
                            match save_custom_theme(&saved_theme) {
                                Ok(()) => {
                                    let (themes, warnings) = load_all_themes_with_warnings();
                                    this.themes = themes;
                                    this.startup_theme_warnings = warnings;
                                    this.apply_theme(&saved_theme.id);
                                    this.theme_editor.close();
                                    this.top_alert = Some((
                                        format!("Tema «{}» guardado y aplicado.", saved_theme.name),
                                        Instant::now() + Duration::from_secs(4),
                                    ));
                                }
                                Err(err) => {
                                    this.theme_editor.status_msg = Some(err);
                                }
                            }
                        }
                    }
                    cx.notify();
                },
            );
            root = root.child(editor);
        }

        if self.context_menu_open {
            let playlist_target = self.context_menu_playlist_target.and_then(|idx| {
                self.playlist
                    .items
                    .get(idx)
                    .map(|it| PlaylistContextTarget {
                        index: idx,
                        title: it.title.clone(),
                        in_library: self
                            .history_store
                            .library
                            .iter()
                            .any(|e| e.target == it.path),
                    })
            });
            let ctx_menu = render_context_menu(
                ContextMenuProps {
                    x: self.context_menu_pos.0,
                    y: self.context_menu_pos.1,
                    win_width: win_w,
                    win_height: win_h,
                    has_media: self.has_media,
                    is_fullscreen: window.is_fullscreen(),
                    can_show_live_chat: can_show_chat,
                    live_chat_open: self.live_chat_open,
                    playlist_target,
                    active_submenu: self.context_submenu,
                    tracks: &self.tracks,
                    themes: &self.themes,
                    active_theme_id: &self.config.theme_id,
                    active_decode_mode: self.config.decode_mode,
                    active_cookie_browser: self.config.cookie_browser,
                    theme: &theme,
                },
                cx,
                |this, action, win, cx| {
                    match action {
                        ContextMenuAction::OpenFile => {
                            this.close_all_menus();
                            this.pick_media_dialog(win, cx);
                        }
                        ContextMenuAction::OpenUrl => {
                            this.open_url_dialog();
                        }
                        ContextMenuAction::TogglePlaylist => {
                            let was_open = this.playlist_panel_open;
                            this.close_all_menus();
                            this.playlist_panel_open = !was_open;
                            if this.playlist_panel_open
                                && this.playlist_tab == PlaylistPanelTab::Library
                            {
                                this.live_monitor
                                    .request_refresh(&this.history_store.library);
                            }
                            this.wake_controls();
                        }
                        ContextMenuAction::ToggleLiveChat => {
                            this.close_all_menus();
                            this.toggle_live_chat();
                        }
                        ContextMenuAction::OpenHistoryLibrary => {
                            this.close_all_menus();
                            this.history_modal.open();
                            this.live_monitor
                                .request_refresh(&this.history_store.library);
                        }
                        ContextMenuAction::OpenShortcuts => {
                            this.close_all_menus();
                            this.shortcuts_modal.open();
                        }
                        ContextMenuAction::ToggleFullscreen => {
                            this.close_all_menus();
                            win.toggle_fullscreen();
                        }
                        ContextMenuAction::SelectAudioTrack(id, label) => {
                            if let Some(p) = this.engine.clone() {
                                p.set_audio_track(id);
                                p.show_osd_text(&format!("Audio: {label}"));
                            }
                            this.close_all_menus();
                        }
                        ContextMenuAction::AddSubtitleFile => {
                            this.close_all_menus();
                            this.pick_subtitle_dialog(cx);
                        }
                        ContextMenuAction::SelectSubtitleTrack(id, label) => {
                            this.select_subtitle_and_remember(id, &label);
                            this.close_all_menus();
                        }
                        ContextMenuAction::SelectDecodeMode(mode) => {
                            this.config.decode_mode = mode;
                            this.config.save();
                            if let Some(ref p) = this.engine {
                                p.apply_decode_mode(mode);
                                p.show_osd_text(&format!("Decodificación: {}", mode.label()));
                            }
                            if let Some(url) = this
                                .current_media_path
                                .as_deref()
                                .filter(|u| streaming::is_stream_url(u))
                                .map(str::to_string)
                            {
                                this.stream_cache.invalidate(&url);
                                this.apply_stream_ytdl_options(&url, None);
                            }
                            this.resume_toast = Some((
                                format!("Modo cambiado: {}", mode.label()),
                                Instant::now() + Duration::from_secs(4),
                            ));
                            this.close_all_menus();
                        }
                        ContextMenuAction::SelectCookieBrowser(browser) => {
                            browser_cookies::cleanup_temp_cookies();
                            browser_cookies::prewarm_in_background(browser);
                            this.config.cookie_browser = browser;
                            this.config.save();
                            this.stream_cache.set_cookie_browser(browser);
                            if let Some(url) = this
                                .current_media_path
                                .as_deref()
                                .filter(|u| streaming::is_stream_url(u))
                                .map(str::to_string)
                            {
                                this.stream_cache.invalidate(&url);
                                let chosen = if !matches!(
                                    browser,
                                    config::CookieBrowser::None | config::CookieBrowser::Auto
                                ) {
                                    browser_cookies::get_cached_cookie_candidates(browser)
                                        .unwrap_or_default()
                                        .into_iter()
                                        .next()
                                } else {
                                    None
                                };
                                this.apply_stream_ytdl_options(&url, chosen.as_ref());
                            }
                            this.resume_toast = Some((
                                format!("Cookies de navegador: {}", browser.label()),
                                Instant::now() + Duration::from_secs(4),
                            ));
                            this.close_all_menus();
                        }
                        ContextMenuAction::UpdateYtDlp => {
                            this.close_all_menus();
                            match streaming::check_or_update_ytdlp() {
                                Ok(msg) => {
                                    this.top_alert =
                                        Some((msg, Instant::now() + Duration::from_secs(5)));
                                }
                                Err(err) => {
                                    this.show_error_notice(err);
                                }
                            }
                        }
                        ContextMenuAction::SelectTheme(id) => {
                            this.apply_theme(&id);
                            this.close_all_menus();
                        }
                        ContextMenuAction::OpenThemeEditor => {
                            this.open_theme_editor();
                        }
                        ContextMenuAction::PlaylistPlayIndex(idx) => {
                            this.context_menu_open = false;
                            this.context_menu_playlist_target = None;
                            this.play_playlist_index(idx, win);
                        }
                        ContextMenuAction::PlaylistToggleLibrary(idx) => {
                            if let Some(item) = this.playlist.items.get(idx).cloned() {
                                let added =
                                    this.history_store.toggle_library(&item.path, &item.title);
                                if added {
                                    this.live_monitor
                                        .request_refresh(&this.history_store.library);
                                }
                                this.top_alert = Some((
                                    if added {
                                        format!("Guardado en Biblioteca: {}", item.title)
                                    } else {
                                        format!("Quitado de Biblioteca: {}", item.title)
                                    },
                                    Instant::now() + Duration::from_secs(3),
                                ));
                            }
                            this.context_menu_open = false;
                            this.context_menu_playlist_target = None;
                        }
                        ContextMenuAction::PlaylistRemoveIndex(idx) => {
                            let was_current = this.playlist.current_index == Some(idx);
                            this.playlist.remove_at(idx);
                            if was_current {
                                if let Some(cur) = this.playlist.current_index {
                                    this.play_playlist_index(cur, win);
                                }
                            }
                            this.save_last_session_snapshot();
                            this.playback_store.save();
                            this.context_menu_open = false;
                            this.context_menu_playlist_target = None;
                        }
                        ContextMenuAction::PlaylistClearAll => {
                            this.playlist.clear();
                            this.playlist_switch_prompt = false;
                            this.save_last_session_snapshot();
                            this.playback_store.save();
                            this.context_menu_open = false;
                            this.context_menu_playlist_target = None;
                        }
                    }
                    cx.notify();
                },
                |this, sub, cx| {
                    if this.context_submenu != sub {
                        this.context_submenu = sub;
                        if sub != Some(ContextSubmenu::Theme) {
                            this.preview_theme_id = None;
                        }
                        cx.notify();
                    }
                },
                |this, preview_id, cx| {
                    if this.preview_theme_id != preview_id {
                        this.preview_theme_id = preview_id;
                        cx.notify();
                    }
                },
            );
            root = root.child(ctx_menu);
        }

        if let Some(ref prompt) = self.pending_folder_progress {
            let modal =
                render_folder_progress_modal(prompt, &theme, cx, |this, action, win, cx| {
                    match action {
                        FolderProgressAction::Cancel => {
                            this.pending_folder_progress = None;
                        }
                        FolderProgressAction::RestartAll => {
                            if let Some(p) = this.pending_folder_progress.take() {
                                this.playback_store.reset_paths_progress(&p.collected_paths);
                                this.playback_store.save();
                                this.finalize_added_playlist_paths(&p.raw_paths, false, win);
                            }
                        }
                        FolderProgressAction::ContinueProgress => {
                            if let Some(p) = this.pending_folder_progress.take() {
                                this.finalize_added_playlist_paths(&p.raw_paths, true, win);
                            }
                        }
                    }
                    cx.notify();
                });
            root = root.child(modal);
        }

        if let Some((ref cancel_url, ref cancel_title)) = self.pending_temp_cancel {
            let modal = render_temp_cancel_confirm_modal(
                cancel_url,
                cancel_title,
                &theme,
                cx,
                |this, action, _win, cx| {
                    match action {
                        TempCancelAction::KeepDownloading => {
                            this.pending_temp_cancel = None;
                        }
                        TempCancelAction::ConfirmCancel(url_to_cancel) => {
                            this.temp_cache.cancel_url(&url_to_cancel);
                            this.pending_temp_cancel = None;
                            this.top_alert = Some((
                                "Descarga temporal cancelada y archivos eliminados.".to_string(),
                                Instant::now() + Duration::from_secs(4),
                            ));
                        }
                    }
                    cx.notify();
                },
            );
            root = root.child(modal);
        }

        if self.temp_download_dialog.open {
            let dl_dialog = render_temp_download_dialog(
                &self.temp_download_dialog,
                self.config.temp_download_limit_mbps,
                self.config.temp_download_use_half,
                self.temp_cache.active_count(),
                &theme,
                cx,
                |this, action, _win, cx| {
                    this.handle_temp_download_dialog_action(action);
                    cx.notify();
                },
            );
            root = root.child(dl_dialog);
        }

        if self.url_dialog.open {
            let temp_ready = self.temp_cache.list_ready();
            let dialog = url_dialog::render_url_dialog(
                &self.url_dialog,
                &self.yt_search,
                &temp_ready,
                &theme,
                cx,
                |this, action, win, cx| {
                    this.handle_url_dialog_action(action, win, cx);
                    cx.notify();
                },
            );
            root = root.child(dialog);
        }

        if self.shortcuts_modal.open {
            let modal = render_shortcuts_modal(
                &self.shortcuts_modal,
                &self.shortcuts_config,
                &theme,
                cx,
                |this, action, _win, cx| {
                    match action {
                        ShortcutsModalAction::Close => this.shortcuts_modal.close(),
                        ShortcutsModalAction::StartCapture(id) => {
                            this.shortcuts_modal.capturing = Some(id);
                            this.shortcuts_modal.feedback = Some(format!(
                                "Presioná la nueva tecla para «{}» (Esc cancela).",
                                id.label()
                            ));
                        }
                        ShortcutsModalAction::ResetDefaults => {
                            this.shortcuts_config.reset_defaults();
                            this.shortcuts_modal.capturing = None;
                            this.shortcuts_modal.feedback =
                                Some("Atajos restaurados a los valores por defecto.".to_string());
                        }
                    }
                    cx.notify();
                },
            );
            root = root.child(modal);
        }

        if self.history_modal.open {
            let cur_target = self.current_media_path.as_deref();
            let cur_title_owned = self
                .current_stream_title
                .clone()
                .or_else(|| cur_target.map(extract_clean_title));
            let modal = render_history_library_modal(
                &self.history_modal,
                &self.history_store,
                &self.live_monitor.statuses,
                self.live_monitor.checking,
                cur_target,
                cur_title_owned.as_deref(),
                &theme,
                cx,
                |this, action, win, cx| {
                    match action {
                        HistoryLibraryAction::Close => this.history_modal.close(),
                        HistoryLibraryAction::SwitchTab(tab) => {
                            this.history_modal.tab = tab;
                            this.history_modal.feedback = None;
                            if tab == HistoryLibraryTab::Library {
                                this.live_monitor
                                    .request_refresh(&this.history_store.library);
                            }
                        }
                        HistoryLibraryAction::OpenItem { target, is_stream } => {
                            this.history_modal.close();
                            if is_stream {
                                this.begin_stream_connect(target, None, win);
                            } else if Path::new(&target).exists() {
                                this.open_media(&target, win);
                            } else {
                                this.show_error_notice(
                                    "El archivo local ya no existe en esa ruta.".to_string(),
                                );
                            }
                        }
                        HistoryLibraryAction::ToggleLibrary { target, title } => {
                            let added = this.history_store.toggle_library(&target, &title);
                            this.history_modal.feedback = Some(if added {
                                "Agregado a Biblioteca.".to_string()
                            } else {
                                "Quitado de Biblioteca.".to_string()
                            });
                            if added {
                                this.live_monitor
                                    .request_refresh(&this.history_store.library);
                            }
                        }
                        HistoryLibraryAction::ToggleNotifyLive(target) => {
                            if let Some(enabled) = this.history_store.toggle_notify_live(&target) {
                                this.history_modal.feedback = Some(if enabled {
                                    "Aviso en vivo activado para este canal.".to_string()
                                } else {
                                    "Aviso en vivo desactivado.".to_string()
                                });
                                if enabled {
                                    this.live_monitor
                                        .request_refresh(&this.history_store.library);
                                }
                            }
                        }
                        HistoryLibraryAction::RefreshLiveStatus => {
                            this.live_monitor
                                .request_refresh(&this.history_store.library);
                        }
                        HistoryLibraryAction::RemoveHistory(target) => {
                            this.history_store.remove_history(&target);
                        }
                        HistoryLibraryAction::ClearHistory => {
                            this.history_store.clear_history();
                            this.history_modal.feedback = Some("Historial limpiado.".to_string());
                        }
                    }
                    cx.notify();
                },
            );
            root = root.child(modal);
        }

        root
    }
}

fn main() {
    let font_status = font_manager::prepare_and_register_fonts();
    let initial_file = std::env::args().nth(1);

    Application::new().run(move |cx: &mut App| {
        let cfg = AppConfig::load();
        let playback_store = PlaybackStore::load();
        let (themes, startup_theme_warnings) = load_all_themes_with_warnings();
        let initial_focus_idx = themes
            .iter()
            .position(|t| t.id == cfg.theme_id)
            .unwrap_or(0);
        let initial_theme = themes
            .get(initial_focus_idx)
            .cloned()
            .expect("Debe existir al menos un tema");

        let bounds = Bounds::centered(None, size(px(1280.0), px(720.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_background: WindowBackgroundAppearance::Transparent,
                ..Default::default()
            },
            |window, cx| {
                let focus_handle = cx.focus_handle();
                focus_handle.focus(window);

                let scale = window.scale_factor();
                let init_w = (1280.0 * scale) as i32;
                let init_h = (720.0 * scale) as i32;

                let surface = WinSurface::new(window, init_w, init_h).ok().map(Arc::new);
                let shared = Arc::new(Mutex::new(SharedState::default()));
                let mut init_playlist = PlaylistState::default();
                let mut init_media_path: Option<String> = None;
                let mut pending_session_prompt: Option<LastSession> = None;

                let (engine, pending_load, status, title, initial_error) = match surface
                    .as_ref()
                    .ok_or_else(|| "Error iniciando superficie".to_string())
                    .and_then(|s| MpvEngine::new(s.hwnd).map(Arc::new))
                {
                    Ok(eng) => {
                        eng.command_str(&format!("set volume {:.0}", cfg.volume.clamp(0.0, 200.0)));
                        eng.apply_subtitle_style(&cfg.sub_style);
                        eng.apply_decode_mode(cfg.decode_mode);

                        let worker_eng = Arc::clone(&eng);
                        let worker_shared = Arc::clone(&shared);
                        std::thread::spawn(move || {
                            let mut tick_count: u8 = 0;
                            loop {
                                std::thread::sleep(Duration::from_millis(150));
                                let state = worker_eng.get_state();
                                let stream_metrics = worker_eng.get_stream_metrics();
                                let mpv_path = worker_eng.get_path();
                                tick_count = tick_count.wrapping_add(1);
                                let (tracks, media_title) = if tick_count % 7 == 0 {
                                    (Some(worker_eng.get_tracks()), worker_eng.get_media_title())
                                } else {
                                    (None, worker_eng.get_media_title())
                                };
                                if let Ok(mut guard) = worker_shared.lock() {
                                    guard.playback = state;
                                    guard.stream_metrics = stream_metrics;
                                    guard.media_title = media_title;
                                    guard.mpv_path = mpv_path;
                                    if let Some(t) = tracks {
                                        guard.tracks = t;
                                    }
                                }
                            }
                        });

                        if let Some(ref path) = initial_file {
                            let name = extract_file_name(path);
                            let p_ref = Path::new(path);
                            if p_ref.is_dir() {
                                init_playlist.load_folder_recursive(p_ref);
                                let paths: Vec<String> =
                                    init_playlist.items.iter().map(|i| i.path.clone()).collect();
                                let resume_idx =
                                    playback_store.latest_index_for_paths(&paths).unwrap_or(0);
                                if let Some(target) = init_playlist.items.get(resume_idx).cloned() {
                                    init_playlist.current_index = Some(resume_idx);
                                    init_media_path = Some(target.path.clone());
                                    eng.load_file(&target.path);
                                    (
                                        Some(eng),
                                        Some(PendingLoad {
                                            file_name: target.title.clone(),
                                            started_at: Instant::now(),
                                            fast_cached: false,
                                            saw_active_load: false,
                                        }),
                                        format!("Abriendo: {}", target.title),
                                        target.title,
                                        None,
                                    )
                                } else {
                                    (
                                        Some(eng),
                                        None,
                                        "Arrastra un video (.mkv, .mp4) aqui".into(),
                                        "Kynex".to_string(),
                                        Some((
                                            "La carpeta no contiene videos compatibles".into(),
                                            Instant::now() + Duration::from_secs(4),
                                        )),
                                    )
                                }
                            } else if is_video_extension(p_ref) && p_ref.exists() {
                                init_playlist.load_folder_for_file(path);
                                init_media_path = Some(path.clone());
                                eng.load_file(path);
                                (
                                    Some(eng),
                                    Some(PendingLoad {
                                        file_name: name.clone(),
                                        started_at: Instant::now(),
                                        fast_cached: false,
                                        saw_active_load: false,
                                    }),
                                    format!("Abriendo: {name}"),
                                    name,
                                    None,
                                )
                            } else {
                                (
                                    Some(eng),
                                    None,
                                    "Arrastra un video (.mkv, .mp4) aqui".into(),
                                    "Kynex".to_string(),
                                    Some((
                                        format!("No se pudo reproducir «{name}»"),
                                        Instant::now() + Duration::from_secs(4),
                                    )),
                                )
                            }
                        } else {
                            if let Some(session) = playback_store.last_session().cloned() {
                                let s_ref = Path::new(&session.media_path);
                                if s_ref.is_file() && is_video_extension(s_ref) {
                                    pending_session_prompt = Some(session);
                                }
                            }
                            (
                                Some(eng),
                                None,
                                "Arrastra un video (.mkv, .mp4) aqui".into(),
                                "Kynex".to_string(),
                                None,
                            )
                        }
                    }
                    Err(e) => (
                        None,
                        None,
                        format!("Error iniciando motor: {e}"),
                        "Kynex".to_string(),
                        None,
                    ),
                };

                window.set_window_title(&title);

                let mut init_playback = PlaybackState::default();
                init_playback.volume = cfg.volume.clamp(0.0, 200.0);

                let history_store = HistoryLibraryStore::load();
                let mut live_monitor = LiveMonitor::default();
                live_monitor.request_refresh(&history_store.library);

                let view = cx.new(|_| KynexApp {
                    surface,
                    engine,
                    shared,
                    has_media: false,
                    current_media_path: init_media_path,
                    expected_mpv_path: None,
                    current_stream_title: None,
                    known_stream_duration: 0.0,
                    pending_load,
                    pending_stream: None,
                    pending_quality_seek: None,
                    stream_metrics: streaming::StreamMetrics::default(),
                    stream_quality: stream_quality::StreamQualityState::default(),
                    stream_cache: {
                        let sc = stream_cache::StreamCache::new();
                        sc.set_cookie_browser(cfg.cookie_browser);
                        browser_cookies::prewarm_in_background(cfg.cookie_browser);
                        std::thread::spawn(|| {
                            if let Some(ver) = streaming::ytdlp_version() {
                                eprintln!("[KYNEX] yt-dlp detectado: {ver}");
                            } else {
                                eprintln!("[KYNEX] AVISO: yt-dlp no encontrado junto a Kynex.exe ni en PATH");
                            }
                        });
                        sc
                    },
                    temp_cache: temp_video_cache::TempVideoCache::new(),
                    temp_download_dialog: TempDownloadDialogState::default(),
                    pending_temp_cancel: None,
                    pending_folder_progress: None,
                    top_alert: None,
                    temp_toast: None,
                    twitch_proxy: None,
                    quality_menu_open: false,
                    ad_mitigation: ad_mitigation::AdMitigationState::default(),
                    live_chat: live_chat::LiveChatManager::default(),
                    live_chat_open: false,
                    live_chat_input: String::new(),
                    live_chat_input_focused: false,
                    live_chat_emote_size: 32,
                    live_monitor,
                    live_notify_banners: Vec::new(),
                    url_dialog: url_dialog::UrlDialogState::default(),
                    yt_search: yt_search::YtSearchManager::default(),
                    shortcuts_modal: ShortcutsModalState::default(),
                    shortcuts_config: ShortcutsConfig::load(),
                    history_modal: HistoryLibraryModalState::default(),
                    history_store,
                    pending_session_prompt,
                    status,
                    focus_handle,
                    playback: init_playback,
                    tracks: Vec::new(),
                    tracks_menu_open: false,
                    tracks_menu_tab: TracksMenuTab::Tracks,
                    theme_selector_open: false,
                    theme_editor: ThemeEditorState::new(&initial_theme),
                    playlist_panel_open: false,
                    playlist_tab: PlaylistPanelTab::Queue,
                    playlist_scroll: 0,
                    playlist_switch_prompt: false,
                    playlist: init_playlist,
                    playback_store,
                    resume_toast: None,
                    eof_handled: false,
                    context_menu_open: false,
                    context_menu_pos: (0.0, 0.0),
                    context_submenu: None,
                    context_menu_playlist_target: None,
                    controls_visible: true,
                    last_mouse_move: Instant::now(),
                    last_sub_margin: 28,
                    is_seeking: false,
                    last_seek_cmd: Instant::now(),
                    last_seek_at: Instant::now(),
                    volume_popover_open: false,
                    is_dragging_volume: false,
                    sub_delay: 0.0,
                    audio_delay: 0.0,
                    sub_color_hex: "#FFFFFF".to_string(),
                    font_status: Arc::clone(&font_status),
                    preferred_sub_applied: false,
                    sub_check_deadline: None,
                    ignore_worker_until: Instant::now(),
                    last_progress_save: Instant::now(),
                    last_size: (init_w, init_h),
                    config: cfg,
                    themes,
                    preview_theme_id: None,
                    theme_focus_idx: initial_focus_idx,
                    theme_error: None,
                    startup_theme_warnings,
                    error_notice: initial_error,
                    suppress_outside_close: false,
                });

                let weak_view = view.downgrade();
                let win_handle = window.window_handle();
                cx.spawn(async move |cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(32))
                            .await;
                        let alive = win_handle
                            .update(cx, |_, window, cx| {
                                let _ = weak_view.update(cx, |this, cx| {
                                    if this.sync_from_worker(window) {
                                        cx.notify();
                                    }
                                });
                            })
                            .is_ok();
                        if !alive {
                            break;
                        }
                    }
                })
                .detach();
                view
            },
        )
        .unwrap();
    });
}
