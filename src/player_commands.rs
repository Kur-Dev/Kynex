use crate::config::SubtitleStyleConfig;
use crate::mpv_engine::TrackInfo;
use crate::palette::{delete_custom_theme, import_theme_file, load_all_themes_with_warnings};
use crate::playlist::{PlaylistItem, collect_paths_from_inputs, is_video_extension};
use crate::streaming;
use crate::subtitle_presets;
use crate::temp_video_cache::TempDownloadStatus;
use crate::ui::controls_bar::ControlsBarAction;
use crate::ui::folder_progress_modal::FolderProgressPrompt;
use crate::ui::tracks_menu::TracksMenuAction;
use crate::{KynexApp, PendingLoad, SharedState, extract_file_name, format_time, normalize_lang};
use gpui::{Context, PathPromptOptions, Window};
use std::path::Path;
use std::time::{Duration, Instant};

impl KynexApp {
    pub(crate) fn edit_custom_theme(&mut self, theme_id: &str) {
        let Some(target) = self.themes.iter().find(|t| t.id == theme_id).cloned() else {
            return;
        };
        let custom_list: Vec<_> = self
            .themes
            .iter()
            .filter(|t| !crate::palette::is_builtin_theme_id(&t.id))
            .cloned()
            .collect();
        self.close_all_menus();
        self.theme_editor.open_with(&target, custom_list);
    }

    pub(crate) fn delete_custom_theme_and_reload(&mut self, theme_id: &str) {
        match delete_custom_theme(theme_id) {
            Ok(()) => {
                let (themes, warnings) = load_all_themes_with_warnings();
                self.themes = themes;
                self.startup_theme_warnings = warnings;
                self.theme_error = None;

                if self.config.theme_id == theme_id
                    || !self.themes.iter().any(|t| t.id == self.config.theme_id)
                {
                    let fallback = self
                        .themes
                        .first()
                        .map(|t| t.id.to_string())
                        .unwrap_or_else(|| "negro_violeta".to_string());
                    self.apply_theme(&fallback);
                } else {
                    self.theme_focus_idx = self
                        .themes
                        .iter()
                        .position(|t| t.id == self.config.theme_id)
                        .unwrap_or(0);
                }

                if self.preview_theme_id.as_deref() == Some(theme_id) {
                    self.preview_theme_id = None;
                }

                let custom_list: Vec<_> = self
                    .themes
                    .iter()
                    .filter(|t| !crate::palette::is_builtin_theme_id(&t.id))
                    .cloned()
                    .collect();
                if self.theme_editor.open && self.theme_editor.base_theme.id == theme_id {
                    let active = self
                        .themes
                        .iter()
                        .find(|t| t.id == self.config.theme_id)
                        .cloned()
                        .unwrap_or_else(|| self.themes[0].clone());
                    self.theme_editor.open_with(&active, custom_list);
                    self.theme_editor.status_msg =
                        Some("Tema eliminado; vuelto al tema activo.".to_string());
                } else {
                    self.theme_editor.custom_themes = custom_list;
                }

                self.top_alert = Some((
                    "Tema personalizado eliminado.".to_string(),
                    Instant::now() + Duration::from_secs(3),
                ));
            }
            Err(err) => {
                self.theme_error = Some(err.clone());
                if self.theme_editor.open {
                    self.theme_editor.status_msg = Some(err);
                }
            }
        }
    }

    pub(crate) fn apply_volume_from_x(&mut self, click_x: f32, win_width: f32) {
        let slider_left = win_width - 16.0 - 220.0 + 12.0;
        let slider_width = 196.0;
        let pct = ((click_x - slider_left) / slider_width * 200.0)
            .clamp(0.0, 200.0)
            .round() as f64;
        if let Some(p) = self.engine.clone() {
            self.playback.volume = pct;
            self.playback.muted = false;
            self.config.volume = pct;
            self.wake_controls();
            self.lock_worker_sync();
            p.command_str(&format!("set volume {:.0}", pct));
            p.set_property_str("mute", "no");
            p.show_osd_text(&format!("Volumen: {:.0}%", pct));
        }
    }

    pub(crate) fn adjust_volume(&mut self, delta: f64) {
        if !self.has_media {
            return;
        }
        if let Some(p) = self.engine.clone() {
            let new_vol = (self.playback.volume + delta).clamp(0.0, 200.0);
            self.playback.volume = new_vol;
            self.playback.muted = false;
            self.config.volume = new_vol;
            self.config.save();
            self.wake_controls();
            self.lock_worker_sync();
            p.command_str(&format!("set volume {:.0}", new_vol));
            p.set_property_str("mute", "no");
            p.show_osd_text(&format!("Volumen: {:.0}%", new_vol));
        }
    }

    pub(crate) fn apply_sub_style_to_engine(&mut self) {
        self.config.save();
        if let Some(p) = self.engine.clone() {
            p.apply_subtitle_style(&self.config.sub_style);
            subtitle_presets::apply_color_to_engine(
                &p,
                &self.sub_color_hex,
                self.config.sub_style.text_opacity,
            );
        }
    }

    pub(crate) fn adjust_sub_delay(&mut self, delta: f64) {
        self.sub_delay = ((self.sub_delay + delta) * 10.0).round() / 10.0;
        if let Some(p) = self.engine.clone() {
            p.set_property_str("sub-delay", &format!("{:.1}", self.sub_delay));
            p.show_osd_text(&format!("Retraso subtítulo: {:+.1}s", self.sub_delay));
        }
    }

    pub(crate) fn adjust_audio_delay(&mut self, delta: f64) {
        self.audio_delay = ((self.audio_delay + delta) * 10.0).round() / 10.0;
        if let Some(p) = self.engine.clone() {
            p.set_property_str("audio-delay", &format!("{:.1}", self.audio_delay));
            p.show_osd_text(&format!("Retraso audio: {:+.1}s", self.audio_delay));
        }
    }

    pub(crate) fn save_last_session_snapshot(&mut self) {
        if let Some(ref path) = self.current_media_path {
            let paths: Vec<String> = if streaming::is_stream_url(path) {
                Vec::new()
            } else {
                self.playlist
                    .items
                    .iter()
                    .filter(|it| !it.ephemeral && !streaming::is_stream_url(&it.path))
                    .map(|it| it.path.clone())
                    .collect()
            };
            self.playback_store
                .set_last_session(path, paths, self.playlist.current_index);
        }
    }

    pub(crate) fn save_current_playback_progress(&mut self, force_watched: bool) {
        self.save_last_session_snapshot();
        if let Some(ref path) = self.current_media_path {
            if !streaming::is_stream_url(path) && self.playback.duration > 5.0 {
                if force_watched {
                    self.playback_store
                        .mark_watched(path, self.playback.duration);
                } else {
                    self.playback_store.record_progress(
                        path,
                        self.playback.time_pos,
                        self.playback.duration,
                    );
                }
            }
        }
        self.playback_store.save();
    }

    pub(crate) fn resume_last_session(&mut self, window: &mut Window) {
        let Some(session) = self.pending_session_prompt.take() else {
            return;
        };

        if streaming::is_stream_url(&session.media_path) {
            self.begin_stream_connect(session.media_path, None, window);
            return;
        }

        let s_ref = Path::new(&session.media_path);
        if !s_ref.is_file() || !is_video_extension(s_ref) {
            self.show_error_notice("El archivo de la última sesión ya no existe".to_string());
            return;
        }

        let restored_items: Vec<PlaylistItem> = session
            .playlist_paths
            .iter()
            .filter(|p| {
                let pp = Path::new(p);
                pp.is_file() && is_video_extension(pp)
            })
            .map(|p| PlaylistItem {
                path: p.clone(),
                title: extract_file_name(p),
                ephemeral: false,
            })
            .collect();

        if !restored_items.is_empty() {
            self.playlist.items = restored_items;
            self.playlist.current_index = self
                .playlist
                .items
                .iter()
                .position(|it| it.path == session.media_path)
                .or(session.playlist_index)
                .filter(|&i| i < self.playlist.items.len());
        } else {
            self.playlist.load_folder_for_file(&session.media_path);
        }

        self.start_playback_path(&session.media_path, window);
    }

    pub(crate) fn select_subtitle_and_remember(&mut self, id: Option<i64>, label: &str) {
        if let Some(p) = self.engine.clone() {
            p.set_subtitle_track(id);
            p.show_osd_text(&format!("Subtítulo: {label}"));
        }
        if let Some(tid) = id {
            if let Some(track) = self
                .tracks
                .iter()
                .find(|t| t.id == tid && t.track_type == "sub")
            {
                if !track.lang.is_empty() {
                    self.config.preferred_sub_lang = Some(normalize_lang(&track.lang));
                    self.config.save();
                }
            }
            self.sub_check_deadline = Some(Instant::now() + Duration::from_secs(3));
        } else {
            self.config.preferred_sub_lang = None;
            self.config.save();
            self.sub_check_deadline = None;
        }
    }

    pub(crate) fn start_playback_path(&mut self, path: &str, window: &mut Window) {
        self.save_current_playback_progress(false);
        self.pending_session_prompt = None;
        self.pending_stream = None;
        self.pending_quality_seek = None;

        let same_channel = self
            .current_media_path
            .as_deref()
            .and_then(crate::live_chat::canonical_channel_key)
            .zip(crate::live_chat::canonical_channel_key(path))
            .is_some_and(|(a, b)| a == b);
        if !same_channel {
            self.live_chat_open = false;
            self.live_chat_input_focused = false;
            self.live_chat.stop();
        }
        self.ad_mitigation.reset();
        self.known_stream_duration = 0.0;

        let is_url = streaming::is_stream_url(path);
        let mut file_name = extract_file_name(path);
        if !is_url {
            let p_ref = Path::new(path);
            if !is_video_extension(p_ref) || !p_ref.exists() {
                self.show_error_notice(format!("No se pudo reproducir «{}»", file_name));
                return;
            }
        }

        let initial_resume_pos = if !is_url {
            self.playback_store
                .resume_position(path)
                .filter(|&pos| pos > 1.0)
        } else {
            None
        };

        if let Some(p) = self.engine.clone() {
            if let Ok(mut guard) = self.shared.lock() {
                *guard = SharedState::default();
            }

            if let Some(pos) = initial_resume_pos {
                p.set_property_str("start", &format!("+{pos:.3}"));
            } else {
                p.set_property_str("start", "none");
            }
            p.set_property_str("audio-files", "");

            let (load_target, cached_title, fast_cached) = if is_url {
                self.stream_quality.reset_for_new_stream();
                self.prepare_stream_target(path, None)
            } else {
                self.twitch_proxy = None;
                self.clear_stream_ytdl_options();
                (path.to_string(), None, false)
            };

            if !fast_cached {
                p.stop();
            }

            if let Some(ref ct) = cached_title {
                file_name = ct.clone();
            }

            let keep_playlist = self.playlist_panel_open;
            p.reset_subtitle_auto();
            p.apply_subtitle_style(&self.config.sub_style);
            subtitle_presets::apply_color_to_engine(
                &p,
                &self.sub_color_hex,
                self.config.sub_style.text_opacity,
            );
            self.expected_mpv_path = Some(load_target.clone());
            p.load_file(&load_target);
            p.set_property_str("pause", "no");

            window.set_window_title(&file_name);
            self.status = if is_url {
                format!("Cargando URL ({})…", file_name)
            } else {
                format!("Abriendo: {}", file_name)
            };
            self.has_media = fast_cached && self.has_media;
            self.current_media_path = Some(path.to_string());
            self.current_stream_title = cached_title;
            self.eof_handled = false;
            self.playlist_switch_prompt = false;
            self.preferred_sub_applied = false;
            self.sub_check_deadline = None;
            self.sub_delay = 0.0;
            self.audio_delay = 0.0;
            p.set_property_str("sub-delay", "0.0");
            p.set_property_str("audio-delay", "0.0");
            self.pending_load = Some(PendingLoad {
                file_name,
                started_at: Instant::now(),
                fast_cached,
                saw_active_load: false,
            });
            self.playback.paused = false;
            self.playback.time_pos = initial_resume_pos.unwrap_or(0.0);
            self.playback.duration = 0.0;
            self.tracks.clear();
            self.stream_metrics = streaming::StreamMetrics::default();
            self.close_all_menus();
            self.playlist_panel_open = keep_playlist;
            self.wake_controls();
            self.lock_worker_sync();
            self.save_last_session_snapshot();
            self.playback_store.save();

            if !fast_cached {
                if let Some(ref surface) = self.surface {
                    surface.set_visible(false);
                }
            }
        }
    }

    pub(crate) fn open_media(&mut self, path: &str, window: &mut Window) {
        let p_ref = Path::new(path);
        if is_video_extension(p_ref) && p_ref.exists() {
            self.playlist.load_folder_for_file(path);
            self.playlist_scroll = 0;
        }
        self.start_playback_path(path, window);
    }

    pub(crate) fn open_single_file_from_dialog(&mut self, path: &str, window: &mut Window) {
        let p_ref = Path::new(path);
        if !p_ref.exists() {
            self.show_error_notice("El archivo seleccionado no existe".into());
            return;
        }

        let is_playing_now =
            self.has_media || self.pending_load.is_some() || self.pending_stream.is_some();
        let path_owned = path.to_string();

        if is_video_extension(p_ref) {
            self.playlist.add_paths(&[path_owned.clone()]);
        } else {
            let already = self.playlist.items.iter().any(|it| it.path == path_owned);
            if !already {
                self.playlist.items.push(PlaylistItem {
                    path: path_owned.clone(),
                    title: extract_file_name(path),
                    ephemeral: false,
                });
            }
        }

        if !is_playing_now {
            if let Some(idx) = self
                .playlist
                .items
                .iter()
                .position(|it| it.path == path_owned)
            {
                self.play_playlist_index(idx, window);
            } else {
                self.start_playback_path(path, window);
            }
        } else {
            self.playlist_switch_prompt = false;
            self.save_last_session_snapshot();
            self.playback_store.save();
            self.top_alert = Some((
                format!("Añadido a la lista: {}", extract_file_name(path)),
                Instant::now() + Duration::from_secs(3),
            ));
        }
    }

    pub(crate) fn play_playlist_index(&mut self, idx: usize, window: &mut Window) {
        if let Some(target_path) = self.playlist.switch_to_index(idx) {
            self.start_playback_path(&target_path, window);
        }
    }

    pub(crate) fn play_next(&mut self, auto_advance: bool, window: &mut Window) {
        if let Some(next_idx) = self.playlist.next_index(auto_advance) {
            self.play_playlist_index(next_idx, window);
        }
    }

    pub(crate) fn play_prev(&mut self, window: &mut Window) {
        if let Some(prev_idx) = self.playlist.prev_index() {
            self.play_playlist_index(prev_idx, window);
        }
    }

    pub(crate) fn apply_seek_from_x(&mut self, click_x: f32, win_width: f32, exact: bool) {
        let eff_duration = self.playback.duration.max(self.known_stream_duration);
        if eff_duration <= 0.0 {
            return;
        }
        let bar_start = 84.0;
        let bar_width = (win_width - 168.0).max(1.0);
        let ratio = ((click_x - bar_start) / bar_width).clamp(0.0, 1.0) as f64;
        let max_pos = (eff_duration - 0.05).max(0.0);
        let new_pos = (eff_duration * ratio).clamp(0.0, max_pos);

        self.playback.time_pos = new_pos;
        self.playback.duration = eff_duration;
        self.eof_handled = false;
        self.last_seek_at = Instant::now();
        self.wake_controls();
        self.lock_worker_sync_ms(if exact { 950 } else { 500 });

        if exact || self.last_seek_cmd.elapsed() >= Duration::from_millis(70) {
            self.last_seek_cmd = Instant::now();
            if let Some(p) = self.engine.clone() {
                p.command_str(&format!("seek {:.3} absolute+exact", new_pos));
                p.show_osd_text(&format!(
                    "{} / {}",
                    format_time(new_pos),
                    format_time(eff_duration)
                ));
            }
        }
    }

    pub(crate) fn handle_controls_bar_action(
        &mut self,
        action: ControlsBarAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            ControlsBarAction::WakeControls => {
                self.wake_controls();
            }
            ControlsBarAction::SeekStart(x, win_width) => {
                if !self.is_live_stream() {
                    self.is_seeking = true;
                    self.apply_seek_from_x(x, win_width, false);
                }
            }
            ControlsBarAction::SeekMove(x, win_width) => {
                if self.is_seeking && !self.is_live_stream() {
                    self.apply_seek_from_x(x, win_width, false);
                }
            }
            ControlsBarAction::SeekEnd(x, win_width) => {
                if self.is_seeking {
                    self.is_seeking = false;
                    if !self.is_live_stream() {
                        self.apply_seek_from_x(x, win_width, true);
                    }
                }
            }
            ControlsBarAction::Prev => {
                self.close_all_menus();
                self.play_prev(window);
            }
            ControlsBarAction::TogglePlay => {
                self.close_all_menus();
                if let Some(p) = self.engine.clone() {
                    p.toggle_pause();
                    self.playback.paused = !self.playback.paused;
                    self.wake_controls();
                    self.lock_worker_sync();
                }
            }
            ControlsBarAction::Next => {
                self.close_all_menus();
                self.play_next(false, window);
            }
            ControlsBarAction::SeekRelative(delta) => {
                self.close_all_menus();
                if !self.is_live_stream() {
                    if let Some(p) = self.engine.clone() {
                        let eff_duration = self.playback.duration.max(self.known_stream_duration);
                        p.command_str(&format!("seek {:.0} exact", delta));
                        let target = if delta >= 0.0 {
                            (self.playback.time_pos + delta).min(eff_duration)
                        } else {
                            (self.playback.time_pos + delta).max(0.0)
                        };
                        self.playback.time_pos = target;
                        self.playback.duration = eff_duration;
                        self.last_seek_at = Instant::now();
                        self.wake_controls();
                        self.lock_worker_sync_ms(600);
                        p.show_osd_text(&format!(
                            "{} / {}",
                            format_time(target),
                            format_time(eff_duration)
                        ));
                    }
                }
            }
            ControlsBarAction::OpenFile => {
                self.close_all_menus();
                self.pick_media_dialog(window, cx);
            }
            ControlsBarAction::TogglePlaylist => {
                self.wake_controls();
                let was_open = self.playlist_panel_open;
                self.close_all_menus();
                self.playlist_panel_open = !was_open;
            }
            ControlsBarAction::ToggleThemeSelector => {
                self.wake_controls();
                let was_open = self.theme_selector_open;
                self.close_all_menus();
                self.theme_selector_open = !was_open;
            }
            ControlsBarAction::ToggleTracksMenu => {
                self.wake_controls();
                let was_open = self.tracks_menu_open;
                self.close_all_menus();
                self.tracks_menu_open = !was_open;
            }
            ControlsBarAction::ToggleQualityMenu => {
                if self.is_playing_ready_temp() {
                    return;
                }
                self.wake_controls();
                let was_open = self.quality_menu_open;
                self.close_all_menus();
                self.quality_menu_open = !was_open;
            }
            ControlsBarAction::ToggleTempDownload => {
                self.wake_controls();
                self.close_all_menus();
                if let Some(url) = self.current_media_path.clone() {
                    if streaming::is_stream_url(&url) && !self.is_live_stream() {
                        let title = self
                            .current_stream_title
                            .clone()
                            .unwrap_or_else(|| streaming::stream_display_title(&url));
                        match self.temp_cache.status_for(&url) {
                            TempDownloadStatus::Downloading { .. } => {
                                self.pending_temp_cancel = Some((url, title));
                            }
                            TempDownloadStatus::Ready(_) => {
                                self.top_alert = Some((
                                    "Ya está descargado de forma temporal (se borrará al cerrar)."
                                        .to_string(),
                                    Instant::now() + Duration::from_secs(5),
                                ));
                            }
                            TempDownloadStatus::Idle | TempDownloadStatus::Error(_) => {
                                self.open_temp_download_for_url(url, title);
                            }
                        }
                    }
                }
            }
            ControlsBarAction::ToggleLiveChat => {
                self.wake_controls();
                self.close_all_menus();
                self.toggle_live_chat();
            }
            ControlsBarAction::ToggleMute => {
                self.close_all_menus();
                if let Some(p) = self.engine.clone() {
                    p.command_str("cycle mute");
                    self.playback.muted = !self.playback.muted;
                    self.wake_controls();
                    self.lock_worker_sync();
                    if self.playback.muted {
                        p.show_osd_text("Volumen: Silenciado");
                    } else {
                        p.show_osd_text(&format!("Volumen: {:.0}%", self.playback.volume));
                    }
                }
            }
            ControlsBarAction::OpenVolumePopover => {
                self.volume_popover_open = true;
                self.wake_controls();
            }
            ControlsBarAction::CloseVolumePopover => {
                if !self.is_dragging_volume {
                    self.volume_popover_open = false;
                }
            }
            ControlsBarAction::VolumeDragStart(x, win_width) => {
                self.is_dragging_volume = true;
                self.apply_volume_from_x(x, win_width);
            }
            ControlsBarAction::VolumeDragMove(x, win_width) => {
                self.wake_controls();
                if self.is_dragging_volume {
                    self.apply_volume_from_x(x, win_width);
                }
            }
            ControlsBarAction::VolumeDragEnd => {
                if self.is_dragging_volume {
                    self.is_dragging_volume = false;
                    self.config.save();
                }
            }
            ControlsBarAction::ToggleFullscreen => {
                self.close_all_menus();
                self.wake_controls();
                window.toggle_fullscreen();
            }
        }
    }

    pub(crate) fn handle_tracks_menu_action(
        &mut self,
        action: TracksMenuAction,
        cx: &mut Context<Self>,
    ) {
        match action {
            TracksMenuAction::SelectTab(tab) => {
                self.tracks_menu_tab = tab;
            }
            TracksMenuAction::AddSubtitleFile => {
                self.pick_subtitle_dialog(cx);
                self.close_all_menus();
            }
            TracksMenuAction::SelectSubtitleTrack(id, label) => {
                self.select_subtitle_and_remember(id, &label);
                self.close_all_menus();
            }
            TracksMenuAction::SelectAudioTrack(id, label) => {
                if let Some(p) = self.engine.clone() {
                    p.set_audio_track(id);
                    p.show_osd_text(&format!("Audio: {}", label));
                }
                self.close_all_menus();
            }
            TracksMenuAction::AdjustSubDelay(delta) => {
                self.adjust_sub_delay(delta);
            }
            TracksMenuAction::AdjustAudioDelay(delta) => {
                self.adjust_audio_delay(delta);
            }
            TracksMenuAction::SetFontFamily(fname) => {
                self.config.sub_style.font_family = fname;
                self.apply_sub_style_to_engine();
            }
            TracksMenuAction::SetColorHex(hex_val) => {
                self.sub_color_hex = hex_val;
                self.apply_sub_style_to_engine();
            }
            TracksMenuAction::ApplyOptimalContrast => {
                self.sub_color_hex = "#F5EED8".to_string();
                self.config.sub_style.border_size = 2.5;
                self.config.sub_style.shadow_offset = 2.5;
                self.config.sub_style.back_opacity = 45;
                self.config.sub_style.text_opacity = 100;
                self.apply_sub_style_to_engine();
            }
            TracksMenuAction::AdjustFontSize(delta) => {
                self.config.sub_style.font_size =
                    (self.config.sub_style.font_size + delta).clamp(28.0, 84.0);
                self.apply_sub_style_to_engine();
            }
            TracksMenuAction::ToggleBold => {
                self.config.sub_style.bold = !self.config.sub_style.bold;
                self.apply_sub_style_to_engine();
            }
            TracksMenuAction::ToggleItalic => {
                self.config.sub_style.italic = !self.config.sub_style.italic;
                self.apply_sub_style_to_engine();
            }
            TracksMenuAction::ToggleUnderline => {
                self.config.sub_style.underline = !self.config.sub_style.underline;
                self.apply_sub_style_to_engine();
            }
            TracksMenuAction::CycleTextOpacity => {
                self.config.sub_style.text_opacity = match self.config.sub_style.text_opacity {
                    100 => 85,
                    85 => 70,
                    _ => 100,
                };
                self.apply_sub_style_to_engine();
            }
            TracksMenuAction::CycleBorderSize => {
                self.config.sub_style.border_size = if self.config.sub_style.border_size < 0.5 {
                    1.5
                } else if self.config.sub_style.border_size < 2.0 {
                    2.5
                } else if self.config.sub_style.border_size < 3.0 {
                    3.5
                } else {
                    0.0
                };
                self.apply_sub_style_to_engine();
            }
            TracksMenuAction::CycleShadowOffset => {
                self.config.sub_style.shadow_offset = if self.config.sub_style.shadow_offset < 0.5 {
                    2.5
                } else if self.config.sub_style.shadow_offset < 3.5 {
                    4.5
                } else if self.config.sub_style.shadow_offset < 5.5 {
                    6.5
                } else {
                    0.0
                };
                self.apply_sub_style_to_engine();
            }
            TracksMenuAction::CycleBackOpacity => {
                self.config.sub_style.back_opacity = match self.config.sub_style.back_opacity {
                    0 => 45,
                    45 => 75,
                    75 => 90,
                    _ => 0,
                };
                self.apply_sub_style_to_engine();
            }
            TracksMenuAction::CycleWidth => {
                let (next_margin, next_chars) = match self.config.sub_style.margin_x {
                    25 => (120, 44),
                    120 => (240, 34),
                    _ => (25, 56),
                };
                self.config.sub_style.margin_x = next_margin;
                self.config.sub_style.max_chars_per_line = next_chars;
                self.apply_sub_style_to_engine();
            }
            TracksMenuAction::ResetSubStyle => {
                self.sub_color_hex = "#FFFFFF".to_string();
                self.config.sub_style = SubtitleStyleConfig::default();
                self.apply_sub_style_to_engine();
            }
        }
    }

    pub(crate) fn pick_media_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Seleccionar video".into()),
        });

        let win_handle = window.window_handle();

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                if let Some(path) = paths.first() {
                    let path_str = path.to_string_lossy().to_string();
                    let _ = win_handle.update(cx, |_, window, cx| {
                        let _ = this.update(cx, |app, cx| {
                            app.open_single_file_from_dialog(&path_str, window);
                            cx.notify();
                        });
                    });
                }
            }
        })
        .detach();
    }

    pub(crate) fn handle_added_playlist_paths(&mut self, strs: &[String], window: &mut Window) {
        let collected_paths = collect_paths_from_inputs(strs);
        if collected_paths.is_empty() {
            self.show_error_notice("No se encontraron videos compatibles".into());
            return;
        }

        let progress_items = self.playback_store.inspect_paths_progress(&collected_paths);
        if !progress_items.is_empty() {
            self.pending_folder_progress = Some(FolderProgressPrompt {
                raw_paths: strs.to_vec(),
                collected_paths,
                progress_items,
            });
            return;
        }

        self.finalize_added_playlist_paths(strs, true, window);
    }

    pub(crate) fn finalize_added_playlist_paths(
        &mut self,
        strs: &[String],
        resume_latest: bool,
        window: &mut Window,
    ) {
        let was_empty = self.playlist.items.is_empty();
        self.playlist.add_paths(strs);
        if self.playlist.items.is_empty() {
            self.show_error_notice("No se encontraron videos compatibles".into());
            return;
        }
        if !self.has_media && self.pending_load.is_none() && self.pending_stream.is_none() {
            self.playlist_switch_prompt = false;
            let paths: Vec<String> = self.playlist.items.iter().map(|i| i.path.clone()).collect();
            let target_idx = if resume_latest {
                self.playback_store
                    .latest_index_for_paths(&paths)
                    .unwrap_or(0)
            } else {
                0
            };
            self.play_playlist_index(target_idx, window);
        } else if self.has_media {
            if let Some(cur_path) = self.current_media_path.as_deref() {
                if let Some(found_idx) = self
                    .playlist
                    .items
                    .iter()
                    .position(|it| it.path == cur_path)
                {
                    self.playlist.items[found_idx].ephemeral = false;
                    self.playlist.current_index = Some(found_idx);
                    self.playlist_switch_prompt = false;
                    self.save_last_session_snapshot();
                    self.playback_store.save();
                    return;
                }
            }
            if was_empty {
                self.playlist_switch_prompt = true;
            }
        }
    }

    pub(crate) fn pick_playlist_files_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Añadir videos a la lista".into()),
        });

        let win_handle = window.window_handle();

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                let strs: Vec<String> = paths
                    .iter()
                    .map(|p| p.to_string_lossy().to_string())
                    .collect();
                let _ = win_handle.update(cx, |_, window, cx| {
                    let _ = this.update(cx, |app, cx| {
                        app.handle_added_playlist_paths(&strs, window);
                        cx.notify();
                    });
                });
            }
        })
        .detach();
    }

    pub(crate) fn pick_playlist_folder_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Seleccionar carpeta de videos o serie".into()),
        });

        let win_handle = window.window_handle();

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                let strs: Vec<String> = paths
                    .iter()
                    .map(|p| p.to_string_lossy().to_string())
                    .collect();
                let _ = win_handle.update(cx, |_, window, cx| {
                    let _ = this.update(cx, |app, cx| {
                        app.handle_added_playlist_paths(&strs, window);
                        cx.notify();
                    });
                });
            }
        })
        .detach();
    }

    pub(crate) fn load_external_subtitle(&mut self, path: &str) {
        let sub_name = extract_file_name(path);
        let Ok(meta) = std::fs::metadata(path) else {
            self.show_error_notice(format!("No se pudo leer el subtítulo «{}»", sub_name));
            return;
        };
        if meta.len() < 10 {
            self.show_error_notice(format!(
                "El archivo de subtítulos «{}» está vacío o incompleto",
                sub_name
            ));
            return;
        }
        if let Some(p) = self.engine.clone() {
            p.add_subtitle(path);
            p.show_osd_text(&format!("Subtítulo cargado: {}", sub_name));
            self.sub_check_deadline = Some(Instant::now() + Duration::from_secs(3));
        }
    }

    pub(crate) fn pick_subtitle_dialog(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Seleccionar archivo de subtítulos".into()),
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                if let Some(path) = paths.first() {
                    let path_str = path.to_string_lossy().to_string();
                    let _ = this.update(cx, |app, cx| {
                        app.load_external_subtitle(&path_str);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn pick_theme_dialog(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Importar tema (.json)".into()),
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                if let Some(path) = paths.first() {
                    let path_clone = path.clone();
                    let _ = this.update(cx, |app, cx| {
                        match import_theme_file(&path_clone) {
                            Ok(new_theme) => {
                                let (themes, warnings) = load_all_themes_with_warnings();
                                app.themes = themes;
                                app.startup_theme_warnings = warnings;
                                app.apply_theme(&new_theme.id);
                                app.theme_error = None;
                            }
                            Err(err) => {
                                app.theme_error = Some(err);
                            }
                        }
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub(crate) fn apply_preferred_subtitle_if_needed(&mut self) {
        if self.preferred_sub_applied || self.tracks.is_empty() {
            return;
        }
        self.preferred_sub_applied = true;

        let Some(ref pref) = self.config.preferred_sub_lang else {
            return;
        };

        let sub_tracks: Vec<&TrackInfo> = self
            .tracks
            .iter()
            .filter(|t| t.track_type == "sub")
            .collect();
        if sub_tracks.is_empty() {
            return;
        }

        let matching = sub_tracks
            .iter()
            .filter(|t| normalize_lang(&t.lang) == *pref)
            .min_by_key(|t| if t.is_bitmap_subtitle() { 1 } else { 0 });

        if let Some(target) = matching {
            if !target.selected {
                if let Some(ref p) = self.engine {
                    p.set_subtitle_track(Some(target.id));
                }
            }
            if target.is_bitmap_subtitle() {
                self.sub_check_deadline = Some(Instant::now() + Duration::from_secs(3));
            }
        }
    }
}
